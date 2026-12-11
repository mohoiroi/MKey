//! Module kiểm tra & tự động cập nhật MKey qua GitHub Releases (`mohoiroi/MKey`) bằng WinHTTP thuần.

use crate::state::SharedState;
use serde::Deserialize;
use std::sync::Arc;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/mohoiroi/MKey/releases/latest";

/// Trạng thái kiểm tra / tải bản cập nhật hiển thị trực tiếp trong tab Tiện ích.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        html_url: String,
        zip_url: Option<String>,
    },
    Downloading,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub html_url: String,
    pub zip_url: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Phân tích chuỗi phiên bản `v0.2.1` hoặc `0.2` thành `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// Trả về `true` nếu `latest` mới hơn `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Phân tích JSON trả về từ GitHub Releases API (`/releases/latest`).
pub fn parse_github_release_json(body: &str) -> Result<ReleaseInfo, String> {
    let rel: GhRelease = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let zip_url = rel
        .assets
        .into_iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
        .map(|a| a.browser_download_url);
    Ok(ReleaseInfo {
        version: rel.tag_name,
        html_url: rel.html_url,
        zip_url,
    })
}

/// Khởi chạy kiểm tra cập nhật bất đồng bộ trên luồng nền (không bao giờ chặn UI hay Hook).
#[cfg(windows)]
pub fn spawn_check_update(state: Arc<SharedState>, delay_secs: u64, silent_errors: bool) {
    if !silent_errors {
        state.set_update_status(UpdateStatus::Checking);
    }
    let _ = std::thread::Builder::new()
        .name("mkey-updater".into())
        .spawn(move || {
            if delay_secs > 0 {
                std::thread::sleep(std::time::Duration::from_secs(delay_secs));
                if state.quit_requested.load(std::sync::atomic::Ordering::SeqCst)
                    || !state.config.read().auto_update
                {
                    return;
                }
            }

            match winhttp_get_bytes(GITHUB_LATEST_RELEASE_URL, true) {
                Ok(bytes) => {
                    let body = String::from_utf8_lossy(&bytes);
                    match parse_github_release_json(&body) {
                        Ok(info) => {
                            if is_newer_version(CURRENT_VERSION, &info.version) {
                                state.set_update_status(UpdateStatus::Available {
                                    version: info.version,
                                    html_url: info.html_url,
                                    zip_url: info.zip_url,
                                });
                            } else if !silent_errors {
                                state.set_update_status(UpdateStatus::UpToDate);
                            }
                        }
                        Err(_) => {
                            if !silent_errors {
                                state.set_update_status(UpdateStatus::UpToDate);
                            }
                        }
                    }
                }
                Err(err) => {
                    if !silent_errors {
                        state.set_update_status(UpdateStatus::Error(err));
                    }
                }
            }
        });
}

/// Tải bản `.zip` mới nhất, giải nén `MKey.exe` và thay thế tự động rồi khởi chạy lại MKey
/// (giữ nguyên `config.json` cạnh `MKey.exe`). Nếu không có `.zip`, mở trang Release trên trình duyệt.
#[cfg(windows)]
pub fn spawn_install_update(state: Arc<SharedState>, html_url: String, zip_url: Option<String>) {
    let Some(url) = zip_url else {
        open_url_in_browser(&html_url);
        return;
    };

    state.set_update_status(UpdateStatus::Downloading);
    let _ = std::thread::Builder::new()
        .name("mkey-update-install".into())
        .spawn(move || {
            match download_and_stage_update(&url) {
                Ok(()) => {
                    // Đóng tiến trình hiện tại để script thay thế MKey.exe và mở bản mới
                    state.request_quit();
                }
                Err(_) => {
                    state.set_update_status(UpdateStatus::Error("Mở trình duyệt để tải".into()));
                    open_url_in_browser(&html_url);
                }
            }
        });
}

#[cfg(windows)]
fn download_and_stage_update(zip_url: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let bytes = winhttp_get_bytes(zip_url, false)?;
    let tmp_dir = std::env::temp_dir().join("mkey_update_stage");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;

    let zip_path = tmp_dir.join("MKey-update.zip");
    std::fs::write(&zip_path, &bytes).map_err(|e| e.to_string())?;

    let cur_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ps_script = format!(
        "Start-Sleep -Milliseconds 1200; \
         Expand-Archive -Path '{zip}' -DestinationPath '{stage}' -Force; \
         $newExe = Get-ChildItem -Path '{stage}' -Filter 'MKey.exe' -Recurse | Select-Object -First 1; \
         if ($newExe) {{ Copy-Item -Path $newExe.FullName -Destination '{dst}' -Force; Start-Process -FilePath '{dst}' -ArgumentList '--wait-restart' }}; \
         Remove-Item -Path '{stage}' -Recurse -Force -ErrorAction SilentlyContinue",
        zip = zip_path.display().to_string().replace('\'', "''"),
        stage = tmp_dir.display().to_string().replace('\'', "''"),
        dst = cur_exe.display().to_string().replace('\'', "''"),
    );

    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg(windows)]
fn open_url_in_browser(url: &str) {
    use crate::platform::to_wide;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let op = to_wide("open");
    let target = to_wide(url);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Tải dữ liệu HTTPS gọn nhẹ qua WinHTTP (tự theo redirect 302 của GitHub CDN, giới hạn an toàn 20 MB).
#[cfg(windows)]
fn winhttp_get_bytes(url: &str, github_api: bool) -> Result<Vec<u8>, String> {
    use crate::platform::to_wide;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    let stripped = url
        .strip_prefix("https://")
        .ok_or_else(|| "URL không hợp lệ".to_string())?;
    let (host, path) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, "/"),
    };

    let ua = to_wide(&format!("MKey/{}", CURRENT_VERSION));
    let host_w = to_wide(host);
    let verb_w = to_wide("GET");
    let path_w = to_wide(path);
    let headers_w = if github_api {
        Some(to_wide("Accept: application/vnd.github+json\r\n"))
    } else {
        None
    };

    unsafe {
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if h_session.is_null() {
            return Err("Không khởi tạo được kết nối".into());
        }
        // Giới hạn timeout hợp lý (resolve 5s, connect 5s, send 8s, receive 15s) tránh treo luồng kiểm tra cập nhật
        let _ = WinHttpSetTimeouts(h_session, 5_000, 5_000, 8_000, 15_000);

        let h_connect = WinHttpConnect(h_session, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err("Không kết nối được máy chủ".into());
        }

        let h_req = WinHttpOpenRequest(
            h_connect,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Không tạo được yêu cầu".into());
        }

        let (hdr_ptr, hdr_len) = match &headers_w {
            Some(h) => (h.as_ptr(), (h.len() - 1) as u32),
            None => (null(), 0),
        };

        let sent = WinHttpSendRequest(h_req, hdr_ptr, hdr_len, null_mut(), 0, 0, 0);
        let ok = sent != 0 && WinHttpReceiveResponse(h_req, null_mut()) != 0;
        if !ok {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Không có kết nối mạng".into());
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            null_mut(),
        );
        if status_code != 200 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(if status_code == 404 {
                "Chưa có bản phát hành".into()
            } else {
                format!("HTTP {}", status_code)
            });
        }

        const MAX_BYTES: usize = 20 * 1024 * 1024;
        let mut data = Vec::with_capacity(4096);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            if data.len() + (avail as usize) > MAX_BYTES {
                WinHttpCloseHandle(h_req);
                WinHttpCloseHandle(h_connect);
                WinHttpCloseHandle(h_session);
                return Err("Tệp vượt quá giới hạn".into());
            }
            let start = data.len();
            data.resize(start + avail as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(h_req, data[start..].as_mut_ptr() as *mut _, avail, &mut read) == 0 {
                WinHttpCloseHandle(h_req);
                WinHttpCloseHandle(h_connect);
                WinHttpCloseHandle(h_session);
                return Err("Tải xuống bị gián đoạn".into());
            }
            data.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);
        Ok(data)
    }
}
