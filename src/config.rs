use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// 7 kiểu gõ tiếng Việt đầy đủ chuẩn EVKey / UniKey / OpenKey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputMethod {
    /// Telex đầy đủ (bao gồm w→ư, [→ơ, ]→ư)
    Telex,
    /// VNI chuẩn (1-5, 0, 6-9)
    Vni,
    /// VIQR chuẩn RFC 1456 (', `, ?, ~, ., ^, (, +, dd, \)
    Viqr,
    /// Telex đơn giản (Simple Telex 1: không tự biến w→ư khi đứng một mình, không dùng [ ])
    SimpleTelex1,
    /// Telex đơn giản 2 (Simple Telex 2: có w→ư nhưng bỏ phím [ ])
    SimpleTelex2,
    /// Kết hợp cả Telex và VNI cùng lúc
    TelexVni,
    /// Tự định nghĩa từng phím dấu
    Custom,
}

impl InputMethod {
    pub const ALL: [InputMethod; 7] = [
        InputMethod::Telex,
        InputMethod::Vni,
        InputMethod::Viqr,
        InputMethod::SimpleTelex1,
        InputMethod::SimpleTelex2,
        InputMethod::TelexVni,
        InputMethod::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            InputMethod::Telex => "Telex",
            InputMethod::Vni => "VNI",
            InputMethod::Viqr => "VIQR",
            InputMethod::SimpleTelex1 => "Telex đơn giản",
            InputMethod::SimpleTelex2 => "Telex đơn giản 2",
            InputMethod::TelexVni => "Telex + VNI",
            InputMethod::Custom => "Tự định nghĩa",
        }
    }
}

/// Bảng phím do người dùng tự định nghĩa khi chọn kiểu gõ `Custom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomKeymap {
    pub acute: char,
    pub grave: char,
    pub hook: char,
    pub tilde: char,
    pub dot: char,
    pub remove_tone: char,
    pub circumflex: char,
    pub horn: char,
    pub breve: char,
    pub d_bar: char,
}

impl Default for CustomKeymap {
    fn default() -> Self {
        Self {
            acute: 's',
            grave: 'f',
            hook: 'r',
            tilde: 'x',
            dot: 'j',
            remove_tone: 'z',
            circumflex: '6',
            horn: 'w',
            breve: '8',
            d_bar: 'd',
        }
    }
}

/// Kiểu đặt dấu thanh cho các vần oa, oe, uy (không có phụ âm cuối).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToneStyle {
    /// Kiểu mới: hoà, hoè, thuý, khoẻ, tuỳ
    Modern,
    /// Kiểu cũ: hòa, hòe, thúy, khỏe, tùy
    Classic,
}

impl ToneStyle {
    pub fn label(self) -> &'static str {
        match self {
            ToneStyle::Modern => "Mới (hoà, thuý)",
            ToneStyle::Classic => "Cũ (hòa, thúy)",
        }
    }
}

/// Chế độ giao diện Sáng / Tối / Theo hệ thống Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        ThemeMode::System
    }
}

/// Bộ màu gợi ý mở rộng (12 màu) cho màu trong & màu viền biểu tượng khay hệ thống.
pub const TRAY_COLOR_PRESETS: &[(&str, [u8; 3])] = &[
    ("Trắng", [255, 255, 255]),
    ("Đen", [20, 20, 24]),
    ("Bạc", [203, 213, 225]),
    ("Đỏ", [239, 68, 68]),
    ("Đỏ thẫm", [142, 0, 0]),
    ("Cam", [249, 115, 22]),
    ("Vàng", [234, 179, 8]),
    ("Xanh lá", [34, 197, 94]),
    ("Ngọc", [20, 184, 166]),
    ("Xanh lơ", [6, 182, 212]),
    ("Xanh dương", [59, 130, 246]),
    ("Tím", [168, 85, 247]),
    ("Hồng", [236, 72, 153]),
];

pub fn rgb_to_colorref(rgb: [u8; 3]) -> u32 {
    ((rgb[2] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[0] as u32)
}

pub fn colorref_to_rgb(c: u32) -> [u8; 3] {
    [(c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8]
}

pub fn rgb_label(rgb: [u8; 3]) -> String {
    if let Some((name, _)) = TRAY_COLOR_PRESETS.iter().find(|(_, p)| *p == rgb) {
        (*name).to_string()
    } else {
        format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
    }
}

/// Màu chữ biểu tượng khay hệ thống (`V` / `E` nền trong suốt — giữ để tương thích cấu hình cũ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrayIconColor {
    White,
    Black,
    Red,
    Orange,
    Green,
    Blue,
    Purple,
    Pink,
}

impl Default for TrayIconColor {
    fn default() -> Self {
        TrayIconColor::White
    }
}

impl TrayIconColor {
    pub const ALL: [TrayIconColor; 8] = [
        TrayIconColor::White,
        TrayIconColor::Black,
        TrayIconColor::Red,
        TrayIconColor::Orange,
        TrayIconColor::Green,
        TrayIconColor::Blue,
        TrayIconColor::Purple,
        TrayIconColor::Pink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TrayIconColor::White => "Trắng",
            TrayIconColor::Black => "Đen",
            TrayIconColor::Red => "Đỏ",
            TrayIconColor::Orange => "Cam",
            TrayIconColor::Green => "Xanh lá",
            TrayIconColor::Blue => "Xanh dương",
            TrayIconColor::Purple => "Tím",
            TrayIconColor::Pink => "Hồng",
        }
    }

    /// Trả về `(R, G, B)` chuẩn hiển thị rõ trên thanh Taskbar Windows.
    pub const fn rgb(self) -> (u8, u8, u8) {
        match self {
            TrayIconColor::White => (255, 255, 255),
            TrayIconColor::Black => (24, 24, 28),
            TrayIconColor::Red => (239, 68, 68),
            TrayIconColor::Orange => (245, 158, 11),
            TrayIconColor::Green => (34, 197, 94),
            TrayIconColor::Blue => (59, 130, 246),
            TrayIconColor::Purple => (168, 85, 247),
            TrayIconColor::Pink => (236, 72, 153),
        }
    }

    /// Trả về `COLORREF` (`0x00BBGGRR`) cho Win32 GDI.
    pub const fn colorref(self) -> u32 {
        let (r, g, b) = self.rgb();
        ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
    }
}

/// Phím tắt chuyển Việt / Anh thông minh: hỗ trợ mọi phím & tổ hợp trừ ESC (`0x1B`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomHotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    #[serde(default)]
    pub win: bool,
    /// Mã phím ảo Windows VK tùy chọn (`None` = tổ hợp thuần modifier như Ctrl+Shift, Alt+Shift).
    /// Cho phép cả phím bổ trợ phân biệt trái/phải (`VK_RCONTROL`, `VK_RMENU`, `VK_RSHIFT`, ...) khi chạm đơn.
    pub key_vk: Option<u16>,
}

impl Default for CustomHotkey {
    fn default() -> Self {
        Self::ctrl_shift()
    }
}

impl CustomHotkey {
    pub const fn ctrl_shift() -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            key_vk: None,
        }
    }

    pub const fn alt_z() -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: true,
            win: false,
            key_vk: Some(b'Z' as u16),
        }
    }

    pub const fn ctrl_space() -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            win: false,
            key_vk: Some(0x20),
        }
    }

    /// Hỗ trợ tất cả các phím & tổ hợp phím trừ `ESC` (0x1B).
    pub fn is_valid(self) -> bool {
        let mod_count =
            (self.ctrl as u8) + (self.shift as u8) + (self.alt as u8) + (self.win as u8);
        match self.key_vk {
            Some(0x1B) | Some(0x00) => false, // Chặn ESC và mã rỗng
            Some(_) => true,
            None => mod_count >= 2,
        }
    }

    pub fn key_name(vk: u16) -> String {
        match vk {
            0x08 => "Backspace".into(),
            0x09 => "Tab".into(),
            0x0D => "Enter".into(),
            0x13 => "Pause".into(),
            0x14 => "CapsLock".into(),
            0x20 => "Space".into(),
            0x21 => "PgUp".into(),
            0x22 => "PgDn".into(),
            0x23 => "End".into(),
            0x24 => "Home".into(),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2C => "PrtSc".into(),
            0x2D => "Insert".into(),
            0x2E => "Delete".into(),
            0x5D => "Menu".into(),
            0x60..=0x69 => format!("Num{}", vk - 0x60),
            0x6A => "Num*".into(),
            0x6B => "Num+".into(),
            0x6D => "Num-".into(),
            0x6E => "Num.".into(),
            0x6F => "Num/".into(),
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            0x90 => "NumLock".into(),
            0x91 => "ScrollLock".into(),
            0xA0 => "L-Shift".into(),
            0xA1 => "R-Shift".into(),
            0xA2 => "L-Ctrl".into(),
            0xA3 => "R-Ctrl".into(),
            0xA4 => "L-Alt".into(),
            0xA5 => "R-Alt".into(),
            0xBA => ";".into(),
            0xBB => "=".into(),
            0xBC => ",".into(),
            0xBD => "-".into(),
            0xBE => ".".into(),
            0xBF => "/".into(),
            0xC0 => "~".into(),
            0xDB => "[".into(),
            0xDC => "\\".into(),
            0xDD => "]".into(),
            0xDE => "'".into(),
            0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
            _ => format!("Key({:02X})", vk),
        }
    }

    pub fn tokens(self) -> Vec<String> {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        if let Some(vk) = self.key_vk {
            parts.push(Self::key_name(vk));
        }
        parts
    }

    pub fn label(self) -> String {
        let parts = self.tokens();
        if parts.is_empty() {
            "Chưa đặt".into()
        } else {
            parts.join(" + ")
        }
    }
}

/// Một mục gõ tắt (Macro).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroEntry {
    pub shortcut: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Toàn bộ cấu hình của MKey (kết hợp tinh hoa OpenKey / EVKey / UniKey).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Đang bật chế độ gõ tiếng Việt (`true` = V, `false` = E).
    pub vietnamese_enabled: bool,
    /// Kiểu gõ trong 7 kiểu chuẩn EVKey.
    pub input_method: InputMethod,
    /// Bảng phím tự định nghĩa (khi `input_method == Custom`).
    #[serde(default)]
    pub custom_keymap: CustomKeymap,
    /// Kiểu bỏ dấu mới hoặc cũ.
    pub tone_style: ToneStyle,
    /// Cho phép bỏ dấu tự do (gõ dấu sau phụ âm cuối, vd: toanf -> toàn).
    #[serde(default = "default_true")]
    pub free_tone_placement: bool,
    /// Gõ nhanh phụ âm đầu kiểu OpenKey Quick Telex (cc=ch, gg=gi, kk=kh, nn=ng, pp=ph, qq=qu, tt=th).
    #[serde(default)]
    pub quick_telex: bool,
    /// Tự viết hoa chữ cái đầu câu (sau dấu chấm + Space hoặc Enter, kiểu EVKey/OpenKey).
    #[serde(default)]
    pub auto_capitalize_sentence: bool,
    /// Kiểm tra chính tả âm tiết tiếng Việt trước khi bỏ dấu (tắt để gõ tự do từ viết tắt/từ ngoại).
    #[serde(default = "default_true")]
    pub spell_check: bool,
    /// Tự động khôi phục phím sai chính tả / từ tiếng Anh về nguyên gốc.
    #[serde(default = "default_true")]
    pub smart_english_restore: bool,
    /// Tự nhớ chế độ Việt/Anh riêng cho từng ứng dụng (Smart Switch Key).
    #[serde(default = "default_true")]
    pub smart_switch_key: bool,
    /// Phát âm thanh nhẹ khi chuyển chế độ Việt / Anh.
    #[serde(default = "default_true")]
    pub switch_sound: bool,
    /// Sửa lỗi gợi ý thanh địa chỉ trình duyệt / Excel bằng ký tự rỗng 0x202F.
    #[serde(default = "default_true")]
    pub fix_recommend_browser: bool,
    /// Chế độ sửa lỗi riêng cho Chromium (Chrome, Edge, Brave, Cốc Cốc) bằng Shift+Left.
    #[serde(default)]
    pub fix_chromium_browser: bool,
    /// Bật tính năng gõ tắt (Macro).
    #[serde(default = "default_true")]
    pub macro_enabled: bool,
    /// Cho phép gõ tắt cả khi đang ở chế độ tiếng Anh.
    #[serde(default)]
    pub macro_when_english: bool,
    /// Phím tắt chuyển Việt / Anh tùy chỉnh.
    #[serde(default)]
    pub hotkey: CustomHotkey,
    /// Chủ đề giao diện: Theo hệ thống, Sáng hoặc Tối.
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Màu chữ V / E trên biểu tượng khay hệ thống (tương thích bản cũ).
    #[serde(default)]
    pub tray_icon_color: TrayIconColor,
    /// Màu trong (màu chữ V / E) tùy chỉnh đầy đủ RGB `[R, G, B]` trên khay hệ thống.
    #[serde(default)]
    pub tray_fill_rgb: Option<[u8; 3]>,
    /// Màu viền chữ V / E tùy chỉnh đầy đủ RGB `[R, G, B]` trên khay hệ thống (`None` = không viền).
    #[serde(default)]
    pub tray_border_rgb: Option<[u8; 3]>,
    /// Mở ẩn xuống khay hệ thống khi khởi động.
    #[serde(default)]
    pub start_minimized: bool,
    /// Tự động khởi động cùng Windows.
    #[serde(default)]
    pub run_with_windows: bool,
    /// Chạy với quyền Quản trị viên (Admin) để gõ được trong ứng dụng nâng quyền.
    #[serde(default)]
    pub run_as_admin: bool,
    /// Tự động kiểm tra bản cập nhật mới từ GitHub khi khởi động.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// Bảng ghi nhớ ngôn ngữ theo tên file `.exe`.
    #[serde(default)]
    pub app_language_map: BTreeMap<String, bool>,
    /// Danh sách gõ tắt.
    pub macros: Vec<MacroEntry>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            vietnamese_enabled: true,
            input_method: InputMethod::Telex,
            custom_keymap: CustomKeymap::default(),
            tone_style: ToneStyle::Modern,
            free_tone_placement: true,
            quick_telex: false,
            auto_capitalize_sentence: false,
            spell_check: true,
            smart_english_restore: true,
            smart_switch_key: true,
            switch_sound: true,
            fix_recommend_browser: true,
            fix_chromium_browser: false,
            macro_enabled: true,
            macro_when_english: false,
            hotkey: CustomHotkey::ctrl_shift(),
            theme_mode: ThemeMode::System,
            tray_icon_color: TrayIconColor::White,
            tray_fill_rgb: None,
            tray_border_rgb: None,
            start_minimized: false,
            run_with_windows: false,
            run_as_admin: false,
            auto_update: true,
            app_language_map: BTreeMap::new(),
            macros: vec![
                MacroEntry {
                    shortcut: "vn".into(),
                    replacement: "Việt Nam".into(),
                    enabled: true,
                },
                MacroEntry {
                    shortcut: "hn".into(),
                    replacement: "Hà Nội".into(),
                    enabled: true,
                },
                MacroEntry {
                    shortcut: "hcm".into(),
                    replacement: "TP. Hồ Chí Minh".into(),
                    enabled: true,
                },
                MacroEntry {
                    shortcut: "dc".into(),
                    replacement: "được".into(),
                    enabled: true,
                },
                MacroEntry {
                    shortcut: "ko".into(),
                    replacement: "không".into(),
                    enabled: true,
                },
            ],
        }
    }
}

impl AppConfig {
    pub fn effective_tray_fill(&self) -> [u8; 3] {
        self.tray_fill_rgb.unwrap_or_else(|| {
            let (r, g, b) = self.tray_icon_color.rgb();
            [r, g, b]
        })
    }

    pub fn effective_tray_border(&self) -> Option<[u8; 3]> {
        self.tray_border_rgb
    }

    /// Đường dẫn tệp cấu hình dạng Portable: đặt `config.json` ngay cạnh `MKey.exe`.
    /// Chỉ dự phòng sang `%APPDATA%` nếu thư mục chứa `.exe` không có quyền ghi.
    pub fn config_path() -> Option<PathBuf> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return Some(dir.join("config.json"));
            }
        }
        Self::fallback_config_path()
    }

    fn fallback_config_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("com", "mkey", "MKey")
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&content) {
                    return cfg;
                }
            }
            // Khởi tạo ngay `config.json` cạnh file .exe khi chạy lần đầu
            let default_cfg = Self::default();
            if default_cfg.save_to_path(&path).is_ok() {
                return default_cfg;
            }
        }
        if let Some(fallback) = Self::fallback_config_path() {
            if let Ok(content) = fs::read_to_string(&fallback) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&content) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(path) = Self::config_path() {
            if self.save_to_path(&path).is_ok() {
                return Ok(());
            }
        }
        let Some(fallback) = Self::fallback_config_path() else {
            return Err("Không xác định được thư mục lưu cấu hình".into());
        };
        self.save_to_path(&fallback)
    }

    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        static SAVE_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
        let _guard = SAVE_LOCK.lock();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&content).map_err(|e| e.to_string())
    }
}
