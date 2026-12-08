#![cfg(windows)]

use crate::config::{rgb_to_colorref, InputMethod};
use crate::icon::create_tray_icon;
use crate::platform::{get_foreground_exe_name, to_wide};
use crate::state::{SharedState, WM_APP_OPEN_SETTINGS, WM_APP_QUIT, WM_APP_TRAY_UPDATE};
use crate::ui;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, IsDialogMessageW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON,
    WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAY_CALLBACK: u32 = 0x8000 + 200;
const TRAY_ICON_ID: u32 = 1;

const MENU_TOGGLE_VIET: usize = 1001;
const MENU_METHOD_BASE: usize = 1100;
const MENU_OPEN_SETTINGS: usize = 1200;
const MENU_QUIT: usize = 1201;

static TRAY_STATE: OnceLock<Arc<SharedState>> = OnceLock::new();
static ICON_V_HANDLE: AtomicIsize = AtomicIsize::new(0);
static ICON_E_HANDLE: AtomicIsize = AtomicIsize::new(0);
static CACHED_TRAY_STYLE: AtomicU64 = AtomicU64::new(u64::MAX);

fn pack_tray_style(fill: [u8; 3], border: Option<[u8; 3]>) -> u64 {
    let f = rgb_to_colorref(fill) as u64;
    let b = match border {
        Some(rgb) => (1u64 << 32) | ((rgb_to_colorref(rgb) as u64) << 33),
        None => 0,
    };
    f | b
}

unsafe fn ensure_tray_icons_for_style(fill: [u8; 3], border: Option<[u8; 3]>) {
    let desired = pack_tray_style(fill, border);
    if CACHED_TRAY_STYLE.load(Ordering::SeqCst) == desired
        && ICON_V_HANDLE.load(Ordering::SeqCst) != 0
        && ICON_E_HANDLE.load(Ordering::SeqCst) != 0
    {
        return;
    }
    let new_v = create_tray_icon(true, fill, border);
    let new_e = create_tray_icon(false, fill, border);
    let old_v = ICON_V_HANDLE.swap(new_v as isize, Ordering::SeqCst) as HICON;
    let old_e = ICON_E_HANDLE.swap(new_e as isize, Ordering::SeqCst) as HICON;
    CACHED_TRAY_STYLE.store(desired, Ordering::SeqCst);
    if !old_v.is_null() {
        DestroyIcon(old_v);
    }
    if !old_e.is_null() {
        DestroyIcon(old_e);
    }
}

/// Vòng lặp thông điệp Win32 chính (quản lý System Tray + cửa sổ MKey tạo theo nhu cầu).
pub fn run_tray_and_ui_loop(state: Arc<SharedState>, open_settings_on_start: bool) {
    let _ = TRAY_STATE.set(state.clone());

    unsafe {
        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("MKeyTrayWindowClass");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let title = to_wide("MKey Tray");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        state.tray_hwnd.store(hwnd as isize, Ordering::SeqCst);

        let (initial_fill, initial_border) = {
            let cfg = state.config.read();
            (cfg.effective_tray_fill(), cfg.effective_tray_border())
        };
        ensure_tray_icons_for_style(initial_fill, initial_border);

        let nid = build_notify_data(hwnd, &state);
        Shell_NotifyIconW(NIM_ADD, &nid);

        if open_settings_on_start {
            ui::open_or_focus_settings(state.clone());
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let settings_hwnd = state.settings_hwnd.load(Ordering::SeqCst) as HWND;
            let recording = state.recording_hotkey.load(Ordering::SeqCst);
            if !settings_hwnd.is_null()
                && !recording
                && IsDialogMessageW(settings_hwnd, &mut msg) != 0
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let mut del_nid: NOTIFYICONDATAW = zeroed();
        del_nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        del_nid.hWnd = hwnd;
        del_nid.uID = TRAY_ICON_ID;
        Shell_NotifyIconW(NIM_DELETE, &del_nid);

        let iv = ICON_V_HANDLE.swap(0, Ordering::SeqCst) as HICON;
        let ie = ICON_E_HANDLE.swap(0, Ordering::SeqCst) as HICON;
        if !iv.is_null() {
            DestroyIcon(iv);
        }
        if !ie.is_null() {
            DestroyIcon(ie);
        }
        state.tray_hwnd.store(0, Ordering::SeqCst);
    }
}

pub fn get_tray_icon(is_vietnamese: bool) -> HICON {
    let ptr = if is_vietnamese {
        ICON_V_HANDLE.load(Ordering::SeqCst)
    } else {
        ICON_E_HANDLE.load(Ordering::SeqCst)
    };
    ptr as HICON
}

unsafe fn build_notify_data(hwnd: HWND, state: &SharedState) -> NOTIFYICONDATAW {
    let cfg = state.config.read();
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY_CALLBACK;
    nid.hIcon = get_tray_icon(cfg.vietnamese_enabled);

    let mode_text = if cfg.vietnamese_enabled {
        "Tiếng Việt (V)"
    } else {
        "Tiếng Anh (E)"
    };
    let tip = format!("MKey: {} • {}", mode_text, cfg.input_method.label());
    let wide_tip: Vec<u16> = tip.encode_utf16().collect();
    let copy_len = wide_tip.len().min(nid.szTip.len() - 1);
    nid.szTip[..copy_len].copy_from_slice(&wide_tip[..copy_len]);
    nid.szTip[copy_len] = 0;

    nid
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_TRAY_UPDATE => {
            if let Some(state) = TRAY_STATE.get() {
                let (fill, border) = {
                    let cfg = state.config.read();
                    (cfg.effective_tray_fill(), cfg.effective_tray_border())
                };
                ensure_tray_icons_for_style(fill, border);
                let nid = build_notify_data(hwnd, state);
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            0
        }
        WM_APP_OPEN_SETTINGS => {
            if let Some(state) = TRAY_STATE.get() {
                ui::open_or_focus_settings(state.clone());
            }
            0
        }
        WM_APP_QUIT => {
            if let Some(state) = TRAY_STATE.get() {
                let shwnd = state.settings_hwnd.load(Ordering::SeqCst) as HWND;
                if !shwnd.is_null() {
                    DestroyWindow(shwnd);
                }
            }
            DestroyWindow(hwnd);
            0
        }
        WM_TRAY_CALLBACK => {
            let mouse_msg = lparam as u32;
            if let Some(state) = TRAY_STATE.get() {
                match mouse_msg {
                    WM_LBUTTONUP => {
                        let exe = get_foreground_exe_name();
                        state.toggle_vietnamese(exe.as_deref());
                    }
                    WM_LBUTTONDBLCLK => {
                        ui::open_or_focus_settings(state.clone());
                    }
                    WM_RBUTTONUP => {
                        show_context_menu(hwnd, state);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_COMMAND => {
            let cmd_id = wparam & 0xFFFF;
            if let Some(state) = TRAY_STATE.get() {
                if cmd_id == MENU_TOGGLE_VIET {
                    let exe = get_foreground_exe_name();
                    state.toggle_vietnamese(exe.as_deref());
                } else if (MENU_METHOD_BASE..MENU_METHOD_BASE + InputMethod::ALL.len())
                    .contains(&cmd_id)
                {
                    let method = InputMethod::ALL[cmd_id - MENU_METHOD_BASE];
                    state.set_input_method(method);
                } else if cmd_id == MENU_OPEN_SETTINGS {
                    ui::open_or_focus_settings(state.clone());
                } else if cmd_id == MENU_QUIT {
                    state.request_quit();
                }
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_context_menu(hwnd: HWND, state: &SharedState) {
    let cfg = state.config.read().clone();
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }

    let toggle_label = if cfg.vietnamese_enabled {
        to_wide("Tiếng Việt (V) — Bấm để chuyển sang Anh")
    } else {
        to_wide("Tiếng Anh (E) — Bấm để chuyển sang Việt")
    };
    AppendMenuW(
        menu,
        MF_STRING | if cfg.vietnamese_enabled { MF_CHECKED } else { MF_UNCHECKED },
        MENU_TOGGLE_VIET,
        toggle_label.as_ptr(),
    );

    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    for (i, method) in InputMethod::ALL.iter().enumerate() {
        let lbl = to_wide(method.label());
        AppendMenuW(
            menu,
            MF_STRING | if cfg.input_method == *method { MF_CHECKED } else { MF_UNCHECKED },
            MENU_METHOD_BASE + i,
            lbl.as_ptr(),
        );
    }

    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    let open_label = to_wide("Mở bảng điều khiển...");
    AppendMenuW(menu, MF_STRING, MENU_OPEN_SETTINGS, open_label.as_ptr());

    let quit_label = to_wide("Thoát MKey");
    AppendMenuW(menu, MF_STRING, MENU_QUIT, quit_label.as_ptr());

    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
}
