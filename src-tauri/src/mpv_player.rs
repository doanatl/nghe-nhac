use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde_json::json;
use tracing::{info, warn};

use crate::config::{resolve_binary, MPV_PIPE_NAME};
use crate::error::{AppError, AppResult};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Bộ điều khiển duy nhất 1 tiến trình mpv chạy ngầm (chỉ âm thanh, giao tiếp qua Named Pipe)
pub struct MpvPlayer {
    child: Option<Child>,
    volume: u8,
    eof_tx: Sender<()>,
}

/// Luồng đọc sự kiện từ mpv; gửi tín hiệu khi 1 bài phát hết (end-file / eof)
static POS_MS: AtomicU64 = AtomicU64::new(0);
static DUR_MS: AtomicU64 = AtomicU64::new(0);

pub fn position_secs() -> f64 {
    POS_MS.load(Ordering::Relaxed) as f64 / 1000.0
}
pub fn duration_secs() -> f64 {
    DUR_MS.load(Ordering::Relaxed) as f64 / 1000.0
}
fn reset_progress() {
    POS_MS.store(0, Ordering::Relaxed);
    DUR_MS.store(0, Ordering::Relaxed);
}
/// Lấy số trong `"data":123.4}`; null/thiếu -> None
fn parse_data(line: &str) -> Option<f64> {
    let i = line.find("\"data\":")? + 7;
    let rest = &line[i..];
    let end = rest.find(|c| c == ',' || c == '}').unwrap_or(rest.len());
    rest[..end].trim().parse::<f64>().ok()
}

fn spawn_event_reader(tx: Sender<()>) {
    thread::spawn(move || {
        let mut file = None;
        for _ in 0..60 {
            if let Ok(f) = OpenOptions::new().read(true).write(true).open(MPV_PIPE_NAME) {
                file = Some(f);
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let Some(f) = file else { return };
        if let Ok(mut w) = f.try_clone() {
            let _ = w.write_all(
                b"{\"command\":[\"observe_property\",1,\"time-pos\"]}\n{\"command\":[\"observe_property\",2,\"duration\"]}\n",
            );
        }
        for line in BufReader::new(f).lines() {
            let Ok(line) = line else { break };
            if line.contains("\"event\":\"property-change\"") {
                let ms = (parse_data(&line).unwrap_or(0.0) * 1000.0) as u64;
                if line.contains("\"name\":\"time-pos\"") {
                    POS_MS.store(ms, Ordering::Relaxed);
                } else if line.contains("\"name\":\"duration\"") {
                    DUR_MS.store(ms, Ordering::Relaxed);
                }
                continue;
            }
            if line.contains("\"event\":\"end-file\"") && line.contains("\"reason\":\"eof\"") {
                let _ = tx.send(());
            }
        }
    });
}

impl MpvPlayer {
    pub fn new(eof_tx: Sender<()>) -> Self {
        Self {
            child: None,
            volume: 80,
            eof_tx,
        }
    }

    fn is_running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                Ok(Some(_)) | Err(_) => self.child = None,
            }
        }
        false
    }

    pub fn ensure_started(&mut self) -> AppResult<()> {
        if self.is_running() {
            return Ok(());
        }

        let bin = resolve_binary("mpv.exe");
        info!(?bin, pipe = MPV_PIPE_NAME, "Khởi động tiến trình mpv chạy ngầm");

        let mut cmd = Command::new(bin);
        cmd.args([
            "--idle=yes",
            "--no-video",
            "--no-terminal",
            "--force-window=no",
            "--ytdl=no",
            "--audio-display=no",
            &format!("--volume={}", self.volume),
            &format!("--input-ipc-server={MPV_PIPE_NAME}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| AppError::Mpv(format!("Không thể khởi chạy mpv.exe: {e}")))?;
        self.child = Some(child);

        // Chờ một chút để mpv khởi tạo pipe, tránh mở rồi đóng gấp ngay lập tức gây lỗi 231
        thread::sleep(Duration::from_millis(250));
        spawn_event_reader(self.eof_tx.clone());
        Ok(())
    }

    fn send_command(&mut self, command: serde_json::Value) -> AppResult<()> {
        self.ensure_started()?;
        let payload = format!("{command}\n");

        // Thử kết nối lại tối đa 25 lần (~1.25 giây) nếu pipe đang bận (os error 231) hoặc chưa sẵn sàng (os error 2)
        let mut last_err = String::new();
        for _ in 0..25 {
            match OpenOptions::new().write(true).open(MPV_PIPE_NAME) {
                Ok(mut pipe) => {
                    pipe.write_all(payload.as_bytes())
                        .map_err(|e| AppError::Mpv(format!("Gửi lệnh tới mpv thất bại: {e}")))?;
                    pipe.flush()
                        .map_err(|e| AppError::Mpv(format!("Flush lệnh tới mpv thất bại: {e}")))?;
                    return Ok(());
                }
                Err(e) => {
                    let code = e.raw_os_error();
                    if code == Some(231) || code == Some(2) {
                        last_err = e.to_string();
                        thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                    return Err(AppError::Mpv(format!(
                        "Không kết nối được IPC pipe của mpv: {e}"
                    )));
                }
            }
        }

        Err(AppError::Mpv(format!(
            "Không kết nối được IPC pipe của mpv sau nhiều lần thử: {last_err}"
        )))
    }

    pub fn play_url(&mut self, url: &str) -> AppResult<()> {
        reset_progress();
        self.send_command(json!({ "command": ["loadfile", url, "replace"] }))?;
        self.set_paused(false)
    }

    pub fn seek(&mut self, secs: f64) -> AppResult<()> {
        self.send_command(json!({ "command": ["seek", secs, "absolute"] }))
    }

    pub fn set_paused(&mut self, paused: bool) -> AppResult<()> {
        self.send_command(json!({ "command": ["set_property", "pause", paused] }))
    }

    pub fn set_volume(&mut self, volume: u8) -> AppResult<()> {
        let clamped = volume.min(100);
        self.volume = clamped;
        if self.is_running() {
            self.send_command(json!({ "command": ["set_property", "volume", clamped] }))?;
        }
        Ok(())
    }

    pub fn volume(&self) -> u8 {
        self.volume
    }

    pub fn stop(&mut self) -> AppResult<()> {
        if self.is_running() {
            let _ = self.send_command(json!({ "command": ["stop"] }));
        }
        Ok(())
    }

    /// Đóng sạch tiến trình mpv, tránh chạy ngầm (zombie process) sau khi tắt app
    pub fn shutdown(&mut self) {
        if let Some(mut child) = self.child.take() {
            info!("Đang tắt tiến trình mpv...");
            if let Ok(mut pipe) = OpenOptions::new().write(true).open(MPV_PIPE_NAME) {
                let _ = pipe.write_all(b"{\"command\":[\"quit\"]}\n");
                let _ = pipe.flush();
            }
            thread::sleep(Duration::from_millis(120));
            if let Ok(None) = child.try_wait() {
                if let Err(e) = child.kill() {
                    warn!(error = %e, "Không thể kill tiến trình mpv");
                }
            }
            let _ = child.wait();
        }
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
