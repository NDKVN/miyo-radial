# Miyo Radial (`MiyoRadial.exe`)

Tiện ích mở rộng siêu nhẹ cho Windows File Explorer & Desktop viết bằng **Rust native** (`~3.8 MB` Private RAM, `~0%` CPU khi nghỉ, **1 file `.exe` Portable độc lập** đã nhúng sẵn icon riêng, manifest DPI Per-Monitor V2, thông tin ứng dụng và script PDF/Ảnh — copy đi đâu cũng chạy ngay, không cần .NET hay thư mục `scripts/` đi kèm).

## Tính năng chính

### 1. Radial Menu 4 hướng (`Alt + Click trái` vào file/thư mục)
Hỗ trợ cả File Explorer (Windows 11 nhiều tab) và Desktop (kể cả **OneDrive Desktop**).
- **Trên** (`1` / `W` / `↑`): Copy đường dẫn (`Copy Path`)
- **Phải** (`2` / `D` / `→` — **Ô thông minh tự đổi theo loại file**):
  - `.pdf` → **PDF → Word** (xuất `.docx` bằng `pdf2docx` chạy ngầm)
  - `.zip` → **Giải nén**
  - `.png / .jpg / .jpeg / .webp / .bmp` → **Ảnh → PDF**
  - File code/text (`.py`, `.cs`, `.rs`, `.js`, `.ts`, `.json`, `.html`, `.css`, `.md`, `.yaml`, `.ps1`, `.c`, `.cpp`...) → **VS Code**
  - `.htm / .url` → **Trình duyệt**
  - Nhạc/video (`.mp3`, `.wav`, `.flac`, `.mp4`, `.mkv`, `.webm`...) → **Phát ngay**
  - File Office (`.docx`, `.xlsx`, `.pptx`...) → **Nhân bản** (`- Copy`)
  - `.exe / .msi / .lnk` → **Mở nhanh**
  - Thư mục → **Terminal**
- **Dưới** (`3` / `S` / `↓`): Nén thành `.zip` (`Nén ZIP`)
- **Trái** (`4` / `A` / `←`): Thuộc tính file (`Thuộc tính`)
- **Tâm vòng tròn**: Hiện tên file + dung lượng (`MB`/`KB`/`Thư mục`), click để đóng (`Esc` cũng đóng).

### 2. Bảng ứng dụng nhanh **Miyo Launcher** (`Giữ Ctrl + bấm Alt 2 lần`)
- Nhấn giữ **`Ctrl`** rồi gõ **`Alt` 2 lần** liên tiếp để bung/ẩn bảng ứng dụng hay dùng ngay giữa màn hình.
- Tự nhận diện icon gốc của các phần mềm đã cài (**VS Code, Antigravity, Chrome, Edge, Terminal, Explorer, Zalo, Discord, Telegram, Word, Excel, PowerPoint...**).
- Hỗ trợ chọn bằng **chuột**, **phím `1`–`9` (`0` = app số 10)**, **phím mũi tên + `Enter`**, và **`Esc`** để đóng.
- Có thể tùy chỉnh danh sách app trực tiếp trong `LauncherApps` của `config.json`.

### 3. Cá nhân hóa & Độ ổn định
- **4 Giao diện (Theme)**: `Midnight Slate`, `Frosted Light`, `Soft Sakura`, `Deep Emerald` (áp dụng cho cả Radial Menu, Launcher và Toast).
- **Âm thanh hiệu ứng** tổng hợp ngay trong RAM (bật/tắt từ khay hệ thống).
- Tự phục hồi hook sau Sleep (`WM_POWERBROADCAST`), tự khôi phục icon khay hệ thống nếu Explorer restart (`TaskbarCreated`), chống re-entrancy `RefCell`, cache GDI+ backbuffer/font, và timeout subprocess 180 giây.

## Build bản Rust

```powershell
.\build.ps1
```

*(Bản C# cũ vẫn được lưu trữ trên nhánh `main`.)*
