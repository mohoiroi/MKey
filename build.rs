//! Build script nhúng biểu tượng ứng dụng `MKey.ico` đa độ phân giải (16→256px)
//! và thông tin phiên bản PE (`VS_VERSION_INFO`) trực tiếp vào `MKey.exe` — không cần crate ngoài.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let ico_path = out_dir.join("mkey.ico");
    let rc_path = out_dir.join("mkey.rc");
    let res_obj = out_dir.join("mkey_res.o");

    // 1. Tạo tệp mkey.ico đa độ phân giải (16, 24, 32, 48, 64, 128 px) chuẩn DIB 32-bit
    // Tránh nhúng 256px DIB không nén (bWidth=0) vì Windows 11 Explorer yêu cầu PNG cho cỡ 256px
    let ico_bytes = build_multi_size_ico(&[16, 24, 32, 48, 64, 128]);
    fs::write(&ico_path, &ico_bytes).expect("Failed to write mkey.ico");

    // 2. Tạo tệp tài nguyên Windows .rc (Icon + Version Info)
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_content = format!(
        r#"1 ICON "{ico}"

1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Mohoiroi\0"
            VALUE "FileDescription", "MKey - Vietnamese Input Method\0"
            VALUE "FileVersion", "0.1.0.0\0"
            VALUE "InternalName", "MKey\0"
            VALUE "LegalCopyright", "MIT License - Mohoiroi\0"
            VALUE "OriginalFilename", "MKey.exe\0"
            VALUE "ProductName", "MKey\0"
            VALUE "ProductVersion", "0.1.0\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#,
        ico = ico_escaped
    );
    fs::write(&rc_path, rc_content).expect("Failed to write mkey.rc");

    // 3. Biên dịch tài nguyên bằng windres (GNU toolchain) hoặc rc.exe (MSVC toolchain)
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let status = Command::new("windres")
            .args([
                "-O",
                "coff",
                "-i",
                rc_path.to_str().unwrap(),
                "-o",
                res_obj.to_str().unwrap(),
            ])
            .status()
            .expect("Failed to invoke windres");
        assert!(status.success(), "windres exited with error");
        println!("cargo:rustc-link-arg-bin=MKey={}", res_obj.display());
    } else if target_env == "msvc" {
        let res_file = out_dir.join("mkey.res");
        let status = Command::new("rc")
            .args([
                "/nologo",
                "/fo",
                res_file.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .status()
            .expect("Failed to invoke rc.exe");
        assert!(status.success(), "rc.exe exited with error");
        println!("cargo:rustc-link-arg-bin=MKey={}", res_file.display());
    }
}

fn build_multi_size_ico(sizes: &[u32]) -> Vec<u8> {
    let mut payloads: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in sizes {
        payloads.push((sz, build_ico_dib_entry(sz)));
    }

    let header_len = 6 + payloads.len() * 16;
    let total_len = header_len + payloads.iter().map(|(_, p)| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_len);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // Type = ICON
    out.extend_from_slice(&(payloads.len() as u16).to_le_bytes());

    let mut offset = header_len as u32;
    for (sz, data) in &payloads {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim); // bWidth
        out.push(dim); // bHeight
        out.push(0); // bColorCount
        out.push(0); // bReserved
        out.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }

    for (_, data) in payloads {
        out.extend_from_slice(&data);
    }

    out
}

fn build_ico_dib_entry(size: u32) -> Vec<u8> {
    let s = size as usize;
    let rgba = render_brand_logo_straight_bgra(size);
    let and_stride = ((s + 31) / 32) * 4;
    let xor_bytes = s * s * 4;
    let and_bytes = and_stride * s;

    let mut buf = Vec::with_capacity(40 + xor_bytes + and_bytes);
    // BITMAPINFOHEADER (40 bytes)
    buf.extend_from_slice(&40u32.to_le_bytes()); // biSize
    buf.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    buf.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    buf.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    buf.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    buf.extend_from_slice(&0u32.to_le_bytes()); // biSizeImage = 0 (chuẩn BI_RGB cho Windows Explorer)
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    // XOR color data (bottom-up rows, straight-alpha BGRA)
    for y in (0..s).rev() {
        let row_start = y * s * 4;
        buf.extend_from_slice(&rgba[row_start..row_start + s * 4]);
    }

    // AND mask (bottom-up rows, 1 bit per pixel: 1 = transparent, 0 = opaque)
    for y in (0..s).rev() {
        let mut row = vec![0u8; and_stride];
        for x in 0..s {
            let alpha = rgba[(y * s + x) * 4 + 3];
            if alpha == 0 {
                row[x / 8] |= 0x80 >> (x % 8);
            }
        }
        buf.extend_from_slice(&row);
    }

    buf
}

fn render_brand_logo_straight_bgra(size: u32) -> Vec<u8> {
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

                    let d_outer = sd_squircle(nx, ny, 0.96, 4.6);
                    if d_outer > 0.0 {
                        continue;
                    }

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
            if alpha > 0.0 {
                let idx = (py * s + px) * 4;
                // Straight-alpha (không premultiply) chuẩn cho tệp .ico Windows
                pixels[idx] = (acc_b / acc_a).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 1] = (acc_g / acc_a).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 2] = (acc_r / acc_a).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    pixels
}

fn sd_squircle(px: f32, py: f32, radius: f32, power: f32) -> f32 {
    let norm = (px.abs().powf(power) + py.abs().powf(power)).powf(1.0 / power);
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
