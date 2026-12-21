use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, Manager, State};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::local_scanner;
use crate::models::{PlayerStatus, Playlist, Track, TrackSource};
use crate::mpv_player::MpvPlayer;
use crate::queue::PlayQueue;
use crate::ytdlp;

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
