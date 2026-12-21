//! Điều khiển media của Windows (nút Prev/Play/Next trên taskbar, màn hình khóa, phím media).
//! Chạy độc lập với cửa sổ nên vẫn hiện khi app bị ẩn/đóng vào tray.
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use crate::models::{Track, TrackSource};

#[derive(Debug, Clone, Copy)]
pub enum Button {
    Play,
    Pause,
    Next,
    Previous,
}

#[allow(dead_code)]
enum Cmd {
    Track { title: String, artist: String, thumb: Option<String> },
    Playing(bool),
}

static TX: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();

fn send(c: Cmd) {
    if let Some(m) = TX.get() {
        if let Ok(tx) = m.lock() {
            let _ = tx.send(c);
        }
    }
}

pub fn set_track(t: &Track) {
    let thumb = if matches!(t.source, TrackSource::YtMusic) {
        Some(format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", t.id))
    } else {
        None
    };
    send(Cmd::Track { title: t.title.clone(), artist: t.artist.clone(), thumb });
}

pub fn set_playing(p: bool) {
    send(Cmd::Playing(p));
}

pub fn init(on_button: Sender<Button>) {
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || imp::run(rx, on_button));
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::HSTRING;
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Media::Playback::MediaPlayer;
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    };
    use windows::Storage::Streams::RandomAccessStreamReference;

    pub fn run(rx: Receiver<Cmd>, on_button: Sender<Button>) {
        if let Err(e) = run_inner(rx, on_button) {
            tracing::warn!(error = %e, "Không khởi tạo được media controls");
        }
    }

    fn run_inner(rx: Receiver<Cmd>, on_button: Sender<Button>) -> windows::core::Result<()> {
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?;
        let smtc = player.SystemMediaTransportControls()?;
        smtc.SetIsEnabled(true)?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsNextEnabled(true)?;
        smtc.SetIsPreviousEnabled(true)?;

        smtc.ButtonPressed(&TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_, args| {
            if let Some(a) = args.as_ref() {
                if let Ok(b) = a.Button() {
                    let btn = if b == SystemMediaTransportControlsButton::Play {
                        Some(Button::Play)
                    } else if b == SystemMediaTransportControlsButton::Pause {
                        Some(Button::Pause)
                    } else if b == SystemMediaTransportControlsButton::Next {
                        Some(Button::Next)
                    } else if b == SystemMediaTransportControlsButton::Previous {
                        Some(Button::Previous)
                    } else {
                        None
                    };
                    if let Some(btn) = btn {
                        let _ = on_button.send(btn);
                    }
                }
            }
            Ok(())
        }))?;

        for cmd in rx {
            match cmd {
                Cmd::Playing(p) => {
                    smtc.SetPlaybackStatus(if p {
                        MediaPlaybackStatus::Playing
                    } else {
                        MediaPlaybackStatus::Paused
                    })?;
                }
                Cmd::Track { title, artist, thumb } => {
                    let u = smtc.DisplayUpdater()?;
                    u.SetType(MediaPlaybackType::Music)?;
                    let m = u.MusicProperties()?;
                    m.SetTitle(&HSTRING::from(title))?;
                    m.SetArtist(&HSTRING::from(artist))?;
                    if let Some(t) = thumb {
                        if let Ok(uri) = Uri::CreateUri(&HSTRING::from(t)) {
                            if let Ok(r) = RandomAccessStreamReference::CreateFromUri(&uri) {
                                let _ = u.SetThumbnail(&r);
                            }
                        }
                    }
                    u.Update()?;
                }
            }
        }
        drop(player);
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn run(rx: Receiver<Cmd>, _on_button: Sender<Button>) {
        for _ in rx {}
    }
}
