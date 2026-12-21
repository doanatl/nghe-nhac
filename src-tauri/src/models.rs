use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TrackSource {
    Local,
    YtMusic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_secs: Option<u64>,
    pub source: TrackSource,
    pub uri: String,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LoopMode {
    None,
    All,
    One,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerStatus {
    pub current_track: Option<Track>,
    pub is_playing: bool,
    pub volume: u8,
    pub queue_index: Option<usize>,
    pub queue_len: usize,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
    pub position_secs: f64,
    pub duration_secs: f64,
}
