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

pub fn is_chromium_browser(exe_name: Option<&str>) -> bool {
    let Some(name) = exe_name else {
        return false;
    };
    CHROMIUM_BROWSERS.iter().any(|&b| b.eq_ignore_ascii_case(name))
}

/// Gửi phím mặt nạ rỗng (`0xE8`, gắn `MKEY_EXTRA_INFO`) để ngăn Windows mở Start Menu
/// khi thả phím `Win` (hoặc focus thanh Menu khi thả `Alt`) sau tổ hợp như `Win + Backspace` / `Alt + Z`.
pub fn send_hotkey_mask_key() {
    let pair = [make_vk_input(0xE8, false, 0), make_vk_input(0xE8, true, 0)];
    unsafe {
        SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
    }
}

/// Gửi `backspaces` phím Backspace và chuỗi ký tự Unicode `text` tới ứng dụng đang focus
/// theo đúng kỹ thuật từng bước (`vSendKeyStepByStep`) và sửa lỗi autocomplete của OpenKey.
pub fn send_replacement(
    mut backspaces: usize,
    text: &str,
    fix_recommend_browser: bool,
    fix_chromium_browser: bool,
    active_exe: Option<&str>,
) {
    // Cơ chế phá autocomplete thanh địa chỉ trình duyệt / Excel từ `OpenKey.cpp`
    if backspaces > 0 && fix_recommend_browser {
        if fix_chromium_browser && is_chromium_browser(active_exe) {
            // Chế độ Chromium của OpenKey: gửi Shift + Left để bôi đen ký tự cuối & hủy gợi ý
            send_shift_left();
            if backspaces == 1 {
                backspaces = 0;
            }
        } else {
            // Chèn ký tự rỗng 0x202F rồi tăng thêm 1 Backspace để xóa sạch phần gợi ý autocomplete
            send_unicode_unit(0x202F);
            backspaces += 1;
        }
    }

    // 1. Gửi từng phím Backspace (từng cặp down+up riêng để tương thích tốt nhất với Electron/Browser/Office)
    for _ in 0..backspaces {
        let pair = [make_vk_input(VK_BACK, false, 0), make_vk_input(VK_BACK, true, 0)];
        unsafe {
            SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
        }
    }

    // 2. Gửi từng UTF-16 code unit bằng KEYEVENTF_UNICODE
    for unit in text.encode_utf16() {
        send_unicode_unit(unit);
    }
}

fn send_unicode_unit(code_unit: u16) {
    let pair = [
        make_unicode_input(code_unit, false),
        make_unicode_input(code_unit, true),
    ];
    unsafe {
        SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32);
    }
}

fn send_shift_left() {
    unsafe {
        let shift_down = make_vk_input(VK_LSHIFT, false, 0);
        SendInput(1, &shift_down, size_of::<INPUT>() as i32);

        let left_pair = [
            make_vk_input(VK_LEFT, false, KEYEVENTF_EXTENDEDKEY),
            make_vk_input(VK_LEFT, true, KEYEVENTF_EXTENDEDKEY),
        ];
        SendInput(2, left_pair.as_ptr(), size_of::<INPUT>() as i32);

        let shift_up = make_vk_input(VK_LSHIFT, true, 0);
        SendInput(1, &shift_up, size_of::<INPUT>() as i32);
    }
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
