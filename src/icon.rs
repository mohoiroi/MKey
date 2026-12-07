//! Module biểu tượng MKey tách biệt rõ ràng:
//! 1. Logo ứng dụng (`create_brand_icon`): logo đỏ thẫm khắc âm chữ `V` tạo hình `M` trên nền trắng bo góc.
//! 2. Biểu tượng khay hệ thống (`create_tray_icon`): nền TRONG SUỐT hoàn toàn, chữ `V` / `E`
//!    render bằng `Segoe UI Bold` độ phân giải cao, tự căn chỉnh khung quang học (86% chiều cao)
//!    và tô màu tùy chọn theo `TrayIconColor`.

use crate::config::TrayIconColor;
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

/// Render logo MKey đỏ thẫm (`#8E0000`) khắc âm chữ `V` tạo hình `M` trên nền trắng bo góc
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

                    let d_tile = sd_rounded_box(nx, ny, 0.94, 0.94, 0.24);
                    if d_tile > 0.0 {
                        continue;
                    }

                    // Khối chữ nhật bo góc đỏ thẫm (#8E0000) cắt âm hình chữ V mở xuống đáy
                    let d_box = sd_rounded_box(nx, ny, 0.72, 0.62, 0.14);
                    let d_arm_l = sd_capsule(nx, ny, -0.32, -0.24, 0.0, 0.72, 0.118);
                    let d_arm_r = sd_capsule(nx, ny, 0.32, -0.24, 0.0, 0.72, 0.118);
                    let d_v = smin(d_arm_l, d_arm_r, 0.045);
                    let d_mark = smax(d_box, -d_v, 0.055);

                    let (r, g, b) = if d_mark <= 0.0 {
                        (142.0_f32, 0.0_f32, 0.0_f32)
                    } else if d_tile > -0.032 {
                        (226.0_f32, 226.0_f32, 230.0_f32)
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

/// Cắt sát khung mực của glyph trắng trên nền đen, căn giữa quang học (lấp ~86% chiều cao)
/// rồi lấy mẫu diện tích 4x4 sang buffer BGRA premultiplied theo màu `(r, g, b)` trên nền trong suốt 100%.
pub fn rasterize_cropped_glyph_to_bgra(
    hi_bgra: &[u8],
    hi_size: u32,
    out_size: u32,
    rgb: (u8, u8, u8),
) -> Vec<u8> {
    let hs = hi_size as usize;
    let os = out_size as usize;
    let mut out = vec![0u8; os * os * 4];

    // 1. Tìm bounding-box thực tế của nét chữ (bỏ khoảng trắng thừa của font metric)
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

    let bw = (max_x - min_x + 1) as f32;
    let bh = (max_y - min_y + 1) as f32;
    let target_h = (os as f32) * 0.86;
    let target_w_max = (os as f32) * 0.84;
    let scale = (target_h / bh).min(target_w_max / bw);
    let draw_w = bw * scale;
    let draw_h = bh * scale;
    let off_x = ((os as f32) - draw_w) * 0.5;
    let off_y = ((os as f32) - draw_h) * 0.5;

    let (cr, cg, cb) = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);

    // 2. Lấy mẫu 4x4 subpixel song tuyến vào lưới đích -> chữ to cân đối, viền mượt sắc nét
    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    let sample_bilinear = |sx: f32, sy: f32| -> f32 {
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

    for py in 0..os {
        for px in 0..os {
            let mut acc = 0.0f32;
            for sy in 0..SUB {
                let dy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                let src_y = min_y as f32 + (dy - off_y) / scale;
                if src_y < (min_y as f32 - 0.5) || src_y > (max_y as f32 + 0.5) {
                    continue;
                }
                for sx in 0..SUB {
                    let dx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let src_x = min_x as f32 + (dx - off_x) / scale;
                    if src_x < (min_x as f32 - 0.5) || src_x > (max_x as f32 + 0.5) {
                        continue;
                    }
                    acc += sample_bilinear(src_x, src_y);
                }
            }
            let cov = (acc * INV_SUB2).clamp(0.0, 1.0);
            if cov > 0.004 {
                // Nhấn gamma 0.84 để nét chữ nổi bật, sắc nét ở kích thước khay 16-24px
                let alpha = cov.powf(0.84).clamp(0.0, 1.0);
                let idx = (py * os + px) * 4;
                out[idx] = (cb * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (cg * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (cr * alpha).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    out
}

/// Tạo `HICON` khay hệ thống nền trong suốt hoàn toàn, chữ `V` / `E` sắc nét theo `TrayIconColor`.
#[cfg(windows)]
pub unsafe fn create_tray_icon(vietnamese: bool, color: TrayIconColor) -> HICON {
    let size = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
    let hi_size: u32 = 128;
    let hi_i = hi_size as i32;

    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = hi_i;
    bmi.bmiHeader.biHeight = -hi_i; // Top-down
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
        let font_h = -108;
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
        final_pixels = rasterize_cropped_glyph_to_bgra(hi_slice, hi_size, size, color.rgb());
        DeleteObject(hbm_hi as _);
    }

    hicon_from_bgra(&final_pixels, size)
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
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
