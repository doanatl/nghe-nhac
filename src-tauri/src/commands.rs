use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use tauri::{AppHandle, Manager, State};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::local_scanner;
use crate::models::{PlayerStatus, Playlist, Track, TrackSource};
use crate::mpv_player::MpvPlayer;
use crate::queue::PlayQueue;
use crate::ytdlp;

static AUTOPLAY: AtomicBool = AtomicBool::new(true);

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub cookie_kind: String, // "none" | "firefox" | "file"
    pub cookie_value: String,
    pub autoplay: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { cookie_kind: "none".into(), cookie_value: String::new(), autoplay: true }
    }
}

fn apply_settings(s: &Settings) {
    ytdlp::set_cookies(&s.cookie_kind, &s.cookie_value);
    AUTOPLAY.store(s.autoplay, Ordering::Relaxed);
}

/// Gọi lúc khởi động: nạp settings.json và áp dụng
pub fn init_settings() {
    let s = std::fs::read_to_string(crate::config::settings_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default();
    apply_settings(&s);
}

#[tauri::command]
pub fn get_settings() -> Settings {
    std::fs::read_to_string(crate::config::settings_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn save_app_settings(settings: Settings) -> AppResult<Settings> {
    let json = serde_json::to_string_pretty(&settings)
        .map_err(|e| AppError::InvalidState(format!("Không lưu được cài đặt: {e}")))?;
    std::fs::write(crate::config::settings_path(), json)
        .map_err(|e| AppError::InvalidState(format!("Không ghi được settings.json: {e}")))?;
    apply_settings(&settings);
    Ok(settings)
}

/// kind: "liked" | "watch_later" | "radio" (radio cần seed_id = video id đang nghe)
#[tauri::command]
pub async fn get_feed(kind: String, seed_id: Option<String>) -> AppResult<Vec<Track>> {
    let url = match kind.as_str() {
        "liked" => "https://music.youtube.com/playlist?list=LM".to_string(),
        "watch_later" => "https://www.youtube.com/playlist?list=WL".to_string(),
        "radio" => {
            let id = seed_id.ok_or_else(|| AppError::InvalidState("Hãy phát một bài YT trước".into()))?;
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(AppError::InvalidState("ID bài hát không hợp lệ".into()));
            }
            format!("https://www.youtube.com/watch?v={id}&list=RD{id}")
        }
        _ => return Err(AppError::InvalidState("Loại danh sách không hợp lệ".into())),
    };
    tokio::task::spawn_blocking(move || ytdlp::fetch_playlist_tracks(&url, 40))
        .await
        .map_err(|e| AppError::InvalidState(format!("Lỗi tác vụ nền: {e}")))?
}

/// Mở trang đăng nhập YouTube Music bằng trình duyệt đã chọn (chrome/firefox); lỗi thì dùng trình duyệt mặc định
#[tauri::command]
pub fn open_login_page(browser: String) -> AppResult<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let url = "https://music.youtube.com";
        let name = if browser == "firefox" { "firefox" } else { "chrome" };
        let run = |args: &[&str]| {
            std::process::Command::new("cmd")
                .args(args)
                .creation_flags(0x0800_0000)
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        if !run(&["/C", "start", "", name, url]) && !run(&["/C", "start", "", url]) {
            return Err(AppError::InvalidState("Không mở được trình duyệt".into()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = browser;
        Err(AppError::InvalidState("Chỉ hỗ trợ Windows".into()))
    }
}

/// Thử đọc Bài đã thích để biết cookie có dùng được không
#[tauri::command]
pub async fn check_login() -> AppResult<String> {
    let r = tokio::task::spawn_blocking(|| {
        ytdlp::fetch_playlist_tracks("https://music.youtube.com/playlist?list=LM", 1)
    })
    .await
    .map_err(|e| AppError::InvalidState(format!("Lỗi tác vụ nền: {e}")))?;
    Ok(match r {
        Ok(t) if !t.is_empty() => "✅ Đã đăng nhập: đọc được danh sách Bài đã thích".to_string(),
        Ok(_) => "⚠️ Kết nối được nhưng danh sách trống (chưa đăng nhập hoặc chưa thích bài nào)".to_string(),
        Err(e) => {
            let m = e.to_string();
            let l = m.to_lowercase();
            if l.contains("decrypt") || l.contains("dpapi") || l.contains("cookie database") || l.contains("could not copy") {
                "❌ Không đọc được cookie Chrome (Chrome mã hóa cookie). Hãy đóng hẳn Chrome rồi thử lại, hoặc dùng file cookies.txt.".to_string()
            } else if l.contains("sign in") || l.contains("log in") || l.contains("login") || l.contains("private") || l.contains("does not exist") || l.contains("authentication") {
                "❌ Chưa đăng nhập hoặc cookie đã hết hạn".to_string()
            } else {
                format!("❌ Lỗi: {}", m.chars().take(200).collect::<String>())
            }
        }
    })
}

#[tauri::command]
pub fn get_library(state: State<'_, AppState>, kind: String) -> AppResult<Vec<Track>> {
    let db = lk(&state.db)?;
    match kind.as_str() {
        "favorites" => db.list_favorites(),
        "most_played" => db.list_most_played(),
        "recent" => db.list_recent(),
        _ => Err(AppError::InvalidState("Loại thư viện không hợp lệ".into())),
    }
}

#[tauri::command]
pub fn toggle_favorite(state: State<'_, AppState>, track: Track) -> AppResult<bool> {
    lk(&state.db)?.toggle_favorite(&track)
}

#[tauri::command]
pub fn get_favorite_ids(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    lk(&state.db)?.favorite_ids()
}

/// THỬ NGHIỆM: trang chủ YouTube Music
#[tauri::command]
pub async fn get_home() -> AppResult<Vec<crate::home::HomeSection>> {
    let s = get_settings();
    let tmp = crate::config::settings_path().with_file_name("yt-cookies.tmp.txt");
    let mut tmp_used = false;
    let cookie = match s.cookie_kind.as_str() {
        "file" if !s.cookie_value.trim().is_empty() => Some(s.cookie_value.trim().to_string()),
        "firefox" | "chrome" => {
            let t2 = tmp.clone();
            let ok = tokio::task::spawn_blocking(move || ytdlp::dump_cookies(&t2)).await.unwrap_or(false);
            tmp_used = true;
            ok.then(|| tmp.to_string_lossy().to_string())
        }
        _ => None,
    };
    let r = crate::home::fetch_home(cookie).await;
    if tmp_used {
        let _ = std::fs::remove_file(&tmp); // không giữ file cookie trên đĩa
    }
    r
}

/// Hết hàng đợi: lấy radio (Mix) từ bài đang phát và nối vào hàng đợi. true nếu có bài mới.
fn extend_with_radio(state: &AppState) -> bool {
    let Some(cur) = lk(&state.queue).ok().and_then(|q| q.current()) else { return false };
    if !matches!(cur.source, TrackSource::YtMusic) {
        return false;
    }
    let url = format!("https://www.youtube.com/watch?v={0}&list=RD{0}", cur.id);
    let Ok(tracks) = ytdlp::fetch_playlist_tracks(&url, 25) else { return false };
    let Ok(mut q) = lk(&state.queue) else { return false };
    let existing: std::collections::HashSet<String> = q.list().into_iter().map(|t| t.id).collect();
    let mut added = 0;
    for t in tracks {
        if !existing.contains(&t.id) {
            q.push(t);
            added += 1;
        }
    }
    added > 0
}

pub struct AppState {
    pub player: Mutex<MpvPlayer>,
    pub queue: Mutex<PlayQueue>,
    pub is_playing: Mutex<bool>,
    pub db: Mutex<Database>,
}

fn build_status(state: &AppState) -> AppResult<PlayerStatus> {
    let player = state
        .player
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa player bị lỗi".into()))?;
    let queue = state
        .queue
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
    let is_playing = *state
        .is_playing
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa trạng thái phát bị lỗi".into()))?;

    Ok(PlayerStatus {
        current_track: queue.current(),
        is_playing,
        volume: player.volume(),
        queue_index: queue.current_index(),
        queue_len: queue.len(),
        shuffle: queue.shuffle(),
        loop_mode: queue.loop_mode(),
        position_secs: crate::mpv_player::position_secs(),
        duration_secs: crate::mpv_player::duration_secs(),
    })
}


fn lk<T>(m: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| AppError::InvalidState("Khóa trạng thái bị lỗi".into()))
}

/// Chạy tác vụ nặng (yt-dlp, mpv IPC) ngoài main thread để UI không bị đơ
async fn run_blocking<T, F>(app: AppHandle, f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        f(&state)
    })
    .await
    .map_err(|e| AppError::InvalidState(format!("Lỗi tác vụ nền: {e}")))?
}

/// Chuyển bài kế tiếp. `restore`: nếu phát lỗi thì trả index về như cũ (bấm Next thủ công);
/// khi tự chuyển bài lúc hết bài thì không restore để có thể bỏ qua bài lỗi.
pub fn advance_next(state: &AppState, restore: bool) -> AppResult<()> {
    let old_idx = lk(&state.queue)?.current_index();
    let next = lk(&state.queue)?.next();
    match next {
        Some(track) => {
            if let Err(e) = play_resolved_track(state, &track) {
                if restore {
                    lk(&state.queue)?.set_index(old_idx);
                }
                return Err(e);
            }
        }
        None => {
            if AUTOPLAY.load(Ordering::Relaxed) && extend_with_radio(state) {
                let more = lk(&state.queue)?.next();
                if let Some(track) = more {
                    if let Err(e) = play_resolved_track(state, &track) {
                        if restore {
                            lk(&state.queue)?.set_index(old_idx);
                        }
                        return Err(e);
                    }
                    return Ok(());
                }
            }
            lk(&state.player)?.stop()?;
            *lk(&state.is_playing)? = false;
            crate::media::set_playing(false);
        }
    }
    Ok(())
}

fn resolve_playable_url(track: &Track) -> AppResult<String> {
    match track.source {
        TrackSource::Local => Ok(track.uri.clone()),
        TrackSource::YtMusic => ytdlp::get_audio_stream_url_cached(&track.uri),
    }
}

fn play_resolved_track(state: &AppState, track: &Track) -> AppResult<()> {
    let playable = resolve_playable_url(track)?;
    let mut player = state
        .player
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa player bị lỗi".into()))?;
    player.play_url(&playable)?;
    drop(player);

    let mut is_playing = state
        .is_playing
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa trạng thái phát bị lỗi".into()))?;
    *is_playing = true;
    drop(is_playing);
    crate::media::set_track(track);
    crate::media::set_playing(true);
    if let Ok(db) = state.db.lock() {
        let _ = db.record_play(track);
    }

    // Tải trước link bài kế tiếp ở luồng riêng để chuyển bài gần như tức thì
    if let Ok(q) = state.queue.lock() {
        if let Some(next) = q.peek_next() {
            if next.source == TrackSource::YtMusic {
                std::thread::spawn(move || {
                    let _ = ytdlp::get_audio_stream_url_cached(&next.uri);
                });
            }
        }
    }
    Ok(())
}

/// Frontend gọi khi người dùng rê chuột vào bài hát: tải trước link để bấm Phát là có nhạc ngay
#[tauri::command]
pub fn prefetch_track(track: Track) {
    if track.source == TrackSource::YtMusic {
        std::thread::spawn(move || {
            let _ = ytdlp::get_audio_stream_url_cached(&track.uri);
        });
    }
}

#[tauri::command]
pub async fn search_ytmusic(query: String, limit: Option<usize>) -> AppResult<Vec<Track>> {
    let l = limit.unwrap_or(15);
    tokio::task::spawn_blocking(move || ytdlp::search_ytmusic(&query, l))
        .await
        .map_err(|e| AppError::InvalidState(format!("Lỗi tác vụ tìm kiếm: {e}")))?
}

#[tauri::command]
pub async fn scan_local_folder(folder_path: String) -> AppResult<Vec<Track>> {
    tokio::task::spawn_blocking(move || local_scanner::scan_directory(&folder_path))
        .await
        .map_err(|e| AppError::InvalidState(format!("Lỗi tác vụ quét thư mục: {e}")))?
}

#[tauri::command]
pub async fn play_track_now(app: AppHandle, track: Track) -> AppResult<PlayerStatus> {
    run_blocking(app, move |state| {
        lk(&state.queue)?.set_queue(vec![track.clone()], 0);
        play_resolved_track(state, &track)?;
        build_status(state)
    })
    .await
}

#[tauri::command]
pub async fn play_tracks_queue(
    app: AppHandle,
    tracks: Vec<Track>,
    start_index: usize,
) -> AppResult<PlayerStatus> {
    run_blocking(app, move |state| {
        let old_tracks = lk(&state.queue)?.list();
        let old_idx = lk(&state.queue)?.current_index();
        let selected = lk(&state.queue)?
            .set_queue(tracks, start_index)
            .ok_or_else(|| AppError::NotFound("Danh sách phát trống".into()))?;
        if let Err(e) = play_resolved_track(state, &selected) {
            let mut q = lk(&state.queue)?;
            q.set_queue(old_tracks, old_idx.unwrap_or(0));
            q.set_index(old_idx);
            return Err(e);
        }
        build_status(state)
    })
    .await
}

#[tauri::command]
pub fn add_to_queue(state: State<'_, AppState>, track: Track) -> AppResult<PlayerStatus> {
    {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.push(track);
    }
    build_status(&state)
}

#[tauri::command]
pub fn get_queue(state: State<'_, AppState>) -> AppResult<Vec<Track>> {
    let queue = state
        .queue
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
    Ok(queue.list())
}

#[tauri::command]
pub fn toggle_pause(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    let next_playing = {
        let mut is_playing = state
            .is_playing
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa trạng thái phát bị lỗi".into()))?;
        *is_playing = !*is_playing;
        *is_playing
    };

    let mut player = state
        .player
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa player bị lỗi".into()))?;
    player.set_paused(!next_playing)?;
    drop(player);
    crate::media::set_playing(next_playing);

    build_status(&state)
}

#[tauri::command]
pub async fn next_track(app: AppHandle) -> AppResult<PlayerStatus> {
    run_blocking(app, |state| {
        advance_next(state, true)?;
        build_status(state)
    })
    .await
}

pub fn go_prev(state: &AppState) -> AppResult<()> {
    let old_idx = lk(&state.queue)?.current_index();
    let prev = lk(&state.queue)?.prev();
    if let Some(track) = prev {
        if let Err(e) = play_resolved_track(state, &track) {
            lk(&state.queue)?.set_index(old_idx);
            return Err(e);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn prev_track(app: AppHandle) -> AppResult<PlayerStatus> {
    run_blocking(app, |state| {
        go_prev(state)?;
        build_status(state)
    })
    .await
}

#[tauri::command]
pub fn seek(state: State<'_, AppState>, position_secs: f64) -> AppResult<PlayerStatus> {
    lk(&state.player)?.seek(position_secs.max(0.0))?;
    build_status(&state)
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: u8) -> AppResult<PlayerStatus> {
    {
        let mut player = state
            .player
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa player bị lỗi".into()))?;
        player.set_volume(volume)?;
    }
    build_status(&state)
}

#[tauri::command]
pub fn toggle_shuffle(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.toggle_shuffle();
    }
    build_status(&state)
}

#[tauri::command]
pub fn cycle_loop_mode(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.cycle_loop_mode();
    }
    build_status(&state)
}

#[tauri::command]
pub fn get_player_status(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    build_status(&state)
}

#[tauri::command]
pub fn list_playlists(state: State<'_, AppState>) -> AppResult<Vec<Playlist>> {
    let db = state
        .db
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa database bị lỗi".into()))?;
    db.list_playlists()
}

#[tauri::command]
pub fn create_playlist(state: State<'_, AppState>, name: String) -> AppResult<Playlist> {
    if name.trim().is_empty() {
        return Err(AppError::InvalidState("Tên playlist không được để trống".into()));
    }
    let db = state
        .db
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa database bị lỗi".into()))?;
    db.create_playlist(&name)
}

#[tauri::command]
pub fn delete_playlist(state: State<'_, AppState>, playlist_id: String) -> AppResult<()> {
    let db = state
        .db
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa database bị lỗi".into()))?;
    db.delete_playlist(&playlist_id)
}

#[tauri::command]
pub fn add_track_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track: Track,
) -> AppResult<()> {
    let db = state
        .db
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa database bị lỗi".into()))?;
    db.add_track(&playlist_id, &track)
}

#[tauri::command]
pub fn remove_track_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> AppResult<()> {
    let db = state
        .db
        .lock()
        .map_err(|_| AppError::InvalidState("Khóa database bị lỗi".into()))?;
    db.remove_track(&playlist_id, &track_id)
}
