use std::fs::OpenOptions;
use std::io::Write;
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
}

impl MpvPlayer {
    pub fn new() -> Self {
        Self {
            child: None,
            volume: 80,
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

        // Đợi Named Pipe sẵn sàng (tối đa ~2 giây)
        for _ in 0..20 {
            if OpenOptions::new().write(true).open(MPV_PIPE_NAME).is_ok() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }

        Err(AppError::Mpv("Hết thời gian chờ mpv mở IPC pipe".into()))
    }

    fn send_command(&mut self, command: serde_json::Value) -> AppResult<()> {
        self.ensure_started()?;
        let payload = format!("{command}\n");

        let mut pipe = OpenOptions::new()
            .write(true)
            .open(MPV_PIPE_NAME)
            .map_err(|e| AppError::Mpv(format!("Không kết nối được IPC pipe của mpv: {e}")))?;

        pipe.write_all(payload.as_bytes())
            .map_err(|e| AppError::Mpv(format!("Gửi lệnh tới mpv thất bại: {e}")))?;
        pipe.flush()
            .map_err(|e| AppError::Mpv(format!("Flush lệnh tới mpv thất bại: {e}")))?;

        Ok(())
    }

    pub fn play_url(&mut self, url: &str) -> AppResult<()> {
        self.send_command(json!({ "command": ["loadfile", url, "replace"] }))?;
        self.set_paused(false)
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
