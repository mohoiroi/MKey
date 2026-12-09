# MKey

**Bộ gõ tiếng Việt tối giản, hiệu năng cao cho Windows** , không phụ thuộc thư viện hay DLL ngoài.  


![Version](https://img.shields.io/badge/version-v1.3.2-8E0000)
![Platform](https://img.shields.io/badge/platform-Windows%20x64-18181B)
![License](https://img.shields.io/badge/license-MIT-22C55E)

---

## Tải về & Sử dụng nhanh (Portable)

1. Tải bản mới nhất tại **[GitHub Releases](https://github.com/mohoiroi/MKey/releases/latest)** (`MKey-v1.3.2-win64-portable.zip` hoặc trực tiếp `MKey.exe`).
2. Giải nén và chạy trực tiếp `MKey.exe` (không cần cài đặt).
3. Tệp `config.json` sẽ tự động được tạo và lưu **ngay bên cạnh `MKey.exe`** — thuận tiện mang theo hoặc sao lưu toàn bộ cấu hình.

---

## Tính năng nổi bật

### Bộ gõ tiếng Việt
- **Đầy đủ 7 kiểu gõ**: Telex, VNI, VIQR, Telex đơn giản, Telex đơn giản 2, Telex + VNI và **Tự định nghĩa** từng phím dấu.
- **Quy tắc bỏ dấu**: Hỗ trợ kiểu mới (`hoà, thuý`) và kiểu cũ (`hòa, thúy`).
- **Tùy chọn gõ thông minh**:
  - **Bỏ dấu tự do**: Đặt dấu ở bất kỳ vị trí nào trong từ.
  - **Quick Telex**: Tự động ghép phụ âm kép (`cc→ch`, `gg→gi`, `kk→kh`, `nn→ng`, `pp→ph`, `qq→qu`, `tt→th`).
  - **Kiểm tra chính tả**: Chỉ bỏ dấu khi âm tiết tiếng Việt hợp lệ (có thể tắt để gõ tự do từ viết tắt / tiếng lóng).
  - **Khôi phục tiếng Anh**: Tự trả nguyên gốc khi gõ từ tiếng Anh (`word`, `class`, `server`, `meet`, `boxes`...).
  - **Khôi phục từ trước**: Xóa ngược (`Backspace`) qua dấu cách sẽ nạp lại từ phía trước để sửa dấu trực tiếp.
- **Phím chuyển ngôn ngữ tự do**: Gán được mọi phím và tổ hợp trừ `ESC` (bao gồm `Win + Backspace`, `Win + Space`, `CapsLock`, `R-Ctrl`, `Ctrl + Shift`...), tự chặn mở Start Menu khi dùng phím `Win`.

### Tiện ích & Tương thích
- **Tự nhớ Việt / Anh theo ứng dụng**: Lưu riêng chế độ gõ cho từng phần mềm (hỗ trợ cả ứng dụng Win32 lẫn ứng dụng UWP/WinUI trên Windows 11).
- **Âm thanh chuyển ngôn ngữ**: Âm bấm phím xúc giác nhẹ (*tíc / tốc*, phát qua WinMM 44.1 kHz Stereo), **chỉ phát khi chuyển bằng phím tắt**.
- **Tự viết hoa đầu câu**: Tự động viết hoa sau dấu kết câu và khi xuống dòng.
- **Sửa lỗi gợi ý trình duyệt & Chromium**: Khắc phục lỗi tự điền trên thanh địa chỉ trình duyệt, Excel và các trình duyệt nhân Chromium (Chrome, Edge, Brave, Cốc Cốc).
- **Gõ tắt (Macro) & Nhập `.txt` UniKey/EVKey**: Tự động thay thế theo chữ hoa/thường (`dc→được`, `Dc→Được`, `DC→ĐƯỢC`), tùy chọn dùng cả khi gõ tiếng Anh, hỗ trợ nhập nhanh danh sách gõ tắt từ tệp `.txt` của UniKey/EVKey.
- **Công cụ Clipboard nhanh (Khay hệ thống)**: Bấm chuột phải vào biểu tượng khay → *Công cụ Clipboard* để bỏ dấu tiếng Việt, đổi CHỮ HOA / chữ thường / Viết Hoa Đầu Từ, hoặc chuyển mã TCVN3 (ABC) & VNI-Windows → Unicode.
- **Chạy với quyền Quản trị viên (Admin)**: Hỗ trợ gõ tiếng Việt trong Task Manager, Terminal Admin; tự tạo tác vụ Task Scheduler khi khởi động cùng Windows để không hiện UAC.
- **Xuất / Nhập cấu hình & Tự động cập nhật**: Sao lưu và khôi phục thiết lập qua tệp `.json`; tự động kiểm tra bản mới từ GitHub Releases (có chấm đỏ báo trên tab *Tiện ích*, thông báo khay và cập nhật 1 chạm).

### Giao diện & Tài nguyên
- **Win32 GDI / DWM gốc**: Giao diện sạch gọn, hỗ trợ DPI cao (100%–200%), chủ đề **Hệ thống / Sáng / Tối**, bộ chuyển `[ Anh | Việt ]` trượt mượt theo thời gian thực.
- **Biểu tượng khay hệ thống (`V` / `E`)**: Nền trong suốt 100%, bảng chọn màu nội bộ đồng bộ Dark/Light với **xem trực tiếp chữ `V` / `E` trên cả nền tối và nền sáng**, tùy chỉnh riêng **Màu chữ** và **Màu viền**.
- **Siêu nhẹ**: Tái sử dụng bộ đệm GDI + tự thu hồi RAM Working Set khi ẩn xuống khay, chạy nền cực nhẹ (~1–3 MB RAM khi ẩn), đóng gói thành 1 tệp thực thi duy nhất `MKey.exe` đã nhúng sẵn biểu tượng đa độ phân giải (16→128 px).

---

## Tự biên dịch từ mã nguồn

Yêu cầu: **Rust toolchain** cho Windows (`x86_64-pc-windows-gnu` kèm `windres`, hoặc `x86_64-pc-windows-msvc` kèm `rc.exe`).

```powershell
cargo test
cargo build --release
.\target\release\MKey.exe
```

---

## Cấu trúc dự án

```text
├── build.rs                # Sinh biểu tượng MKey.ico (16→128px) & thông tin PE
├── src/
│   ├── engine/             # Lõi xử lý dấu, chính tả, gõ tắt, Smart Switch, công cụ Clipboard/.txt
│   ├── platform/           # Hook, SendInput, WinMM Audio, Clipboard, Admin UAC, Updater
│   ├── config.rs           # Cấu hình Portable (config.json cạnh MKey.exe)
│   ├── icon.rs             # Render logo & Tray Icon (màu chữ + màu viền)
│   ├── state.rs            # Trạng thái dùng chung giữa Hook và UI
│   ├── tray.rs             # Khay hệ thống Windows + menu Công cụ Clipboard + thông báo
│   └── ui.rs               # Giao diện Win32 GDI/DWM
└── tests/engine_tests.rs   # 23 bài kiểm thử tự động cho lõi bộ gõ, công cụ & cấu hình
```

---

## Giấy phép

Phát hành theo giấy phép **[MIT License](LICENSE)** — © Mohoiroi.
