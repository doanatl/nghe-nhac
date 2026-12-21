use crate::models::{LoopMode, Track};

/// Quản lý hàng đợi phát nhạc, Next, Previous, Shuffle và Loop
pub struct PlayQueue {
    tracks: Vec<Track>,
    current_index: Option<usize>,
    shuffle: bool,
    loop_mode: LoopMode,
    shuffle_seed: u64,
}

impl PlayQueue {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            current_index: None,
            shuffle: false,
            loop_mode: LoopMode::None,
            shuffle_seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9E37_79B9_7F4A_7C15) | 1,
        }
    }

    pub fn set_queue(&mut self, tracks: Vec<Track>, start_index: usize) -> Option<Track> {
        self.tracks = tracks;
        if self.tracks.is_empty() {
            self.current_index = None;
            return None;
        }
        let idx = start_index.min(self.tracks.len() - 1);
        self.current_index = Some(idx);
        self.tracks.get(idx).cloned()
    }

    pub fn push(&mut self, track: Track) {
        // Không tự đặt current_index: hàng đợi rỗng + thêm bài chưa có nghĩa là đang phát.
        self.tracks.push(track);
    }

    pub fn set_index(&mut self, idx: Option<usize>) {
        self.current_index = idx.filter(|i| *i < self.tracks.len());
    }

    pub fn list(&self) -> Vec<Track> {
        self.tracks.clone()
    }

    pub fn current(&self) -> Option<Track> {
        self.current_index.and_then(|i| self.tracks.get(i).cloned())
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.shuffle = !self.shuffle;
        self.shuffle
    }

    pub fn loop_mode(&self) -> LoopMode {
        self.loop_mode
    }

    pub fn cycle_loop_mode(&mut self) -> LoopMode {
        self.loop_mode = match self.loop_mode {
            LoopMode::None => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::None,
        };
        self.loop_mode
    }

    pub fn next(&mut self) -> Option<Track> {
        let len = self.tracks.len();
        if len == 0 {
            return None;
        }

        let Some(current) = self.current_index else {
            self.current_index = Some(0);
            return self.tracks.first().cloned();
        };
        let next_idx = if self.loop_mode == LoopMode::One {
            current
        } else if self.shuffle && len > 1 {
            // Pseudo-random nhẹ không cần thêm crate rand
            self.shuffle_seed = self
                .shuffle_seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mut pick = (self.shuffle_seed as usize) % len;
            if pick == current {
                pick = (pick + 1) % len;
            }
            pick
        } else if current + 1 < len {
            current + 1
        } else if self.loop_mode == LoopMode::All {
            0
        } else {
            return None;
        };

        self.current_index = Some(next_idx);
        self.tracks.get(next_idx).cloned()
    }

    /// Bài sẽ phát kế tiếp nếu đoán được (không shuffle, không lặp 1 bài) để tải link trước
    pub fn peek_next(&self) -> Option<Track> {
        if self.shuffle || self.loop_mode == LoopMode::One || self.tracks.is_empty() {
            return None;
        }
        let cur = self.current_index?;
        if cur + 1 < self.tracks.len() {
            self.tracks.get(cur + 1).cloned()
        } else if self.loop_mode == LoopMode::All {
            self.tracks.first().cloned()
        } else {
            None
        }
    }

    pub fn prev(&mut self) -> Option<Track> {
        let len = self.tracks.len();
        if len == 0 {
            return None;
        }

        let current = self.current_index.unwrap_or(0);
        let prev_idx = if current > 0 {
            current - 1
        } else if self.loop_mode == LoopMode::All {
            len - 1
        } else {
            0
        };

        self.current_index = Some(prev_idx);
        self.tracks.get(prev_idx).cloned()
    }
}
