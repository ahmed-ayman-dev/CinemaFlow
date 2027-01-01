use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("LOCALAPPDATA environment variable is not available")]
    MissingLocalAppData,
    #[error("Failed to create database directory '{path}': {source}")]
    CreateDir {
        path: String,
        source: std::io::Error,
    },
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Database lock poisoned")]
    LockPoisoned,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WatchHistoryEntry {
    pub path_hash: String,
    pub file_path: String,
    pub title: String,
    pub last_pos_sec: f64,
    pub duration_sec: f64,
    pub last_speed: f64,
    pub subtitle_track: Option<i64>,
    pub audio_track: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkEntry {
    pub id: i64,
    pub path_hash: String,
    pub timestamp_sec: f64,
    pub label: String,
    pub created_at: i64,
}

pub struct Database {
    conn: Mutex<Connection>,
    path: PathBuf,
    journal_mode: String,
}

impl Database {
    /// Resolve the default CinemaFlow database path: `%LOCALAPPDATA%\CinemaFlow\cinemaflow.db`.
    pub fn default_path() -> Result<PathBuf, DbError> {
        let local_app_data =
            std::env::var_os("LOCALAPPDATA").ok_or(DbError::MissingLocalAppData)?;
        Ok(PathBuf::from(local_app_data)
            .join("CinemaFlow")
            .join("cinemaflow.db"))
    }

    pub fn open_default() -> Result<Self, DbError> {
        let path = Self::default_path()?;
        Self::open_at(&path)
    }

    pub fn open_at(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|source| DbError::CreateDir {
                    path: parent.display().to_string(),
                    source,
                })?;
            }
        }

        let conn = Connection::open(path)?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let journal_mode: String =
            conn.query_row("PRAGMA journal_mode=WAL;", [], |row| row.get(0))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let db = Self {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
            journal_mode: journal_mode.to_ascii_lowercase(),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS watch_history (
                path_hash TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                title TEXT NOT NULL,
                last_pos_sec REAL NOT NULL DEFAULT 0.0,
                duration_sec REAL NOT NULL DEFAULT 0.0,
                last_speed REAL NOT NULL DEFAULT 1.0,
                subtitle_track INTEGER,
                audio_track INTEGER,
                updated_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_watch_history_updated_at
                ON watch_history(updated_at DESC);

            CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path_hash TEXT NOT NULL,
                timestamp_sec REAL NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                FOREIGN KEY (path_hash) REFERENCES watch_history(path_hash) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_bookmarks_path_hash
                ON bookmarks(path_hash);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn journal_mode(&self) -> &str {
        &self.journal_mode
    }

    pub fn upsert_progress(&self, entry: &WatchHistoryEntry) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "
            INSERT INTO watch_history (
                path_hash, file_path, title, last_pos_sec, duration_sec,
                last_speed, subtitle_track, audio_track, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(path_hash) DO UPDATE SET
                file_path = excluded.file_path,
                title = excluded.title,
                last_pos_sec = excluded.last_pos_sec,
                duration_sec = excluded.duration_sec,
                last_speed = excluded.last_speed,
                subtitle_track = excluded.subtitle_track,
                audio_track = excluded.audio_track,
                updated_at = excluded.updated_at
            ",
            params![
                entry.path_hash,
                entry.file_path,
                entry.title,
                entry.last_pos_sec.max(0.0),
                entry.duration_sec.max(0.0),
                entry.last_speed.clamp(0.25, 8.0),
                entry.subtitle_track,
                entry.audio_track,
                entry.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_history_entry(&self, path_hash: &str) -> Result<Option<WatchHistoryEntry>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let entry = conn
            .query_row(
                "
                SELECT path_hash, file_path, title, last_pos_sec, duration_sec,
                       last_speed, subtitle_track, audio_track, updated_at
                FROM watch_history
                WHERE path_hash = ?1
                ",
                params![path_hash],
                row_to_history,
            )
            .optional()?;
        Ok(entry)
    }

    pub fn get_history(&self, limit: usize) -> Result<Vec<WatchHistoryEntry>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "
            SELECT path_hash, file_path, title, last_pos_sec, duration_sec,
                   last_speed, subtitle_track, audio_track, updated_at
            FROM watch_history
            ORDER BY updated_at DESC
            LIMIT ?1
            ",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 500) as i64], row_to_history)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_history_entry(&self, path_hash: &str) -> Result<bool, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let affected = conn.execute(
            "DELETE FROM watch_history WHERE path_hash = ?1",
            params![path_hash],
        )?;
        Ok(affected > 0)
    }

    pub fn add_bookmark(
        &self,
        path_hash: &str,
        timestamp_sec: f64,
        label: &str,
    ) -> Result<BookmarkEntry, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let created_at = unix_timestamp_secs();
        let ts = timestamp_sec.max(0.0);
        conn.execute(
            "
            INSERT INTO bookmarks (path_hash, timestamp_sec, label, created_at)
            VALUES (?1, ?2, ?3, ?4)
            ",
            params![path_hash, ts, label, created_at],
        )?;
        let id = conn.last_insert_rowid();
        Ok(BookmarkEntry {
            id,
            path_hash: path_hash.to_string(),
            timestamp_sec: ts,
            label: label.to_string(),
            created_at,
        })
    }

    pub fn list_bookmarks(&self, path_hash: &str) -> Result<Vec<BookmarkEntry>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "
            SELECT id, path_hash, timestamp_sec, label, created_at
            FROM bookmarks
            WHERE path_hash = ?1
            ORDER BY timestamp_sec ASC
            ",
        )?;
        let rows = stmt.query_map(params![path_hash], |row| {
            Ok(BookmarkEntry {
                id: row.get(0)?,
                path_hash: row.get(1)?,
                timestamp_sec: row.get(2)?,
                label: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<bool, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let affected = conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "
            INSERT INTO settings (key, value) VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value
            ",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::LockPoisoned)?;
        let val = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }
}

fn row_to_history(row: &rusqlite::Row<'_>) -> rusqlite::Result<WatchHistoryEntry> {
    Ok(WatchHistoryEntry {
        path_hash: row.get(0)?,
        file_path: row.get(1)?,
        title: row.get(2)?,
        last_pos_sec: row.get(3)?,
        duration_sec: row.get(4)?,
        last_speed: row.get(5)?,
        subtitle_track: row.get(6)?,
        audio_track: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

/// Deterministic SHA-256 hex digest of a canonical media path.
/// Lowercased on Windows so case-equivalent paths map to the same history entry.
pub fn compute_path_hash(canonical_path: &str) -> String {
    let normalized = if cfg!(windows) {
        canonical_path.to_lowercase()
    } else {
        canonical_path.to_string()
    };
    let digest = Sha256::digest(normalized.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn unix_timestamp_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_db_path(label: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        std::env::temp_dir()
            .join(format!("cinemaflow_test_{pid}_{id}_{label}"))
            .join("cinemaflow.db")
    }

    fn cleanup_temp_db(path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn opens_in_wal_mode_and_persists_crud() {
        let path = temp_db_path("wal_crud");
        let _ = std::fs::remove_file(&path);

        let db = Database::open_at(&path).expect("open db");
        assert_eq!(db.journal_mode(), "wal");

        let hash = compute_path_hash(r"C:\Videos\Movie.mkv");
        let entry = WatchHistoryEntry {
            path_hash: hash.clone(),
            file_path: r"C:\Videos\Movie.mkv".to_string(),
            title: "Movie.mkv".to_string(),
            last_pos_sec: 123.5,
            duration_sec: 3600.0,
            last_speed: 1.25,
            subtitle_track: Some(1),
            audio_track: Some(2),
            updated_at: 1_700_000_000,
        };
        db.upsert_progress(&entry).expect("insert history");

        // Update existing entry via ON CONFLICT
        let mut updated = entry.clone();
        updated.last_pos_sec = 456.75;
        updated.updated_at = 1_700_000_050;
        db.upsert_progress(&updated).expect("update history");

        let fetched = db
            .get_history_entry(&hash)
            .expect("get entry")
            .expect("entry present");
        assert_eq!(fetched.last_pos_sec, 456.75);
        assert_eq!(fetched.last_speed, 1.25);
        assert_eq!(fetched.subtitle_track, Some(1));
        assert_eq!(fetched.audio_track, Some(2));

        let list = db.get_history(10).expect("list history");
        assert_eq!(list.len(), 1);

        // Bookmarks CRUD
        let b1 = db
            .add_bookmark(&hash, 60.0, "Intro end")
            .expect("add bookmark 1");
        let b2 = db
            .add_bookmark(&hash, 12.0, "Cold open")
            .expect("add bookmark 2");
        let bookmarks = db.list_bookmarks(&hash).expect("list bookmarks");
        assert_eq!(bookmarks.len(), 2);
        assert_eq!(bookmarks[0].id, b2.id); // sorted by timestamp_sec ASC
        assert_eq!(bookmarks[1].id, b1.id);
        assert!(db.delete_bookmark(b2.id).expect("delete bookmark"));
        assert_eq!(db.list_bookmarks(&hash).expect("list after delete").len(), 1);

        // Settings CRUD
        assert_eq!(db.get_setting("volume").expect("get missing"), None);
        db.set_setting("volume", "85").expect("set volume");
        assert_eq!(
            db.get_setting("volume").expect("get volume"),
            Some("85".to_string())
        );
        db.set_setting("volume", "70").expect("update volume");
        assert_eq!(
            db.get_setting("volume").expect("get updated"),
            Some("70".to_string())
        );

        // Reopen DB to verify persistence across sessions
        drop(db);
        let db2 = Database::open_at(&path).expect("reopen db");
        assert_eq!(db2.journal_mode(), "wal");
        assert_eq!(
            db2.get_setting("volume").expect("persisted setting"),
            Some("70".to_string())
        );
        assert_eq!(
            db2.get_history_entry(&hash)
                .expect("persisted history")
                .unwrap()
                .last_pos_sec,
            456.75
        );

        // FK cascade delete removes bookmarks tied to watch_history entry
        assert!(db2.delete_history_entry(&hash).expect("delete history"));
        assert!(db2.list_bookmarks(&hash).expect("cascaded bookmarks").is_empty());

        drop(db2);
        cleanup_temp_db(&path);
    }

    #[test]
    fn path_hash_is_case_insensitive_on_windows() {
        let a = compute_path_hash(r"C:\Media\Sample.MP4");
        let b = compute_path_hash(r"c:\media\sample.mp4");
        assert_eq!(a.len(), 64);
        if cfg!(windows) {
            assert_eq!(a, b);
        }
    }
}
