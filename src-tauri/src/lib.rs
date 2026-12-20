mod commands;
mod config;
mod db;
mod error;
mod local_scanner;
mod models;
mod mpv_player;
mod queue;
mod ytdlp;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, RunEvent, WindowEvent};
use tracing::info;

use commands::AppState;
use config::resolve_db_path;
use db::Database;
use mpv_player::MpvPlayer;
use queue::PlayQueue;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init();

    let db_path = resolve_db_path();
    info!(?db_path, "Mở cơ sở dữ liệu SQLite");
    let database = Database::open(&db_path).expect("Không thể khởi tạo cơ sở dữ liệu SQLite");

    let app_state = AppState {
        player: Mutex::new(MpvPlayer::new()),
        queue: Mutex::new(PlayQueue::new()),
        is_playing: Mutex::new(false),
        db: Mutex::new(database),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(|app| {
            // Tạo System Tray để thu nhỏ chơi game nhưng vẫn phát nhạc ngầm
            let show_i = MenuItem::with_id(app, "show", "Mở MyVibe", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Thoát hoàn toàn", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("MyVibe")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            if let Ok(mut player) = state.player.lock() {
                                player.shutdown();
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Khi bấm nút X: ẩn xuống khay hệ thống thay vì tắt nhạc
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::search_ytmusic,
            commands::scan_local_folder,
            commands::play_track_now,
            commands::play_tracks_queue,
            commands::add_to_queue,
            commands::get_queue,
            commands::toggle_pause,
            commands::next_track,
            commands::prev_track,
            commands::set_volume,
            commands::toggle_shuffle,
            commands::cycle_loop_mode,
            commands::get_player_status,
            commands::list_playlists,
            commands::create_playlist,
            commands::delete_playlist,
            commands::add_track_to_playlist,
            commands::remove_track_from_playlist,
        ])
        .build(tauri::generate_context!())
        .expect("Lỗi khi khởi tạo ứng dụng Tauri");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                if let Ok(mut player) = state.player.lock() {
                    player.shutdown();
                }
            }
        }
    });
}
