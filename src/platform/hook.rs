use crate::config::{CustomHotkey, InputMethod};
use crate::engine::rules::is_method_command_char;
use crate::engine::EngineAction;
use crate::platform::sender::{send_hotkey_mask_key, send_replacement, MKEY_EXTRA_INFO};
use crate::platform::{get_exe_name_from_hwnd, get_foreground_exe_name, is_system_ime_open};
use crate::state::{SharedState, WM_APP_HOTKEY_REC_KEY};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, PostMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

static GLOBAL_STATE: OnceLock<Arc<SharedState>> = OnceLock::new();
static LAST_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_EXE: parking_lot::RwLock<Option<String>> = parking_lot::RwLock::new(None);

fn set_cached_exe(exe: Option<String>) {
    *LAST_EXE.write() = exe;
}

fn get_cached_exe() -> Option<String> {
    LAST_EXE.read().clone()
}

// Trạng thái theo dõi phím bổ trợ cho tổ hợp thuần modifier (VD: Ctrl+Shift, Alt+Shift, Ctrl+Alt)
static CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static ALT_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static MOD_COMBO_ARMED: AtomicBool = AtomicBool::new(false);
/// Khi người dùng cài phím tắt là chạm đơn 1 phím bổ trợ (VD: `R-Ctrl`, `R-Alt`, `R-Shift`).
static SINGLE_MOD_ARMED_VK: AtomicIsize = AtomicIsize::new(0);

/// Khởi chạy luồng nền gắn Low-Level Keyboard Hook, Mouse Hook và WinEvent Hook (Smart Switch Key).
pub fn spawn_hook_thread(state: Arc<SharedState>) {
    let _ = GLOBAL_STATE.set(state.clone());

    thread::Builder::new()
        .name("mkey-hook".into())
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            state.hook_thread_id.store(tid as isize, Ordering::SeqCst);

            let hmodule = GetModuleHandleW(std::ptr::null());
            let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmodule, 0);
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmodule, 0);
            let win_event_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            if !kb_hook.is_null() {
                state.hook_active.store(true, Ordering::SeqCst);
                // Ghi nhận ngay ứng dụng đang focus lúc khởi động cho Smart Switch Key
                let fg = GetForegroundWindow();
                if !fg.is_null() {
                    LAST_HWND.store(fg as isize, Ordering::SeqCst);
                }
                if let Some(exe) = get_foreground_exe_name() {
                    set_cached_exe(Some(exe.clone()));
                    state.handle_app_switch(&exe);
                }
                state.notify_ui_refresh();

                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                UnhookWindowsHookEx(kb_hook);
            }

            if !mouse_hook.is_null() {
                UnhookWindowsHookEx(mouse_hook);
            }
            if !win_event_hook.is_null() {
                UnhookWinEvent(win_event_hook);
            }
            state.hook_active.store(false, Ordering::SeqCst);
        })
        .expect("Không thể khởi tạo luồng hook bàn phím");
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if let Some(state) = GLOBAL_STATE.get() {
        let target_hwnd = if hwnd.is_null() {
            GetForegroundWindow()
        } else {
            hwnd
        };
        if !target_hwnd.is_null() {
            LAST_HWND.store(target_hwnd as isize, Ordering::SeqCst);
        }
        if let Some(exe) = get_exe_name_from_hwnd(target_hwnd).or_else(get_foreground_exe_name) {
            set_cached_exe(Some(exe.clone()));
            state.handle_app_switch(&exe);
        } else {
            set_cached_exe(None);
            state.engine.lock().reset();
        }
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam as u32;
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            if let Some(state) = GLOBAL_STATE.get() {
                state.engine.lock().reset();
                // Dự phòng khi click chuyển sang cửa sổ khác mà WinEvent đến trễ
                let fg_hwnd = GetForegroundWindow();
                let fg_val = fg_hwnd as isize;
                if fg_val != 0 && LAST_HWND.swap(fg_val, Ordering::SeqCst) != fg_val {
                    if let Some(exe) = get_exe_name_from_hwnd(fg_hwnd) {
                        set_cached_exe(Some(exe.clone()));
                        state.handle_app_switch(&exe);
                    } else {
                        set_cached_exe(None);
                    }
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let kb = &*(lparam as *const KBDLLHOOKSTRUCT);

    if kb.dwExtraInfo == MKEY_EXTRA_INFO || (kb.flags & LLKHF_INJECTED) != 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let Some(state) = GLOBAL_STATE.get() else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };

    let msg = wparam as u32;
    let vk = kb.vkCode as u16;
    let is_keydown = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
    let is_keyup = matches!(msg, WM_KEYUP | WM_SYSKEYUP);

    // Chế độ ghi nhận phím chuyển toàn cục: chặn & chuyển thẳng mã phím (kể cả Win + Backspace, Win + Space, Alt + Tab...)
    // về cửa sổ cài đặt để Windows không bật Start Menu hay cướp tổ hợp hệ thống.
    if state.recording_hotkey_combo.load(Ordering::SeqCst) {
        CTRL_DOWN.store(false, Ordering::SeqCst);
        SHIFT_DOWN.store(false, Ordering::SeqCst);
        ALT_DOWN.store(false, Ordering::SeqCst);
        WIN_DOWN.store(false, Ordering::SeqCst);
        MOD_COMBO_ARMED.store(false, Ordering::SeqCst);
        SINGLE_MOD_ARMED_VK.store(0, Ordering::SeqCst);

        let shwnd = state.settings_hwnd.load(Ordering::SeqCst);
        if shwnd != 0 && (is_keydown || is_keyup) {
            PostMessageW(
                shwnd as HWND,
                WM_APP_HOTKEY_REC_KEY,
                vk as WPARAM,
                if is_keydown { 1 } else { 0 },
            );
            return 1;
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Khi đang ghi nhận phím tự định nghĩa (CustomKey dùng WM_CHAR) -> tạm nhường hoàn toàn
    if state.recording_hotkey.load(Ordering::SeqCst) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let fg_hwnd = GetForegroundWindow();
    let fg_val = fg_hwnd as isize;
    let prev_fg = LAST_HWND.swap(fg_val, Ordering::SeqCst);
    if fg_val != 0 && fg_val != prev_fg {
        if let Some(exe) = get_exe_name_from_hwnd(fg_hwnd) {
            set_cached_exe(Some(exe.clone()));
            state.handle_app_switch(&exe);
        } else {
            set_cached_exe(None);
            state.engine.lock().reset();
        }
    }

    let hotkey = state.config.read().hotkey;

    // 1. Theo dõi phím tắt thuần modifier (VD: Ctrl+Shift, Alt+Shift, Ctrl+Alt) hoặc chạm đơn R-Ctrl/R-Alt/R-Shift
    if handle_modifier_hotkey(state, hotkey, vk, is_keydown, is_keyup) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    if !is_keydown {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Bấm phím không phải modifier sẽ hủy trạng thái chờ của tổ hợp/chạm đơn modifier
    if !is_modifier_vk(vk) {
        MOD_COMBO_ARMED.store(false, Ordering::SeqCst);
        SINGLE_MOD_ARMED_VK.store(0, Ordering::SeqCst);
    }

    let ctrl = is_key_down(VK_CONTROL) || is_key_down(VK_LCONTROL) || is_key_down(VK_RCONTROL);
    let alt = is_key_down(VK_MENU) || is_key_down(VK_LMENU) || is_key_down(VK_RMENU);
    let win = is_key_down(VK_LWIN) || is_key_down(VK_RWIN);
    let shift = is_key_down(VK_SHIFT) || is_key_down(VK_LSHIFT) || is_key_down(VK_RSHIFT);
    let caps_lock = (GetKeyState(VK_CAPITAL as i32) & 1) != 0;

    // 2. Phím tắt có kèm phím chính (mọi phím trừ ESC — kể cả Win + Backspace, CapsLock, F9, ~, Insert...)
    if let Some(target_vk) = hotkey.key_vk {
        if !is_modifier_vk(target_vk)
            && hotkey.is_valid()
            && vk == target_vk
            && ctrl == hotkey.ctrl
            && shift == hotkey.shift
            && alt == hotkey.alt
            && win == hotkey.win
        {
            // Ngăn Windows bật Start Menu (khi thả Win) hoặc kích hoạt menu bar (khi thả Alt)
            if hotkey.win || hotkey.alt {
                send_hotkey_mask_key();
            }
            let exe = get_foreground_exe_name();
            state.toggle_vietnamese_via_hotkey(exe.as_deref());
            return 1;
        }
    }

    if is_system_ime_open(fg_hwnd) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    if ctrl || alt || win {
        state.engine.lock().reset();
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // 3. Enter kích hoạt viết hoa chữ đầu dòng mới (nếu bật)
    if vk == VK_RETURN {
        state.engine.lock().process_enter();
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // 4. Các phím điều hướng khác
    if matches!(
        vk,
        VK_TAB
            | VK_ESCAPE
            | VK_DELETE
            | VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
    ) {
        state.engine.lock().reset();
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // 5. Backspace
    if vk == VK_BACK {
        state.engine.lock().process_backspace();
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // 6. Ánh xạ phím in được -> phân luồng ký tự lệnh/từ vs ký tự ngắt từ theo kiểu gõ hiện tại
    if let Some(ch) = map_printable_vk(vk, shift, caps_lock) {
        let (method, custom_keymap) = {
            let cfg = state.config.read();
            (cfg.input_method, cfg.custom_keymap.clone())
        };

        let is_word_or_cmd = ch.is_ascii_alphabetic()
            || (ch.is_ascii_digit() && !shift)
            || matches!(ch, '@' | '#' | '_')
            || (method == InputMethod::Viqr && ch == '\\')
            || is_method_command_char(method, &custom_keymap, ch, shift);

        let action = if is_word_or_cmd {
            state.engine.lock().process_char(ch, shift)
        } else {
            state.engine.lock().process_delimiter(ch)
        };
        return execute_action(state, action, code, wparam, lparam);
    }

    if !is_modifier_vk(vk) {
        state.engine.lock().reset();
    }

    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe fn execute_action(
    state: &SharedState,
    action: EngineAction,
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match action {
        EngineAction::PassThrough => CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam),
        EngineAction::Replace { backspaces, text } => {
            let (fix_browser, fix_chromium) = {
                let cfg = state.config.read();
                (cfg.fix_recommend_browser, cfg.fix_chromium_browser)
            };
            let exe = if fix_browser {
                get_cached_exe()
            } else {
                None
            };
            send_replacement(backspaces, &text, fix_browser, fix_chromium, exe.as_deref());
            1
        }
    }
}

fn handle_modifier_hotkey(
    state: &SharedState,
    hotkey: CustomHotkey,
    vk: u16,
    is_keydown: bool,
    is_keyup: bool,
) -> bool {
    let is_c = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
    let is_s = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
    let is_a = matches!(vk, VK_MENU | VK_LMENU | VK_RMENU);
    let is_w = matches!(vk, VK_LWIN | VK_RWIN);

    if !is_c && !is_s && !is_a && !is_w {
        return false;
    }

    if is_keydown {
        if is_c {
            CTRL_DOWN.store(true, Ordering::SeqCst);
        }
        if is_s {
            SHIFT_DOWN.store(true, Ordering::SeqCst);
        }
        if is_a {
            ALT_DOWN.store(true, Ordering::SeqCst);
        }
        if is_w {
            WIN_DOWN.store(true, Ordering::SeqCst);
        }

        if hotkey.key_vk.is_none() && hotkey.is_valid() {
            let exact_match = CTRL_DOWN.load(Ordering::SeqCst) == hotkey.ctrl
                && SHIFT_DOWN.load(Ordering::SeqCst) == hotkey.shift
                && ALT_DOWN.load(Ordering::SeqCst) == hotkey.alt
                && WIN_DOWN.load(Ordering::SeqCst) == hotkey.win;
            MOD_COMBO_ARMED.store(exact_match, Ordering::SeqCst);
        } else if let Some(target_vk) = hotkey.key_vk {
            // Chạm đơn 1 phím bổ trợ cụ thể (VD: R-Ctrl, R-Alt, R-Shift)
            if is_modifier_vk(target_vk)
                && !hotkey.ctrl
                && !hotkey.shift
                && !hotkey.alt
                && !hotkey.win
            {
                let total_down = (CTRL_DOWN.load(Ordering::SeqCst) as u8)
                    + (SHIFT_DOWN.load(Ordering::SeqCst) as u8)
                    + (ALT_DOWN.load(Ordering::SeqCst) as u8)
                    + (WIN_DOWN.load(Ordering::SeqCst) as u8);
                if vk == target_vk && total_down == 1 {
                    SINGLE_MOD_ARMED_VK.store(vk as isize, Ordering::SeqCst);
                } else {
                    SINGLE_MOD_ARMED_VK.store(0, Ordering::SeqCst);
                }
            }
        }
    } else if is_keyup {
        if is_c {
            CTRL_DOWN.store(false, Ordering::SeqCst);
        }
        if is_s {
            SHIFT_DOWN.store(false, Ordering::SeqCst);
        }
        if is_a {
            ALT_DOWN.store(false, Ordering::SeqCst);
        }
        if is_w {
            WIN_DOWN.store(false, Ordering::SeqCst);
        }

        if hotkey.key_vk.is_none() && MOD_COMBO_ARMED.swap(false, Ordering::SeqCst) {
            if hotkey.win || hotkey.alt {
                send_hotkey_mask_key();
            }
            let exe = get_foreground_exe_name();
            state.toggle_vietnamese_via_hotkey(exe.as_deref());
        } else if SINGLE_MOD_ARMED_VK.load(Ordering::SeqCst) == vk as isize {
            SINGLE_MOD_ARMED_VK.store(0, Ordering::SeqCst);
            if matches!(vk, VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU | VK_MENU) {
                send_hotkey_mask_key();
            }
            let exe = get_foreground_exe_name();
            state.toggle_vietnamese_via_hotkey(exe.as_deref());
        }
    }

    true
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

unsafe fn is_key_down(vk: u16) -> bool {
    (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0
}

/// Ánh xạ thống nhất mọi phím ký tự in được trên bàn phím US chuẩn.
fn map_printable_vk(vk: u16, shift: bool, caps_lock: bool) -> Option<char> {
    if vk == VK_SPACE {
        return Some(' ');
    }

    if (b'A' as u16..=b'Z' as u16).contains(&vk) {
        let base = (vk as u8) as char;
        return Some(if shift ^ caps_lock {
            base
        } else {
            base.to_ascii_lowercase()
        });
    }

    if (b'0' as u16..=b'9' as u16).contains(&vk) {
        if !shift {
            return Some((vk as u8) as char);
        }
        return match vk as u8 {
            b'1' => Some('!'),
            b'2' => Some('@'),
            b'3' => Some('#'),
            b'4' => Some('$'),
            b'5' => Some('%'),
            b'6' => Some('^'),
            b'7' => Some('&'),
            b'8' => Some('*'),
            b'9' => Some('('),
            b'0' => Some(')'),
            _ => None,
        };
    }

    match vk {
        VK_OEM_PERIOD => Some(if shift { '>' } else { '.' }),
        VK_OEM_COMMA => Some(if shift { '<' } else { ',' }),
        VK_OEM_1 => Some(if shift { ':' } else { ';' }),
        VK_OEM_2 => Some(if shift { '?' } else { '/' }),
        VK_OEM_7 => Some(if shift { '"' } else { '\'' }),
        VK_OEM_4 => Some(if shift { '{' } else { '[' }),
        VK_OEM_6 => Some(if shift { '}' } else { ']' }),
        VK_OEM_MINUS => Some(if shift { '_' } else { '-' }),
        VK_OEM_PLUS => Some(if shift { '+' } else { '=' }),
        VK_OEM_5 => Some(if shift { '|' } else { '\\' }),
        VK_OEM_3 => Some(if shift { '~' } else { '`' }),
        _ => None,
    }
}
