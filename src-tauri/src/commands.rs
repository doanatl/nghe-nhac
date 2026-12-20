use std::sync::Mutex;

use tauri::State;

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
    })
}

fn resolve_playable_url(track: &Track) -> AppResult<String> {
    match track.source {
        TrackSource::Local => Ok(track.uri.clone()),
        TrackSource::YtMusic => ytdlp::get_audio_stream_url(&track.uri),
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
    Ok(())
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
pub fn play_track_now(state: State<'_, AppState>, track: Track) -> AppResult<PlayerStatus> {
    {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.set_queue(vec![track.clone()], 0);
    }
    play_resolved_track(&state, &track)?;
    build_status(&state)
}

#[tauri::command]
pub fn play_tracks_queue(
    state: State<'_, AppState>,
    tracks: Vec<Track>,
    start_index: usize,
) -> AppResult<PlayerStatus> {
    let selected = {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.set_queue(tracks, start_index)
    }
    .ok_or_else(|| AppError::NotFound("Danh sách phát trống".into()))?;

    play_resolved_track(&state, &selected)?;
    build_status(&state)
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

    build_status(&state)
}

#[tauri::command]
pub fn next_track(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    let next = {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.next()
    };

    if let Some(track) = next {
        play_resolved_track(&state, &track)?;
    } else {
        let mut player = state
            .player
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa player bị lỗi".into()))?;
        player.stop()?;
        drop(player);
        let mut is_playing = state
            .is_playing
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa trạng thái phát bị lỗi".into()))?;
        *is_playing = false;
    }

    build_status(&state)
}

#[tauri::command]
pub fn prev_track(state: State<'_, AppState>) -> AppResult<PlayerStatus> {
    let prev = {
        let mut queue = state
            .queue
            .lock()
            .map_err(|_| AppError::InvalidState("Khóa queue bị lỗi".into()))?;
        queue.prev()
    };

    if let Some(track) = prev {
        play_resolved_track(&state, &track)?;
    }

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
