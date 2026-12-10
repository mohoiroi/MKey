use std::mem::size_of;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VK_BACK, VK_LEFT, VK_LSHIFT,
};

/// Giá trị nhận diện đặc biệt gắn vào `dwExtraInfo` của các phím do VietKey-RS phát ra
/// để bộ hook bỏ qua, tránh lặp vô hạn.
pub const MKEY_EXTRA_INFO: usize = 0x4D4B_4559; // "MKEY"

const CHROMIUM_BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "coccoc.exe",
    "browser.exe",
    "opera.exe",
    "vivaldi.exe",
];

const BROWSER_OR_EXCEL_APPS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "coccoc.exe",
    "browser.exe",
    "opera.exe",
    "vivaldi.exe",
    "firefox.exe",
    "excel.exe",
];

/// Nhóm phần mềm Adobe (OWL/Drover UI) dễ lặp/nuốt ký tự `VK_PACKET` nếu gộp nhiều
/// `KEYEVENTF_UNICODE` trong cùng 1 lệnh `SendInput` (VD: `"or"` bị nhân đôi thành `"oo"`).
const ADOBE_APPS: &[&str] = &[
    "illustrator.exe",
    "photoshop.exe",
    "indesign.exe",
    "afterfx.exe",
    "adobe premiere pro.exe",
    "acrobat.exe",
    "dreamweaver.exe",
    "animate.exe",
];

pub fn is_chromium_browser(exe_name: Option<&str>) -> bool {
    let Some(name) = exe_name else {
        return false;
    };
    CHROMIUM_BROWSERS.iter().any(|&b| b.eq_ignore_ascii_case(name))
}

pub fn is_browser_or_excel(exe_name: Option<&str>) -> bool {
    let Some(name) = exe_name else {
        return false;
    };
    BROWSER_OR_EXCEL_APPS
        .iter()
        .any(|&b| b.eq_ignore_ascii_case(name))
}

pub fn is_adobe_app(exe_name: Option<&str>) -> bool {
    let Some(name) = exe_name else {
        return false;
    };
    ADOBE_APPS.iter().any(|&a| a.eq_ignore_ascii_case(name))
}

/// Gửi phím mặt nạ rỗng (`0xE8`, gắn `MKEY_EXTRA_INFO`) để ngăn Windows mở Start Menu
/// khi thả phím `Win` (hoặc focus thanh Menu khi thả `Alt`) sau tổ hợp như `Win + Backspace` / `Alt + Z`.
pub fn send_hotkey_mask_key() {
    let pair = [make_vk_input(0xE8, false, 0), make_vk_input(0xE8, true, 0)];
    unsafe {
        SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
    }
}

/// Gửi toàn bộ chuỗi `[fix autocomplete nếu là trình duyệt/Excel] + [backspaces] + [Unicode UTF-16]`
/// trong **MỘT lệnh `SendInput` nguyên tử duy nhất** để Windows không bao giờ chèn xen phím gõ nhanh
/// của người dùng vào giữa Backspace và ký tự thay thế (khắc phục triệt để lỗi lặp từ / loạn dấu).
pub fn send_replacement(
    mut backspaces: usize,
    text: &str,
    fix_recommend_browser: bool,
    fix_chromium_browser: bool,
    active_exe: Option<&str>,
) {
    // Nhánh tương thích riêng cho Adobe (Illustrator/Photoshop...): gửi từng cặp phím kèm nghỉ 1ms
    // để vòng lặp OWL/Drover kịp giải mã từng `VK_PACKET`, tránh lặp ký tự (VD: "lỏ"+"r" -> "loo").
    if is_adobe_app(active_exe) {
        for _ in 0..backspaces {
            let pair = [make_vk_input(VK_BACK, false, 0), make_vk_input(VK_BACK, true, 0)];
            unsafe {
                SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let mut units = text.encode_utf16().peekable();
        while let Some(unit) = units.next() {
            let pair = [
                make_unicode_input(unit, false),
                make_unicode_input(unit, true),
            ];
            unsafe {
                SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
            }
            if units.peek().is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        return;
    }

    let utf16_len = text.encode_utf16().count();
    let mut inputs: Vec<INPUT> = Vec::with_capacity((backspaces + utf16_len + 4) * 2);

    // Chỉ áp dụng cơ chế phá autocomplete cho trình duyệt / Excel (không bơm 0x202F vào Notepad, Chat, IDE, Terminal...)
    if backspaces > 0 && fix_recommend_browser && is_browser_or_excel(active_exe) {
        if fix_chromium_browser && is_chromium_browser(active_exe) {
            // Chế độ Chromium: gửi Shift + Left để bôi đen ký tự cuối & hủy gợi ý
            push_shift_left(&mut inputs);
            if backspaces == 1 {
                backspaces = 0;
            }
        } else {
            // Chèn ký tự rỗng 0x202F rồi tăng thêm 1 Backspace để xóa sạch phần gợi ý autocomplete
            push_unicode_unit(&mut inputs, 0x202F);
            backspaces += 1;
        }
    }

    // 1. Thêm toàn bộ phím Backspace vào cùng batch nguyên tử
    for _ in 0..backspaces {
        inputs.push(make_vk_input(VK_BACK, false, 0));
        inputs.push(make_vk_input(VK_BACK, true, 0));
    }

    // 2. Thêm toàn bộ UTF-16 code unit bằng KEYEVENTF_UNICODE vào cùng batch nguyên tử
    for unit in text.encode_utf16() {
        push_unicode_unit(&mut inputs, unit);
    }

    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32);
        }
    }
}

#[inline]
fn push_unicode_unit(inputs: &mut Vec<INPUT>, code_unit: u16) {
    inputs.push(make_unicode_input(code_unit, false));
    inputs.push(make_unicode_input(code_unit, true));
}

#[inline]
fn push_shift_left(inputs: &mut Vec<INPUT>) {
    inputs.push(make_vk_input(VK_LSHIFT, false, 0));
    inputs.push(make_vk_input(VK_LEFT, false, KEYEVENTF_EXTENDEDKEY));
    inputs.push(make_vk_input(VK_LEFT, true, KEYEVENTF_EXTENDEDKEY));
    inputs.push(make_vk_input(VK_LSHIFT, true, 0));
}

fn make_vk_input(vk: u16, key_up: bool, extra_flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: extra_flags | if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: MKEY_EXTRA_INFO,
            },
        },
    }
}

fn make_unicode_input(code_unit: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: code_unit,
                dwFlags: KEYEVENTF_UNICODE | if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: MKEY_EXTRA_INFO,
            },
        },
    }
}
