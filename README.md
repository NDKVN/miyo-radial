# Miyo Radial Menu

Tiện ích mở rộng cho Windows File Explorer & Desktop: siêu nhẹ (~46 MB RAM, ~0% CPU khi nghỉ), chạy ngầm ở khay hệ thống và tự khởi động cùng Windows. Khi giữ phím tắt kích hoạt và click vào bất kỳ file hoặc thư mục nào, một **Radial Menu (menu vòng tròn 4 hướng)** với hiệu ứng nảy 60fps, vòng radar neon theo chuột và âm thanh chạm nhẹ sẽ bung ra ngay tại con trỏ.

## Cách sử dụng

1. Chạy `MiyoRadial.exe` — app chạy ngầm ở khay hệ thống (System Tray) và tự động đăng ký khởi động cùng Windows (`--silent`).
2. Mở **File Explorer** hoặc ra **Desktop**, giữ **`Alt` + Click trái** vào một file/thư mục bất kỳ để mở Radial Menu:
   - **Trên**: Copy đường dẫn (`Copy Path`)
   - **Phải (Ô thông minh tự biến đổi theo loại file)**:
     - `.pdf` → **PDF → Word** (chuyển sang `.docx` chạy ngầm bằng `pdf2docx`)
     - `.zip` → **Giải nén** (giải nén nhanh vào thư mục cùng tên)
     - `.png/.jpg/.jpeg/.webp/.bmp` → **Ảnh → PDF**
     - File code/text (`.py`, `.cs`, `.js`, `.json`, `.txt`, `.md`...) → **VS Code**
     - File Office (`.docx`, `.xlsx`, `.pptx`...) → **Nhân bản** (tạo bản sao `- Copy`)
     - Thư mục → **Terminal** (mở Windows Terminal tại thư mục đó)
   - **Dưới**: Nén thành file `.zip` (`Nén ZIP`)
   - **Trái**: Mở hộp thoại thuộc tính (`Thuộc tính`)
   - **Tâm vòng tròn**: Hiển thị tên file + dung lượng (`MB`/`KB`), click vào tâm để đóng.
3. Click chuột phải vào biểu tượng ở khay hệ thống để:
   - Đổi **Giao diện (Theme)**: `Cyber Neon`, `Sakura Glow`, `Matrix Hacker`, `Frosted Light`
   - Bật/tắt **Ô thông minh theo loại file** hoặc **Âm thanh hiệu ứng**
   - Mở **Test phím Fn / Đổi phím tắt...**

## Biên dịch lại

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```
