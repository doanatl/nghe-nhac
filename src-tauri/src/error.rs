use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Lỗi yt-dlp: {0}")]
    YtDlp(String),

    #[error("Lỗi trình phát mpv: {0}")]
    Mpv(String),

    #[error("Lỗi cơ sở dữ liệu: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Lỗi đọc/ghi tệp: {0}")]
    Io(#[from] std::io::Error),

    #[error("Lỗi dữ liệu JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Không tìm thấy: {0}")]
    NotFound(String),

    #[error("Trạng thái không hợp lệ: {0}")]
    InvalidState(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        #[derive(Serialize)]
        struct ErrorPayload<'a> {
            kind: &'a str,
            message: String,
        }

        let kind = match self {
            AppError::YtDlp(_) => "YTDLP_ERROR",
            AppError::Mpv(_) => "MPV_ERROR",
            AppError::Database(_) => "DB_ERROR",
            AppError::Io(_) => "IO_ERROR",
            AppError::Json(_) => "JSON_ERROR",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::InvalidState(_) => "INVALID_STATE",
        };

        ErrorPayload {
            kind,
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;
