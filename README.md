# MyVibe v0.1 — Full Project Package (Windows · Tauri v2 + Rust + mpv + yt-dlp)

Trọn bộ mã nguồn **MyVibe** đã chia module rõ ràng (Backend Rust + Frontend TypeScript).

## Cấu trúc thư mục
- `src/` — Frontend (HTML/CSS/TS gọn nhẹ)
  - `main.ts`: Giao diện & bắt sự kiện
  - `api.ts`: Gọi lệnh sang Rust qua Tauri `invoke`
  - `state.ts`: Kiểu dữ liệu & trạng thái ứng dụng
  - `style.css`: Giao diện tối giản Dark Mode
- `src-tauri/` — Backend (Rust)
  - `src/main.rs`: Entry point (ẩn console Windows khi build release)
  - `src/lib.rs`: Khởi tạo Tauri, System Tray (bấm `X` ẩn xuống khay chơi game vẫn phát nhạc), dọn dẹp tiến trình `mpv` khi thoát
  - `src/config.rs`: Tìm `yt-dlp.exe`, `mpv.exe`, đường dẫn SQLite `%APPDATA%\MyVibe\myvibe.db`
  - `src/error.rs`: Chuẩn hóa lỗi (`AppError`) trả về JSON cho UI
  - `src/models.rs`: `Track`, `Playlist`, `LoopMode`, `PlayerStatus`
  - `src/ytdlp.rs`: Tìm kiếm YT Music & lấy link stream (ẩn cửa sổ CMD bằng `CREATE_NO_WINDOW`)
  - `src/mpv_player.rs`: Điều khiển duy nhất 1 tiến trình `mpv.exe` chạy ngầm qua Windows Named Pipe
  - `src/queue.rs`: Quản lý hàng đợi, Next, Previous, Shuffle, Loop
  - `src/local_scanner.rs`: Quét nhạc offline (`.mp3`, `.flac`, `.wav`, `.m4a`, `.ogg`, `.opus`, `.aac`)
  - `src/db.rs`: SQLite lưu Playlist trộn (Local + YT Music)
  - `src/commands.rs`: Toàn bộ Tauri commands

## Cách chạy trên Windows
1. Giải nén file ZIP này vào thư mục `myvibe/`.
2. Cài đặt gói npm:
   ```powershell
   npm install
   ```
3. Tải `yt-dlp.exe` và `mpv.exe` (Windows 64-bit) bỏ vào `src-tauri/binaries/` (hoặc đảm bảo đã thêm vào `PATH`).
4. Copy file icon nốt nhạc tím của bạn vào `myvibe/` với tên `app-icon.png` rồi chạy:
   ```powershell
   npm run tauri icon app-icon.png
   ```
5. Chạy thử ứng dụng:
   ```powershell
   npm run tauri dev
   ```
6. Đóng gói file cài đặt `.exe` / `.msi`:
   ```powershell
   npm run tauri build
   ```


## Build tự động trên GitHub Actions (Không cần cài Rust / Visual Studio trên máy)
Gói này đã kèm sẵn file `.github/workflows/build-windows.yml`.
1. Tạo repo mới trên GitHub và đẩy toàn bộ code trong thư mục này lên nhánh `main` (nhớ kèm file `app-icon.png` ở thư mục gốc).
2. GitHub Actions sẽ tự động:
   - Cài Node.js 20 và Rust stable.
   - Tải bản `yt-dlp.exe` mới nhất vào `src-tauri/binaries/`.
   - Tạo bộ icon Windows từ `app-icon.png`.
   - Build bộ cài `.exe` (NSIS) và `.msi`.
3. Vào tab **Actions** → chọn lượt chạy vừa xong → kéo xuống mục **Artifacts** để tải `MyVibe-Windows-Installer`.
*(Sau khi cài, nếu chưa có `mpv.exe`, bạn chỉ cần tải bản Windows 64-bit và bỏ vào cùng thư mục với `MyVibe.exe` hoặc thư mục `binaries/`.)*
