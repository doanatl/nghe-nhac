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
            ",
        )?;
        Ok(())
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
