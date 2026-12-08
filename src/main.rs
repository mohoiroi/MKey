#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use mkey::config::AppConfig;
use mkey::state::SharedState;

fn main() {
    #[cfg(windows)]
    {
        // Bật Per-Monitor DPI v2 để giao diện Win32 sắc nét trên màn hình 125%/150%/200%
        unsafe {
            windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }

        // Chống chạy trùng nhiều tiến trình MKey
        let _instance_guard = match mkey::platform::SingleInstanceGuard::acquire() {
            Some(guard) => guard,
            None => return,
        };

        let config = AppConfig::load();
        let open_on_start = !config.start_minimized;
        let auto_update = config.auto_update;
        let state = SharedState::new(config);

        // 1. Luồng nền gắn Keyboard/Mouse/WinEvent Hook
        mkey::platform::hook::spawn_hook_thread(state.clone());

        // 1b. Tự động kiểm tra bản mới ngầm sau 3 giây (nếu người dùng bật Tự động cập nhật)
        if auto_update {
            mkey::platform::updater::spawn_check_update(state.clone(), 3, true);
        }

        // 2. Luồng chính chạy System Tray + mở cửa sổ Cài đặt theo nhu cầu
        mkey::tray::run_tray_and_ui_loop(state.clone(), open_on_start);

        // 3. Dọn dẹp hook sạch sẽ trước khi thoát
        state.request_quit();
    }
}
