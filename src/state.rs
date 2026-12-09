use crate::config::{AppConfig, InputMethod};
use crate::engine::smart_switch::SmartSwitchManager;
use crate::engine::VietEngine;
use crate::platform::updater::UpdateStatus;
use parking_lot::{Mutex, RwLock};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;

/// Thông điệp Win32 nội bộ gửi tới cửa sổ Tray / UI trên luồng chính.
pub const WM_APP_TRAY_UPDATE: u32 = 0x8000 + 101;
pub const WM_APP_OPEN_SETTINGS: u32 = 0x8000 + 102;
pub const WM_APP_UI_REFRESH: u32 = 0x8000 + 103;
pub const WM_APP_QUIT: u32 = 0x8000 + 104;
pub const WM_APP_HOTKEY_REC_KEY: u32 = 0x8000 + 105;
pub const WM_APP_TRAY_NOTIFY_UPDATE: u32 = 0x8000 + 106;

/// Trạng thái dùng chung tối giản giữa 2 luồng: Keyboard/WinEvent Hook và luồng chính (Tray + Settings UI).
pub struct SharedState {
    pub config: RwLock<AppConfig>,
    pub engine: Mutex<VietEngine>,
    pub smart_switch: Mutex<SmartSwitchManager>,
    pub update_status: RwLock<UpdateStatus>,
    pub tray_hwnd: AtomicIsize,
    pub settings_hwnd: AtomicIsize,
    pub hook_thread_id: AtomicIsize,
    pub hook_active: AtomicBool,
    pub recording_hotkey: AtomicBool,
    pub recording_hotkey_combo: AtomicBool,
    pub update_notified: AtomicBool,
    pub quit_requested: AtomicBool,
}

impl SharedState {
    pub fn new(config: AppConfig) -> Arc<Self> {
        let smart_switch = SmartSwitchManager::new(config.app_language_map.clone());
        let engine = VietEngine::new(config.clone());
        Arc::new(Self {
            config: RwLock::new(config),
            engine: Mutex::new(engine),
            smart_switch: Mutex::new(smart_switch),
            update_status: RwLock::new(UpdateStatus::Idle),
            tray_hwnd: AtomicIsize::new(0),
            settings_hwnd: AtomicIsize::new(0),
            hook_thread_id: AtomicIsize::new(0),
            hook_active: AtomicBool::new(false),
            recording_hotkey: AtomicBool::new(false),
            recording_hotkey_combo: AtomicBool::new(false),
            update_notified: AtomicBool::new(false),
            quit_requested: AtomicBool::new(false),
        })
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.read().clone()
    }

    pub fn is_vietnamese(&self) -> bool {
        self.config.read().vietnamese_enabled
    }

    pub fn update_status_snapshot(&self) -> UpdateStatus {
        self.update_status.read().clone()
    }

    pub fn set_update_status(&self, status: UpdateStatus) {
        let should_notify = matches!(status, UpdateStatus::Available { .. })
            && !self.update_notified.swap(true, Ordering::SeqCst);
        *self.update_status.write() = status;
        self.notify_ui_refresh();
        if should_notify {
            #[cfg(windows)]
            {
                let hwnd = self.tray_hwnd.load(Ordering::SeqCst);
                if hwnd != 0 {
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                            hwnd as windows_sys::Win32::Foundation::HWND,
                            WM_APP_TRAY_NOTIFY_UPDATE,
                            0,
                            0,
                        );
                    }
                }
            }
        }
    }

    /// Cập nhật toàn bộ cấu hình, đồng bộ engine, registry/task startup (nếu đổi), lưu đĩa & làm mới Tray/UI.
    pub fn apply_config(&self, mut new_cfg: AppConfig) {
        let (prev_startup, prev_admin) = {
            let cur = self.config.read();
            (cur.run_with_windows, cur.run_as_admin)
        };
        new_cfg.app_language_map = self.smart_switch.lock().snapshot();

        #[cfg(windows)]
        if new_cfg.run_with_windows != prev_startup || new_cfg.run_as_admin != prev_admin {
            let _ = crate::platform::set_run_on_startup(new_cfg.run_with_windows, new_cfg.run_as_admin);
        }
        #[cfg(not(windows))]
        let _ = (prev_startup, prev_admin);

        *self.config.write() = new_cfg.clone();
        self.engine.lock().update_config(new_cfg.clone());
        let _ = new_cfg.save();
        self.notify_tray_update();
        self.notify_ui_refresh();
    }

    /// Nhập toàn bộ cấu hình từ tệp sao lưu `.json`, đồng bộ lại cả bản đồ Smart Switch & lưu `config.json`.
    pub fn import_config(&self, new_cfg: AppConfig) {
        let (prev_startup, prev_admin) = {
            let cur = self.config.read();
            (cur.run_with_windows, cur.run_as_admin)
        };
        *self.smart_switch.lock() = SmartSwitchManager::new(new_cfg.app_language_map.clone());

        #[cfg(windows)]
        if new_cfg.run_with_windows != prev_startup || new_cfg.run_as_admin != prev_admin {
            let _ = crate::platform::set_run_on_startup(new_cfg.run_with_windows, new_cfg.run_as_admin);
        }
        #[cfg(not(windows))]
        let _ = (prev_startup, prev_admin);

        *self.config.write() = new_cfg.clone();
        self.engine.lock().update_config(new_cfg.clone());
        let _ = new_cfg.save();
        self.notify_tray_update();
        self.notify_ui_refresh();
    }

    /// Bật/tắt nhanh chế độ Tiếng Việt (từ Tray hoặc UI — không phát âm thanh).
    pub fn toggle_vietnamese(&self, active_exe: Option<&str>) -> bool {
        let next = !self.config.read().vietnamese_enabled;
        self.set_vietnamese_inner(next, active_exe, false)
    }

    /// Bật/tắt nhanh chế độ Tiếng Việt bằng phím tắt (phát âm báo nếu bật `switch_sound`).
    pub fn toggle_vietnamese_via_hotkey(&self, active_exe: Option<&str>) -> bool {
        let next = !self.config.read().vietnamese_enabled;
        self.set_vietnamese_inner(next, active_exe, true)
    }

    /// Đặt trực tiếp chế độ Tiếng Việt (`true`) hoặc Tiếng Anh (`false`) từ giao diện (không phát âm thanh).
    pub fn set_vietnamese(&self, enabled: bool, active_exe: Option<&str>) -> bool {
        self.set_vietnamese_inner(enabled, active_exe, false)
    }

    fn save_config_async(cfg: AppConfig) {
        let _ = std::thread::Builder::new()
            .name("mkey-cfg-save".into())
            .spawn(move || {
                let _ = cfg.save();
            });
    }

    fn set_vietnamese_inner(&self, enabled: bool, active_exe: Option<&str>, from_hotkey: bool) -> bool {
        let should_play_sound;
        let to_save;
        {
            let mut cfg = self.config.write();
            if cfg.vietnamese_enabled == enabled {
                return enabled;
            }
            cfg.vietnamese_enabled = enabled;
            should_play_sound = from_hotkey && cfg.switch_sound;
            if cfg.smart_switch_key {
                let mut sm = self.smart_switch.lock();
                let updated = match active_exe {
                    Some(exe) if !SmartSwitchManager::is_ignored(exe) => {
                        sm.record_app_language(exe, enabled)
                    }
                    _ => sm.record_for_last_app(enabled),
                };
                if updated {
                    cfg.app_language_map = sm.snapshot();
                }
            }
            self.engine.lock().set_vietnamese_enabled(enabled);
            to_save = cfg.clone();
        }
        Self::save_config_async(to_save);
        #[cfg(windows)]
        if should_play_sound {
            crate::platform::play_switch_sound(enabled);
        }
        #[cfg(not(windows))]
        let _ = should_play_sound;

        self.notify_tray_update();
        self.notify_ui_refresh();
        enabled
    }

    /// Áp dụng Smart Switch Key khi chuyển cửa sổ sang ứng dụng khác (port `OpenKey.cpp` `winEventProcCallback`).
    pub fn handle_app_switch(&self, exe_name: &str) {
        self.engine.lock().reset();
        let (enabled, current_viet) = {
            let cfg = self.config.read();
            (cfg.smart_switch_key, cfg.vietnamese_enabled)
        };
        if !enabled {
            return;
        }
        let switch_target = self.smart_switch.lock().on_app_switch(exe_name, current_viet);

        let mut changed_lang = false;
        let mut to_save: Option<AppConfig> = None;

        {
            let mut cfg = self.config.write();
            if let Some(saved_lang) = switch_target {
                if cfg.vietnamese_enabled != saved_lang {
                    cfg.vietnamese_enabled = saved_lang;
                    self.engine.lock().set_vietnamese_enabled(saved_lang);
                    changed_lang = true;
                }
            } else {
                // Ứng dụng mới vừa được ghi nhận vào bản đồ Smart Switch
                cfg.app_language_map = self.smart_switch.lock().snapshot();
                to_save = Some(cfg.clone());
            }
        }
        if let Some(cfg) = to_save {
            Self::save_config_async(cfg);
        }

        if changed_lang {
            self.notify_tray_update();
            self.notify_ui_refresh();
        }
    }

    /// Xóa toàn bộ danh sách ngôn ngữ đã nhớ theo ứng dụng.
    pub fn clear_smart_switch_history(&self) {
        self.smart_switch.lock().clear();
        let mut cfg = self.config.write();
        cfg.app_language_map.clear();
        let _ = cfg.save();
        drop(cfg);
        self.notify_ui_refresh();
    }

    pub fn set_input_method(&self, method: InputMethod) {
        let mut cfg = self.config.write();
        if cfg.input_method != method {
            cfg.input_method = method;
            let snapshot = cfg.clone();
            self.engine.lock().update_config(snapshot.clone());
            let _ = snapshot.save();
            drop(cfg);
            self.notify_tray_update();
            self.notify_ui_refresh();
        }
    }

    pub fn request_open_settings(&self) {
        #[cfg(windows)]
        {
            let hwnd = self.tray_hwnd.load(Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        hwnd as windows_sys::Win32::Foundation::HWND,
                        WM_APP_OPEN_SETTINGS,
                        0,
                        0,
                    );
                }
            }
        }
    }

    pub fn notify_tray_update(&self) {
        #[cfg(windows)]
        {
            let hwnd = self.tray_hwnd.load(Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        hwnd as windows_sys::Win32::Foundation::HWND,
                        WM_APP_TRAY_UPDATE,
                        0,
                        0,
                    );
                }
            }
        }
    }

    pub fn notify_ui_refresh(&self) {
        #[cfg(windows)]
        {
            let hwnd = self.settings_hwnd.load(Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        hwnd as windows_sys::Win32::Foundation::HWND,
                        WM_APP_UI_REFRESH,
                        0,
                        0,
                    );
                }
            }
        }
    }

    pub fn request_quit(&self) {
        self.quit_requested.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        {
            let tid = self.hook_thread_id.load(Ordering::SeqCst) as u32;
            if tid != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                        tid,
                        windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT,
                        0,
                        0,
                    );
                }
            }
            let hwnd = self.tray_hwnd.load(Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        hwnd as windows_sys::Win32::Foundation::HWND,
                        WM_APP_QUIT,
                        0,
                        0,
                    );
                }
            }
        }
    }
}
