use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;

use crate::error::{AppError, AppResult};
use crate::models::{Track, TrackSource};

const ALLOWED_EXTS: &[&str] = &["mp3", "flac", "wav", "m4a", "ogg", "opus", "aac"];

/// Quét thư mục nhạc offline trên máy tính và đọc metadata (tên bài, ca sĩ, thời lượng)
pub fn scan_directory(folder_path: &str) -> AppResult<Vec<Track>> {
    let root = Path::new(folder_path);
    if !root.exists() || !root.is_dir() {
        return Err(AppError::NotFound(format!(
            "Thư mục không tồn tại: {folder_path}"
        )));
    }

    let mut tracks = Vec::new();
    collect_recursive(root, &mut tracks)?;
    tracks.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(tracks)
}

fn collect_recursive(dir: &Path, out: &mut Vec<Track>) -> AppResult<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        // Bỏ qua symlink/junction để tránh đệ quy vô hạn
        if entry.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        if path.is_dir() {
            let _ = collect_recursive(&path, out);
            continue;
        }

        let ext_ok = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| ALLOWED_EXTS.contains(&e.to_lowercase().as_str()))
            .unwrap_or(false);

        if !ext_ok {
            continue;
        }

        let fallback_title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Không rõ tên")
            .to_string();

        let mut title = fallback_title;
        let mut artist = "Nhạc máy tính".to_string();
        let mut duration_secs = None;

        if let Ok(tagged) = Probe::open(&path).and_then(|p| p.read()) {
            duration_secs = Some(tagged.properties().duration().as_secs());
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(t) = tag.title() {
                    if !t.trim().is_empty() {
                        title = t.to_string();
                    }
                }
                if let Some(a) = tag.artist() {
                    if !a.trim().is_empty() {
                        artist = a.to_string();
                    }
                }
            }
        }

        out.push(Track {
            id: {
                // ID ổn định theo đường dẫn: quét nhiều lần không bị trùng trong playlist
                let mut h = DefaultHasher::new();
                path.to_string_lossy().hash(&mut h);
                format!("local-{:016x}", h.finish())
            },
            title,
            artist,
            duration_secs,
            source: TrackSource::Local,
            uri: path.to_string_lossy().to_string(),
            thumbnail: None,
        });
    }
    Ok(())
}
