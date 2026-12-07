use std::collections::BTreeMap;

/// Các tiến trình hệ thống/chính ứng dụng không áp dụng Smart Switch Key (theo OpenKey).
const IGNORED_APPS: &[&str] = &[
    "explorer.exe",
    "mkey.exe",
    "applicationframehost.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "lockapp.exe",
];

/// Port từ `SmartSwitchKey.cpp` của OpenKey: quản lý chế độ Việt/Anh riêng cho từng ứng dụng.
#[derive(Debug, Default)]
pub struct SmartSwitchManager {
    data: BTreeMap<String, bool>,
    last_app: String,
}

impl SmartSwitchManager {
    pub fn new(initial: BTreeMap<String, bool>) -> Self {
        Self {
            data: initial,
            last_app: String::new(),
        }
    }

    pub fn snapshot(&self) -> BTreeMap<String, bool> {
        self.data.clone()
    }

    pub fn clear(&mut self) {
        self.data.clear();
        self.last_app.clear();
    }

    pub fn count(&self) -> usize {
        self.data.len()
    }

    pub fn is_ignored(exe_name: &str) -> bool {
        let lower = exe_name.to_ascii_lowercase();
        lower.is_empty() || IGNORED_APPS.iter().any(|&a| a == lower)
    }

    /// Khi người dùng chuyển sang cửa sổ ứng dụng mới:
    /// - Trả về `Some(lang)` nếu ứng dụng đã từng được ghi nhớ chế độ trước đó.
    /// - Nếu là ứng dụng mới, tự ghi nhớ chế độ hiện tại và trả về `None`.
    pub fn on_app_switch(&mut self, exe_name: &str, current_vietnamese: bool) -> Option<bool> {
        let key = exe_name.to_ascii_lowercase();
        if Self::is_ignored(&key) || key == self.last_app {
            return None;
        }
        self.last_app = key.clone();
        if let Some(&saved) = self.data.get(&key) {
            Some(saved)
        } else {
            self.data.insert(key, current_vietnamese);
            None
        }
    }

    /// Ghi nhận lựa chọn mới khi người dùng tự đổi Việt/Anh trong một ứng dụng.
    pub fn record_app_language(&mut self, exe_name: &str, vietnamese: bool) -> bool {
        let key = exe_name.to_ascii_lowercase();
        if Self::is_ignored(&key) {
            return false;
        }
        self.last_app = key.clone();
        self.data.insert(key, vietnamese);
        true
    }

    /// Ghi nhận lựa chọn mới cho ứng dụng gần nhất (dùng khi người dùng bấm đổi ngôn ngữ
    /// trực tiếp trên cửa sổ MKey hoặc biểu tượng khay hệ thống).
    pub fn record_for_last_app(&mut self, vietnamese: bool) -> bool {
        if self.last_app.is_empty() || Self::is_ignored(&self.last_app) {
            return false;
        }
        self.data.insert(self.last_app.clone(), vietnamese);
        true
    }
}
