use std::mem::size_of;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_BACK, VK_LEFT, VK_LSHIFT, VK_RSHIFT,
};

/// Giá trị nhận diện đặc biệt gắn vào `dwExtraInfo` của các phím do VietKey-RS phát ra
/// để bộ hook bỏ qua, tránh lặp vô hạn.
pub const MKEY_EXTRA_INFO: usize = 0x4D4B_4559; // "MKEY"

const CHROMIUM_BROWSERS: &[&str] = &[
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "brave.exe",
    "coccoc.exe",
    "browser.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "thorium.exe",
];

const BROWSER_OR_EXCEL_APPS: &[&str] = &[
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "brave.exe",
    "coccoc.exe",
    "browser.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "thorium.exe",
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
    backspaces: usize,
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

    let shift_already_down = unsafe {
        (GetAsyncKeyState(VK_LSHIFT as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RSHIFT as i32) as u16 & 0x8000) != 0
    };
    let inputs = build_replacement_inputs(
        backspaces,
        text,
        fix_recommend_browser,
        fix_chromium_browser,
        active_exe,
        shift_already_down,
    );

    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32);
        }
    }
}

/// Dựng danh sách sự kiện `INPUT` nguyên tử cho một lần thay thế văn bản.
///
/// - Trên trình duyệt Chromium (Chrome, Edge, Brave, Cốc Cốc, Opera, Vivaldi, Arc...):
///   luôn dùng `Shift + Left` thay vì chèn ký tự khoảng trắng `0x202F` + tăng thêm 1 Backspace.
///   Cách `0x202F` khiến các ô nhập web lọc khoảng trắng / `.trim()` (VD: Cloudflare Dashboard,
///   ô nhập domain/email/URL/React controlled input) xóa bỏ `0x202F` rồi nhận thừa 1 Backspace,
///   làm mất ký tự đứng trước (VD: gõ `d` + `o` + `o` thành `ô`, mất chữ `d`).
/// - Trên Firefox / Excel: dùng `0x200C` (Zero-Width Non-Joiner, không thuộc nhóm khoảng trắng `\s`)
///   để vừa hủy gợi ý autocomplete vừa không bị `.trim()` / regex `\s` loại bỏ.
fn build_replacement_inputs(
    mut backspaces: usize,
    text: &str,
    fix_recommend_browser: bool,
    fix_chromium_browser: bool,
    active_exe: Option<&str>,
    shift_already_down: bool,
) -> Vec<INPUT> {
    let utf16_len = text.encode_utf16().count();
    let mut inputs: Vec<INPUT> = Vec::with_capacity((backspaces + utf16_len + 4) * 2);

    if backspaces > 0 {
        let is_chromium = is_chromium_browser(active_exe);
        if is_chromium && (fix_recommend_browser || fix_chromium_browser) {
            // Chế độ Chromium: gửi Shift + Left để bôi đen ký tự cuối (và gom cả phần gợi ý Omnibox nếu có).
            // Không bơm ký tự giả và không cộng thêm Backspace nên không bao giờ xóa nhầm ký tự phía trước.
            push_shift_left(&mut inputs, shift_already_down);
            if backspaces == 1 && !text.is_empty() {
                backspaces = 0;
            }
        } else if fix_recommend_browser && is_browser_or_excel(active_exe) {
            // Firefox / Excel: chèn U+200C (ZWNJ, không phải whitespace nên không bị `.trim()` xóa)
            // rồi tăng thêm 1 Backspace để hủy phần gợi ý autocomplete.
            push_unicode_unit(&mut inputs, 0x200C);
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

    inputs
}

#[inline]
fn push_unicode_unit(inputs: &mut Vec<INPUT>, code_unit: u16) {
    inputs.push(make_unicode_input(code_unit, false));
    inputs.push(make_unicode_input(code_unit, true));
}

#[inline]
fn push_shift_left(inputs: &mut Vec<INPUT>, shift_already_down: bool) {
    if !shift_already_down {
        inputs.push(make_vk_input(VK_LSHIFT, false, 0));
    }
    inputs.push(make_vk_input(VK_LEFT, false, KEYEVENTF_EXTENDEDKEY));
    inputs.push(make_vk_input(VK_LEFT, true, KEYEVENTF_EXTENDEDKEY));
    if !shift_already_down {
        inputs.push(make_vk_input(VK_LSHIFT, true, 0));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key_events(inputs: &[INPUT]) -> Vec<(u16, u16, u32)> {
        inputs
            .iter()
            .map(|inp| unsafe { (inp.Anonymous.ki.wVk, inp.Anonymous.ki.wScan, inp.Anonymous.ki.dwFlags) })
            .collect()
    }

    #[test]
    fn chromium_uses_shift_left_even_when_legacy_flag_false() {
        // Mô phỏng gõ `do` + `o` -> `dô` (backspaces = 1, text = "ô") trên Edge/Chrome
        // với config cũ (fix_recommend_browser = true, fix_chromium_browser = false).
        let inputs = build_replacement_inputs(1, "ô", true, false, Some("msedge.exe"), false);
        let events = key_events(&inputs);

        // Phải dùng Shift+Left + 'ô', không chèn 0x202F và không gửi Backspace thừa
        assert_eq!(events.len(), 6);
        assert_eq!(events[0], (VK_LSHIFT, 0, 0));
        assert_eq!(events[1], (VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY));
        assert_eq!(events[2], (VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
        assert_eq!(events[3], (VK_LSHIFT, 0, KEYEVENTF_KEYUP));
        assert_eq!(events[4], (0, 'ô' as u16, KEYEVENTF_UNICODE));
        assert_eq!(events[5], (0, 'ô' as u16, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }

    #[test]
    fn chromium_preserves_held_shift() {
        // Khi người dùng đang giữ Shift gõ chữ HOA `DO` + `O` -> `DÔ`
        let inputs = build_replacement_inputs(1, "Ô", true, true, Some("chrome.exe"), true);
        let events = key_events(&inputs);

        assert_eq!(events.len(), 4);
        assert_eq!(events[0], (VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY));
        assert_eq!(events[1], (VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
        assert_eq!(events[2], (0, 'Ô' as u16, KEYEVENTF_UNICODE));
        assert_eq!(events[3], (0, 'Ô' as u16, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }

    #[test]
    fn chromium_multi_backspace_keeps_exact_count() {
        // `dô` -> `đô`: backspaces = 2, text = "đô"
        // Shift+Left bôi đen `ô`, Backspace #1 xóa `ô`, Backspace #2 xóa `d`, rồi chèn `đô`
        let inputs = build_replacement_inputs(2, "đô", true, true, Some("msedge.exe"), false);
        let events = key_events(&inputs);

        let back_downs = events.iter().filter(|&&(vk, _, f)| vk == VK_BACK && f == 0).count();
        assert_eq!(back_downs, 2);
        assert!(events.iter().all(|&(_, scan, _)| scan != 0x202F));
    }

    #[test]
    fn firefox_uses_non_whitespace_zwnj_instead_of_202f() {
        let inputs = build_replacement_inputs(1, "ô", true, false, Some("firefox.exe"), false);
        let events = key_events(&inputs);

        assert_eq!(events[0], (0, 0x200C, KEYEVENTF_UNICODE));
        assert!(events.iter().all(|&(_, scan, _)| scan != 0x202F));
        let back_downs = events.iter().filter(|&&(vk, _, f)| vk == VK_BACK && f == 0).count();
        assert_eq!(back_downs, 2);
    }

    #[test]
    fn non_browser_sends_plain_backspaces() {
        let inputs = build_replacement_inputs(1, "ô", true, true, Some("notepad.exe"), false);
        let events = key_events(&inputs);

        assert_eq!(events.len(), 4);
        assert_eq!(events[0], (VK_BACK, 0, 0));
        assert_eq!(events[1], (VK_BACK, 0, KEYEVENTF_KEYUP));
        assert_eq!(events[2], (0, 'ô' as u16, KEYEVENTF_UNICODE));
        assert_eq!(events[3], (0, 'ô' as u16, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
}
