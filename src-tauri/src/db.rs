use std::path::Path;

use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::{Playlist, Track, TrackSource};

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> AppResult<()> {
        self.conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL DEFAULT (strftime('%s','now'))
            );
            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                duration_secs INTEGER,
                source TEXT NOT NULL,
                uri TEXT NOT NULL,
                thumbnail TEXT,
                position INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (playlist_id, track_id),
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS plays (
                track_id TEXT PRIMARY KEY,
                play_count INTEGER NOT NULL DEFAULT 0,
                last_played INTEGER NOT NULL DEFAULT 0,
                track_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS favorites (
                track_id TEXT PRIMARY KEY,
                added_at INTEGER NOT NULL DEFAULT 0,
                track_json TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn record_play(&self, t: &Track) -> AppResult<()> {
        let j = serde_json::to_string(t).unwrap_or_default();
        self.conn.execute(
            "INSERT INTO plays(track_id, play_count, last_played, track_json)
             VALUES(?1, 1, strftime('%s','now'), ?2)
             ON CONFLICT(track_id) DO UPDATE SET play_count = play_count + 1,
               last_played = strftime('%s','now'), track_json = ?2",
            params![t.id, j],
        )?;
        Ok(())
    }

    fn query_tracks(&self, sql: &str, limit: i64) -> AppResult<Vec<Track>> {
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map(params![limit], |r| r.get::<_, String>(0))?;
        let mut v = Vec::new();
        for j in rows.flatten() {
            if let Ok(t) = serde_json::from_str::<Track>(&j) {
                v.push(t);
            }
        }
        Ok(v)
    }

    pub fn list_recent(&self) -> AppResult<Vec<Track>> {
        self.query_tracks("SELECT track_json FROM plays ORDER BY last_played DESC LIMIT ?1", 50)
    }
    pub fn list_most_played(&self) -> AppResult<Vec<Track>> {
        self.query_tracks("SELECT track_json FROM plays ORDER BY play_count DESC, last_played DESC LIMIT ?1", 50)
    }
    pub fn list_favorites(&self) -> AppResult<Vec<Track>> {
        self.query_tracks("SELECT track_json FROM favorites ORDER BY added_at DESC, rowid DESC LIMIT ?1", 2000)
    }
    pub fn favorite_ids(&self) -> AppResult<Vec<String>> {
        let mut st = self.conn.prepare("SELECT track_id FROM favorites")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.flatten().collect())
    }
    /// true = vừa thêm vào yêu thích, false = vừa bỏ
    pub fn toggle_favorite(&self, t: &Track) -> AppResult<bool> {
        let n = self.conn.execute("DELETE FROM favorites WHERE track_id = ?1", params![t.id])?;
        if n > 0 {
            return Ok(false);
        }
        let j = serde_json::to_string(t).unwrap_or_default();
        self.conn.execute(
            "INSERT INTO favorites(track_id, added_at, track_json) VALUES(?1, strftime('%s','now'), ?2)",
            params![t.id, j],
        )?;
        Ok(true)
    }

    pub fn list_playlists(&self) -> AppResult<Vec<Playlist>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM playlists ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut playlists = Vec::new();
        for row in rows {
            let (id, name) = row?;
            let tracks = self.get_tracks_for_playlist(&id)?;
            playlists.push(Playlist { id, name, tracks });
        }
        Ok(playlists)
    }

    fn get_tracks_for_playlist(&self, playlist_id: &str) -> AppResult<Vec<Track>> {
        let mut stmt = self.conn.prepare(
            "SELECT track_id, title, artist, duration_secs, source, uri, thumbnail
             FROM playlist_tracks
             WHERE playlist_id = ?1
             ORDER BY position ASC",
        )?;

        let rows = stmt.query_map(params![playlist_id], |row| {
            let source_str: String = row.get(4)?;
            let source = if source_str == "ytmusic" {
                TrackSource::YtMusic
            } else {
                TrackSource::Local
            };

            Ok(Track {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                duration_secs: row.get::<_, Option<i64>>(3)?.map(|v| v.max(0) as u64),
                source,
                uri: row.get(5)?,
                thumbnail: row.get(6)?,
            })
        })?;

        let mut tracks = Vec::new();
        for row in rows {
            tracks.push(row?);
        }
        Ok(tracks)
    }

    pub fn create_playlist(&self, name: &str) -> AppResult<Playlist> {
        let id = Uuid::new_v4().to_string();
        let trimmed = name.trim();
        self.conn.execute(
            "INSERT INTO playlists (id, name) VALUES (?1, ?2)",
            params![id, trimmed],
        )?;
        Ok(Playlist {
            id,
            name: trimmed.to_string(),
            tracks: vec![],
        })
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(())
    }

    pub fn add_track(&self, playlist_id: &str, track: &Track) -> AppResult<()> {
        let next_pos: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;

        let source_str = match track.source {
            TrackSource::YtMusic => "ytmusic",
            TrackSource::Local => "local",
        };

        self.conn.execute(
            "INSERT OR REPLACE INTO playlist_tracks
             (playlist_id, track_id, title, artist, duration_secs, source, uri, thumbnail, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                playlist_id,
                track.id,
                track.title,
                track.artist,
                track.duration_secs.map(|v| v as i64),
                source_str,
                track.uri,
                track.thumbnail,
                next_pos,
            ],
        )?;
        Ok(())
    }

    pub fn remove_track(&self, playlist_id: &str, track_id: &str) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )?;
        Ok(())
    }
}
