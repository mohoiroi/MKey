# MKey v0.1.0

Bộ gõ tiếng Việt tối giản, siêu nhẹ viết bằng **Rust thuần & Win32 API** dành cho Windows.  
**Phát triển bởi Mohoiroi.**

## Điểm nổi bật

- **Siêu nhẹ & đóng gói Portable**: Một tệp thực thi duy nhất `MKey.exe` (~570 KB), không phụ thuộc DLL ngoài, ~5 MB RAM nền, tự sinh và lưu `config.json` ngay bên cạnh tệp chạy.
- **Đầy đủ 7 kiểu gõ tiếng Việt**: Telex, VNI, VIQR, Telex đơn giản, Telex đơn giản 2, Telex + VNI, và Tự định nghĩa từng phím dấu.
- **Phím chuyển thông minh**: Hỗ trợ mọi phím và tổ hợp trừ `ESC` (kể cả `Win + Backspace`, `Win + Space`, `CapsLock`, `R-Ctrl`, `Ctrl + Shift`...), tự chặn mở Start Menu khi dùng phím `Win`.
- **Tiện ích thông minh**:
  - Tự nhớ chế độ Việt / Anh theo từng ứng dụng (hỗ trợ cả ứng dụng Win32 & UWP Windows 11).
  - Bỏ dấu kiểu mới (`hoà, thuý`) / kiểu cũ (`hòa, thúy`), bỏ dấu tự do, Quick Telex, tự khôi phục từ tiếng Anh, khôi phục từ trước khi Backspace qua dấu cách.
  - Sửa lỗi gợi ý thanh địa chỉ trình duyệt / Excel (`0x202F`) và chế độ Chromium (`Shift + Left`).
  - Tự viết hoa chữ cái đầu câu, gõ tắt (Macro) phân biệt hoa/thường.
  - Âm thanh thông báo chuyển ngôn ngữ êm dịu (WinMM 44.1 kHz Stereo độc lập với System Sounds).
- **Giao diện Win32 GDI / DWM sắc nét**:
  - Chủ đề **Hệ thống / Sáng / Tối**, khử răng cưa 4×4 cho nút gạt & bảng chọn 8 màu biểu tượng khay hệ thống.
  - Bộ chuyển `[ Anh | Việt ]` trượt mượt theo thời gian thực.
  - Xuất / Nhập cấu hình dạng `.json`.

## Sử dụng nhanh (Portable)

Tải [dist/MKey/MKey.exe](dist/MKey/MKey.exe) và chạy trực tiếp — tệp `config.json` sẽ tự động được tạo ngay bên cạnh.

## Tự biên dịch từ mã nguồn

```powershell
cargo test
cargo build --release
.\target\release\MKey.exe
```

## Giấy phép

Phát hành theo giấy phép **MIT License**.
