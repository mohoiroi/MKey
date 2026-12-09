#[cfg(windows)]
pub mod hook;
#[cfg(windows)]
pub mod sender;
pub mod updater;

#[cfg(windows)]
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Kiểm tra single-instance trên Windows để tránh mở nhiều bản sao bộ gõ cùng lúc.
#[cfg(windows)]
pub struct SingleInstanceGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let wait_restart = std::env::args().any(|a| a == "--wait-restart");
        let retries = if wait_restart { 12 } else { 1 };
        let name = to_wide("Global\\MKeySingleInstanceMutex");
        for attempt in 0..retries {
            unsafe {
                let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                if handle.is_null() {
                    return None;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(handle);
                    if attempt + 1 < retries {
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        continue;
                    }
                    return None;
                }
                return Some(Self { handle });
            }
        }
        None
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

/// Tra tên file `.exe` (chữ thường) từ một `PID`.
#[cfg(windows)]
unsafe fn query_exe_name_by_pid(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return None;
    }
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(proc);
    if ok == 0 || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let exe = full.rsplit('\\').next().unwrap_or(&full);
    Some(exe.to_ascii_lowercase())
}

/// Tìm PID thực sự của ứng dụng UWP/WinUI chạy bên trong `ApplicationFrameHost.exe` (Notepad Win11, Terminal, WhatsApp...).
#[cfg(windows)]
unsafe fn resolve_uwp_child_pid(host_hwnd: windows_sys::Win32::Foundation::HWND, host_pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetWindowThreadProcessId};

    struct Ctx {
        host_pid: u32,
        found_pid: u32,
    }
    unsafe extern "system" fn enum_proc(child: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut Ctx);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(child, &mut pid);
        if pid != 0 && pid != ctx.host_pid {
            ctx.found_pid = pid;
            return 0; // Dừng duyệt ngay khi tìm thấy tiến trình con thực sự
        }
        1
    }

    let mut ctx = Ctx {
        host_pid,
        found_pid: 0,
    };
    EnumChildWindows(host_hwnd, Some(enum_proc), &mut ctx as *mut Ctx as LPARAM);
    if ctx.found_pid != 0 {
        Some(ctx.found_pid)
    } else {
        None
    }
}

/// Lấy tên file `.exe` (chữ thường) từ một `HWND` cụ thể (hỗ trợ cả ứng dụng Win32 và UWP/WinUI).
#[cfg(windows)]
pub fn get_exe_name_from_hwnd(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    unsafe {
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let exe = query_exe_name_by_pid(pid)?;
        if exe == "applicationframehost.exe" {
            if let Some(child_pid) = resolve_uwp_child_pid(hwnd, pid) {
                if let Some(real_exe) = query_exe_name_by_pid(child_pid) {
                    return Some(real_exe);
                }
            }
        }
        Some(exe)
    }
}

/// Lấy tên file `.exe` (chữ thường) của cửa sổ đang active (port từ `OpenKeyHelper::getFrontMostAppExecuteName`).
#[cfg(windows)]
pub fn get_foreground_exe_name() -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    unsafe { get_exe_name_from_hwnd(GetForegroundWindow()) }
}

/// Tạo âm thanh gõ công tắc cơ tinh tế (tactile wood/keycap *tíc / tốc*, 44.1 kHz Stereo 16-bit PCM):
/// - `25ms` đệm đầu giúp loa/tai nghe không cắt mất âm khởi đầu.
/// - `58ms` xung gõ cộng hưởng tự nhiên (pitch drop nhanh như phím cơ/gỗ êm, không chói gắt kiểu chuông thông báo).
/// - `60ms` đệm cuối xả hết buffer phần cứng.
pub fn build_chime_pcm_stereo(freq_start: f32, freq_end: f32) -> Vec<i16> {
    const SAMPLE_RATE: u32 = 44_100;
    const LEAD_MS: u32 = 25;
    const TAP_MS: u32 = 58;
    const TAIL_MS: u32 = 60;

    let lead_frames = ((SAMPLE_RATE * LEAD_MS) / 1000) as usize;
    let tap_frames = ((SAMPLE_RATE * TAP_MS) / 1000) as usize;
    let tail_frames = ((SAMPLE_RATE * TAIL_MS) / 1000) as usize;
    let total_frames = lead_frames + tap_frames + tail_frames;

    let mut pcm = vec![0i16; total_frames * 2];
    let mut phase = 0.0_f32;
    let mut overtone_phase = 0.0_f32;
    let inv_sr = 1.0_f32 / (SAMPLE_RATE as f32);

    for i in 0..tap_frames {
        let t = (i as f32) / ((tap_frames.saturating_sub(1).max(1)) as f32);
        // Pitch tụt nhanh trong 35% đầu tạo cảm giác gõ nút bấm xúc giác (tactile pop)
        let pitch_env = (-t * 7.5).exp();
        let freq = freq_end + (freq_start - freq_end) * pitch_env;

        // Xung khởi đầu cực nhanh (2.5ms) + tắt êm bằng hàm mũ tự nhiên (gỗ / phím cơ)
        let attack = if t < 0.045 {
            0.5 - 0.5 * (std::f32::consts::PI * (t / 0.045)).cos()
        } else {
            1.0
        };
        let decay = (-t * 6.2).exp() * (1.0 - t * t);
        let env = attack * decay;

        // Nhấn nhẹ 1 lớp gỗ/bấm cơ siêu ngắn ở 15% đầu để có độ sắc nét tactile
        let click_env = attack * (-t * 22.0).exp();

        phase += std::f32::consts::TAU * freq * inv_sr;
        overtone_phase += std::f32::consts::TAU * (freq * 2.42) * inv_sr;

        let body = phase.sin() * 0.86 + overtone_phase.sin() * 0.14 * click_env;
        let sample = body * env * 0.34;
        let s16 = (sample * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        let frame = lead_frames + i;
        pcm[frame * 2] = s16;
        pcm[frame * 2 + 1] = s16;
    }

    pcm
}

/// Tạo buffer WAV PCM 16-bit Stereo 44.1 kHz (dùng cho kiểm thử).
pub fn build_chime_wav(freq_a: f32, freq_b: f32) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44_100;
    let pcm = build_chime_pcm_stereo(freq_a, freq_b);
    let data_bytes = (pcm.len() * 2) as u32;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // Stereo
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes()); // ByteRate
    wav.extend_from_slice(&4u16.to_le_bytes()); // BlockAlign
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in pcm {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Phát âm thanh chuyển ngôn ngữ ổn định tuyệt đối qua **1 luồng âm thanh chuyên biệt** (`waveOut` 44.1kHz Stereo):
/// - Không bao giờ tạo nhiều luồng tranh chấp thiết bị khi bấm chuyển liên tục (`waveOutReset` tức thì).
/// - Giữ thiết bị mở trong 6 giây sau lần phát cuối để đổi ngôn ngữ liên tiếp có độ trễ 0ms và không bị mất đầu tiếng;
///   tự đóng khi nhàn rỗi để tự nhận thiết bị loa/tai nghe mới nếu người dùng cắm rút.
#[cfg(windows)]
pub fn play_switch_sound(vietnamese: bool) {
    use std::mem::{size_of, zeroed};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows_sys::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
        waveOutWrite, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER, WHDR_DONE,
    };

    static AUDIO_TX: OnceLock<Sender<bool>> = OnceLock::new();

    let tx = AUDIO_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<bool>();
        let _ = std::thread::Builder::new()
            .name("mkey-audio".into())
            .spawn(move || unsafe {
                let pcm_viet = build_chime_pcm_stereo(960.0, 720.0);
                let pcm_eng = build_chime_pcm_stereo(560.0, 410.0);

                let fmt = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_PCM as u16,
                    nChannels: 2,
                    nSamplesPerSec: 44_100,
                    nAvgBytesPerSec: 44_100 * 4,
                    nBlockAlign: 4,
                    wBitsPerSample: 16,
                    cbSize: 0,
                };

                let mut hwo: HWAVEOUT = std::ptr::null_mut();
                let mut pending: Option<bool> = None;

                let close_dev = |dev: &mut HWAVEOUT| {
                    if !dev.is_null() {
                        let _ = waveOutReset(*dev);
                        let _ = waveOutClose(*dev);
                        *dev = std::ptr::null_mut();
                    }
                };

                loop {
                    let first_msg = if let Some(v) = pending.take() {
                        Some(v)
                    } else if hwo.is_null() {
                        match rx.recv() {
                            Ok(v) => Some(v),
                            Err(_) => break,
                        }
                    } else {
                        match rx.recv_timeout(Duration::from_secs(6)) {
                            Ok(v) => Some(v),
                            Err(RecvTimeoutError::Timeout) => {
                                close_dev(&mut hwo);
                                None
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    };

                    let Some(mut target_viet) = first_msg else {
                        continue;
                    };
                    // Nếu có nhiều yêu cầu liên tiếp đang đợi -> chỉ phát trạng thái mới nhất
                    while let Ok(newer) = rx.try_recv() {
                        target_viet = newer;
                    }

                    // Mở thiết bị nếu chưa mở
                    if hwo.is_null() {
                        let res = waveOutOpen(&mut hwo, WAVE_MAPPER, &fmt, 0, 0, 0);
                        if res != 0 || hwo.is_null() {
                            hwo = std::ptr::null_mut();
                            continue;
                        }
                    } else {
                        let _ = waveOutReset(hwo);
                    }

                    let samples = if target_viet { &pcm_viet } else { &pcm_eng };
                    let mut hdr: WAVEHDR = zeroed();
                    hdr.lpData = samples.as_ptr() as *mut _;
                    hdr.dwBufferLength = (samples.len() * 2) as u32;

                    if waveOutPrepareHeader(hwo, &mut hdr, size_of::<WAVEHDR>() as u32) != 0 {
                        close_dev(&mut hwo);
                        continue;
                    }

                    if waveOutWrite(hwo, &mut hdr, size_of::<WAVEHDR>() as u32) != 0 {
                        let _ = waveOutUnprepareHeader(hwo, &mut hdr, size_of::<WAVEHDR>() as u32);
                        close_dev(&mut hwo);
                        continue;
                    }

                    // Đợi phát xong (tối đa ~350ms), nếu có lệnh chuyển mới -> lưu vào `pending` và ngắt phát cũ ngay
                    for _ in 0..35 {
                        if (hdr.dwFlags & WHDR_DONE) != 0 {
                            break;
                        }
                        if let Ok(newer) = rx.try_recv() {
                            pending = Some(newer);
                            let _ = waveOutReset(hwo);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }

                    let _ = waveOutUnprepareHeader(hwo, &mut hdr, size_of::<WAVEHDR>() as u32);
                }

                close_dev(&mut hwo);
            });
        tx
    });

    let _ = tx.send(vietnamese);
}

/// Mở hộp thoại Windows gốc để chọn nơi **Xuất cài đặt** (`*.json`).
#[cfg(windows)]
pub fn pick_export_config_path(owner: windows_sys::Win32::Foundation::HWND) -> Option<std::path::PathBuf> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let filter: Vec<u16> = "Cấu hình MKey (*.json)\0*.json\0Tất cả tệp (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Xuất cài đặt MKey");
    let def_ext = to_wide("json");

    let mut file_buf = [0u16; 1024];
    let default_name = to_wide("mkey-config.json");
    let copy_len = default_name.len().min(file_buf.len());
    file_buf[..copy_len].copy_from_slice(&default_name[..copy_len]);

    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        if GetSaveFileNameW(&mut ofn) != 0 {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..end]);
            if !s.is_empty() {
                return Some(std::path::PathBuf::from(s));
            }
        }
    }
    None
}

/// Mở hộp thoại Windows gốc để chọn tệp **Nhập cài đặt** (`*.json`).
#[cfg(windows)]
pub fn pick_import_config_path(owner: windows_sys::Win32::Foundation::HWND) -> Option<std::path::PathBuf> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let filter: Vec<u16> = "Cấu hình MKey (*.json)\0*.json\0Tất cả tệp (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Nhập cài đặt MKey");
    let mut file_buf = [0u16; 1024];

    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..end]);
            if !s.is_empty() {
                return Some(std::path::PathBuf::from(s));
            }
        }
    }
    None
}

/// Mở hộp thoại Windows gốc để chọn tệp bảng gõ tắt UniKey / EVKey (`*.txt`).
#[cfg(windows)]
pub fn pick_import_macro_txt_path(owner: windows_sys::Win32::Foundation::HWND) -> Option<std::path::PathBuf> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let filter: Vec<u16> = "Bảng gõ tắt UniKey/EVKey (*.txt)\0*.txt\0Tất cả tệp (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Nhập bảng gõ tắt (.txt)");
    let mut file_buf = [0u16; 1024];

    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..end]);
            if !s.is_empty() {
                return Some(std::path::PathBuf::from(s));
            }
        }
    }
    None
}

/// Đọc văn bản Unicode (`CF_UNICODETEXT`) từ Clipboard Windows.
#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h_data = GetClipboardData(CF_UNICODETEXT);
        let result = if !h_data.is_null() {
            let ptr = GlobalLock(h_data as _) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(h_data as _);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

/// Ghi văn bản Unicode (`CF_UNICODETEXT`) vào Clipboard Windows.
#[cfg(windows)]
pub fn write_clipboard_text(text: &str) -> bool {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };

    const CF_UNICODETEXT: u32 = 13;
    let wide = to_wide(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if h_mem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(h_mem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(h_mem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(h_mem);
        let ok = !SetClipboardData(CF_UNICODETEXT, h_mem as _).is_null();
        if !ok {
            GlobalFree(h_mem);
        }
        CloseClipboard();
        ok
    }
}

/// Kiểm tra tiến trình MKey hiện tại có đang chạy với quyền Quản trị viên (Administrator) hay không.
#[cfg(windows)]
pub fn is_running_as_admin() -> bool {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev: TOKEN_ELEVATION = zeroed();
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut TOKEN_ELEVATION as *mut _,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

/// Khởi chạy lại `MKey.exe` với quyền Quản trị viên (UAC `runas`). Trả về `true` nếu người dùng đồng ý.
#[cfg(windows)]
pub fn relaunch_as_admin() -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide("--wait-restart");
    unsafe {
        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        (res as isize) > 32
    }
}

/// Thu hồi các trang RAM vật lý dư thừa sau khi khởi tạo hoặc khi đóng cửa sổ cài đặt (giữ idle ~1-3 MB).
#[cfg(windows)]
pub fn trim_process_memory() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Kiểm tra xem IME hệ thống (tiếng Nhật / Trung / Hàn) có đang mở không.
/// - Nhánh nhanh: kiểm tra `GetKeyboardLayout` trước — nếu là bàn phím Anh/Việt/châu Âu thì trả `false`
///   ngay lập tức mà **không gửi IPC sang tiến trình khác** (tránh nghẽn `WH_KEYBOARD_LL` khi gõ nhanh).
/// - Khi đúng là layout CJK mới hỏi `WM_IME_CONTROL` qua `SendMessageTimeoutW` giới hạn tối đa 15ms.
#[cfg(windows)]
pub fn is_system_ime_open(hwnd: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_IME_CONTROL,
    };

    const IMC_GETOPENSTATUS: usize = 0x0005;

    unsafe {
        if hwnd.is_null() {
            return false;
        }
        let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let hkl = GetKeyboardLayout(tid) as usize;
        let primary_lang = (hkl & 0x03FF) as u16;
        // Chỉ CJK mới có IME hệ thống: 0x04 = Chinese, 0x11 = Japanese, 0x12 = Korean
        if !matches!(primary_lang, 0x04 | 0x11 | 0x12) {
            return false;
        }

        let ime_wnd = ImmGetDefaultIMEWnd(hwnd);
        if ime_wnd.is_null() {
            return false;
        }
        let mut res: usize = 0;
        let ok = SendMessageTimeoutW(
            ime_wnd,
            WM_IME_CONTROL,
            IMC_GETOPENSTATUS,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            15,
            &mut res,
        );
        ok != 0 && res != 0
    }
}

/// Lấy đường dẫn đầy đủ tới tệp `MKey.exe` đang chạy.
#[cfg(windows)]
fn current_exe_path_string() -> Option<String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

    unsafe {
        let mut exe_buf = [0u16; 512];
        let len = GetModuleFileNameW(null_mut(), exe_buf.as_mut_ptr(), exe_buf.len() as u32);
        if len == 0 {
            None
        } else {
            Some(String::from_utf16_lossy(&exe_buf[..len as usize]))
        }
    }
}

/// Xóa mục khởi động thường (`HKCU\...\Run\MKey` & `VietKeyRS`) để tránh mở lại bản chưa có Admin gây bật hộp thoại UAC.
#[cfg(windows)]
fn clear_hkcu_run_entries() {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = to_wide("MKey");
    let legacy_name = to_wide("VietKeyRS");

    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey)
            == ERROR_SUCCESS
        {
            let _ = RegDeleteValueW(hkey, value_name.as_ptr());
            let _ = RegDeleteValueW(hkey, legacy_name.as_ptr());
            RegCloseKey(hkey);
        }
    }
}

/// Đăng ký hoặc hủy khởi động cùng Windows:
/// - Nếu `run_as_admin == true`: xóa `HKCU\Run` (không ghi fallback gây hiện UAC) và tạo tác vụ `MKeyAutoStart`
///   qua Task Scheduler (`/RL HIGHEST`, cho phép chạy khi dùng pin & không giới hạn thời gian chạy).
/// - Nếu `run_as_admin == false`: xóa `MKeyAutoStart` và dùng khóa `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
#[cfg(windows)]
pub fn set_run_on_startup(enabled: bool, run_as_admin: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe_path = current_exe_path_string();

    if !enabled || !run_as_admin {
        let _ = std::process::Command::new("schtasks.exe")
            .args(["/Delete", "/TN", "MKeyAutoStart", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    if enabled && run_as_admin {
        clear_hkcu_run_entries();
        if !is_running_as_admin() {
            // Chưa có quyền Admin: tiến trình sau khi nâng quyền UAC sẽ tự đồng bộ tác vụ MKeyAutoStart trong main.rs
            return Err("Cần quyền Quản trị viên để đăng ký tác vụ không UAC".into());
        }
        let Some(ref path) = exe_path else {
            return Err("Không lấy được đường dẫn tệp thực thi".into());
        };
        let tr = format!("\"{}\"", path);
        let ok = std::process::Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                "MKeyAutoStart",
                "/TR",
                &tr,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            return Err("Không tạo được tác vụ MKeyAutoStart".into());
        }

        // Gỡ giới hạn chạy 72h & cho phép khởi chạy bình thường kể cả khi laptop đang dùng pin
        let _ = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "Set-ScheduledTask -TaskName 'MKeyAutoStart' -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew) | Out-Null",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        return Ok(());
    }

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = to_wide("MKey");
    let legacy_name = to_wide("VietKeyRS");

    unsafe {
        let mut hkey: HKEY = null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("Không mở được Registry Run (mã lỗi {})", status));
        }

        let _ = RegDeleteValueW(hkey, legacy_name.as_ptr());

        let res = if enabled {
            if let Some(ref path) = exe_path {
                let cmd = to_wide(&format!("\"{}\"", path));
                let byte_len = (cmd.len() * 2) as u32;
                let st = RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd.as_ptr() as *const u8,
                    byte_len,
                );
                if st == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(format!("Lỗi ghi Registry Startup ({})", st))
                }
            } else {
                Err("Không lấy được đường dẫn tệp thực thi".into())
            }
        } else {
            let _ = RegDeleteValueW(hkey, value_name.as_ptr());
            Ok(())
        };

        let _ = null::<u16>();
        RegCloseKey(hkey);
        res
    }
}

/// Đồng bộ lại tác vụ khởi động quyền Admin mỗi khi tiến trình đã nâng quyền khởi chạy:
/// tự động dọn `HKCU\Run\MKey` còn sót (vốn gây bật hộp thoại UAC khi mở máy) và cập nhật `MKeyAutoStart`.
#[cfg(windows)]
pub fn sync_elevated_startup_task() {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !is_running_as_admin() {
        return;
    }
    clear_hkcu_run_entries();

    let Some(path) = current_exe_path_string() else {
        return;
    };
    let path_lower = path.to_ascii_lowercase();
    let up_to_date = std::process::Command::new("schtasks.exe")
        .args(["/Query", "/TN", "MKeyAutoStart", "/XML"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| {
            let xml = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
            xml.contains(&path_lower)
                && xml.contains("<runlevel>highestavailable</runlevel>")
                && xml.contains("<disallowstartifonbatteries>false</disallowstartifonbatteries>")
                && xml.contains("<executiontimelimit>pt0s</executiontimelimit>")
        });

    if !up_to_date {
        let _ = set_run_on_startup(true, true);
    }
}

/// Kiểm tra Windows hiện đang dùng Dark Mode hay Light Mode (`AppsUseLightTheme`).
#[cfg(windows)]
pub fn is_windows_dark_mode() -> bool {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = to_wide("AppsUseLightTheme");

    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let mut val: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            null_mut(),
            &mut val as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        ok == ERROR_SUCCESS && val == 0
    }
}
