//! Module biểu tượng MKey tách biệt rõ ràng:
//! 1. Logo ứng dụng (`create_brand_icon`): khối squircle đỏ thẫm (`#8E0000`) full-bleed khắc âm chữ `V` trắng mở đáy.
//! 2. Biểu tượng khay hệ thống (`create_tray_icon`): nền TRONG SUỐT hoàn toàn, chữ `V` / `E`
//!    render bằng `Segoe UI Bold` độ phân giải cao, hỗ trợ tùy chỉnh cả **màu trong** và **màu viền** RGB đầy đủ.

#[cfg(windows)]
use crate::platform::to_wide;
#[cfg(windows)]
use std::mem::{size_of, zeroed};
#[cfg(windows)]
use std::ptr::null_mut;
#[cfg(windows)]
use windows_sys::Win32::Foundation::RECT;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, FillRect, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_BOLD, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXICON, SM_CXSMICON,
};

/// Render logo MKey squircle đỏ thẫm (`#8E0000`) full-bleed khắc âm chữ `V` trắng mở xuống đáy
/// (premultiplied BGRA, siêu lấy mẫu 4x4 SSAA) cho thanh tiêu đề, Taskbar và trang Thông tin.
pub fn render_brand_logo_bgra(size: u32) -> Vec<u8> {
    let s = size as usize;
    let mut pixels = vec![0u8; s * s * 4];
    let inv = 1.0 / (size as f32);

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    for py in 0..s {
        for px in 0..s {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for sy in 0..SUB {
                let fy = (py as f32 + (sy as f32 + 0.5) / SUB as f32) * inv;
                for sx in 0..SUB {
                    let fx = (px as f32 + (sx as f32 + 0.5) / SUB as f32) * inv;
                    let nx = fx * 2.0 - 1.0;
                    let ny = fy * 2.0 - 1.0;

                    // Khối squircle bo tròn mềm toàn khung (superellipse p = 4.6) đúng tỷ lệ logo mới
                    let d_outer = sd_squircle(nx, ny, 0.96, 4.6);
                    if d_outer > 0.0 {
                        continue;
                    }

                    // Chữ V trắng đậm bo tròn 2 đầu trên và mở thoáng xuống mép dưới
                    let d_arm_l = sd_capsule(nx, ny, -0.56, -0.34, 0.0, 1.02, 0.175);
                    let d_arm_r = sd_capsule(nx, ny, 0.56, -0.34, 0.0, 1.02, 0.175);
                    let d_v = smin(d_arm_l, d_arm_r, 0.06);
                    let d_red = smax(d_outer, -d_v, 0.065);

                    let (r, g, b) = if d_red <= 0.0 {
                        (142.0_f32, 0.0_f32, 0.0_f32)
                    } else {
                        (255.0_f32, 255.0_f32, 255.0_f32)
                    };

                    acc_r += r;
                    acc_g += g;
                    acc_b += b;
                    acc_a += 1.0;
                }
            }

            let alpha = (acc_a * INV_SUB2).clamp(0.0, 1.0);
            let idx = (py * s + px) * 4;
            if alpha > 0.0 {
                pixels[idx] = (acc_b * INV_SUB2).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 1] = (acc_g * INV_SUB2).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 2] = (acc_r * INV_SUB2).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    pixels
}

/// Cắt sát khung mực của glyph trắng trên nền đen, tùy chọn tạo viền tròn sắc nét quanh nét chữ,
/// rồi lấy mẫu 4x4 sang buffer BGRA premultiplied với màu trong `fill_rgb` và màu viền `border_rgb`.
pub fn rasterize_cropped_glyph_to_bgra(
    hi_bgra: &[u8],
    hi_size: u32,
    out_size: u32,
    fill_rgb: [u8; 3],
    border_rgb: Option<[u8; 3]>,
) -> Vec<u8> {
    let hs = hi_size as usize;
    let os = out_size as usize;
    let mut out = vec![0u8; os * os * 4];

    // 1. Tìm bounding-box thực tế của nét chữ
    let mut min_x = hs;
    let mut min_y = hs;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..hs {
        for x in 0..hs {
            let luma = hi_bgra[(y * hs + x) * 4 + 2];
            if luma > 12 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    if !found {
        return out;
    }

    // 2. Nếu có màu viền -> tạo mask giãn hình tròn bán kính 5px (tỷ lệ tối ưu ~1px ở icon 16-24px, giữ khe chữ E thoáng sắc nét)
    let has_border = border_rgb.is_some();
    let rad: i32 = if has_border { 5 } else { 0 };
    let border_mask = if has_border {
        let mut mask = vec![0u8; hs * hs];
        let mut offsets = Vec::new();
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                if dx * dx + dy * dy <= rad * rad + 2 {
                    offsets.push((dx, dy));
                }
            }
        }
        let y_lo = min_y.saturating_sub(rad as usize);
        let y_hi = (max_y + rad as usize).min(hs - 1);
        let x_lo = min_x.saturating_sub(rad as usize);
        let x_hi = (max_x + rad as usize).min(hs - 1);
        for y in y_lo..=y_hi {
            for x in x_lo..=x_hi {
                let mut best = 0u8;
                for &(dx, dy) in &offsets {
                    let sx = x as i32 + dx;
                    let sy = y as i32 + dy;
                    if sx >= 0 && sy >= 0 && sx < hs as i32 && sy < hs as i32 {
                        let v = hi_bgra[(sy as usize * hs + sx as usize) * 4 + 2];
                        if v > best {
                            best = v;
                            if best == 255 {
                                break;
                            }
                        }
                    }
                }
                mask[y * hs + x] = best;
            }
        }
        Some(mask)
    } else {
        None
    };

    let pad = rad as usize;
    let crop_x0 = min_x.saturating_sub(pad);
    let crop_y0 = min_y.saturating_sub(pad);
    let crop_x1 = (max_x + pad).min(hs - 1);
    let crop_y1 = (max_y + pad).min(hs - 1);

    let bw = (crop_x1 - crop_x0 + 1) as f32;
    let bh = (crop_y1 - crop_y0 + 1) as f32;
    let target_h = (os as f32) * if has_border { 0.90 } else { 0.86 };
    let target_w_max = (os as f32) * if has_border { 0.88 } else { 0.84 };
    let scale = (target_h / bh).min(target_w_max / bw);
    let draw_w = bw * scale;
    let draw_h = bh * scale;
    let off_x = ((os as f32) - draw_w) * 0.5;
    let off_y = ((os as f32) - draw_h) * 0.5;

    let (fr, fg, fb) = (fill_rgb[0] as f32, fill_rgb[1] as f32, fill_rgb[2] as f32);
    let (br, bg, bb) = border_rgb
        .map(|c| (c[0] as f32, c[1] as f32, c[2] as f32))
        .unwrap_or((0.0, 0.0, 0.0));

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    let sample_fill = |sx: f32, sy: f32| -> f32 {
        if sx < 0.0 || sy < 0.0 || sx >= (hs - 1) as f32 || sy >= (hs - 1) as f32 {
            return 0.0;
        }
        let x0 = sx.floor() as usize;
        let y0 = sy.floor() as usize;
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        let g = |x: usize, y: usize| hi_bgra[(y * hs + x) * 4 + 2] as f32 / 255.0;
        let top = g(x0, y0) * (1.0 - fx) + g(x0 + 1, y0) * fx;
        let bot = g(x0, y0 + 1) * (1.0 - fx) + g(x0 + 1, y0 + 1) * fx;
        top * (1.0 - fy) + bot * fy
    };

    let sample_border = |mask: &[u8], sx: f32, sy: f32| -> f32 {
        if sx < 0.0 || sy < 0.0 || sx >= (hs - 1) as f32 || sy >= (hs - 1) as f32 {
            return 0.0;
        }
        let x0 = sx.floor() as usize;
        let y0 = sy.floor() as usize;
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        let g = |x: usize, y: usize| mask[y * hs + x] as f32 / 255.0;
        let top = g(x0, y0) * (1.0 - fx) + g(x0 + 1, y0) * fx;
        let bot = g(x0, y0 + 1) * (1.0 - fx) + g(x0 + 1, y0 + 1) * fx;
        top * (1.0 - fy) + bot * fy
    };

    for py in 0..os {
        for px in 0..os {
            let mut acc_f = 0.0_f32;
            let mut acc_b = 0.0_f32;
            for sy in 0..SUB {
                let dy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                let src_y = crop_y0 as f32 + (dy - off_y) / scale;
                if src_y < (crop_y0 as f32 - 0.5) || src_y > (crop_y1 as f32 + 0.5) {
                    continue;
                }
                for sx in 0..SUB {
                    let dx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let src_x = crop_x0 as f32 + (dx - off_x) / scale;
                    if src_x < (crop_x0 as f32 - 0.5) || src_x > (crop_x1 as f32 + 0.5) {
                        continue;
                    }
                    acc_f += sample_fill(src_x, src_y);
                    if let Some(ref mask) = border_mask {
                        acc_b += sample_border(mask, src_x, src_y);
                    }
                }
            }

            let af = (acc_f * INV_SUB2).clamp(0.0, 1.0);
            let ab = (acc_b * INV_SUB2).clamp(0.0, 1.0);

            if has_border {
                let alpha_b = if ab > 0.004 { ab.powf(0.84).clamp(0.0, 1.0) } else { 0.0 };
                let alpha_f = if af > 0.004 { af.powf(0.86).clamp(0.0, 1.0) } else { 0.0 };
                // Hòa trộn premultiplied: chữ (fill) nằm trên lớp viền (border) trên nền trong suốt
                let inv_f = 1.0 - alpha_f;
                let out_a = (alpha_f + alpha_b * inv_f).clamp(0.0, 1.0);
                if out_a > 0.004 {
                    let out_r = fr * alpha_f + br * alpha_b * inv_f;
                    let out_g = fg * alpha_f + bg * alpha_b * inv_f;
                    let out_b = fb * alpha_f + bb * alpha_b * inv_f;
                    let idx = (py * os + px) * 4;
                    out[idx] = out_b.round().clamp(0.0, 255.0) as u8;
                    out[idx + 1] = out_g.round().clamp(0.0, 255.0) as u8;
                    out[idx + 2] = out_r.round().clamp(0.0, 255.0) as u8;
                    out[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            } else if af > 0.004 {
                let alpha = af.powf(0.84).clamp(0.0, 1.0);
                let idx = (py * os + px) * 4;
                out[idx] = (fb * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (fg * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (fr * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    out
}

/// Render buffer BGRA premultiplied cho biểu tượng khay hệ thống (`V` / `E`) có màu trong & màu viền tùy chỉnh
/// (dùng chung cho cả `create_tray_icon` và ô xem trước trực tiếp trong UI).
#[cfg(windows)]
pub unsafe fn render_tray_icon_bgra(
    vietnamese: bool,
    size: u32,
    fill_rgb: [u8; 3],
    border_rgb: Option<[u8; 3]>,
) -> Vec<u8> {
    let hi_size: u32 = 128;
    let hi_i = hi_size as i32;

    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = hi_i;
    bmi.bmiHeader.biHeight = -hi_i;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits_ptr: *mut std::ffi::c_void = null_mut();
    let hbm_hi = CreateDIBSection(
        null_mut(),
        &bmi,
        DIB_RGB_COLORS,
        &mut bits_ptr,
        null_mut(),
        0,
    );

    let mut final_pixels = vec![0u8; (size * size * 4) as usize];

    if !hbm_hi.is_null() && !bits_ptr.is_null() {
        let mem_dc = CreateCompatibleDC(null_mut());
        let old_bmp = SelectObject(mem_dc, hbm_hi as _);

        let black_brush = CreateSolidBrush(0x0000_0000);
        let full_rc = RECT {
            left: 0,
            top: 0,
            right: hi_i,
            bottom: hi_i,
        };
        FillRect(mem_dc, &full_rc, black_brush);
        DeleteObject(black_brush as _);

        let font_fam = to_wide("Segoe UI");
        let font_h = -104;
        let font = CreateFontW(
            font_h,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            DEFAULT_PITCH as u32,
            font_fam.as_ptr(),
        );
        let old_font = SelectObject(mem_dc, font as _);
        SetBkMode(mem_dc, TRANSPARENT as i32);
        SetTextColor(mem_dc, 0x00FF_FFFF);

        let glyph = to_wide(if vietnamese { "V" } else { "E" });
        let mut text_rc = full_rc;
        DrawTextW(
            mem_dc,
            glyph.as_ptr(),
            1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        SelectObject(mem_dc, old_font);
        DeleteObject(font as _);
        SelectObject(mem_dc, old_bmp);
        DeleteDC(mem_dc);

        let hi_slice = std::slice::from_raw_parts(
            bits_ptr as *const u8,
            (hi_size * hi_size * 4) as usize,
        );
        final_pixels = rasterize_cropped_glyph_to_bgra(hi_slice, hi_size, size, fill_rgb, border_rgb);
        DeleteObject(hbm_hi as _);
    }

    final_pixels
}

/// Tạo `HICON` khay hệ thống nền trong suốt hoàn toàn, chữ `V` / `E` sắc nét với màu trong & màu viền tùy chỉnh.
#[cfg(windows)]
pub unsafe fn create_tray_icon(
    vietnamese: bool,
    fill_rgb: [u8; 3],
    border_rgb: Option<[u8; 3]>,
) -> HICON {
    let size = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
    let final_pixels = render_tray_icon_bgra(vietnamese, size, fill_rgb, border_rgb);
    hicon_from_bgra(&final_pixels, size)
}

fn sd_squircle(px: f32, py: f32, radius: f32, power: f32) -> f32 {
    let ax = px.abs();
    let ay = py.abs();
    let norm = (ax.powf(power) + ay.powf(power)).powf(1.0 / power);
    norm - radius
}

fn sd_capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h) - r
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// Tạo `HICON` logo ứng dụng MKey (đỏ thẫm khắc âm V trên nền trắng bo góc) cho thanh tiêu đề & Taskbar.
#[cfg(windows)]
pub unsafe fn create_brand_icon(small: bool) -> HICON {
    let metric = if small { SM_CXSMICON } else { SM_CXICON };
    let size = GetSystemMetrics(metric).max(if small { 16 } else { 32 }) as u32;
    let pixels = render_brand_logo_bgra(size);
    hicon_from_bgra(&pixels, size)
}

#[cfg(windows)]
unsafe fn hicon_from_bgra(pixels: &[u8], size: u32) -> HICON {
    let s = size as i32;
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = s;
    bmi.bmiHeader.biHeight = -s;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits_ptr: *mut std::ffi::c_void = null_mut();
    let hbm_color = CreateDIBSection(
        null_mut(),
        &bmi,
        DIB_RGB_COLORS,
        &mut bits_ptr,
        null_mut(),
        0,
    );
    if !hbm_color.is_null() && !bits_ptr.is_null() {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits_ptr as *mut u8, pixels.len());
    }

    let mask_bytes = vec![0u8; ((size * size) as usize).div_ceil(8)];
    let hbm_mask = CreateBitmap(s, s, 1, 1, mask_bytes.as_ptr() as *const _);
    let icon_info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = CreateIconIndirect(&icon_info);
    if !hbm_color.is_null() {
        DeleteObject(hbm_color as _);
    }
    if !hbm_mask.is_null() {
        DeleteObject(hbm_mask as _);
    }
    hicon
}
