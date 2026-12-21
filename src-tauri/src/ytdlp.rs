use std::collections::HashMap;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde_json::Value;
use tracing::{info, warn};

use crate::config::resolve_binary;
use crate::error::{AppError, AppResult};
use crate::models::{Track, TrackSource};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

static COOKIES: Mutex<Option<(String, String)>> = Mutex::new(None);

/// kind: "none" | "firefox" | "file" (value = đường dẫn cookies.txt)
pub fn set_cookies(kind: &str, value: &str) {
    if let Ok(mut c) = COOKIES.lock() {
        *c = if kind == "none" { None } else { Some((kind.to_string(), value.to_string())) };
    }
    if let Ok(mut m) = URL_CACHE.get_or_init(Default::default).lock() {
        m.clear();
    }
}

fn ytdlp_command() -> Command {
    let bin = resolve_binary("yt-dlp.exe");
    let mut cmd = Command::new(bin);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(c) = COOKIES.lock() {
        match c.as_ref() {
            Some((k, _)) if k == "firefox" || k == "chrome" => {
                cmd.args(["--cookies-from-browser", k.as_str()]);
            }
            Some((k, v)) if k == "file" && !v.trim().is_empty() => {
                cmd.args(["--cookies", v.trim()]);
            }
            _ => {}
        }
    }
    cmd
}

/// Tìm kiếm nhanh bài hát trên YT Music / YouTube (chỉ lấy metadata, không trích xuất stream)
pub fn search_ytmusic(query: &str, limit: usize) -> AppResult<Vec<Track>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(vec![]);
    }

    let safe_limit = limit.clamp(1, 30);
    let search_expr = format!("ytsearch{safe_limit}:{trimmed}");
    info!(query = trimmed, limit = safe_limit, "Đang tìm kiếm YT Music");

    let output = ytdlp_command()
        .args([
            "--flat-playlist",
            "--dump-json",
            "--no-warnings",
            &search_expr,
        ])
        .output()
        .map_err(|e| AppError::YtDlp(format!("Không thể chạy yt-dlp.exe: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        warn!(error = %stderr, "yt-dlp search thất bại");
        return Err(AppError::YtDlp(if stderr.is_empty() {
            "Lệnh tìm kiếm thất bại".into()
        } else {
            stderr
        }));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut tracks = Vec::new();

    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };

        let Some(id) = v.get("id").and_then(Value::as_str) else {
            continue;
        };
        let title = v
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Không rõ tiêu đề")
            .to_string();
        let artist = v
            .get("uploader")
            .or_else(|| v.get("channel"))
            .and_then(Value::as_str)
            .unwrap_or("Không rõ nghệ sĩ")
            .to_string();
        let duration_secs = v.get("duration").and_then(Value::as_f64).map(|d| d.max(0.0) as u64);
        let thumbnail = v
            .get("thumbnail")
            .and_then(Value::as_str)
            .map(String::from);

        tracks.push(Track {
            id: id.to_string(),
            title,
            artist,
            duration_secs,
            source: TrackSource::YtMusic,
            uri: format!("https://music.youtube.com/watch?v={id}"),
            thumbnail,
        });
    }

    Ok(tracks)
}

/// Lấy URL luồng âm thanh trực tiếp (Opus/M4A) cho 1 bài hát cụ thể
pub fn get_audio_stream_url(video_url: &str) -> AppResult<String> {
    info!(url = video_url, "Đang trích xuất link stream âm thanh");

    let output = ytdlp_command()
        .args([
            "-f",
            "bestaudio/best",
            "--no-playlist",
            "--no-warnings",
            "-g",
            "--",
            video_url,
        ])
        .output()
        .map_err(|e| AppError::YtDlp(format!("Không thể chạy yt-dlp.exe: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::YtDlp(if stderr.is_empty() {
            "Không lấy được luồng âm thanh".into()
        } else {
            stderr
        }));
    }

    let url = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    if url.is_empty() {
        return Err(AppError::YtDlp("yt-dlp trả về link stream rỗng".into()));
    }

    Ok(url)
}

static URL_CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();

/// Như `get_audio_stream_url` nhưng nhớ link 4 giờ (link YouTube hết hạn sau ~6 giờ)
pub fn get_audio_stream_url_cached(video_url: &str) -> AppResult<String> {
    let cache = URL_CACHE.get_or_init(Default::default);
    if let Ok(m) = cache.lock() {
        if let Some((u, t)) = m.get(video_url) {
            if t.elapsed() < Duration::from_secs(4 * 3600) {
                return Ok(u.clone());
            }
        }
    }
    let url = get_audio_stream_url(video_url)?; // không giữ lock khi chạy yt-dlp
    if let Ok(mut m) = cache.lock() {
        if m.len() > 64 {
            m.clear();
        }
        m.insert(video_url.to_string(), (url.clone(), Instant::now()));
    }
    Ok(url)
}

/// Lấy danh sách bài từ playlist/mix (Liked `LM`, Watch Later `WL`, radio `RD<id>`...)
pub fn fetch_playlist_tracks(url: &str, limit: usize) -> AppResult<Vec<Track>> {
    let end = limit.clamp(1, 100).to_string();
    let output = ytdlp_command()
        .args([
            "--flat-playlist", "--dump-json", "--no-warnings", "--yes-playlist",
            "--playlist-end", &end, "--", url,
        ])
        .output()
        .map_err(|e| AppError::YtDlp(format!("Không thể chạy yt-dlp.exe: {e}")))?;
    if !output.status.success() {
        let e = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::YtDlp(if e.is_empty() { "Không lấy được danh sách (có thể cần đăng nhập)".into() } else { e }));
    }
    let mut tracks = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let Some(id) = v.get("id").and_then(Value::as_str) else { continue };
        let title = v.get("title").and_then(Value::as_str).unwrap_or("Không rõ tiêu đề");
        if title.starts_with("[Deleted") || title.starts_with("[Private") {
            continue;
        }
        let artist = v.get("uploader").or_else(|| v.get("channel")).and_then(Value::as_str).unwrap_or("Không rõ nghệ sĩ");
        let duration_secs = v.get("duration").and_then(Value::as_f64).map(|d| d.max(0.0) as u64);
        tracks.push(Track {
            id: id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            duration_secs,
            source: TrackSource::YtMusic,
            uri: format!("https://music.youtube.com/watch?v={id}"),
            thumbnail: None,
        });
    }
    Ok(tracks)
}

/// Nhờ yt-dlp (đã nạp cookie trình duyệt) ghi cookie ra file Netscape để dùng cho InnerTube
pub fn dump_cookies(path: &std::path::Path) -> bool {
    let _ = std::fs::remove_file(path);
    let p = path.to_string_lossy().to_string();
    let _ = ytdlp_command()
        .args([
            "--cookies", p.as_str(), "--simulate", "--flat-playlist", "--playlist-end", "1",
            "--no-warnings", "--", "https://music.youtube.com/playlist?list=LM",
        ])
        .output();
    path.exists()
}
