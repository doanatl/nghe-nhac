use std::path::PathBuf;

pub const MPV_PIPE_NAME: &str = r"\\.\pipe\myvibe-mpv";

/// Tìm tệp thực thi (yt-dlp.exe / mpv.exe) theo thứ tự ưu tiên:
/// 1. `src-tauri/binaries/<name>` (khi chạy dev)
/// 2. Thư mục cạnh file .exe đang chạy (`binaries/<name>`)
/// 3. Gọi trực tiếp từ PATH hệ thống
pub fn resolve_binary(name: &str) -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            let candidate = dir.join("binaries").join(name);
            if candidate.exists() {
                return candidate;
            }
            let same_dir = dir.join(name);
            if same_dir.exists() {
                return same_dir;
            }
        }
    }

    let dev_candidate = PathBuf::from("src-tauri").join("binaries").join(name);
    if dev_candidate.exists() {
        return dev_candidate;
    }

    let dev_candidate_rel = PathBuf::from("binaries").join(name);
    if dev_candidate_rel.exists() {
        return dev_candidate_rel;
    }

    PathBuf::from(name)
}

/// Đường dẫn file SQLite lưu Playlist cá nhân
pub fn resolve_db_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("MyVibe");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("myvibe.db")
}

pub fn settings_path() -> PathBuf {
    resolve_db_path().with_file_name("settings.json")
}
