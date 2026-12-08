#![cfg(windows)]

use crate::config::{
    rgb_to_colorref, AppConfig, CustomHotkey, InputMethod, MacroEntry, ThemeMode, ToneStyle,
};
use crate::icon::{create_brand_icon, render_brand_logo_bgra, render_tray_icon_bgra};
use crate::platform::updater::{spawn_check_update, spawn_install_update, UpdateStatus};
use crate::platform::{
    is_windows_dark_mode, pick_custom_color, pick_export_config_path, pick_import_config_path,
    to_wide,
};
use crate::state::{SharedState, WM_APP_HOTKEY_REC_KEY, WM_APP_UI_REFRESH};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Once};
use std::time::Instant;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, IntersectClipRect,
    InvalidateRect, LineTo, MoveToEx, RestoreDC, RoundRect, SaveDC, SelectObject, SetBkColor,
    SetBkMode, SetDIBitsToDevice, SetTextColor, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK, FW_BOLD,
    FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, KillTimer, LoadCursorW, RegisterClassW, SendMessageW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, ES_AUTOHSCROLL, ES_LEFT, HICON, IDC_ARROW, IDC_HAND, ICON_BIG,
    ICON_SMALL, SM_CXSCREEN, SM_CYSCREEN, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, WM_ACTIVATE,
    WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SETFONT,
    WM_SETICON, WM_SETTINGCHANGE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const EM_SETCUEBANNER: u32 = 0x1501;
const IDOK_CMD: usize = 1;
const TIMER_LANG_ANIM: usize = 1;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const LOGICAL_WIDTH: i32 = 532;
const LOGICAL_HEIGHT: i32 = 598;

const ID_EDIT_SHORTCUT: isize = 201;
const ID_EDIT_REPLACEMENT: isize = 202;

static REGISTER_CLASS_ONCE: Once = Once::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Input,
    Utilities,
    Macros,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomKeySlot {
    Acute,
    Grave,
    Hook,
    Tilde,
    Dot,
    RemoveTone,
    Circumflex,
    Horn,
    Breve,
    DBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordingMode {
    None,
    /// Ghi trực tiếp bất kỳ tổ hợp phím nào (Ctrl+Shift, Alt+Z, Ctrl+Space, Win+Z, F9...)
    HotkeyCombo,
    CustomKey(CustomKeySlot),
}

#[derive(Clone)]
enum UiAction {
    SelectTab(Tab),
    SetVietnamese(bool),
    ToggleMethodDropdown,
    SelectInputMethod(InputMethod),
    SetToneStyle(ToneStyle),
    StartRecordHotkeyCombo,
    SetHotkeyPreset(CustomHotkey),
    StartRecordCustomKey(CustomKeySlot),
    ToggleFreeTone,
    ToggleQuickTelex,
    ToggleSpellCheck,
    ToggleSmartRestore,
    ToggleAutoCapSentence,
    ToggleSmartSwitch,
    ClearSmartSwitch,
    ToggleSwitchSound,
    ToggleFixBrowser,
    ToggleFixChromium,
    SetThemeMode(ThemeMode),
    PickCustomTrayFill,
    ClearTrayBorder,
    PickCustomTrayBorder,
    ToggleRunWithWindows,
    ToggleStartMinimized,
    ToggleAutoUpdate,
    CheckOrInstallUpdate,
    ToggleMacroEnabled,
    ToggleMacroInEnglish,
    AddMacro,
    ToggleMacroItem(usize),
    DeleteMacroItem(usize),
    ExportConfig,
    ImportConfig,
    HideToTray,
    QuitApp,
}

struct UiEffect {
    repaint: bool,
    sync_macro_inputs: Option<MacroInputLayout>,
    clear_macro_inputs: Option<(HWND, HWND)>,
    apply_dwm_dark: Option<bool>,
    start_lang_anim: bool,
    focus_main_window: bool,
    export_config: bool,
    import_config: bool,
    pick_tray_fill: bool,
    pick_tray_border: bool,
    close_window: bool,
    quit_state: Option<Arc<SharedState>>,
}

impl UiEffect {
    fn none() -> Self {
        Self {
            repaint: false,
            sync_macro_inputs: None,
            clear_macro_inputs: None,
            apply_dwm_dark: None,
            start_lang_anim: false,
            focus_main_window: false,
            export_config: false,
            import_config: false,
            pick_tray_fill: false,
            pick_tray_border: false,
            close_window: false,
            quit_state: None,
        }
    }

    fn repaint_only() -> Self {
        Self {
            repaint: true,
            ..Self::none()
        }
    }
}

struct MacroInputLayout {
    show: bool,
    edit_shortcut: HWND,
    edit_replacement: HWND,
    r1: RECT,
    r2: RECT,
}

struct HitRegion {
    rect: RECT,
    action: UiAction,
}

#[derive(Clone, Copy)]
struct Palette {
    canvas_bg: COLORREF,
    header_bg: COLORREF,
    surface_bg: COLORREF,
    surface_border: COLORREF,
    row_hover: COLORREF,
    track_bg: COLORREF,
    /// Nền phần tử đang chọn (dịu mắt trên Dark Mode, không chói trắng gắt)
    selected_bg: COLORREF,
    selected_border: COLORREF,
    selected_fg: COLORREF,
    /// Nút CTA chính (dùng tiết chế: nút + Thêm, trạng thái đang ghi phím)
    cta_bg: COLORREF,
    cta_hover: COLORREF,
    cta_fg: COLORREF,
    /// Lớp menu thả xuống nổi đồng bộ theme
    menu_bg: COLORREF,
    menu_border: COLORREF,
    menu_shadow: COLORREF,
    /// Nút phím keycap hiển thị tổ hợp phím tắt
    keycap_bg: COLORREF,
    keycap_border: COLORREF,
    keycap_lip: COLORREF,
    /// Cần gạt công tắc (toggle)
    toggle_on: COLORREF,
    toggle_on_hover: COLORREF,
    toggle_off: COLORREF,
    toggle_knob_on: COLORREF,
    toggle_knob_off: COLORREF,
    text_primary: COLORREF,
    text_secondary: COLORREF,
    text_muted: COLORREF,
    success_green: COLORREF,
    danger_fg: COLORREF,
    danger_hover: COLORREF,
    input_bg: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

impl Palette {
    /// Bảng màu Monochrome dịu mắt, phân tầng bề mặt tinh tế theo chuẩn Operate mode (`impeccable`).
    fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                canvas_bg: rgb(17, 17, 20),
                header_bg: rgb(22, 22, 26),
                surface_bg: rgb(27, 27, 32),
                surface_border: rgb(42, 42, 50),
                row_hover: rgb(35, 35, 42),
                track_bg: rgb(18, 18, 22),
                selected_bg: rgb(48, 48, 57),
                selected_border: rgb(74, 74, 86),
                selected_fg: rgb(248, 248, 250),
                cta_bg: rgb(238, 238, 242),
                cta_hover: rgb(255, 255, 255),
                cta_fg: rgb(14, 14, 17),
                menu_bg: rgb(32, 32, 38),
                menu_border: rgb(62, 62, 72),
                menu_shadow: rgb(10, 10, 12),
                keycap_bg: rgb(38, 38, 46),
                keycap_border: rgb(64, 64, 76),
                keycap_lip: rgb(18, 18, 22),
                toggle_on: rgb(228, 228, 234),
                toggle_on_hover: rgb(244, 244, 248),
                toggle_off: rgb(52, 52, 62),
                toggle_knob_on: rgb(18, 18, 22),
                toggle_knob_off: rgb(180, 180, 192),
                text_primary: rgb(244, 244, 246),
                text_secondary: rgb(164, 164, 176),
                text_muted: rgb(118, 118, 130),
                success_green: rgb(34, 197, 94),
                danger_fg: rgb(248, 113, 113),
                danger_hover: rgb(48, 24, 28),
                input_bg: rgb(19, 19, 23),
            }
        } else {
            Self {
                canvas_bg: rgb(244, 244, 246),
                header_bg: rgb(255, 255, 255),
                surface_bg: rgb(255, 255, 255),
                surface_border: rgb(226, 226, 232),
                row_hover: rgb(244, 244, 247),
                track_bg: rgb(235, 235, 240),
                selected_bg: rgb(255, 255, 255),
                selected_border: rgb(208, 208, 216),
                selected_fg: rgb(12, 12, 16),
                cta_bg: rgb(24, 24, 28),
                cta_hover: rgb(42, 42, 48),
                cta_fg: rgb(255, 255, 255),
                menu_bg: rgb(255, 255, 255),
                menu_border: rgb(206, 206, 214),
                menu_shadow: rgb(216, 216, 224),
                keycap_bg: rgb(250, 250, 252),
                keycap_border: rgb(206, 206, 216),
                keycap_lip: rgb(218, 218, 226),
                toggle_on: rgb(24, 24, 28),
                toggle_on_hover: rgb(46, 46, 54),
                toggle_off: rgb(208, 208, 216),
                toggle_knob_on: rgb(255, 255, 255),
                toggle_knob_off: rgb(255, 255, 255),
                text_primary: rgb(12, 12, 16),
                text_secondary: rgb(82, 82, 92),
                text_muted: rgb(118, 118, 128),
                success_green: rgb(22, 163, 74),
                danger_fg: rgb(185, 28, 28),
                danger_hover: rgb(254, 238, 238),
                input_bg: rgb(248, 248, 250),
            }
        }
    }
}

struct Fonts {
    title: HFONT,
    section: HFONT,
    body_bold: HFONT,
    body: HFONT,
    caption: HFONT,
    mono: HFONT,
}

impl Fonts {
    unsafe fn create(dpi: i32) -> Self {
        let px = |pt: i32| -((pt * dpi + 48) / 96);
        let family = to_wide("Segoe UI");
        let mono_family = to_wide("Consolas");
        let mk = |h: i32, weight: u32, fam: &[u16]| {
            CreateFontW(
                h,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                fam.as_ptr(),
            )
        };
        Self {
            title: mk(px(18), FW_SEMIBOLD, &family),
            section: mk(px(12), FW_SEMIBOLD, &family),
            body_bold: mk(px(13), FW_MEDIUM, &family),
            body: mk(px(13), FW_NORMAL, &family),
            caption: mk(px(11), FW_NORMAL, &family),
            mono: mk(px(12), FW_BOLD, &mono_family),
        }
    }

    unsafe fn destroy(&self) {
        for f in [
            self.title,
            self.section,
            self.body_bold,
            self.body,
            self.caption,
            self.mono,
        ] {
            if !f.is_null() {
                DeleteObject(f as _);
            }
        }
    }
}

struct WindowData {
    state: Arc<SharedState>,
    hwnd: HWND,
    dpi: i32,
    dark: bool,
    tab: Tab,
    method_dropdown_open: bool,
    dropdown_anchor: RECT,
    recording: RecordingMode,
    /// Lưu tổ hợp/phím bổ trợ đang giữ khi ghi phím để hiển thị trực tiếp và chốt khi thả tay.
    rec_peak_hotkey: Option<CustomHotkey>,
    rec_ctrl: bool,
    rec_shift: bool,
    rec_alt: bool,
    rec_win: bool,
    /// Hoạt ảnh trượt mượt theo thời gian thực cho bộ chuyển `[ Anh | Việt ]` (`0.0` = Anh, `1.0` = Việt).
    lang_anim_pos: f32,
    lang_anim_from: f32,
    lang_anim_target: f32,
    lang_anim_start: Option<Instant>,
    lang_anim_progress: f32,
    /// Thông báo nhanh cạnh nút Xuất/Nhập cài đặt (`(nội dung, thành công)`).
    footer_notice: Option<(String, bool)>,
    hovered_idx: Option<usize>,
    tracking_mouse: bool,
    macro_scroll: i32,
    util_scroll: i32,
    util_max_scroll: i32,
    hits: Vec<HitRegion>,
    fonts: Fonts,
    brand_icon_small: HICON,
    brand_icon_big: HICON,
    edit_bg_brush: HBRUSH,
    edit_shortcut: HWND,
    edit_replacement: HWND,
}

impl WindowData {
    fn s(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }

    fn palette(&self) -> Palette {
        Palette::for_theme(self.dark)
    }

    fn set_recording(&mut self, mode: RecordingMode) {
        self.recording = mode;
        self.rec_peak_hotkey = None;
        self.rec_ctrl = false;
        self.rec_shift = false;
        self.rec_alt = false;
        self.rec_win = false;
        self.state
            .recording_hotkey
            .store(mode != RecordingMode::None, Ordering::SeqCst);
        self.state
            .recording_hotkey_combo
            .store(mode == RecordingMode::HotkeyCombo, Ordering::SeqCst);
    }

    fn sync_lang_anim_target(&mut self, vietnamese: bool) -> bool {
        let next_target = if vietnamese { 1.0 } else { 0.0 };
        if (self.lang_anim_target - next_target).abs() < 0.001
            && self.lang_anim_start.is_none()
            && (self.lang_anim_pos - next_target).abs() < 0.001
        {
            return false;
        }
        let was_active = self.lang_anim_start.is_some();
        self.lang_anim_from = self.lang_anim_pos;
        self.lang_anim_target = next_target;
        self.lang_anim_start = Some(Instant::now());
        self.lang_anim_progress = 0.0;
        !was_active
    }

    fn macro_input_layout(&self) -> MacroInputLayout {
        let pad = self.s(18);
        let cw = self.s(LOGICAL_WIDTH) - pad * 2;
        let y = self.s(170);
        let h = self.s(22);
        let w1 = self.s(106);
        let w2 = cw - w1 - self.s(144);
        MacroInputLayout {
            show: self.tab == Tab::Macros,
            edit_shortcut: self.edit_shortcut,
            edit_replacement: self.edit_replacement,
            r1: RECT {
                left: pad + self.s(20),
                top: y,
                right: pad + self.s(20) + w1,
                bottom: y + h,
            },
            r2: RECT {
                left: pad + self.s(20) + w1 + self.s(30),
                top: y,
                right: pad + self.s(20) + w1 + self.s(30) + w2,
                bottom: y + h,
            },
        }
    }

    unsafe fn rebuild_edit_brush(&mut self) {
        if !self.edit_bg_brush.is_null() {
            DeleteObject(self.edit_bg_brush as _);
        }
        self.edit_bg_brush = CreateSolidBrush(self.palette().input_bg);
    }

    unsafe fn cleanup(&mut self) {
        self.set_recording(RecordingMode::None);
        self.fonts.destroy();
        if !self.brand_icon_small.is_null() {
            DestroyIcon(self.brand_icon_small);
        }
        if !self.brand_icon_big.is_null() {
            DestroyIcon(self.brand_icon_big);
        }
        if !self.edit_bg_brush.is_null() {
            DeleteObject(self.edit_bg_brush as _);
            self.edit_bg_brush = null_mut();
        }
    }
}

thread_local! {
    static ACTIVE_UI: RefCell<Option<WindowData>> = const { RefCell::new(None) };
    static PENDING_STATE: RefCell<Option<Arc<SharedState>>> = const { RefCell::new(None) };
}

pub fn open_or_focus_settings(state: Arc<SharedState>) {
    unsafe {
        let existing = state.settings_hwnd.load(Ordering::SeqCst) as HWND;
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
            return;
        }

        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("MKeySettingsRefinedClass");

        REGISTER_CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(settings_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
        });

        PENDING_STATE.with(|slot| *slot.borrow_mut() = Some(state.clone()));

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let title = to_wide("MKey");

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            LOGICAL_WIDTH,
            LOGICAL_HEIGHT,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (LOGICAL_WIDTH * dpi + 48) / 96,
            bottom: (LOGICAL_HEIGHT * dpi + 48) / 96,
        };
        AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi as u32);
        let win_w = rect.right - rect.left;
        let win_h = rect.bottom - rect.top;
        let x = ((GetSystemMetrics(SM_CXSCREEN) - win_w) / 2).max(0);
        let y = ((GetSystemMetrics(SM_CYSCREEN) - win_h) / 2).max(0);

        let (body_font, e1, e2, sm_ic, bg_ic) = ACTIVE_UI.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let data = borrow.as_mut().unwrap();
            data.dpi = dpi;
            data.fonts.destroy();
            data.fonts = Fonts::create(dpi);
            (
                data.fonts.body,
                data.edit_shortcut,
                data.edit_replacement,
                data.brand_icon_small,
                data.brand_icon_big,
            )
        });

        SendMessageW(e1, WM_SETFONT, body_font as WPARAM, 0);
        SendMessageW(e2, WM_SETFONT, body_font as WPARAM, 0);
        let cue1 = to_wide("VD: vn");
        let cue2 = to_wide("VD: Việt Nam");
        SendMessageW(e1, EM_SETCUEBANNER, 1, cue1.as_ptr() as LPARAM);
        SendMessageW(e2, EM_SETCUEBANNER, 1, cue2.as_ptr() as LPARAM);

        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, sm_ic as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, bg_ic as LPARAM);

        SetWindowPos(hwnd, null_mut(), x, y, win_w, win_h, SWP_NOZORDER);
        let is_dark = resolve_dark_mode(state.config.read().theme_mode);
        apply_dwm_chrome(hwnd, is_dark);

        state.settings_hwnd.store(hwnd as isize, Ordering::SeqCst);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
    }
}

unsafe fn apply_dwm_chrome(hwnd: HWND, dark: bool) {
    let dark_val: i32 = if dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark_val as *const i32 as *const _,
        size_of::<i32>() as u32,
    );
    let corner: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner as *const i32 as *const _,
        size_of::<i32>() as u32,
    );
}

unsafe fn apply_macro_layout(layout: MacroInputLayout) {
    if layout.show {
        SetWindowPos(
            layout.edit_shortcut,
            null_mut(),
            layout.r1.left,
            layout.r1.top,
            layout.r1.right - layout.r1.left,
            layout.r1.bottom - layout.r1.top,
            SWP_NOZORDER,
        );
        SetWindowPos(
            layout.edit_replacement,
            null_mut(),
            layout.r2.left,
            layout.r2.top,
            layout.r2.right - layout.r2.left,
            layout.r2.bottom - layout.r2.top,
            SWP_NOZORDER,
        );
        ShowWindow(layout.edit_shortcut, SW_SHOW);
        ShowWindow(layout.edit_replacement, SW_SHOW);
    } else {
        ShowWindow(layout.edit_shortcut, SW_HIDE);
        ShowWindow(layout.edit_replacement, SW_HIDE);
    }
}

fn resolve_dark_mode(mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::System => is_windows_dark_mode(),
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
    }
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let state = PENDING_STATE
                .with(|slot| slot.borrow_mut().take())
                .expect("SharedState missing for settings window");
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let dark = resolve_dark_mode(state.config.read().theme_mode);
            let fonts = Fonts::create(dpi);
            let hinstance = GetModuleHandleW(null());
            let edit_cls = to_wide("EDIT");
            let single_style = WS_CHILD | WS_TABSTOP | (ES_LEFT | ES_AUTOHSCROLL) as u32;

            let edit_shortcut = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                null(),
                single_style,
                0,
                0,
                100,
                22,
                hwnd,
                ID_EDIT_SHORTCUT as _,
                hinstance,
                null(),
            );
            let edit_replacement = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                null(),
                single_style,
                0,
                0,
                160,
                22,
                hwnd,
                ID_EDIT_REPLACEMENT as _,
                hinstance,
                null(),
            );

            let initial_viet = state.config.read().vietnamese_enabled;
            let initial_pos = if initial_viet { 1.0 } else { 0.0 };
            let data = WindowData {
                state,
                hwnd,
                dpi,
                dark,
                tab: Tab::Input,
                method_dropdown_open: false,
                dropdown_anchor: zeroed(),
                recording: RecordingMode::None,
                rec_peak_hotkey: None,
                rec_ctrl: false,
                rec_shift: false,
                rec_alt: false,
                rec_win: false,
                lang_anim_pos: initial_pos,
                lang_anim_from: initial_pos,
                lang_anim_target: initial_pos,
                lang_anim_start: None,
                lang_anim_progress: 1.0,
                footer_notice: None,
                hovered_idx: None,
                tracking_mouse: false,
                macro_scroll: 0,
                util_scroll: 0,
                util_max_scroll: 0,
                hits: Vec::with_capacity(48),
                fonts,
                brand_icon_small: create_brand_icon(true),
                brand_icon_big: create_brand_icon(false),
                edit_bg_brush: CreateSolidBrush(Palette::for_theme(dark).input_bg),
                edit_shortcut,
                edit_replacement,
            };
            ACTIVE_UI.with(|cell| *cell.borrow_mut() = Some(data));
            0
        }
        WM_ERASEBKGND => 1,
        WM_APP_UI_REFRESH => {
            let start_timer = ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    let viet = data.state.is_vietnamese();
                    return data.sync_lang_anim_target(viet);
                }
                false
            });
            if start_timer {
                SetTimer(hwnd, TIMER_LANG_ANIM, 8, None);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_LANG_ANIM {
                const DURATION_MS: f32 = 210.0;
                let stop_timer = ACTIVE_UI.with(|cell| {
                    if let Some(ref mut data) = *cell.borrow_mut() {
                        if let Some(started) = data.lang_anim_start {
                            let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
                            let raw = (elapsed_ms / DURATION_MS).clamp(0.0, 1.0);
                            // Ease-out quartic mượt tự nhiên theo thời gian thực (không phụ thuộc jitter FPS)
                            let eased = 1.0 - (1.0 - raw).powi(4);
                            data.lang_anim_pos =
                                data.lang_anim_from + (data.lang_anim_target - data.lang_anim_from) * eased;
                            data.lang_anim_progress = raw;
                            if raw >= 1.0 {
                                data.lang_anim_pos = data.lang_anim_target;
                                data.lang_anim_start = None;
                                data.lang_anim_progress = 1.0;
                                return true;
                            }
                            return false;
                        }
                    }
                    true
                });
                if stop_timer {
                    KillTimer(hwnd, TIMER_LANG_ANIM);
                }
                InvalidateRect(hwnd, null(), 0);
                UpdateWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE => {
            // Hủy ghi phím toàn cục nếu cửa sổ mất focus để người dùng không bao giờ bị khóa bàn phím
            if (wparam & 0xFFFF) == 0 {
                let cancelled = ACTIVE_UI.with(|cell| {
                    if let Some(ref mut data) = *cell.borrow_mut() {
                        if data.recording != RecordingMode::None {
                            data.set_recording(RecordingMode::None);
                            return true;
                        }
                    }
                    false
                });
                if cancelled {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_APP_HOTKEY_REC_KEY => {
            let vk = (wparam & 0xFFFF) as u16;
            let is_keydown = lparam != 0;
            let handled = ACTIVE_UI.with(|cell| {
                let mut borrow = cell.borrow_mut();
                let Some(ref mut data) = *borrow else {
                    return false;
                };
                if data.recording != RecordingMode::HotkeyCombo {
                    return false;
                }

                // ESC luôn hủy ghi phím
                if vk == VK_ESCAPE {
                    if is_keydown {
                        data.set_recording(RecordingMode::None);
                        return true;
                    }
                    return false;
                }

                if is_modifier_vk(vk) {
                    let is_c = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
                    let is_s = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
                    let is_a = matches!(vk, VK_MENU | VK_LMENU | VK_RMENU);
                    let is_w = matches!(vk, VK_LWIN | VK_RWIN);

                    if is_keydown {
                        if is_c {
                            data.rec_ctrl = true;
                        }
                        if is_s {
                            data.rec_shift = true;
                        }
                        if is_a {
                            data.rec_alt = true;
                        }
                        if is_w {
                            data.rec_win = true;
                        }
                        let mod_count = (data.rec_ctrl as u8)
                            + (data.rec_shift as u8)
                            + (data.rec_alt as u8)
                            + (data.rec_win as u8);
                        if mod_count >= 2 {
                            data.rec_peak_hotkey = Some(CustomHotkey {
                                ctrl: data.rec_ctrl,
                                shift: data.rec_shift,
                                alt: data.rec_alt,
                                win: data.rec_win,
                                key_vk: None,
                            });
                        } else if mod_count == 1 && data.rec_peak_hotkey.is_none() {
                            // WH_KEYBOARD_LL đã cung cấp sẵn VK trái/phải chuẩn (VK_RCONTROL, VK_RMENU, VK_LWIN...)
                            data.rec_peak_hotkey = Some(CustomHotkey {
                                ctrl: false,
                                shift: false,
                                alt: false,
                                win: false,
                                key_vk: Some(vk),
                            });
                        }
                        return true;
                    } else {
                        if is_c {
                            data.rec_ctrl = false;
                        }
                        if is_s {
                            data.rec_shift = false;
                        }
                        if is_a {
                            data.rec_alt = false;
                        }
                        if is_w {
                            data.rec_win = false;
                        }
                        if let Some(combo) = data.rec_peak_hotkey.take() {
                            if combo.is_valid() {
                                let mut cfg = data.state.config_snapshot();
                                cfg.hotkey = combo;
                                data.state.apply_config(cfg);
                                data.set_recording(RecordingMode::None);
                                return true;
                            }
                        }
                        return true;
                    }
                }

                // Mọi phím thường trừ ESC (kể cả Win + Backspace, Win + Space, Alt + Tab, CapsLock, F9, ~...)
                if is_keydown && vk != 0 && vk != VK_ESCAPE {
                    let combo = CustomHotkey {
                        ctrl: data.rec_ctrl,
                        shift: data.rec_shift,
                        alt: data.rec_alt,
                        win: data.rec_win,
                        key_vk: Some(vk),
                    };
                    if combo.is_valid() {
                        let mut cfg = data.state.config_snapshot();
                        cfg.hotkey = combo;
                        data.state.apply_config(cfg);
                        data.set_recording(RecordingMode::None);
                        return true;
                    }
                }
                false
            });
            if handled {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_SETTINGCHANGE => {
            let mode = ACTIVE_UI.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|d| d.state.config.read().theme_mode)
                    .unwrap_or(ThemeMode::System)
            });
            let dark = resolve_dark_mode(mode);
            apply_dwm_chrome(hwnd, dark);
            let changed = ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    if data.dark != dark {
                        data.dark = dark;
                        data.rebuild_edit_brush();
                        return true;
                    }
                }
                false
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            let style = ACTIVE_UI.with(|cell| {
                cell.borrow().as_ref().map(|data| {
                    let pal = data.palette();
                    (pal.text_primary, pal.input_bg, data.edit_bg_brush)
                })
            });
            if let Some((fg, bg, brush)) = style {
                SetTextColor(hdc, fg);
                SetBkColor(hdc, bg);
                return brush as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = (wparam & 0xFFFF) as u16;
            let handled = ACTIVE_UI.with(|cell| {
                let mut borrow = cell.borrow_mut();
                let Some(ref mut data) = *borrow else {
                    return false;
                };
                if vk == VK_ESCAPE {
                    let mut did = false;
                    if data.method_dropdown_open {
                        data.method_dropdown_open = false;
                        did = true;
                    }
                    if data.recording != RecordingMode::None {
                        data.set_recording(RecordingMode::None);
                        did = true;
                    }
                    return did;
                }
                false
            });

            if handled {
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            let ch_u32 = wparam as u32;
            let handled = ACTIVE_UI.with(|cell| {
                let mut borrow = cell.borrow_mut();
                let Some(ref mut data) = *borrow else {
                    return false;
                };
                let RecordingMode::CustomKey(slot) = data.recording else {
                    return false;
                };
                if ch_u32 == 27 {
                    data.set_recording(RecordingMode::None);
                    return true;
                }
                if let Some(ch) = char::from_u32(ch_u32) {
                    if ch.is_ascii_graphic() {
                        let lower = ch.to_ascii_lowercase();
                        let mut cfg = data.state.config_snapshot();
                        match slot {
                            CustomKeySlot::Acute => cfg.custom_keymap.acute = lower,
                            CustomKeySlot::Grave => cfg.custom_keymap.grave = lower,
                            CustomKeySlot::Hook => cfg.custom_keymap.hook = lower,
                            CustomKeySlot::Tilde => cfg.custom_keymap.tilde = lower,
                            CustomKeySlot::Dot => cfg.custom_keymap.dot = lower,
                            CustomKeySlot::RemoveTone => cfg.custom_keymap.remove_tone = lower,
                            CustomKeySlot::Circumflex => cfg.custom_keymap.circumflex = lower,
                            CustomKeySlot::Horn => cfg.custom_keymap.horn = lower,
                            CustomKeySlot::Breve => cfg.custom_keymap.breve = lower,
                            CustomKeySlot::DBar => cfg.custom_keymap.d_bar = lower,
                        }
                        data.state.apply_config(cfg);
                        data.set_recording(RecordingMode::None);
                        return true;
                    }
                }
                false
            });
            if handled {
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            if (wparam & 0xFFFF) == IDOK_CMD {
                let in_macros = ACTIVE_UI.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .is_some_and(|d| d.tab == Tab::Macros)
                });
                if in_macros {
                    dispatch_action(hwnd, UiAction::AddMacro);
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let (need_track, need_repaint) = ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    let track = !data.tracking_mouse;
                    data.tracking_mouse = true;
                    let new_hover = find_hit(&data.hits, x, y);
                    let changed = new_hover != data.hovered_idx;
                    data.hovered_idx = new_hover;
                    return (track, changed);
                }
                (false, false)
            });
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
            }
            if need_repaint {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let need_repaint = ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    data.tracking_mouse = false;
                    return data.hovered_idx.take().is_some();
                }
                false
            });
            if need_repaint {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) == 1 {
                let hovering = ACTIVE_UI.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .is_some_and(|d| d.hovered_idx.is_some())
                });
                SetCursor(LoadCursorW(
                    null_mut(),
                    if hovering { IDC_HAND } else { IDC_ARROW },
                ));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            let need_repaint = ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    if data.tab == Tab::Macros {
                        let count = data.state.config.read().macros.len() as i32;
                        let max_scroll = (count - 6).max(0);
                        data.macro_scroll = if delta < 0 {
                            (data.macro_scroll + 1).min(max_scroll)
                        } else {
                            (data.macro_scroll - 1).max(0)
                        };
                        return true;
                    } else if data.tab == Tab::Utilities && data.util_max_scroll > 0 {
                        let step = data.s(42);
                        let next = if delta < 0 {
                            (data.util_scroll + step).min(data.util_max_scroll)
                        } else {
                            (data.util_scroll - step).max(0)
                        };
                        if next != data.util_scroll {
                            data.util_scroll = next;
                            data.hovered_idx = None;
                            return true;
                        }
                    }
                }
                false
            });
            if need_repaint {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let action = ACTIVE_UI.with(|cell| {
                let borrow = cell.borrow();
                let data = borrow.as_ref()?;
                let idx = find_hit(&data.hits, x, y)?;
                Some(data.hits[idx].action.clone())
            });
            if let Some(act) = action {
                dispatch_action(hwnd, act);
            } else {
                // Click vùng trống -> đóng dropdown hoặc hủy ghi phím
                let changed = ACTIVE_UI.with(|cell| {
                    if let Some(ref mut d) = *cell.borrow_mut() {
                        let mut did = false;
                        if d.method_dropdown_open {
                            d.method_dropdown_open = false;
                            did = true;
                        }
                        if d.recording != RecordingMode::None {
                            d.set_recording(RecordingMode::None);
                            did = true;
                        }
                        return did;
                    }
                    false
                });
                if changed {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            ACTIVE_UI.with(|cell| {
                if let Some(ref mut data) = *cell.borrow_mut() {
                    paint_window(hdc, data);
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_LANG_ANIM);
            let old_data = ACTIVE_UI.with(|cell| cell.borrow_mut().take());
            if let Some(mut data) = old_data {
                data.state.settings_hwnd.store(0, Ordering::SeqCst);
                data.cleanup();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn find_hit(hits: &[HitRegion], x: i32, y: i32) -> Option<usize> {
    for (i, h) in hits.iter().enumerate().rev() {
        if x >= h.rect.left && x <= h.rect.right && y >= h.rect.top && y <= h.rect.bottom {
            return Some(i);
        }
    }
    None
}

unsafe fn get_edit_text(edit: HWND) -> String {
    let len = GetWindowTextLengthW(edit);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn dispatch_action(hwnd: HWND, action: UiAction) {
    let macro_inputs = if matches!(action, UiAction::AddMacro) {
        let handles = ACTIVE_UI.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|d| (d.edit_shortcut, d.edit_replacement))
        });
        handles.map(|(e1, e2)| (e1, e2, get_edit_text(e1), get_edit_text(e2)))
    } else {
        None
    };

    let effect = ACTIVE_UI.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(ref mut data) = *borrow else {
            return UiEffect::none();
        };

        if !matches!(action, UiAction::ToggleMethodDropdown) {
            data.method_dropdown_open = false;
        }
        if !matches!(
            action,
            UiAction::StartRecordHotkeyCombo | UiAction::StartRecordCustomKey(_)
        ) && data.recording != RecordingMode::None
        {
            data.set_recording(RecordingMode::None);
        }

        if !matches!(action, UiAction::ExportConfig | UiAction::ImportConfig) {
            data.footer_notice = None;
        }

        match action {
            UiAction::ExportConfig => UiEffect {
                export_config: true,
                ..UiEffect::none()
            },
            UiAction::ImportConfig => UiEffect {
                import_config: true,
                ..UiEffect::none()
            },
            UiAction::HideToTray => UiEffect {
                close_window: true,
                ..UiEffect::none()
            },
            UiAction::QuitApp => UiEffect {
                quit_state: Some(data.state.clone()),
                ..UiEffect::none()
            },
            UiAction::SelectTab(tab) => {
                data.tab = tab;
                data.hovered_idx = None;
                let layout = data.macro_input_layout();
                UiEffect {
                    repaint: true,
                    sync_macro_inputs: Some(layout),
                    ..UiEffect::none()
                }
            }
            UiAction::SetVietnamese(enabled) => {
                data.state.set_vietnamese(enabled, None);
                let start_anim = data.sync_lang_anim_target(enabled);
                UiEffect {
                    repaint: true,
                    start_lang_anim: start_anim,
                    ..UiEffect::none()
                }
            }
            UiAction::ToggleMethodDropdown => {
                data.method_dropdown_open = !data.method_dropdown_open;
                data.hovered_idx = None;
                UiEffect {
                    repaint: true,
                    focus_main_window: data.method_dropdown_open,
                    ..UiEffect::none()
                }
            }
            UiAction::SelectInputMethod(method) => {
                data.state.set_input_method(method);
                data.hovered_idx = None;
                UiEffect::repaint_only()
            }
            UiAction::StartRecordHotkeyCombo => {
                let next = if data.recording == RecordingMode::HotkeyCombo {
                    RecordingMode::None
                } else {
                    RecordingMode::HotkeyCombo
                };
                data.set_recording(next);
                UiEffect {
                    repaint: true,
                    focus_main_window: next != RecordingMode::None,
                    ..UiEffect::none()
                }
            }
            UiAction::SetHotkeyPreset(hk) => {
                let mut cfg = data.state.config_snapshot();
                cfg.hotkey = hk;
                data.state.apply_config(cfg);
                UiEffect::repaint_only()
            }
            UiAction::StartRecordCustomKey(slot) => {
                let target = RecordingMode::CustomKey(slot);
                let next = if data.recording == target {
                    RecordingMode::None
                } else {
                    target
                };
                data.set_recording(next);
                UiEffect {
                    repaint: true,
                    focus_main_window: next != RecordingMode::None,
                    ..UiEffect::none()
                }
            }
            UiAction::SetThemeMode(mode) => {
                let mut cfg = data.state.config_snapshot();
                cfg.theme_mode = mode;
                data.state.apply_config(cfg);
                let dark = resolve_dark_mode(mode);
                if data.dark != dark {
                    data.dark = dark;
                    data.rebuild_edit_brush();
                }
                UiEffect {
                    repaint: true,
                    apply_dwm_dark: Some(dark),
                    ..UiEffect::none()
                }
            }
            UiAction::PickCustomTrayFill => UiEffect {
                pick_tray_fill: true,
                ..UiEffect::none()
            },
            UiAction::ClearTrayBorder => {
                let mut cfg = data.state.config_snapshot();
                cfg.tray_border_rgb = None;
                data.state.apply_config(cfg);
                UiEffect::repaint_only()
            }
            UiAction::PickCustomTrayBorder => UiEffect {
                pick_tray_border: true,
                ..UiEffect::none()
            },
            UiAction::ClearSmartSwitch => {
                data.state.clear_smart_switch_history();
                UiEffect::repaint_only()
            }
            UiAction::CheckOrInstallUpdate => {
                let status = data.state.update_status_snapshot();
                match status {
                    UpdateStatus::Checking | UpdateStatus::Downloading => {}
                    UpdateStatus::Available {
                        html_url, zip_url, ..
                    } => {
                        spawn_install_update(data.state.clone(), html_url, zip_url);
                    }
                    _ => {
                        spawn_check_update(data.state.clone(), 0, false);
                    }
                }
                UiEffect::repaint_only()
            }
            UiAction::AddMacro => {
                if let Some((e1, e2, s_raw, r_raw)) = macro_inputs {
                    let shortcut = s_raw.trim().to_string();
                    let replacement = r_raw.trim().to_string();
                    if !shortcut.is_empty() && !replacement.is_empty() {
                        let mut cfg = data.state.config_snapshot();
                        if let Some(existing) = cfg
                            .macros
                            .iter_mut()
                            .find(|m| m.shortcut.eq_ignore_ascii_case(&shortcut))
                        {
                            existing.replacement = replacement;
                            existing.enabled = true;
                        } else {
                            cfg.macros.push(MacroEntry {
                                shortcut,
                                replacement,
                                enabled: true,
                            });
                        }
                        data.state.apply_config(cfg);
                        return UiEffect {
                            repaint: true,
                            clear_macro_inputs: Some((e1, e2)),
                            ..UiEffect::none()
                        };
                    }
                }
                UiEffect::repaint_only()
            }
            other => {
                let mut cfg = data.state.config_snapshot();
                match other {
                    UiAction::SetToneStyle(s) => cfg.tone_style = s,
                    UiAction::ToggleFreeTone => cfg.free_tone_placement = !cfg.free_tone_placement,
                    UiAction::ToggleQuickTelex => cfg.quick_telex = !cfg.quick_telex,
                    UiAction::ToggleSpellCheck => cfg.spell_check = !cfg.spell_check,
                    UiAction::ToggleSmartRestore => {
                        cfg.smart_english_restore = !cfg.smart_english_restore
                    }
                    UiAction::ToggleAutoCapSentence => {
                        cfg.auto_capitalize_sentence = !cfg.auto_capitalize_sentence
                    }
                    UiAction::ToggleSmartSwitch => cfg.smart_switch_key = !cfg.smart_switch_key,
                    UiAction::ToggleSwitchSound => cfg.switch_sound = !cfg.switch_sound,
                    UiAction::ToggleFixBrowser => {
                        cfg.fix_recommend_browser = !cfg.fix_recommend_browser
                    }
                    UiAction::ToggleFixChromium => {
                        cfg.fix_chromium_browser = !cfg.fix_chromium_browser
                    }
                    UiAction::ToggleRunWithWindows => cfg.run_with_windows = !cfg.run_with_windows,
                    UiAction::ToggleStartMinimized => cfg.start_minimized = !cfg.start_minimized,
                    UiAction::ToggleAutoUpdate => cfg.auto_update = !cfg.auto_update,
                    UiAction::ToggleMacroEnabled => cfg.macro_enabled = !cfg.macro_enabled,
                    UiAction::ToggleMacroInEnglish => {
                        cfg.macro_when_english = !cfg.macro_when_english
                    }
                    UiAction::ToggleMacroItem(idx) => {
                        if let Some(m) = cfg.macros.get_mut(idx) {
                            m.enabled = !m.enabled;
                        }
                    }
                    UiAction::DeleteMacroItem(idx) => {
                        if idx < cfg.macros.len() {
                            cfg.macros.remove(idx);
                            let max_scroll = (cfg.macros.len() as i32 - 6).max(0);
                            data.macro_scroll = data.macro_scroll.min(max_scroll);
                        }
                    }
                    _ => {}
                }
                data.state.apply_config(cfg);
                UiEffect::repaint_only()
            }
        }
    });

    if let Some(state) = effect.quit_state {
        state.request_quit();
        return;
    }
    if effect.close_window {
        DestroyWindow(hwnd);
        return;
    }
    if let Some(layout) = effect.sync_macro_inputs {
        apply_macro_layout(layout);
    }
    if let Some((e1, e2)) = effect.clear_macro_inputs {
        let empty = to_wide("");
        SetWindowTextW(e1, empty.as_ptr());
        SetWindowTextW(e2, empty.as_ptr());
    }
    if let Some(dark) = effect.apply_dwm_dark {
        apply_dwm_chrome(hwnd, dark);
    }
    if effect.start_lang_anim {
        SetTimer(hwnd, TIMER_LANG_ANIM, 8, None);
    }
    if effect.export_config {
        let cfg_opt = ACTIVE_UI.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|d| d.state.config_snapshot())
        });
        if let Some(cfg) = cfg_opt {
            if let Some(path) = pick_export_config_path(hwnd) {
                let notice = match cfg.save_to_path(&path) {
                    Ok(()) => ("Đã xuất!".to_string(), true),
                    Err(_) => ("Lỗi xuất".to_string(), false),
                };
                ACTIVE_UI.with(|cell| {
                    if let Some(ref mut d) = *cell.borrow_mut() {
                        d.footer_notice = Some(notice);
                    }
                });
                InvalidateRect(hwnd, null(), 0);
            }
        }
        return;
    }
    if effect.import_config {
        if let Some(path) = pick_import_config_path(hwnd) {
            match AppConfig::load_from_path(&path) {
                Ok(imported) => {
                    let dark = resolve_dark_mode(imported.theme_mode);
                    let viet = imported.vietnamese_enabled;
                    let state_opt = ACTIVE_UI.with(|cell| {
                        cell.borrow().as_ref().map(|d| d.state.clone())
                    });
                    if let Some(state) = state_opt {
                        state.import_config(imported);
                    }
                    let start_anim = ACTIVE_UI.with(|cell| {
                        if let Some(ref mut d) = *cell.borrow_mut() {
                            if d.dark != dark {
                                d.dark = dark;
                                d.rebuild_edit_brush();
                            }
                            d.footer_notice = Some(("Đã nhập!".to_string(), true));
                            return d.sync_lang_anim_target(viet);
                        }
                        false
                    });
                    apply_dwm_chrome(hwnd, dark);
                    if start_anim {
                        SetTimer(hwnd, TIMER_LANG_ANIM, 8, None);
                    }
                }
                Err(_) => {
                    ACTIVE_UI.with(|cell| {
                        if let Some(ref mut d) = *cell.borrow_mut() {
                            d.footer_notice = Some(("Tệp lỗi".to_string(), false));
                        }
                    });
                }
            }
            InvalidateRect(hwnd, null(), 0);
        }
        return;
    }
    if effect.pick_tray_fill {
        let cur = ACTIVE_UI.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|d| d.state.config.read().effective_tray_fill())
        });
        if let Some(init_rgb) = cur {
            if let Some(chosen) = pick_custom_color(hwnd, init_rgb) {
                let state_opt = ACTIVE_UI.with(|cell| cell.borrow().as_ref().map(|d| d.state.clone()));
                if let Some(state) = state_opt {
                    let mut cfg = state.config_snapshot();
                    cfg.tray_fill_rgb = Some(chosen);
                    state.apply_config(cfg);
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
        return;
    }
    if effect.pick_tray_border {
        let cur = ACTIVE_UI.with(|cell| {
            cell.borrow().as_ref().map(|d| {
                d.state
                    .config
                    .read()
                    .effective_tray_border()
                    .unwrap_or([20, 20, 24])
            })
        });
        if let Some(init_rgb) = cur {
            if let Some(chosen) = pick_custom_color(hwnd, init_rgb) {
                let state_opt = ACTIVE_UI.with(|cell| cell.borrow().as_ref().map(|d| d.state.clone()));
                if let Some(state) = state_opt {
                    let mut cfg = state.config_snapshot();
                    cfg.tray_border_rgb = Some(chosen);
                    state.apply_config(cfg);
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
        return;
    }
    if effect.focus_main_window {
        SetFocus(hwnd);
    }
    if effect.repaint {
        InvalidateRect(hwnd, null(), 0);
    }
}

// ============================================================================
// BỘ VẼ GDI DOUBLE-BUFFERED — BỐ CỤC TINH GỌN, MENU ĐỒNG BỘ, LOGO KEYCAP
// ============================================================================

unsafe fn paint_window(screen_hdc: HDC, data: &mut WindowData) {
    let mut rc: RECT = zeroed();
    GetClientRect(data.hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    let mem_dc = CreateCompatibleDC(screen_hdc);
    let mem_bmp = CreateCompatibleBitmap(screen_hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp as _);
    SetBkMode(mem_dc, TRANSPARENT as i32);

    let pal = data.palette();
    let cfg = data.state.config_snapshot();
    data.hits.clear();

    let pad = data.s(18);
    let cw = w - pad * 2;

    fill_rect(mem_dc, RECT { left: 0, top: 0, right: w, bottom: h }, pal.canvas_bg);

    // 1. Header thoáng gọn (62px): chấm trạng thái + tiêu đề chế độ + dòng thông tin phẳng không khung
    let header_h = data.s(62);
    let tab_h = data.s(36);
    fill_rect(
        mem_dc,
        RECT { left: 0, top: 0, right: w, bottom: header_h + tab_h },
        pal.header_bg,
    );
    draw_divider(mem_dc, 0, header_h + tab_h - 1, w, pal.surface_border);

    let hook_ok = data.state.hook_active.load(Ordering::SeqCst);
    let (header_status, dot_color) = if !hook_ok {
        ("Bộ gõ tạm dừng", pal.danger_fg)
    } else if cfg.vietnamese_enabled {
        ("Gõ tiếng Việt", pal.success_green)
    } else {
        ("Gõ tiếng Anh", pal.text_muted)
    };
    draw_aa_circle(
        mem_dc,
        pad + data.s(5),
        data.s(19),
        data.s(4) as f32,
        dot_color,
        pal.header_bg,
    );
    draw_text(
        mem_dc,
        header_status,
        RECT {
            left: pad + data.s(17),
            top: data.s(8),
            right: w - data.s(172),
            bottom: data.s(30),
        },
        data.fonts.title,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let sub = format!("{}  ·  {}", cfg.input_method.label(), cfg.hotkey.label());
    draw_text(
        mem_dc,
        &sub,
        RECT {
            left: pad + data.s(17),
            top: data.s(37),
            right: w - data.s(172),
            bottom: data.s(54),
        },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    draw_header_language_switcher(
        mem_dc,
        data,
        &pal,
        RECT {
            left: w - pad - data.s(144),
            top: data.s(15),
            right: w - pad,
            bottom: data.s(47),
        },
        cfg.vietnamese_enabled,
    );

    // 2. Thanh 4 Tab gọn (Bộ gõ | Tiện ích | Gõ tắt | Thông tin)
    let macro_label = format!("Gõ tắt ({})", cfg.macros.len());
    let tabs = [
        (Tab::Input, "Bộ gõ", data.s(64)),
        (Tab::Utilities, "Tiện ích", data.s(74)),
        (Tab::Macros, macro_label.as_str(), data.s(88)),
        (Tab::About, "Thông tin", data.s(78)),
    ];
    let mut tx = pad;
    for (tab, label, tw) in tabs {
        let trc = RECT {
            left: tx,
            top: header_h,
            right: tx + tw,
            bottom: header_h + tab_h,
        };
        let selected = data.tab == tab;
        let idx = data.hits.len();
        let hovered = data.hovered_idx == Some(idx);

        draw_text(
            mem_dc,
            label,
            trc,
            if selected { data.fonts.body_bold } else { data.fonts.body },
            if selected || hovered { pal.text_primary } else { pal.text_secondary },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        if selected {
            fill_rect(
                mem_dc,
                RECT {
                    left: trc.left + data.s(6),
                    top: trc.bottom - data.s(2),
                    right: trc.right - data.s(6),
                    bottom: trc.bottom,
                },
                pal.text_primary,
            );
        }
        data.hits.push(HitRegion {
            rect: trc,
            action: UiAction::SelectTab(tab),
        });
        tx += tw + data.s(8);
    }

    // 3. Nội dung chính theo Tab (Tab Tiện ích hỗ trợ cuộn chuột mượt kèm cắt khung hiển thị)
    let footer_h = data.s(46);
    let footer_top = h - footer_h;
    let content_top = header_h + tab_h + data.s(14);
    match data.tab {
        Tab::Input => draw_input_tab(mem_dc, data, &cfg, &pal, pad, content_top, cw),
        Tab::Utilities => {
            let vp = RECT {
                left: 0,
                top: header_h + tab_h + 1,
                right: w,
                bottom: footer_top,
            };
            let saved_dc = SaveDC(mem_dc);
            IntersectClipRect(mem_dc, vp.left, vp.top, vp.right, vp.bottom);
            let hits_start = data.hits.len();
            let total_h = draw_utilities_tab(
                mem_dc,
                data,
                &cfg,
                &pal,
                pad,
                content_top - data.util_scroll,
                cw - data.s(8),
            );
            let vp_h = (vp.bottom - vp.top).max(1);
            data.util_max_scroll = (total_h + data.s(26) - vp_h).max(0);
            if data.util_scroll > data.util_max_scroll {
                data.util_scroll = data.util_max_scroll;
            }
            // Cắt vùng bấm chuột của tab Tiện ích nằm gọn trong viewport để không bấm nhầm phần bị cuộn khuất
            let mut idx = hits_start;
            while idx < data.hits.len() {
                let r = &mut data.hits[idx].rect;
                if r.bottom <= vp.top || r.top >= vp.bottom {
                    data.hits.remove(idx);
                } else {
                    r.top = r.top.max(vp.top);
                    r.bottom = r.bottom.min(vp.bottom);
                    idx += 1;
                }
            }
            // Vẽ thanh cuộn mảnh tối giản bên mép phải khi nội dung vượt khung nhìn
            if data.util_max_scroll > 0 {
                let track_top = vp.top + data.s(8);
                let track_bot = vp.bottom - data.s(8);
                let track_h = (track_bot - track_top).max(1);
                let ratio = (vp_h as f32 / (vp_h + data.util_max_scroll) as f32).clamp(0.18, 0.9);
                let thumb_h = ((track_h as f32) * ratio).round().max(data.s(28) as f32) as i32;
                let frac = (data.util_scroll as f32 / data.util_max_scroll as f32).clamp(0.0, 1.0);
                let thumb_y = track_top + (((track_h - thumb_h) as f32) * frac).round() as i32;
                let sb_rc = RECT {
                    left: w - data.s(9),
                    top: thumb_y,
                    right: w - data.s(5),
                    bottom: thumb_y + thumb_h,
                };
                draw_rounded_card(mem_dc, sb_rc, data.s(4), pal.surface_border, pal.surface_border);
            }
            RestoreDC(mem_dc, saved_dc);
        }
        Tab::Macros => draw_macros_tab(mem_dc, data, &cfg, &pal, pad, content_top, cw),
        Tab::About => draw_about_tab(mem_dc, data, &pal, pad, content_top, cw),
    }

    // 4. Thanh chân trang tối giản (46px)
    fill_rect(
        mem_dc,
        RECT { left: 0, top: footer_top, right: w, bottom: h },
        pal.header_bg,
    );
    draw_divider(mem_dc, 0, footer_top, w, pal.surface_border);

    let btn_top = footer_top + data.s(8);
    let btn_bot = h - data.s(8);

    let quit_rc = RECT {
        left: w - pad - data.s(62),
        top: btn_top,
        right: w - pad,
        bottom: btn_bot,
    };
    draw_button(
        mem_dc,
        data,
        quit_rc,
        "Thoát",
        pal.header_bg,
        pal.danger_hover,
        pal.header_bg,
        pal.danger_fg,
        UiAction::QuitApp,
    );

    let hide_rc = RECT {
        left: quit_rc.left - data.s(124),
        top: btn_top,
        right: quit_rc.left - data.s(8),
        bottom: btn_bot,
    };
    draw_button(
        mem_dc,
        data,
        hide_rc,
        "Ẩn xuống khay",
        pal.surface_bg,
        pal.row_hover,
        pal.surface_border,
        pal.text_primary,
        UiAction::HideToTray,
    );

    // 5. Lớp menu thả xuống chọn 7 kiểu gõ
    if data.method_dropdown_open && data.tab == Tab::Input {
        draw_method_dropdown_overlay(mem_dc, data, &cfg, &pal);
    }

    BitBlt(screen_hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp as _);
    DeleteDC(mem_dc);
}

/// Bộ chuyển ngôn ngữ 2 trạng thái ngang hàng `[ Anh | Việt ]` có hoạt ảnh trượt mượt 60fps.
unsafe fn draw_header_language_switcher(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    rc: RECT,
    vietnamese: bool,
) {
    draw_rounded_card(hdc, rc, data.s(8), pal.track_bg, pal.surface_border);

    let inset = data.s(3);
    let inner_w = rc.right - rc.left - inset * 2;
    let half_w = inner_w / 2;
    let left_rc = RECT {
        left: rc.left + inset,
        top: rc.top + inset,
        right: rc.left + inset + half_w,
        bottom: rc.bottom - inset,
    };
    let right_rc = RECT {
        left: rc.left + inset + half_w,
        top: rc.top + inset,
        right: rc.right - inset,
        bottom: rc.bottom - inset,
    };

    let idx_left = data.hits.len();
    let idx_right = idx_left + 1;
    let hover_left = data.hovered_idx == Some(idx_left);
    let hover_right = data.hovered_idx == Some(idx_right);

    // Nền hover nhẹ cho bên chưa chọn
    if hover_left && vietnamese {
        draw_rounded_card(hdc, left_rc, data.s(6), pal.row_hover, pal.row_hover);
    } else if hover_right && !vietnamese {
        draw_rounded_card(hdc, right_rc, data.s(6), pal.row_hover, pal.row_hover);
    }

    // Con trượt nền siêu mượt nội suy theo thời gian thực + hiệu ứng giãn nhẹ khi trượt
    let t = data.lang_anim_pos.clamp(0.0, 1.0);
    let travel = (right_rc.left - left_rc.left) as f32;
    let base_left = left_rc.left + (travel * t).round() as i32;
    let thumb_w = left_rc.right - left_rc.left;
    let kinetic = if data.lang_anim_start.is_some() {
        let p = data.lang_anim_progress.clamp(0.0, 1.0);
        ((data.s(4) as f32) * 4.0 * p * (1.0 - p)).round() as i32
    } else {
        0
    };
    let thumb_rc = RECT {
        left: (base_left - kinetic / 2).max(rc.left + inset),
        top: rc.top + inset,
        right: (base_left + thumb_w + kinetic / 2).min(rc.right - inset),
        bottom: rc.bottom - inset,
    };
    draw_rounded_card(hdc, thumb_rc, data.s(6), pal.selected_bg, pal.selected_border);

    let left_fg = lerp_color(pal.text_secondary, pal.selected_fg, 1.0 - t);
    let right_fg = lerp_color(pal.text_secondary, pal.selected_fg, t);

    // Giữ đồng nhất kiểu chữ body_bold để không bị giật nét giữa đường trượt
    draw_text(
        hdc,
        "Anh",
        left_rc,
        data.fonts.body_bold,
        left_fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text(
        hdc,
        "Việt",
        right_rc,
        data.fonts.body_bold,
        right_fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    data.hits.push(HitRegion {
        rect: left_rc,
        action: UiAction::SetVietnamese(false),
    });
    data.hits.push(HitRegion {
        rect: right_rc,
        action: UiAction::SetVietnamese(true),
    });
}

unsafe fn draw_input_tab(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
    x: i32,
    y: i32,
    cw: i32,
) {
    let show_custom = cfg.input_method == InputMethod::Custom;
    let pad_x = data.s(14);
    let col_gap = data.s(12);

    // Hàng 1 (Bento 2 cột ngang): [ Kiểu gõ ]  |  [ Quy tắc bỏ dấu ]
    let top_h = data.s(74);
    let left_w = data.s(226);
    let right_w = cw - left_w - col_gap;

    let c_method = RECT {
        left: x,
        top: y,
        right: x + left_w,
        bottom: y + top_h,
    };
    draw_rounded_card(hdc, c_method, data.s(10), pal.surface_bg, pal.surface_border);
    draw_text(
        hdc,
        "Kiểu gõ",
        RECT { left: c_method.left + pad_x, top: c_method.top + data.s(10), right: c_method.right - pad_x, bottom: c_method.top + data.s(26) },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    let drop_rc = RECT {
        left: c_method.left + pad_x,
        top: c_method.top + data.s(32),
        right: c_method.right - pad_x,
        bottom: c_method.bottom - data.s(11),
    };
    data.dropdown_anchor = drop_rc;
    let d_idx = data.hits.len();
    let d_hover = data.hovered_idx == Some(d_idx);
    draw_rounded_card(
        hdc,
        drop_rc,
        data.s(7),
        if d_hover || data.method_dropdown_open { pal.row_hover } else { pal.track_bg },
        if data.method_dropdown_open { pal.selected_border } else { pal.surface_border },
    );
    draw_text(
        hdc,
        cfg.input_method.label(),
        RECT { left: drop_rc.left + data.s(11), top: drop_rc.top, right: drop_rc.right - data.s(26), bottom: drop_rc.bottom },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    draw_chevron(
        hdc,
        drop_rc.right - data.s(14),
        (drop_rc.top + drop_rc.bottom) / 2,
        data.s(4),
        data.method_dropdown_open,
        pal.text_secondary,
    );
    data.hits.push(HitRegion {
        rect: drop_rc,
        action: UiAction::ToggleMethodDropdown,
    });

    // Thẻ phải: Quy tắc bỏ dấu
    let c_tone = RECT {
        left: c_method.right + col_gap,
        top: y,
        right: c_method.right + col_gap + right_w,
        bottom: y + top_h,
    };
    draw_rounded_card(hdc, c_tone, data.s(10), pal.surface_bg, pal.surface_border);
    draw_text(
        hdc,
        "Quy tắc bỏ dấu",
        RECT { left: c_tone.left + pad_x, top: c_tone.top + data.s(10), right: c_tone.right - pad_x, bottom: c_tone.top + data.s(26) },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    let tone_track = RECT {
        left: c_tone.left + pad_x,
        top: c_tone.top + data.s(32),
        right: c_tone.right - pad_x,
        bottom: c_tone.bottom - data.s(11),
    };
    draw_rounded_card(hdc, tone_track, data.s(7), pal.track_bg, pal.surface_border);
    let tone_opts = [
        ("Mới (hoà)", cfg.tone_style == ToneStyle::Modern, UiAction::SetToneStyle(ToneStyle::Modern)),
        ("Cũ (hòa)", cfg.tone_style == ToneStyle::Classic, UiAction::SetToneStyle(ToneStyle::Classic)),
    ];
    let t_inner = tone_track.right - tone_track.left - data.s(4);
    let t_w = t_inner / 2;
    for (i, (lbl, active, act)) in tone_opts.into_iter().enumerate() {
        let orc = RECT {
            left: tone_track.left + data.s(2) + (i as i32) * t_w,
            top: tone_track.top + data.s(2),
            right: if i == 1 { tone_track.right - data.s(2) } else { tone_track.left + data.s(2) + t_w },
            bottom: tone_track.bottom - data.s(2),
        };
        let idx = data.hits.len();
        let hov = data.hovered_idx == Some(idx);
        if active {
            draw_rounded_card(hdc, orc, data.s(5), pal.selected_bg, pal.selected_border);
        } else if hov {
            draw_rounded_card(hdc, orc, data.s(5), pal.row_hover, pal.row_hover);
        }
        draw_text(
            hdc,
            lbl,
            orc,
            if active { data.fonts.body_bold } else { data.fonts.body },
            if active { pal.selected_fg } else { pal.text_secondary },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        data.hits.push(HitRegion { rect: orc, action: act });
    }

    let mut next_y = c_method.bottom + data.s(10);

    // Dải tùy chỉnh 10 phím (chỉ hiện khi chọn kiểu gõ Tự định nghĩa)
    if show_custom {
        let custom_rc = RECT {
            left: x,
            top: next_y,
            right: x + cw,
            bottom: next_y + data.s(60),
        };
        draw_rounded_card(hdc, custom_rc, data.s(10), pal.surface_bg, pal.surface_border);
        draw_custom_keymap_strip(
            hdc,
            data,
            cfg,
            pal,
            custom_rc.left + pad_x,
            custom_rc.top + data.s(6),
            cw - pad_x * 2,
        );
        next_y = custom_rc.bottom + data.s(10);
    }

    // Hàng 2: Thẻ Phím chuyển thông minh độc lập
    let hk_card_h = data.s(78);
    let hk_card = RECT {
        left: x,
        top: next_y,
        right: x + cw,
        bottom: next_y + hk_card_h,
    };
    draw_rounded_card(hdc, hk_card, data.s(10), pal.surface_bg, pal.surface_border);
    draw_flexible_hotkey_block(
        hdc,
        data,
        cfg,
        pal,
        hk_card.left + pad_x,
        hk_card.top + data.s(10),
        cw - pad_x * 2,
    );

    // Hàng 3: Tùy chọn gõ — 1 thẻ hợp nhất chia lưới 2×2 bằng đường kẻ mảnh tinh tế
    let s2_y = hk_card.bottom + data.s(14);
    draw_section_label(hdc, data, pal, x, s2_y, cw, "Tùy chọn gõ");

    let grid_top = s2_y + data.s(20);
    let row_h = if show_custom { data.s(70) } else { data.s(88) };
    let grid_rc = RECT {
        left: x,
        top: grid_top,
        right: x + cw,
        bottom: grid_top + row_h * 2,
    };
    draw_rounded_card(hdc, grid_rc, data.s(10), pal.surface_bg, pal.surface_border);

    let mid_x = x + cw / 2;
    let mid_y = grid_top + row_h;

    let tiles = [
        (
            "Bỏ dấu tự do",
            "Đặt dấu ở bất kỳ vị trí nào trong từ",
            cfg.free_tone_placement,
            UiAction::ToggleFreeTone,
        ),
        (
            "Quick Telex",
            "Ghép phụ âm kép (cc→ch, nn→ng, tt→th...)",
            cfg.quick_telex,
            UiAction::ToggleQuickTelex,
        ),
        (
            "Kiểm tra chính tả",
            "Chỉ bỏ dấu khi âm tiết tiếng Việt hợp lệ",
            cfg.spell_check,
            UiAction::ToggleSpellCheck,
        ),
        (
            "Khôi phục tiếng Anh",
            "Tự trả nguyên gốc khi gõ từ tiếng Anh",
            cfg.smart_english_restore,
            UiAction::ToggleSmartRestore,
        ),
    ];

    let inset = data.s(4);
    for (i, (title, desc, checked, action)) in tiles.into_iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let cell = RECT {
            left: if col == 0 { grid_rc.left + inset } else { mid_x + inset },
            top: if row == 0 { grid_rc.top + inset } else { mid_y + inset },
            right: if col == 0 { mid_x - inset } else { grid_rc.right - inset },
            bottom: if row == 0 { mid_y - inset } else { grid_rc.bottom - inset },
        };
        draw_matrix_option_cell(hdc, data, pal, cell, title, desc, checked, action);
    }

    // Đường kẻ chia 2×2 mảnh tinh tế nằm gọn bên trong thẻ
    draw_divider(
        hdc,
        grid_rc.left + data.s(14),
        mid_y,
        cw - data.s(28),
        pal.surface_border,
    );
    fill_rect(
        hdc,
        RECT {
            left: mid_x,
            top: grid_rc.top + data.s(12),
            right: mid_x + 1,
            bottom: grid_rc.bottom - data.s(12),
        },
        pal.surface_border,
    );
}

/// Ô tùy chọn gõ bên trong thẻ lưới 2×2 hợp nhất: gọn mắt, không viền hộp lặp, bấm cả ô để gạt.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_matrix_option_cell(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    rc: RECT,
    title: &str,
    desc: &str,
    checked: bool,
    action: UiAction,
) {
    let idx = data.hits.len();
    let hovered = data.hovered_idx == Some(idx);
    let bg = if hovered { pal.row_hover } else { pal.surface_bg };
    if hovered {
        draw_rounded_card(hdc, rc, data.s(7), bg, bg);
    }
    data.hits.push(HitRegion { rect: rc, action });

    let pad_x = data.s(11);
    let pad_y = data.s(9);
    let toggle_w = data.s(36);
    let toggle_h = data.s(20);
    let tx = rc.right - pad_x - toggle_w;
    let ty = rc.top + pad_y;

    draw_text(
        hdc,
        title,
        RECT {
            left: rc.left + pad_x,
            top: ty,
            right: tx - data.s(8),
            bottom: ty + toggle_h,
        },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    draw_toggle_visual(hdc, data, pal, tx, ty, toggle_w, toggle_h, checked, hovered, bg);

    draw_text(
        hdc,
        desc,
        RECT {
            left: rc.left + pad_x,
            top: ty + toggle_h + data.s(6),
            right: rc.right - pad_x,
            bottom: rc.bottom - data.s(6),
        },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_WORDBREAK,
    );
}

/// Khối tùy chỉnh phím tắt trực quan: hiển thị tổ hợp dạng phím bấm + nút Ghi phím tự do + 3 nút chọn nhanh.
unsafe fn draw_flexible_hotkey_block(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
) {
    let label_w = data.s(96);
    let top_h = data.s(28);

    draw_text(
        hdc,
        "Phím chuyển",
        RECT { left: x, top: y, right: x + label_w, bottom: y + top_h },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let area_x = x + label_w + data.s(6);
    let rec_btn_w = data.s(98);
    let rec_rc = RECT {
        left: x + w - rec_btn_w,
        top: y + data.s(1),
        right: x + w,
        bottom: y + top_h - data.s(1),
    };

    let is_recording = data.recording == RecordingMode::HotkeyCombo;
    if is_recording {
        let prompt_rc = RECT {
            left: area_x,
            top: y + data.s(1),
            right: rec_rc.left - data.s(8),
            bottom: y + top_h - data.s(1),
        };
        draw_rounded_card(hdc, prompt_rc, data.s(6), pal.selected_bg, pal.selected_border);
        let live_text = if let Some(hk) = data.rec_peak_hotkey {
            format!("{} + ... (thả để lưu)", hk.label())
        } else {
            "Nhấn phím bất kỳ trừ ESC...".into()
        };
        draw_text(
            hdc,
            &live_text,
            prompt_rc,
            data.fonts.caption,
            pal.selected_fg,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    } else {
        let mut kx = area_x;
        let tokens = cfg.hotkey.tokens();
        for (i, tok) in tokens.iter().enumerate() {
            if i > 0 {
                draw_text(
                    hdc,
                    "+",
                    RECT { left: kx, top: y, right: kx + data.s(12), bottom: y + top_h },
                    data.fonts.caption,
                    pal.text_muted,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                kx += data.s(12);
            }
            let kw = data.s((tok.len() as i32 * 7 + 16).max(28));
            let krc = RECT {
                left: kx,
                top: y + data.s(2),
                right: (kx + kw).min(rec_rc.left - data.s(8)),
                bottom: y + top_h - data.s(2),
            };
            draw_rounded_card(
                hdc,
                RECT { left: krc.left, top: krc.top + data.s(2), right: krc.right, bottom: krc.bottom + data.s(1) },
                data.s(5),
                pal.keycap_lip,
                pal.keycap_lip,
            );
            draw_rounded_card(hdc, krc, data.s(5), pal.keycap_bg, pal.keycap_border);
            draw_text(
                hdc,
                tok,
                krc,
                data.fonts.mono,
                pal.text_primary,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            kx += kw + data.s(2);
        }
    }

    draw_button(
        hdc,
        data,
        rec_rc,
        if is_recording { "Hủy (ESC)" } else { "Đổi phím..." },
        if is_recording { pal.cta_bg } else { pal.track_bg },
        if is_recording { pal.cta_hover } else { pal.row_hover },
        if is_recording { pal.cta_bg } else { pal.surface_border },
        if is_recording { pal.cta_fg } else { pal.text_primary },
        UiAction::StartRecordHotkeyCombo,
    );

    let preset_y = y + top_h + data.s(8);
    let preset_h = data.s(21);
    let presets = [
        ("Ctrl + Shift", CustomHotkey::ctrl_shift(), data.s(74)),
        ("Alt + Z", CustomHotkey::alt_z(), data.s(54)),
        ("Ctrl + Space", CustomHotkey::ctrl_space(), data.s(78)),
    ];
    let mut px = area_x;
    for (lbl, hk, pw) in presets {
        let active = cfg.hotkey == hk;
        let prc = RECT {
            left: px,
            top: preset_y,
            right: px + pw,
            bottom: preset_y + preset_h,
        };
        let idx = data.hits.len();
        let hovered = data.hovered_idx == Some(idx);
        draw_rounded_card(
            hdc,
            prc,
            data.s(5),
            if active {
                pal.selected_bg
            } else if hovered {
                pal.row_hover
            } else {
                pal.surface_bg
            },
            if active { pal.selected_border } else { pal.surface_border },
        );
        draw_text(
            hdc,
            lbl,
            prc,
            data.fonts.caption,
            if active { pal.selected_fg } else { pal.text_secondary },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        data.hits.push(HitRegion {
            rect: prc,
            action: UiAction::SetHotkeyPreset(hk),
        });
        px += pw + data.s(5);
    }

    draw_text(
        hdc,
        "Mọi phím trừ ESC",
        RECT { left: px + data.s(4), top: preset_y, right: x + w, bottom: preset_y + preset_h },
        data.fonts.caption,
        pal.text_muted,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}

/// Vẽ bảng thả xuống 7 kiểu gõ EVKey đồng bộ tuyệt đối với giao diện Dark/Light.
unsafe fn draw_method_dropdown_overlay(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
) {
    let anchor = data.dropdown_anchor;
    let item_h = data.s(33);
    let pad_y = data.s(5);
    let menu_h = item_h * (InputMethod::ALL.len() as i32) + pad_y * 2;
    let menu_rc = RECT {
        left: anchor.left,
        top: anchor.bottom + data.s(4),
        right: anchor.right,
        bottom: anchor.bottom + data.s(4) + menu_h,
    };

    // Khóa mọi vùng click nền bên dưới khi menu đang mở, chỉ giữ trigger + 7 dòng menu
    data.hits.clear();
    data.hits.push(HitRegion {
        rect: anchor,
        action: UiAction::ToggleMethodDropdown,
    });

    // Bóng đổ nhẹ có offset (chuẩn craft-floor.md)
    draw_rounded_card(
        hdc,
        RECT {
            left: menu_rc.left + data.s(2),
            top: menu_rc.top + data.s(4),
            right: menu_rc.right + data.s(2),
            bottom: menu_rc.bottom + data.s(4),
        },
        data.s(9),
        pal.menu_shadow,
        pal.menu_shadow,
    );
    draw_rounded_card(hdc, menu_rc, data.s(9), pal.menu_bg, pal.menu_border);

    let mut iy = menu_rc.top + pad_y;
    for method in InputMethod::ALL {
        let irc = RECT {
            left: menu_rc.left + data.s(5),
            top: iy,
            right: menu_rc.right - data.s(5),
            bottom: iy + item_h,
        };
        let selected = cfg.input_method == method;
        let idx = data.hits.len();
        let hovered = data.hovered_idx == Some(idx);

        if selected || hovered {
            draw_rounded_card(
                hdc,
                irc,
                data.s(6),
                if hovered { pal.row_hover } else { pal.selected_bg },
                if hovered { pal.row_hover } else { pal.selected_bg },
            );
        }

        // Thanh chỉ báo bên trái + dấu tick gọn giống EVKey Windows 11
        if selected {
            let pill = RECT {
                left: irc.left + data.s(3),
                top: irc.top + data.s(8),
                right: irc.left + data.s(6),
                bottom: irc.bottom - data.s(8),
            };
            draw_rounded_card(hdc, pill, data.s(2), pal.text_primary, pal.text_primary);
        }

        draw_text(
            hdc,
            method.label(),
            RECT {
                left: irc.left + data.s(15),
                top: irc.top,
                right: irc.right - data.s(26),
                bottom: irc.bottom,
            },
            if selected { data.fonts.body_bold } else { data.fonts.body },
            if selected { pal.text_primary } else { pal.text_secondary },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        data.hits.push(HitRegion {
            rect: irc,
            action: UiAction::SelectInputMethod(method),
        });
        iy += item_h;
    }
}

unsafe fn draw_custom_keymap_strip(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
) {
    let km = &cfg.custom_keymap;
    let items = [
        ("Sắc", km.acute, CustomKeySlot::Acute),
        ("Huyền", km.grave, CustomKeySlot::Grave),
        ("Hỏi", km.hook, CustomKeySlot::Hook),
        ("Ngã", km.tilde, CustomKeySlot::Tilde),
        ("Nặng", km.dot, CustomKeySlot::Dot),
        ("Xóa", km.remove_tone, CustomKeySlot::RemoveTone),
        ("Mũ", km.circumflex, CustomKeySlot::Circumflex),
        ("Móc", km.horn, CustomKeySlot::Horn),
        ("Trăng", km.breve, CustomKeySlot::Breve),
        ("Đ", km.d_bar, CustomKeySlot::DBar),
    ];

    let cols = 5i32;
    let gap = data.s(5);
    let cell_w = (w - gap * (cols - 1)) / cols;
    let cell_h = data.s(22);

    for (i, (name, ch, slot)) in items.iter().enumerate() {
        let row = (i as i32) / cols;
        let col = (i as i32) % cols;
        let rx = x + col * (cell_w + gap);
        let ry = y + row * (cell_h + data.s(4));
        let rc = RECT {
            left: rx,
            top: ry,
            right: rx + cell_w,
            bottom: ry + cell_h,
        };
        let is_rec = data.recording == RecordingMode::CustomKey(*slot);
        let text = if is_rec {
            format!("{}: ...", name)
        } else {
            format!("{}: {}", name, ch)
        };
        draw_button(
            hdc,
            data,
            rc,
            &text,
            if is_rec { pal.cta_bg } else { pal.track_bg },
            if is_rec { pal.cta_hover } else { pal.row_hover },
            if is_rec { pal.cta_bg } else { pal.surface_border },
            if is_rec { pal.cta_fg } else { pal.text_primary },
            UiAction::StartRecordCustomKey(*slot),
        );
    }
}

unsafe fn draw_utilities_tab(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
    x: i32,
    y: i32,
    cw: i32,
) -> i32 {
    let remembered = data.state.smart_switch.lock().count();
    let pad_x = data.s(16);

    // Nhóm 1: Hỗ trợ gõ & Tương thích (thoáng rộng 54px/hàng)
    draw_section_label(hdc, data, pal, x, y, cw, "Hỗ trợ gõ & Tương thích");
    let g1_top = y + data.s(22);
    let row_h = data.s(54);
    let g1 = RECT {
        left: x,
        top: g1_top,
        right: x + cw,
        bottom: g1_top + row_h * 5 + data.s(12),
    };
    draw_rounded_card(hdc, g1, data.s(10), pal.surface_bg, pal.surface_border);

    let smart_desc = if remembered > 0 {
        format!("Lưu chế độ gõ riêng từng ứng dụng ({} app)", remembered)
    } else {
        "Lưu chế độ gõ riêng cho từng ứng dụng".to_string()
    };
    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g1.left + data.s(6), top: g1.top + data.s(4), right: g1.right - data.s(6), bottom: g1.top + data.s(4) + row_h },
        "Tự nhớ Việt / Anh theo ứng dụng",
        &smart_desc,
        cfg.smart_switch_key,
        UiAction::ToggleSmartSwitch,
    );
    if remembered > 0 {
        let clear_rc = RECT {
            left: g1.right - data.s(134),
            top: g1.top + data.s(18),
            right: g1.right - data.s(64),
            bottom: g1.top + data.s(40),
        };
        draw_button(
            hdc,
            data,
            clear_rc,
            "Xóa nhớ",
            pal.track_bg,
            pal.row_hover,
            pal.surface_border,
            pal.text_secondary,
            UiAction::ClearSmartSwitch,
        );
    }
    draw_divider(hdc, g1.left + pad_x, g1.top + data.s(5) + row_h, cw - pad_x * 2, pal.surface_border);

    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g1.left + data.s(6), top: g1.top + data.s(6) + row_h, right: g1.right - data.s(6), bottom: g1.top + data.s(6) + row_h * 2 },
        "Âm thanh chuyển ngôn ngữ",
        "Phát âm bấm nhẹ khi đổi bằng phím tắt",
        cfg.switch_sound,
        UiAction::ToggleSwitchSound,
    );
    draw_divider(hdc, g1.left + pad_x, g1.top + data.s(6) + row_h * 2, cw - pad_x * 2, pal.surface_border);

    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g1.left + data.s(6), top: g1.top + data.s(7) + row_h * 2, right: g1.right - data.s(6), bottom: g1.top + data.s(7) + row_h * 3 },
        "Tự viết hoa đầu câu",
        "Tự động viết hoa sau dấu kết câu và xuống dòng",
        cfg.auto_capitalize_sentence,
        UiAction::ToggleAutoCapSentence,
    );
    draw_divider(hdc, g1.left + pad_x, g1.top + data.s(7) + row_h * 3, cw - pad_x * 2, pal.surface_border);

    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g1.left + data.s(6), top: g1.top + data.s(8) + row_h * 3, right: g1.right - data.s(6), bottom: g1.top + data.s(8) + row_h * 4 },
        "Sửa lỗi gợi ý trình duyệt",
        "Khắc phục lỗi tự điền trên trình duyệt và Excel",
        cfg.fix_recommend_browser,
        UiAction::ToggleFixBrowser,
    );
    draw_divider(hdc, g1.left + pad_x, g1.top + data.s(8) + row_h * 4, cw - pad_x * 2, pal.surface_border);

    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g1.left + data.s(6), top: g1.top + data.s(9) + row_h * 4, right: g1.right - data.s(6), bottom: g1.bottom - data.s(4) },
        "Tương thích Chromium",
        "Tối ưu gõ dấu cho Chrome, Edge, Brave, Cốc Cốc",
        cfg.fix_chromium_browser,
        UiAction::ToggleFixChromium,
    );

    // Nhóm 2: Giao diện & Hệ thống (Chủ đề + Màu khay + Khởi động + Ẩn khay + Tự động cập nhật)
    let s2_y = g1.bottom + data.s(20);
    draw_section_label(hdc, data, pal, x, s2_y, cw, "Giao diện & Hệ thống");
    let g2_top = s2_y + data.s(22);
    let theme_h = data.s(48);
    let tray_palette_h = data.s(48);
    let sys_row_h = data.s(54);
    let g2 = RECT {
        left: x,
        top: g2_top,
        right: x + cw,
        bottom: g2_top + theme_h + tray_palette_h + sys_row_h * 3 + data.s(18),
    };
    draw_rounded_card(hdc, g2, data.s(10), pal.surface_bg, pal.surface_border);

    draw_segmented_row(
        hdc,
        data,
        pal,
        g2.left + pad_x,
        g2.top + data.s(9),
        cw - pad_x * 2,
        "Chủ đề",
        &[
            ("Hệ thống", cfg.theme_mode == ThemeMode::System, UiAction::SetThemeMode(ThemeMode::System)),
            ("Sáng", cfg.theme_mode == ThemeMode::Light, UiAction::SetThemeMode(ThemeMode::Light)),
            ("Tối", cfg.theme_mode == ThemeMode::Dark, UiAction::SetThemeMode(ThemeMode::Dark)),
        ],
    );
    draw_divider(hdc, g2.left + pad_x, g2.top + theme_h + data.s(2), cw - pad_x * 2, pal.surface_border);

    let color_top = g2.top + theme_h + data.s(4);
    draw_tray_style_block(
        hdc,
        data,
        pal,
        g2.left + pad_x,
        color_top,
        cw - pad_x * 2,
        cfg.effective_tray_fill(),
        cfg.effective_tray_border(),
    );
    draw_divider(hdc, g2.left + pad_x, color_top + tray_palette_h + data.s(1), cw - pad_x * 2, pal.surface_border);

    let r1_top = color_top + tray_palette_h + data.s(4);
    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g2.left + data.s(6), top: r1_top, right: g2.right - data.s(6), bottom: r1_top + sys_row_h },
        "Khởi động cùng Windows",
        "Tự động mở MKey khi đăng nhập",
        cfg.run_with_windows,
        UiAction::ToggleRunWithWindows,
    );
    draw_divider(hdc, g2.left + pad_x, r1_top + sys_row_h + data.s(1), cw - pad_x * 2, pal.surface_border);

    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g2.left + data.s(6), top: r1_top + sys_row_h + data.s(2), right: g2.right - data.s(6), bottom: r1_top + sys_row_h * 2 + data.s(2) },
        "Ẩn xuống khay khi mở",
        "Khởi chạy ẩn trực tiếp ở khay hệ thống",
        cfg.start_minimized,
        UiAction::ToggleStartMinimized,
    );
    draw_divider(hdc, g2.left + pad_x, r1_top + sys_row_h * 2 + data.s(3), cw - pad_x * 2, pal.surface_border);

    // Hàng Tự động cập nhật (bật/tắt + nút Kiểm tra / Cập nhật ngay)
    let upd_top = r1_top + sys_row_h * 2 + data.s(4);
    let upd_status = data.state.update_status_snapshot();
    let (upd_desc, upd_btn_lbl, is_avail) = match &upd_status {
        UpdateStatus::Idle => (
            "Tự kiểm tra bản mới từ GitHub khi mở".to_string(),
            "Kiểm tra",
            false,
        ),
        UpdateStatus::Checking => ("Đang kiểm tra bản mới...".to_string(), "Đang dò", false),
        UpdateStatus::UpToDate => (
            format!("Đã là bản mới nhất (v{})", APP_VERSION),
            "Kiểm tra",
            false,
        ),
        UpdateStatus::Available { version, .. } => (
            format!("Đã có bản mới {} — sẵn sàng cài đặt", version),
            "Cập nhật",
            true,
        ),
        UpdateStatus::Downloading => ("Đang tải và cài đặt bản mới...".to_string(), "Đang tải", false),
        UpdateStatus::Error(err) => (err.clone(), "Thử lại", false),
    };
    draw_clickable_toggle_row(
        hdc,
        data,
        pal,
        RECT { left: g2.left + data.s(6), top: upd_top, right: g2.right - data.s(6), bottom: g2.bottom - data.s(4) },
        "Tự động cập nhật",
        &upd_desc,
        cfg.auto_update,
        UiAction::ToggleAutoUpdate,
    );
    let upd_btn_rc = RECT {
        left: g2.right - data.s(134),
        top: upd_top + data.s(14),
        right: g2.right - data.s(64),
        bottom: upd_top + data.s(36),
    };
    draw_button(
        hdc,
        data,
        upd_btn_rc,
        upd_btn_lbl,
        if is_avail { pal.cta_bg } else { pal.track_bg },
        if is_avail { pal.cta_hover } else { pal.row_hover },
        if is_avail { pal.cta_bg } else { pal.surface_border },
        if is_avail { pal.cta_fg } else { pal.text_secondary },
        UiAction::CheckOrInstallUpdate,
    );

    // Nhóm 3: Sao lưu & Phục hồi (Xuất / Nhập cài đặt .json)
    let s3_y = g2.bottom + data.s(20);
    draw_section_label(hdc, data, pal, x, s3_y, cw, "Sao lưu & Phục hồi");
    let g3_top = s3_y + data.s(22);
    let g3_h = data.s(98);
    let g3 = RECT {
        left: x,
        top: g3_top,
        right: x + cw,
        bottom: g3_top + g3_h,
    };
    draw_rounded_card(hdc, g3, data.s(10), pal.surface_bg, pal.surface_border);

    draw_text(
        hdc,
        "Xuất & nhập cấu hình",
        RECT { left: g3.left + pad_x, top: g3.top + data.s(12), right: g3.right - pad_x, bottom: g3.top + data.s(31) },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text(
        hdc,
        "Sao lưu hoặc khôi phục thiết lập qua tệp JSON",
        RECT { left: g3.left + pad_x, top: g3.top + data.s(31), right: g3.right - pad_x, bottom: g3.top + data.s(48) },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let btn_y = g3.top + data.s(56);
    let btn_h = data.s(30);
    let exp_rc = RECT {
        left: g3.left + pad_x,
        top: btn_y,
        right: g3.left + pad_x + data.s(76),
        bottom: btn_y + btn_h,
    };
    draw_button(
        hdc,
        data,
        exp_rc,
        "Xuất",
        pal.track_bg,
        pal.row_hover,
        pal.surface_border,
        pal.text_primary,
        UiAction::ExportConfig,
    );

    let imp_rc = RECT {
        left: exp_rc.right + data.s(8),
        top: btn_y,
        right: exp_rc.right + data.s(8) + data.s(76),
        bottom: btn_y + btn_h,
    };
    draw_button(
        hdc,
        data,
        imp_rc,
        "Nhập",
        pal.track_bg,
        pal.row_hover,
        pal.surface_border,
        pal.text_primary,
        UiAction::ImportConfig,
    );

    if let Some((ref msg, ok)) = data.footer_notice {
        draw_text(
            hdc,
            msg,
            RECT {
                left: imp_rc.right + data.s(12),
                top: btn_y,
                right: g3.right - pad_x,
                bottom: btn_y + btn_h,
            },
            data.fonts.caption,
            if ok { pal.success_green } else { pal.danger_fg },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    g3.bottom - y
}

/// Hàng chỉnh màu biểu tượng khay siêu gọn (1 hàng duy nhất 48px):
/// `[ Biểu tượng khay ]   [ ● Màu trong ]  [ ● Màu viền ] [×]     [ V  E ]`
/// Bấm trực tiếp vào từng nút màu để mở bảng 16.7 triệu màu RGB gốc của Windows.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_tray_style_block(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
    fill_rgb: [u8; 3],
    border_rgb: Option<[u8; 3]>,
) {
    let row_h = data.s(46);
    let cy = y + row_h / 2;
    let label_w = data.s(104);

    draw_text(
        hdc,
        "Biểu tượng khay",
        RECT { left: x, top: y, right: x + label_w, bottom: y + row_h },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let btn_h = data.s(28);
    let btn_top = cy - btn_h / 2;
    let btn_bot = btn_top + btn_h;
    let dot_r = data.s(6) as f32 + 0.5;

    // 1. Nút chọn Màu trong (mở bảng màu RGB đầy đủ)
    let fill_rc = RECT {
        left: x + label_w + data.s(8),
        top: btn_top,
        right: x + label_w + data.s(106),
        bottom: btn_bot,
    };
    let f_idx = data.hits.len();
    let f_hov = data.hovered_idx == Some(f_idx);
    let f_bg = if f_hov { pal.row_hover } else { pal.track_bg };
    draw_rounded_card(hdc, fill_rc, data.s(7), f_bg, pal.surface_border);
    draw_aa_color_swatch(
        hdc,
        fill_rc.left + data.s(14),
        cy,
        dot_r,
        rgb_to_colorref(fill_rgb),
        pal.surface_border,
        pal.text_primary,
        pal.text_muted,
        f_bg,
        false,
        false,
    );
    draw_text(
        hdc,
        "Màu trong",
        RECT { left: fill_rc.left + data.s(27), top: fill_rc.top, right: fill_rc.right - data.s(6), bottom: fill_rc.bottom },
        data.fonts.caption,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    data.hits.push(HitRegion {
        rect: fill_rc,
        action: UiAction::PickCustomTrayFill,
    });

    // 2. Nút chọn Màu viền (mở bảng màu RGB đầy đủ)
    let border_rc = RECT {
        left: fill_rc.right + data.s(8),
        top: btn_top,
        right: fill_rc.right + data.s(8) + data.s(92),
        bottom: btn_bot,
    };
    let b_idx = data.hits.len();
    let b_hov = data.hovered_idx == Some(b_idx);
    let b_bg = if b_hov { pal.row_hover } else { pal.track_bg };
    draw_rounded_card(hdc, border_rc, data.s(7), b_bg, pal.surface_border);
    if let Some(brgb) = border_rgb {
        draw_aa_color_swatch(
            hdc,
            border_rc.left + data.s(14),
            cy,
            dot_r,
            rgb_to_colorref(brgb),
            pal.surface_border,
            pal.text_primary,
            pal.text_muted,
            b_bg,
            false,
            false,
        );
    } else {
        draw_aa_none_swatch(
            hdc,
            border_rc.left + data.s(14),
            cy,
            dot_r,
            b_bg,
            pal.surface_border,
            pal.danger_fg,
            pal.text_primary,
            pal.text_muted,
            b_bg,
            false,
            false,
        );
    }
    draw_text(
        hdc,
        "Màu viền",
        RECT { left: border_rc.left + data.s(27), top: border_rc.top, right: border_rc.right - data.s(6), bottom: border_rc.bottom },
        data.fonts.caption,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    data.hits.push(HitRegion {
        rect: border_rc,
        action: UiAction::PickCustomTrayBorder,
    });

    // Nút nhỏ bỏ viền (chỉ hiện khi đang có viền)
    if border_rgb.is_some() {
        let clr_rc = RECT {
            left: border_rc.right + data.s(5),
            top: btn_top,
            right: border_rc.right + data.s(5) + data.s(26),
            bottom: btn_bot,
        };
        draw_button(
            hdc,
            data,
            clr_rc,
            "×",
            pal.track_bg,
            pal.danger_hover,
            pal.surface_border,
            pal.text_secondary,
            UiAction::ClearTrayBorder,
        );
    }

    // 3. Ô xem trước trực tiếp V / E gọn gàng sát mép phải
    let prev_box = RECT {
        left: x + w - data.s(58),
        top: btn_top + data.s(1),
        right: x + w,
        bottom: btn_bot - data.s(1),
    };
    draw_rounded_card(hdc, prev_box, data.s(6), pal.track_bg, pal.surface_border);
    let icon_sz = data.s(16) as u32;
    let py = (prev_box.top + prev_box.bottom - icon_sz as i32) / 2;
    draw_tray_preview_bitmap(
        hdc,
        prev_box.left + data.s(8),
        py,
        icon_sz,
        true,
        fill_rgb,
        border_rgb,
        pal.track_bg,
    );
    draw_tray_preview_bitmap(
        hdc,
        prev_box.left + data.s(33),
        py,
        icon_sz,
        false,
        fill_rgb,
        border_rgb,
        pal.track_bg,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_tray_preview_bitmap(
    hdc: HDC,
    x: i32,
    y: i32,
    size: u32,
    vietnamese: bool,
    fill_rgb: [u8; 3],
    border_rgb: Option<[u8; 3]>,
    bg: COLORREF,
) {
    let mut pixels = render_tray_icon_bgra(vietnamese, size, fill_rgb, border_rgb);
    let (bg_b, bg_g, bg_r) = colorref_bgr_f32(bg);
    for px in pixels.chunks_exact_mut(4) {
        let a = px[3] as f32 / 255.0;
        let inv = 1.0 - a;
        px[0] = (px[0] as f32 + bg_b * inv).round().clamp(0.0, 255.0) as u8;
        px[1] = (px[1] as f32 + bg_g * inv).round().clamp(0.0, 255.0) as u8;
        px[2] = (px[2] as f32 + bg_r * inv).round().clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }
    blit_bgra32(hdc, x, y, size as i32, size as i32, &pixels);
}

/// Vẽ chấm tròn "Không viền" khử răng cưa 4x4 SSAA có nét gạch chéo tinh tế.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_aa_none_swatch(
    hdc: HDC,
    cx: i32,
    cy: i32,
    r: f32,
    fill: COLORREF,
    border: COLORREF,
    slash: COLORREF,
    ring_active: COLORREF,
    ring_hover: COLORREF,
    under_bg: COLORREF,
    selected: bool,
    hovered: bool,
) {
    let half = (r + 4.5).ceil() as i32;
    let sz = (half * 2 + 1) as usize;
    let mut pixels = vec![0u8; sz * sz * 4];
    let center = half as f32 + 0.5;

    let (fb, fg, fr) = colorref_bgr_f32(fill);
    let (bb, bg, br) = colorref_bgr_f32(border);
    let (sb, sg, sr) = colorref_bgr_f32(slash);
    let (ab, ag, ar) = colorref_bgr_f32(ring_active);
    let (hb, hg, hr) = colorref_bgr_f32(ring_hover);
    let (ub, ug, ur) = colorref_bgr_f32(under_bg);

    let r_inner = (r - 1.05).max(1.0);
    let r_ring_in = r + 1.45;
    let r_ring_out = r + 3.05;
    let r_hover_out = r + 2.0;

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    for py in 0..sz {
        for px in 0..sz {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;

            for sy in 0..SUB {
                let fy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                for sx in 0..SUB {
                    let fx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let dx = fx - center;
                    let dy = fy - center;
                    let dist = dx.hypot(dy);
                    let diag_dist = (dx + dy).abs() * 0.7071;
                    let (cr, cg, cb) = if dist <= r_inner {
                        if diag_dist <= 0.95 {
                            (sr, sg, sb)
                        } else {
                            (fr, fg, fb)
                        }
                    } else if dist <= r {
                        (br, bg, bb)
                    } else if selected && dist >= r_ring_in && dist <= r_ring_out {
                        (ar, ag, ab)
                    } else if !selected && hovered && dist <= r_hover_out {
                        (hr, hg, hb)
                    } else {
                        (ur, ug, ub)
                    };
                    acc_r += cr;
                    acc_g += cg;
                    acc_b += cb;
                }
            }

            let idx = (py * sz + px) * 4;
            pixels[idx] = (acc_b * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (acc_g * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (acc_r * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    blit_bgra32(hdc, cx - half, cy - half, sz as i32, sz as i32, &pixels);
}

unsafe fn draw_about_tab(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    cw: i32,
) {
    let pad_x = data.s(16);

    // 1. Thẻ giới thiệu sản phẩm (Logo thiết kế riêng MKey + tên + phiên bản + tác giả)
    let hero_h = data.s(96);
    let hero = RECT {
        left: x,
        top: y,
        right: x + cw,
        bottom: y + hero_h,
    };
    draw_rounded_card(hdc, hero, data.s(10), pal.surface_bg, pal.surface_border);

    let logo_sz = data.s(58);
    let logo_x = hero.left + pad_x;
    let logo_y = hero.top + (hero_h - logo_sz) / 2;
    draw_brand_logo_bitmap(hdc, logo_x, logo_y, logo_sz as u32, pal.surface_bg);

    let text_x = logo_x + logo_sz + data.s(16);
    draw_text(
        hdc,
        "MKey",
        RECT { left: text_x, top: hero.top + data.s(19), right: text_x + data.s(64), bottom: hero.top + data.s(43) },
        data.fonts.title,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let ver_label = format!("v{}", APP_VERSION);
    let ver_rc = RECT {
        left: text_x + data.s(58),
        top: hero.top + data.s(23),
        right: text_x + data.s(110),
        bottom: hero.top + data.s(41),
    };
    draw_rounded_card(hdc, ver_rc, data.s(5), pal.track_bg, pal.surface_border);
    draw_text(
        hdc,
        &ver_label,
        ver_rc,
        data.fonts.caption,
        pal.text_secondary,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    draw_text(
        hdc,
        "Bộ gõ Tiếng Việt tối giản cho Windows",
        RECT { left: text_x, top: hero.top + data.s(45), right: hero.right - pad_x, bottom: hero.top + data.s(65) },
        data.fonts.body,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    draw_text(
        hdc,
        "Phát triển bởi Mohoiroi",
        RECT { left: text_x, top: hero.top + data.s(64), right: hero.right - pad_x, bottom: hero.top + data.s(80) },
        data.fonts.caption,
        pal.text_muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    // 2. Thông tin sản phẩm tinh gọn
    let s2_y = hero.bottom + data.s(18);
    draw_section_label(hdc, data, pal, x, s2_y, cw, "Thông tin sản phẩm");

    let rows: [(&str, &str); 4] = [
        ("Tác giả", "Phát triển bởi Mohoiroi"),
        ("Phiên bản", &format!("MKey {} (x86_64 Windows)", APP_VERSION)),
        ("Kiến trúc", "Rust thuần + Win32 GDI / DWM"),
        ("Giấy phép", "Phần mềm mã nguồn mở (MIT License)"),
    ];
    let spec_top = s2_y + data.s(20);
    let spec_row_h = data.s(42);
    let spec = RECT {
        left: x,
        top: spec_top,
        right: x + cw,
        bottom: spec_top + spec_row_h * (rows.len() as i32) + data.s(8),
    };
    draw_rounded_card(hdc, spec, data.s(10), pal.surface_bg, pal.surface_border);

    let key_w = data.s(96);
    for (i, (k, v)) in rows.iter().enumerate() {
        let ry = spec.top + data.s(4) + (i as i32) * spec_row_h;
        if i > 0 {
            draw_divider(hdc, spec.left + pad_x, ry, cw - pad_x * 2, pal.surface_border);
        }
        draw_text(
            hdc,
            k,
            RECT { left: spec.left + pad_x, top: ry, right: spec.left + pad_x + key_w, bottom: ry + spec_row_h },
            data.fonts.body_bold,
            pal.text_secondary,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        draw_text(
            hdc,
            v,
            RECT { left: spec.left + pad_x + key_w + data.s(6), top: ry, right: spec.right - pad_x, bottom: ry + spec_row_h },
            data.fonts.body,
            pal.text_primary,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
}

unsafe fn draw_macros_tab(
    hdc: HDC,
    data: &mut WindowData,
    cfg: &AppConfig,
    pal: &Palette,
    x: i32,
    y: i32,
    cw: i32,
) {
    let c1 = RECT {
        left: x,
        top: y,
        right: x + cw,
        bottom: y + data.s(96),
    };
    draw_rounded_card(hdc, c1, data.s(10), pal.surface_bg, pal.surface_border);

    draw_text(
        hdc,
        "Bật gõ tắt",
        RECT { left: c1.left + data.s(16), top: c1.top + data.s(10), right: c1.left + data.s(104), bottom: c1.top + data.s(34) },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_toggle_pill(hdc, data, pal, c1.left + data.s(104), c1.top + data.s(12), cfg.macro_enabled, UiAction::ToggleMacroEnabled);

    draw_text(
        hdc,
        "Dùng cả khi gõ Tiếng Anh",
        RECT { left: c1.left + data.s(176), top: c1.top + data.s(10), right: c1.right - data.s(66), bottom: c1.top + data.s(34) },
        data.fonts.body,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_toggle_pill(hdc, data, pal, c1.right - data.s(58), c1.top + data.s(12), cfg.macro_when_english, UiAction::ToggleMacroInEnglish);

    draw_divider(hdc, c1.left + data.s(14), c1.top + data.s(44), cw - data.s(28), pal.surface_border);

    let layout = data.macro_input_layout();
    let pad_b = data.s(6);
    let box1 = RECT {
        left: layout.r1.left - pad_b,
        top: layout.r1.top - pad_b,
        right: layout.r1.right + pad_b,
        bottom: layout.r1.bottom + pad_b,
    };
    draw_rounded_card(hdc, box1, data.s(6), pal.input_bg, pal.surface_border);

    draw_text(
        hdc,
        "→",
        RECT { left: box1.right, top: box1.top, right: layout.r2.left - pad_b, bottom: box1.bottom },
        data.fonts.body_bold,
        pal.text_muted,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let box2 = RECT {
        left: layout.r2.left - pad_b,
        top: layout.r2.top - pad_b,
        right: layout.r2.right + pad_b,
        bottom: layout.r2.bottom + pad_b,
    };
    draw_rounded_card(hdc, box2, data.s(6), pal.input_bg, pal.surface_border);

    let add_rc = RECT {
        left: box2.right + data.s(8),
        top: box1.top,
        right: c1.right - data.s(14),
        bottom: box1.bottom,
    };
    draw_button(
        hdc,
        data,
        add_rc,
        "+ Thêm",
        pal.cta_bg,
        pal.cta_hover,
        pal.cta_bg,
        pal.cta_fg,
        UiAction::AddMacro,
    );

    let c2_top = c1.bottom + data.s(18);
    let c2 = RECT {
        left: x,
        top: c2_top,
        right: x + cw,
        bottom: c2_top + data.s(308),
    };
    draw_rounded_card(hdc, c2, data.s(10), pal.surface_bg, pal.surface_border);

    let visible = 6usize;
    let start = (data.macro_scroll.max(0) as usize).min(cfg.macros.len());
    let end = (start + visible).min(cfg.macros.len());

    let mut ry = c2.top + data.s(10);
    for idx in start..end {
        let entry = &cfg.macros[idx];
        if idx > start {
            draw_divider(hdc, c2.left + data.s(16), ry - data.s(3), cw - data.s(32), pal.surface_border);
        }

        let row_hit_rc = RECT {
            left: c2.left + data.s(8),
            top: ry,
            right: c2.right - data.s(66),
            bottom: ry + data.s(40),
        };
        let row_idx = data.hits.len();
        if data.hovered_idx == Some(row_idx) {
            draw_rounded_card(hdc, row_hit_rc, data.s(6), pal.row_hover, pal.row_hover);
        }
        data.hits.push(HitRegion {
            rect: row_hit_rc,
            action: UiAction::ToggleMacroItem(idx),
        });

        let chk_rc = RECT {
            left: c2.left + data.s(16),
            top: ry + data.s(11),
            right: c2.left + data.s(34),
            bottom: ry + data.s(29),
        };
        draw_rounded_card(
            hdc,
            chk_rc,
            data.s(4),
            if entry.enabled { pal.toggle_on } else { pal.track_bg },
            if entry.enabled { pal.toggle_on } else { pal.surface_border },
        );
        if entry.enabled {
            draw_checkmark(hdc, chk_rc, pal.toggle_knob_on);
        }

        let tag_rc = RECT {
            left: c2.left + data.s(44),
            top: ry + data.s(7),
            right: c2.left + data.s(138),
            bottom: ry + data.s(33),
        };
        draw_rounded_card(hdc, tag_rc, data.s(5), pal.keycap_bg, pal.keycap_border);
        draw_text(
            hdc,
            &entry.shortcut,
            tag_rc,
            data.fonts.mono,
            pal.text_primary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        draw_text(
            hdc,
            "→",
            RECT { left: tag_rc.right + data.s(2), top: tag_rc.top, right: tag_rc.right + data.s(22), bottom: tag_rc.bottom },
            data.fonts.body,
            pal.text_muted,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        draw_text(
            hdc,
            &entry.replacement,
            RECT { left: tag_rc.right + data.s(24), top: tag_rc.top, right: c2.right - data.s(70), bottom: tag_rc.bottom },
            data.fonts.body,
            if entry.enabled { pal.text_primary } else { pal.text_muted },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let del_rc = RECT {
            left: c2.right - data.s(58),
            top: ry + data.s(8),
            right: c2.right - data.s(14),
            bottom: ry + data.s(32),
        };
        draw_button(
            hdc,
            data,
            del_rc,
            "Xóa",
            pal.surface_bg,
            pal.danger_hover,
            pal.surface_bg,
            pal.danger_fg,
            UiAction::DeleteMacroItem(idx),
        );

        ry += data.s(44);
    }

    if cfg.macros.is_empty() {
        draw_text(
            hdc,
            "Chưa có mục gõ tắt nào. Nhập từ tắt phía trên rồi bấm Enter.",
            c2,
            data.fonts.body,
            pal.text_secondary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

// ============================================================================
// CÁC HÀM VẼ COMPONENT TINH CHỈNH
// ============================================================================

unsafe fn draw_section_label(
    hdc: HDC,
    data: &WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
    text: &str,
) {
    draw_text(
        hdc,
        text,
        RECT { left: x + data.s(4), top: y, right: x + w, bottom: y + data.s(18) },
        data.fonts.section,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_segmented_row(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    options: &[(&str, bool, UiAction)],
) {
    let row_h = data.s(32);
    let label_w = data.s(96);
    draw_text(
        hdc,
        label,
        RECT { left: x, top: y, right: x + label_w, bottom: y + row_h },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let seg_rc = RECT {
        left: x + label_w + data.s(6),
        top: y + data.s(1),
        right: x + w,
        bottom: y + row_h - data.s(1),
    };
    draw_rounded_card(hdc, seg_rc, data.s(8), pal.track_bg, pal.surface_border);

    let count = options.len().max(1) as i32;
    let pad = data.s(3);
    let opt_w = (seg_rc.right - seg_rc.left - pad * 2) / count;

    for (i, (text, selected, action)) in options.iter().enumerate() {
        let opt_rc = RECT {
            left: seg_rc.left + pad + opt_w * (i as i32),
            top: seg_rc.top + pad,
            right: if i as i32 == count - 1 {
                seg_rc.right - pad
            } else {
                seg_rc.left + pad + opt_w * (i as i32 + 1)
            },
            bottom: seg_rc.bottom - pad,
        };
        let idx = data.hits.len();
        let hovered = data.hovered_idx == Some(idx);

        if *selected {
            draw_rounded_card(hdc, opt_rc, data.s(6), pal.selected_bg, pal.selected_border);
        } else if hovered {
            draw_rounded_card(hdc, opt_rc, data.s(6), pal.row_hover, pal.row_hover);
        }

        draw_text(
            hdc,
            text,
            opt_rc,
            if *selected { data.fonts.body_bold } else { data.fonts.body },
            if *selected { pal.selected_fg } else { pal.text_secondary },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        data.hits.push(HitRegion {
            rect: opt_rc,
            action: action.clone(),
        });
    }
}

unsafe fn draw_clickable_toggle_row(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    row_rc: RECT,
    title: &str,
    desc: &str,
    checked: bool,
    action: UiAction,
) {
    let idx = data.hits.len();
    let hovered = data.hovered_idx == Some(idx);
    if hovered {
        draw_rounded_card(hdc, row_rc, data.s(7), pal.row_hover, pal.row_hover);
    }
    data.hits.push(HitRegion { rect: row_rc, action });

    let toggle_w = data.s(40);
    let toggle_h = data.s(22);
    let tx = row_rc.right - toggle_w - data.s(10);
    let ty = (row_rc.top + row_rc.bottom - toggle_h) / 2;

    let text_left = row_rc.left + data.s(10);
    let text_right = tx - data.s(12);
    let mid_y = (row_rc.top + row_rc.bottom) / 2;

    draw_text(
        hdc,
        title,
        RECT { left: text_left, top: row_rc.top + data.s(4), right: text_right, bottom: mid_y + data.s(1) },
        data.fonts.body_bold,
        pal.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    draw_text(
        hdc,
        desc,
        RECT { left: text_left, top: mid_y + data.s(2), right: text_right, bottom: row_rc.bottom - data.s(4) },
        data.fonts.caption,
        pal.text_secondary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let under_bg = if hovered { pal.row_hover } else { pal.surface_bg };
    draw_toggle_visual(hdc, data, pal, tx, ty, toggle_w, toggle_h, checked, hovered, under_bg);
}

unsafe fn draw_toggle_pill(
    hdc: HDC,
    data: &mut WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    checked: bool,
    action: UiAction,
) {
    let w = data.s(40);
    let h = data.s(22);
    let rc = RECT { left: x, top: y, right: x + w, bottom: y + h };
    let idx = data.hits.len();
    let hovered = data.hovered_idx == Some(idx);
    data.hits.push(HitRegion { rect: rc, action });
    draw_toggle_visual(hdc, data, pal, x, y, w, h, checked, hovered, pal.surface_bg);
}

/// Vẽ nút gạt dạng viên nang siêu sắc nét (4x4 SSAA SDF) — loại bỏ hoàn toàn viền răng cưa/mờ của GDI.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_visual(
    hdc: HDC,
    data: &WindowData,
    pal: &Palette,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    checked: bool,
    hovered: bool,
    under_bg: COLORREF,
) {
    let uw = w.max(8) as usize;
    let uh = h.max(8) as usize;
    let mut pixels = vec![0u8; uw * uh * 4];

    let track_col = if checked {
        if hovered { pal.toggle_on_hover } else { pal.toggle_on }
    } else {
        pal.toggle_off
    };
    let border_col = if checked { track_col } else { pal.surface_border };
    let knob_col = if checked { pal.toggle_knob_on } else { pal.toggle_knob_off };

    let (ub, ug, ur) = colorref_bgr_f32(under_bg);
    let (tb, tg, tr) = colorref_bgr_f32(track_col);
    let (bb, bg, br) = colorref_bgr_f32(border_col);
    let (kb, kg, kr) = colorref_bgr_f32(knob_col);

    let wf = uw as f32;
    let hf = uh as f32;
    let r_track = hf * 0.5 - 0.5;
    let cy = hf * 0.5;
    let cap_l = r_track + 0.5;
    let cap_r = wf - r_track - 0.5;
    let pad_knob = (data.s(3) as f32).max(2.6);
    let r_knob = (r_track - pad_knob).max(3.0);
    let knob_cx = if checked { cap_r } else { cap_l };

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    for py in 0..uh {
        for px in 0..uw {
            let mut ar = 0.0_f32;
            let mut ag = 0.0_f32;
            let mut ab = 0.0_f32;

            for sy in 0..SUB {
                let fy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                for sx in 0..SUB {
                    let fx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let cx_clamped = fx.clamp(cap_l, cap_r);
                    let d_track = (fx - cx_clamped).hypot(fy - cy) - r_track;
                    let (r, g, b) = if d_track > 0.0 {
                        (ur, ug, ub)
                    } else {
                        let d_knob = (fx - knob_cx).hypot(fy - cy) - r_knob;
                        if d_knob <= 0.0 {
                            (kr, kg, kb)
                        } else if !checked && d_track > -1.05 {
                            (br, bg, bb)
                        } else {
                            (tr, tg, tb)
                        }
                    };
                    ar += r;
                    ag += g;
                    ab += b;
                }
            }

            let idx = (py * uw + px) * 4;
            pixels[idx] = (ab * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (ag * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (ar * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    blit_bgra32(hdc, x, y, uw as i32, uh as i32, &pixels);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_button(
    hdc: HDC,
    data: &mut WindowData,
    rc: RECT,
    label: &str,
    bg: COLORREF,
    hover_bg: COLORREF,
    border: COLORREF,
    fg: COLORREF,
    action: UiAction,
) {
    let idx = data.hits.len();
    let hovered = data.hovered_idx == Some(idx);
    draw_rounded_card(hdc, rc, data.s(7), if hovered { hover_bg } else { bg }, border);
    draw_text(
        hdc,
        label,
        rc,
        data.fonts.body_bold,
        fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    data.hits.push(HitRegion { rect: rc, action });
}

/// Vẽ mũi tên chevron sắc nét bằng nét vẽ GDI (không phụ thuộc ký tự Unicode).
unsafe fn draw_chevron(hdc: HDC, cx: i32, cy: i32, r: i32, up: bool, color: COLORREF) {
    let pen = CreatePen(PS_SOLID as i32, 2, color);
    let old = SelectObject(hdc, pen as _);
    if up {
        MoveToEx(hdc, cx - r, cy + r / 2, null_mut());
        LineTo(hdc, cx, cy - r / 2);
        LineTo(hdc, cx + r, cy + r / 2);
    } else {
        MoveToEx(hdc, cx - r, cy - r / 2, null_mut());
        LineTo(hdc, cx, cy + r / 2);
        LineTo(hdc, cx + r, cy - r / 2);
    }
    SelectObject(hdc, old);
    DeleteObject(pen as _);
}

unsafe fn draw_checkmark(hdc: HDC, rc: RECT, color: COLORREF) {
    let pen = CreatePen(PS_SOLID as i32, 2, color);
    let old = SelectObject(hdc, pen as _);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    MoveToEx(hdc, rc.left + w / 4, rc.top + h / 2, null_mut());
    LineTo(hdc, rc.left + (w * 5) / 11, rc.bottom - h / 4);
    LineTo(hdc, rc.right - w / 5, rc.top + h / 4);
    SelectObject(hdc, old);
    DeleteObject(pen as _);
}

unsafe fn fill_rect(hdc: HDC, rc: RECT, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    FillRect(hdc, &rc, brush);
    DeleteObject(brush as _);
}

unsafe fn draw_divider(hdc: HDC, x: i32, y: i32, w: i32, color: COLORREF) {
    fill_rect(hdc, RECT { left: x, top: y, right: x + w, bottom: y + 1 }, color);
}

unsafe fn draw_rounded_card(hdc: HDC, rc: RECT, radius: i32, fill: COLORREF, border: COLORREF) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID as i32, 1, border);
    let old_b = SelectObject(hdc, brush as _);
    let old_p = SelectObject(hdc, pen as _);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(pen as _);
    DeleteObject(brush as _);
}

#[inline]
fn colorref_bgr_f32(c: COLORREF) -> (f32, f32, f32) {
    (((c >> 16) & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, (c & 0xFF) as f32)
}

unsafe fn blit_bgra32(hdc: HDC, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h; // Top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    SetDIBitsToDevice(
        hdc,
        x,
        y,
        w as u32,
        h as u32,
        0,
        0,
        0,
        h as u32,
        pixels.as_ptr() as *const _,
        &bmi,
        DIB_RGB_COLORS,
    );
}

/// Vẽ chấm tròn nhỏ khử răng cưa 4x4 SSAA sắc nét trên nền `under_bg`.
unsafe fn draw_aa_circle(hdc: HDC, cx: i32, cy: i32, r: f32, fill: COLORREF, under_bg: COLORREF) {
    let half = r.ceil() as i32 + 1;
    let sz = (half * 2 + 1) as usize;
    let mut pixels = vec![0u8; sz * sz * 4];
    let center = half as f32 + 0.5;
    let (fb, fg, fr) = colorref_bgr_f32(fill);
    let (ub, ug, ur) = colorref_bgr_f32(under_bg);

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    for py in 0..sz {
        for px in 0..sz {
            let mut cov = 0.0_f32;
            for sy in 0..SUB {
                let fy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                for sx in 0..SUB {
                    let fx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    if (fx - center).hypot(fy - center) <= r {
                        cov += 1.0;
                    }
                }
            }
            let a = cov * INV_SUB2;
            let inv = 1.0 - a;
            let idx = (py * sz + px) * 4;
            pixels[idx] = (fb * a + ub * inv).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (fg * a + ug * inv).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (fr * a + ur * inv).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    blit_bgra32(hdc, cx - half, cy - half, sz as i32, sz as i32, &pixels);
}

/// Vẽ chấm chọn màu khay hệ thống siêu sắc nét (4x4 SSAA SDF) có vòng chọn sắc cạnh & viền tương phản.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_aa_color_swatch(
    hdc: HDC,
    cx: i32,
    cy: i32,
    r: f32,
    fill: COLORREF,
    border: COLORREF,
    ring_active: COLORREF,
    ring_hover: COLORREF,
    under_bg: COLORREF,
    selected: bool,
    hovered: bool,
) {
    let half = (r + 4.5).ceil() as i32;
    let sz = (half * 2 + 1) as usize;
    let mut pixels = vec![0u8; sz * sz * 4];
    let center = half as f32 + 0.5;

    let (fb, fg, fr) = colorref_bgr_f32(fill);
    let (bb, bg, br) = colorref_bgr_f32(border);
    let (ab, ag, ar) = colorref_bgr_f32(ring_active);
    let (hb, hg, hr) = colorref_bgr_f32(ring_hover);
    let (ub, ug, ur) = colorref_bgr_f32(under_bg);

    let r_inner_disc = r;
    let r_border_inner = (r - 1.05).max(1.0);
    let r_ring_in = r + 1.45;
    let r_ring_out = r + 3.05;
    let r_hover_out = r + 2.0;

    const SUB: usize = 4;
    const INV_SUB2: f32 = 1.0 / ((SUB * SUB) as f32);

    for py in 0..sz {
        for px in 0..sz {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;

            for sy in 0..SUB {
                let fy = py as f32 + (sy as f32 + 0.5) / SUB as f32;
                for sx in 0..SUB {
                    let fx = px as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let dist = (fx - center).hypot(fy - center);
                    let (cr, cg, cb) = if dist <= r_border_inner {
                        (fr, fg, fb)
                    } else if dist <= r_inner_disc {
                        if selected { (fr, fg, fb) } else { (br, bg, bb) }
                    } else if selected && dist >= r_ring_in && dist <= r_ring_out {
                        (ar, ag, ab)
                    } else if !selected && hovered && dist <= r_hover_out {
                        (hr, hg, hb)
                    } else {
                        (ur, ug, ub)
                    };
                    acc_r += cr;
                    acc_g += cg;
                    acc_b += cb;
                }
            }

            let idx = (py * sz + px) * 4;
            pixels[idx] = (acc_b * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (acc_g * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (acc_r * INV_SUB2).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    blit_bgra32(hdc, cx - half, cy - half, sz as i32, sz as i32, &pixels);
}

fn lerp_color(a: COLORREF, b: COLORREF, t: f32) -> COLORREF {
    let t = t.clamp(0.0, 1.0);
    let mix = |c1: u32, c2: u32| -> u32 {
        (c1 as f32 + (c2 as f32 - c1 as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u32
    };
    let r = mix(a & 0xFF, b & 0xFF);
    let g = mix((a >> 8) & 0xFF, (b >> 8) & 0xFF);
    let bl = mix((a >> 16) & 0xFF, (b >> 16) & 0xFF);
    (bl << 16) | (g << 8) | r
}

/// Vẽ logo MKey thiết kế riêng (đỏ thẫm khắc âm V trên nền trắng bo góc) lên màu nền `bg`.
unsafe fn draw_brand_logo_bitmap(hdc: HDC, x: i32, y: i32, size: u32, bg: COLORREF) {
    let mut pixels = render_brand_logo_bgra(size);
    let bg_r = (bg & 0xFF) as f32;
    let bg_g = ((bg >> 8) & 0xFF) as f32;
    let bg_b = ((bg >> 16) & 0xFF) as f32;

    for px in pixels.chunks_exact_mut(4) {
        let a = px[3] as f32 / 255.0;
        let inv = 1.0 - a;
        // render_brand_logo_bgra lưu BGRA premultiplied -> blend trực tiếp: src + bg * (1 - a)
        px[0] = (px[0] as f32 + bg_b * inv).round().clamp(0.0, 255.0) as u8;
        px[1] = (px[1] as f32 + bg_g * inv).round().clamp(0.0, 255.0) as u8;
        px[2] = (px[2] as f32 + bg_r * inv).round().clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }

    blit_bgra32(hdc, x, y, size as i32, size as i32, &pixels);
}

unsafe fn draw_text(
    hdc: HDC,
    text: &str,
    mut rc: RECT,
    font: HFONT,
    color: COLORREF,
    flags: u32,
) {
    let wide = to_wide(text);
    let old_font = SelectObject(hdc, font as _);
    SetTextColor(hdc, color);
    DrawTextW(
        hdc,
        wide.as_ptr(),
        (wide.len() - 1) as i32,
        &mut rc,
        flags | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
}
