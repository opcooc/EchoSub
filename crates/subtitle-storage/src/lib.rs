//! SQLite storage for EchoSub (design-ui §12 / §14.12).
//!
//! - `rusqlite` (bundled SQLite) with `WAL` + `synchronous=NORMAL` for file
//!   databases, foreign keys ON, single connection behind a `Mutex`.
//! - Schema mirrors design-ui §12.2: `sessions`, `subtitles`, `settings`,
//!   `models`, `providers`, `terms`, plus the external-content `subtitles_fts`
//!   FTS5 table kept in sync by `AFTER INSERT/UPDATE/DELETE` triggers.
//!   `models` and `providers` carry a few extra columns required by the
//!   `ModelInfo` / `ProviderConfig` IPC structs (name, state, progress, ...).
//! - Migrations use `PRAGMA user_version` ([`SCHEMA_VERSION`] = 1).
//! - Crash recovery at open: open sessions are closed (`ended_at` set to the
//!   last subtitle timestamp) and their unfinished (`is_final = 0`) rows are
//!   dropped (design-ui §12.4).
//! - Subtitles are keyed per `(session_id, utterance_id, speaker)`:
//!   partial revisions UPDATE the open row, the final revision flips
//!   `is_final = 1`, and finalized rows are never modified again.
//!
//! All fallible methods return [`subtitle_protocol::ApiError`].

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use chrono::{Local, TimeZone};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use subtitle_protocol::{
    ApiError, AppSettings, HistoryPage, HistoryQuery, ModelInfo, ProviderConfig, Speaker, Subtitle,
    SubtitleRecord, Term,
};

pub mod batch;
pub mod export;

pub use batch::{SubtitleWriteBuffer, DEFAULT_FLUSH_BATCH_SIZE, DEFAULT_FLUSH_INTERVAL_MS};
pub use export::{format_clock, format_srt_timecode, render_export, ExportFormat};

/// Current schema version (`PRAGMA user_version`).
pub const SCHEMA_VERSION: u32 = 1;
/// `settings` table key holding the JSON-encoded [`AppSettings`].
pub const SETTINGS_KEY: &str = "app_settings";
/// Default page size for [`Storage::list_history`].
pub const DEFAULT_HISTORY_LIMIT: u32 = 50;
/// Maximum page size for [`Storage::list_history`].
pub const MAX_HISTORY_LIMIT: u32 = 500;

/// Current unix time in milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A row of the `sessions` table (one meeting / listening run).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub title: Option<String>,
    /// `"local:hy-mt3-q4"` | `"cloud:openai"` ...
    pub engine: Option<String>,
    pub model_id: Option<String>,
    pub target_lang: String,
    /// `"output:zoom"` | `"mic"` | `"capture"` ...
    pub audio_source: Option<String>,
}

// ---------------------------------------------------------------------------
// Schema & migrations
// ---------------------------------------------------------------------------

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  started_at    INTEGER NOT NULL,
  ended_at      INTEGER,
  title         TEXT,
  engine        TEXT,
  model_id      TEXT,
  target_lang   TEXT NOT NULL,
  audio_source  TEXT
);

CREATE TABLE IF NOT EXISTS subtitles (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id      INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  utterance_id    INTEGER NOT NULL,
  speaker         TEXT NOT NULL,
  source_text     TEXT,
  translated_text TEXT NOT NULL,
  is_final        INTEGER NOT NULL DEFAULT 0,
  lang            TEXT,
  lcp             REAL,
  latency_ms      INTEGER,
  created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_subtitles_session ON subtitles(session_id, utterance_id);
CREATE INDEX IF NOT EXISTS idx_subtitles_time ON subtitles(created_at);
CREATE INDEX IF NOT EXISTS idx_subtitles_speaker ON subtitles(session_id, utterance_id, speaker);

CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at INTEGER
);

CREATE TABLE IF NOT EXISTS models (
  id            TEXT PRIMARY KEY,
  kind          TEXT NOT NULL,
  path          TEXT NOT NULL,
  size_bytes    INTEGER,
  sha256        TEXT,
  downloaded_at INTEGER,
  is_active     INTEGER DEFAULT 0,
  name          TEXT,
  state         TEXT NOT NULL DEFAULT 'downloaded',
  progress      REAL NOT NULL DEFAULT 1.0,
  quantization  TEXT,
  description   TEXT,
  speed         REAL,
  updated_at    INTEGER
);

CREATE TABLE IF NOT EXISTS providers (
  id          TEXT PRIMARY KEY,
  base_url    TEXT NOT NULL,
  model       TEXT,
  key_ref     TEXT NOT NULL,
  is_active   INTEGER DEFAULT 0,
  name        TEXT,
  has_key     INTEGER DEFAULT 0,
  models      TEXT,
  updated_at  INTEGER
);

CREATE TABLE IF NOT EXISTS terms (
  id  INTEGER PRIMARY KEY,
  src TEXT NOT NULL,
  dst TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS subtitles_fts USING fts5(
  source_text, translated_text, content='subtitles', content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS subtitles_ai AFTER INSERT ON subtitles BEGIN
  INSERT INTO subtitles_fts(rowid, source_text, translated_text)
  VALUES (new.id, COALESCE(new.source_text, ''), COALESCE(new.translated_text, ''));
END;

CREATE TRIGGER IF NOT EXISTS subtitles_ad AFTER DELETE ON subtitles BEGIN
  INSERT INTO subtitles_fts(subtitles_fts, rowid, source_text, translated_text)
  VALUES ('delete', old.id, COALESCE(old.source_text, ''), COALESCE(old.translated_text, ''));
END;

CREATE TRIGGER IF NOT EXISTS subtitles_au AFTER UPDATE ON subtitles BEGIN
  INSERT INTO subtitles_fts(subtitles_fts, rowid, source_text, translated_text)
  VALUES ('delete', old.id, COALESCE(old.source_text, ''), COALESCE(old.translated_text, ''));
  INSERT INTO subtitles_fts(rowid, source_text, translated_text)
  VALUES (new.id, COALESCE(new.source_text, ''), COALESCE(new.translated_text, ''));
END;
"#;

/// Ordered migrations; index `i` upgrades `user_version` from `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[MIGRATION_V1];

fn db_err(err: rusqlite::Error) -> ApiError {
    ApiError::Io(format!("storage: {err}"))
}

fn configure_connection(conn: &Connection) -> Result<(), ApiError> {
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(db_err)?;
    conn.pragma_update(None, "busy_timeout", 5_000)
        .map_err(db_err)?;
    // WAL + NORMAL for file databases. In-memory databases answer "memory"
    // for journal_mode; the result is intentionally ignored.
    let _ =
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0));
    let _ = conn.pragma_update(None, "synchronous", "NORMAL");
    Ok(())
}

fn migrate(conn: &mut Connection) -> Result<u32, ApiError> {
    let mut version: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_err)?;
    while (version as usize) < MIGRATIONS.len() {
        let next = version + 1;
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute_batch(MIGRATIONS[version as usize])
            .map_err(|e| ApiError::Io(format!("storage migration v{next} failed: {e}")))?;
        tx.pragma_update(None, "user_version", next as i64)
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        version = next;
    }
    Ok(version)
}

// ---------------------------------------------------------------------------
// Row helpers
// ---------------------------------------------------------------------------

const SUBTITLE_COLS: &str = "id, session_id, utterance_id, speaker, source_text, \
                             translated_text, is_final, lang, lcp, latency_ms, created_at";
const MODEL_COLS: &str = "id, kind, name, size_bytes, state, progress, path, sha256, \
                          is_active, quantization, description, speed";
const PROVIDER_COLS: &str = "id, name, base_url, model, key_ref, is_active, has_key, models";

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<SubtitleRecord> {
    let speaker_str: String = row.get(3)?;
    let lcp: Option<f64> = row.get(8)?;
    Ok(SubtitleRecord {
        id: row.get(0)?,
        session_id: row.get(1)?,
        utterance_id: row.get::<_, i64>(2)?.max(0) as u64,
        // Rows are only ever written with Speaker::as_str(); fall back safely.
        speaker: Speaker::parse(&speaker_str).unwrap_or(Speaker::Their),
        source_text: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
        translated_text: row.get(5)?,
        is_final: row.get::<_, i64>(6)? != 0,
        lang: row.get(7)?,
        lcp: lcp.map(|v| v as f32),
        latency_ms: row.get(9)?,
        created_at: row.get(10)?,
    })
}

fn row_to_session(row: &Row<'_>) -> rusqlite::Result<SessionRecord> {
    Ok(SessionRecord {
        id: row.get(0)?,
        started_at: row.get(1)?,
        ended_at: row.get(2)?,
        title: row.get(3)?,
        engine: row.get(4)?,
        model_id: row.get(5)?,
        target_lang: row.get(6)?,
        audio_source: row.get(7)?,
    })
}

fn row_to_model(row: &Row<'_>) -> rusqlite::Result<ModelInfo> {
    let id: String = row.get(0)?;
    let name: Option<String> = row.get(2)?;
    let size: Option<i64> = row.get(3)?;
    let state: Option<String> = row.get(4)?;
    let progress: Option<f64> = row.get(5)?;
    let path: Option<String> = row.get(6)?;
    let is_active: Option<i64> = row.get(8)?;
    Ok(ModelInfo {
        id: id.clone(),
        kind: row.get(1)?,
        name: name.filter(|s| !s.is_empty()).unwrap_or(id),
        size_bytes: size.unwrap_or(0).max(0) as u64,
        state: state
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "downloaded".into()),
        progress: progress.unwrap_or(1.0) as f32,
        path: path.filter(|s| !s.is_empty()),
        sha256: row.get(7)?,
        is_active: is_active.unwrap_or(0) != 0,
        quantization: row.get(9)?,
        description: row.get(10)?,
        speed: row.get(11)?,
    })
}

fn row_to_provider(row: &Row<'_>) -> rusqlite::Result<ProviderConfig> {
    let id: String = row.get(0)?;
    let name: Option<String> = row.get(1)?;
    let is_active: Option<i64> = row.get(5)?;
    let has_key: Option<i64> = row.get(6)?;
    let models_json: Option<String> = row.get(7)?;
    let models = models_json
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
    Ok(ProviderConfig {
        id: id.clone(),
        name: name.filter(|s| !s.is_empty()).unwrap_or(id),
        base_url: row.get(2)?,
        model: row.get(3)?,
        key_ref: row.get(4)?,
        is_active: is_active.unwrap_or(0) != 0,
        has_key: has_key.unwrap_or(0) != 0,
        models,
    })
}

fn term_from_row(row: &Row<'_>) -> rusqlite::Result<Term> {
    Ok(Term {
        src: row.get(0)?,
        dst: row.get(1)?,
    })
}

fn u64_to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    for c in input.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Build a safe FTS5 MATCH query from free-form user input: split into
/// alphanumeric runs (works for CJK too) and quote each as a phrase (implicit
/// AND). Returns `None` when there is nothing usable — callers fall back to
/// the `LIKE` branch.
fn build_fts_query(search: &str) -> Option<String> {
    let tokens: Vec<&str> = search
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    Some(
        tokens
            .iter()
            .map(|t| format!("\"{t}\""))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Cutoff timestamp for a history `range` filter (`today` | `7d` | `all` | `custom`).
fn range_cutoff_ms(range: &str, now: i64) -> Result<Option<i64>, ApiError> {
    match range.trim() {
        "all" | "custom" => Ok(None),
        "7d" => Ok(Some(now - 7 * 24 * 60 * 60 * 1000)),
        "today" => {
            let now_dt = Local
                .timestamp_millis_opt(now)
                .single()
                .unwrap_or_else(Local::now);
            let midnight = now_dt
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .expect("00:00:00 is always valid");
            let local = Local
                .from_local_datetime(&midnight)
                .earliest()
                .unwrap_or_else(|| midnight.and_utc().with_timezone(&Local));
            Ok(Some(local.timestamp_millis()))
        }
        other => Err(ApiError::Invalid(format!(
            "unknown history range: {other:?} (expected today | 7d | all | custom)"
        ))),
    }
}

/// Shared upsert used by single and batch writes.
fn upsert_subtitle_conn(
    conn: &Connection,
    session_id: i64,
    sub: &Subtitle,
    created_at: i64,
) -> Result<i64, ApiError> {
    let session_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE id = ?1",
            [session_id],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if session_exists == 0 {
        return Err(ApiError::NotFound(format!(
            "session {session_id} not found"
        )));
    }

    let utterance_id = u64_to_i64(sub.utterance_id);
    let speaker = sub.speaker.as_str();
    let existing: Option<(i64, i64)> = conn
        .query_row(
            "SELECT id, is_final FROM subtitles \
             WHERE session_id = ?1 AND utterance_id = ?2 AND speaker = ?3 \
             ORDER BY id LIMIT 1",
            params![session_id, utterance_id, speaker],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(db_err)?;

    let lcp = sub.lcp as f64;
    let latency = sub.latency_ms.map(u64_to_i64);
    let is_final = sub.is_final as i64;

    match existing {
        // Finalized rows are immutable.
        Some((id, 1)) => Ok(id),
        Some((id, _)) => {
            conn.execute(
                "UPDATE subtitles SET source_text = ?1, translated_text = ?2, is_final = ?3, \
                 lang = ?4, lcp = ?5, latency_ms = ?6 WHERE id = ?7",
                params![sub.source, sub.text, is_final, sub.lang, lcp, latency, id],
            )
            .map_err(db_err)?;
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO subtitles \
                 (session_id, utterance_id, speaker, source_text, translated_text, is_final, \
                  lang, lcp, latency_ms, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    session_id,
                    utterance_id,
                    speaker,
                    sub.source,
                    sub.text,
                    is_final,
                    sub.lang,
                    lcp,
                    latency,
                    created_at
                ],
            )
            .map_err(db_err)?;
            Ok(conn.last_insert_rowid())
        }
    }
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

/// Local SQLite repository. Cheap to share via `Arc`; all methods take `&self`.
pub struct Storage {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage").field("path", &self.path).finish()
    }
}

impl Storage {
    /// Open (or create) the SQLite database at `path`, create parent
    /// directories, enable WAL, run migrations and crash recovery.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ApiError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    ApiError::Io(format!(
                        "cannot create db directory {}: {e}",
                        parent.display()
                    ))
                })?;
            }
        }
        let mut conn = Connection::open(&path)
            .map_err(|e| ApiError::Io(format!("cannot open db {}: {e}", path.display())))?;
        configure_connection(&conn)?;
        migrate(&mut conn)?;
        let storage = Self {
            conn: Mutex::new(conn),
            path: Some(path),
        };
        storage.close_open_sessions()?;
        Ok(storage)
    }

    /// Open an ephemeral in-memory database (tests / previews).
    pub fn open_in_memory() -> Result<Self, ApiError> {
        let mut conn = Connection::open_in_memory().map_err(db_err)?;
        configure_connection(&conn)?;
        migrate(&mut conn)?;
        let storage = Self {
            conn: Mutex::new(conn),
            path: None,
        };
        storage.close_open_sessions()?;
        Ok(storage)
    }

    /// File path of the database (`None` for in-memory).
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Current `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<u32, ApiError> {
        let conn = self.lock();
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(db_err)
    }

    /// Current `PRAGMA journal_mode` (`"wal"` for file DBs, `"memory"` for in-memory).
    pub fn journal_mode(&self) -> Result<String, ApiError> {
        let conn = self.lock();
        conn.query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0))
            .map_err(db_err)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // -- sessions ---------------------------------------------------------

    /// Start a new session and return its id. `title = None` generates
    /// `会议 YYYY-MM-DD HH:MM` from local time.
    pub fn start_session(
        &self,
        target_lang: &str,
        engine: Option<&str>,
        model_id: Option<&str>,
        audio_source: Option<&str>,
        title: Option<&str>,
    ) -> Result<i64, ApiError> {
        let started_at = now_ms();
        let auto_title;
        let title = match title {
            Some(t) => t,
            None => {
                auto_title = format!("会议 {}", Local::now().format("%Y-%m-%d %H:%M"));
                auto_title.as_str()
            }
        };
        let conn = self.lock();
        conn.execute(
            "INSERT INTO sessions (started_at, title, engine, model_id, target_lang, audio_source) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![started_at, title, engine, model_id, target_lang, audio_source],
        )
        .map_err(db_err)?;
        Ok(conn.last_insert_rowid())
    }

    /// Mark a session as ended (`ended_at = now`). Ending an already-ended
    /// session is a no-op; unknown ids return [`ApiError::NotFound`].
    pub fn end_session(&self, session_id: i64) -> Result<(), ApiError> {
        let conn = self.lock();
        let exists: Option<Option<i64>> = conn
            .query_row(
                "SELECT ended_at FROM sessions WHERE id = ?1",
                [session_id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()
            .map_err(db_err)?;
        match exists {
            None => Err(ApiError::NotFound(format!(
                "session {session_id} not found"
            ))),
            Some(_) => {
                conn.execute(
                    "UPDATE sessions SET ended_at = ?1 WHERE id = ?2 AND ended_at IS NULL",
                    params![now_ms(), session_id],
                )
                .map_err(db_err)?;
                Ok(())
            }
        }
    }

    /// Fetch one session by id.
    pub fn session(&self, session_id: i64) -> Result<Option<SessionRecord>, ApiError> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, started_at, ended_at, title, engine, model_id, target_lang, audio_source \
             FROM sessions WHERE id = ?1",
            [session_id],
            row_to_session,
        )
        .optional()
        .map_err(db_err)
    }

    /// Most recently started session, if any.
    pub fn latest_session(&self) -> Result<Option<SessionRecord>, ApiError> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, started_at, ended_at, title, engine, model_id, target_lang, audio_source \
             FROM sessions ORDER BY id DESC LIMIT 1",
            [],
            row_to_session,
        )
        .optional()
        .map_err(db_err)
    }

    /// List sessions newest first (limit clamped to `1..=500`).
    pub fn list_sessions(&self, limit: u32) -> Result<Vec<SessionRecord>, ApiError> {
        let limit = limit.clamp(1, MAX_HISTORY_LIMIT);
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, started_at, ended_at, title, engine, model_id, target_lang, audio_source \
                 FROM sessions ORDER BY id DESC LIMIT ?1",
            )
            .map_err(db_err)?;
        let rows = stmt.query_map([limit], row_to_session).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Crash recovery (also run on open): close sessions that were never ended
    /// (setting `ended_at` to the last subtitle timestamp, or `started_at`),
    /// and drop their unfinished (`is_final = 0`) subtitle rows.
    /// Returns the number of sessions closed.
    pub fn close_open_sessions(&self) -> Result<usize, ApiError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "DELETE FROM subtitles WHERE is_final = 0 AND session_id IN \
             (SELECT id FROM sessions WHERE ended_at IS NULL)",
            [],
        )
        .map_err(db_err)?;
        let closed = tx
            .execute(
                "UPDATE sessions SET ended_at = COALESCE(\
                    (SELECT MAX(created_at) FROM subtitles WHERE session_id = sessions.id), \
                    started_at) \
                 WHERE ended_at IS NULL",
                [],
            )
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(closed)
    }

    // -- subtitles --------------------------------------------------------

    /// Insert or update a subtitle revision by `(session_id, utterance_id, speaker)`.
    ///
    /// * new utterance -> `INSERT` (returns new row id);
    /// * existing open row -> `UPDATE` (partial -> partial, or partial -> final);
    /// * existing finalized row -> no-op (returns its id; final rows are immutable).
    ///
    /// `created_at` is only used for the initial insert. Returns the row id.
    pub fn upsert_subtitle(
        &self,
        session_id: i64,
        sub: &Subtitle,
        created_at: i64,
    ) -> Result<i64, ApiError> {
        let conn = self.lock();
        upsert_subtitle_conn(&conn, session_id, sub, created_at)
    }

    /// [`upsert_subtitle`](Self::upsert_subtitle) with `created_at = now_ms()`.
    pub fn record_subtitle(&self, session_id: i64, sub: &Subtitle) -> Result<i64, ApiError> {
        self.upsert_subtitle(session_id, sub, now_ms())
    }

    /// Upsert many revisions in a single transaction (used by
    /// [`SubtitleWriteBuffer::flush`]).
    pub fn upsert_subtitles_batch(
        &self,
        items: &[(i64, Subtitle, i64)],
    ) -> Result<usize, ApiError> {
        if items.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        for (session_id, sub, created_at) in items {
            upsert_subtitle_conn(&tx, *session_id, sub, *created_at)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(items.len())
    }

    /// Finalize an open utterance: set `translated_text` and `is_final = 1`.
    /// No-op when nothing matches.
    pub fn finish_utterance(
        &self,
        session_id: i64,
        speaker: Speaker,
        utterance_id: u64,
        text: &str,
    ) -> Result<(), ApiError> {
        let conn = self.lock();
        conn.execute(
            "UPDATE subtitles SET translated_text = ?1, is_final = 1 \
             WHERE session_id = ?2 AND utterance_id = ?3 AND speaker = ?4 AND is_final = 0",
            params![text, session_id, u64_to_i64(utterance_id), speaker.as_str()],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Paged history query (`get_history`) with search / range / finals-only
    /// filters, ordered newest first (`created_at DESC, id DESC`).
    ///
    /// `search` matches via FTS5 (source + translated) OR a `LIKE` substring
    /// fallback, so CJK substrings and partial words work too.
    pub fn list_history(&self, query: &HistoryQuery) -> Result<HistoryPage, ApiError> {
        let mut conds: Vec<String> = Vec::new();
        let mut args: Vec<SqlValue> = Vec::new();

        if let Some(search) = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let like = format!("%{}%", escape_like(search));
            match build_fts_query(search) {
                Some(fts) => {
                    conds.push(
                        "(id IN (SELECT rowid FROM subtitles_fts WHERE subtitles_fts MATCH ?) \
                         OR source_text LIKE ? ESCAPE '\\' OR translated_text LIKE ? ESCAPE '\\')"
                            .to_string(),
                    );
                    args.push(SqlValue::Text(fts));
                }
                None => {
                    conds.push(
                        "(source_text LIKE ? ESCAPE '\\' OR translated_text LIKE ? ESCAPE '\\')"
                            .to_string(),
                    );
                }
            }
            args.push(SqlValue::Text(like.clone()));
            args.push(SqlValue::Text(like));
        }

        if let Some(range) = query
            .range
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            if let Some(cutoff) = range_cutoff_ms(range, now_ms())? {
                conds.push("created_at >= ?".to_string());
                args.push(SqlValue::Integer(cutoff));
            }
        }

        // Custom date range (also honoured independently of `range`).
        if let Some(from_ms) = query.from_ms {
            conds.push("created_at >= ?".to_string());
            args.push(SqlValue::Integer(from_ms));
        }
        if let Some(to_ms) = query.to_ms {
            conds.push("created_at <= ?".to_string());
            args.push(SqlValue::Integer(to_ms));
        }

        if query.finals_only == Some(true) {
            conds.push("is_final = 1".to_string());
        }

        let where_sql = if conds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conds.join(" AND "))
        };

        let conn = self.lock();
        let total: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM subtitles{where_sql}"),
                params_from_iter(args.iter()),
                |row| row.get(0),
            )
            .map_err(db_err)?;

        let limit = query
            .limit
            .unwrap_or(DEFAULT_HISTORY_LIMIT)
            .clamp(1, MAX_HISTORY_LIMIT);
        let offset = query.offset.unwrap_or(0);

        let mut page_args = args;
        page_args.push(SqlValue::Integer(limit as i64));
        page_args.push(SqlValue::Integer(offset as i64));
        let sql = format!(
            "SELECT {SUBTITLE_COLS} FROM subtitles{where_sql} \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(params_from_iter(page_args.iter()), row_to_record)
            .map_err(db_err)?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(db_err)?);
        }
        Ok(HistoryPage {
            items,
            total: total.clamp(0, u32::MAX as i64) as u32,
        })
    }

    /// Subtitles of one session in chronological order (`created_at ASC, id ASC`).
    pub fn list_session(
        &self,
        session_id: i64,
        limit: u32,
    ) -> Result<Vec<SubtitleRecord>, ApiError> {
        let limit = if limit == 0 {
            DEFAULT_HISTORY_LIMIT
        } else {
            limit.min(MAX_HISTORY_LIMIT)
        };
        let conn = self.lock();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {SUBTITLE_COLS} FROM subtitles WHERE session_id = ?1 \
                 ORDER BY created_at ASC, id ASC LIMIT ?2"
            ))
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![session_id, limit], row_to_record)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Delete one history row. Returns `true` if a row was removed.
    pub fn delete_history_record(&self, id: i64) -> Result<bool, ApiError> {
        let conn = self.lock();
        let n = conn
            .execute("DELETE FROM subtitles WHERE id = ?1", [id])
            .map_err(db_err)?;
        Ok(n > 0)
    }

    /// Delete all subtitles and sessions, then `VACUUM` the database.
    pub fn clear_history(&self) -> Result<(), ApiError> {
        let conn = self.lock();
        conn.execute_batch("DELETE FROM subtitles; DELETE FROM sessions; VACUUM;")
            .map_err(db_err)?;
        Ok(())
    }

    /// Total number of subtitle rows.
    pub fn count_subtitles(&self) -> Result<u32, ApiError> {
        let conn = self.lock();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM subtitles", [], |row| row.get(0))
            .map_err(db_err)?;
        Ok(n.clamp(0, u32::MAX as i64) as u32)
    }

    /// Final subtitle rows oldest -> newest (the export source set).
    pub fn export_records(&self) -> Result<Vec<SubtitleRecord>, ApiError> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {SUBTITLE_COLS} FROM subtitles WHERE is_final = 1 \
                 ORDER BY created_at ASC, id ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], row_to_record).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Render final subtitles in `format` (`"txt" | "md" | "srt" | "json"`).
    pub fn export_to_string(&self, format: &str) -> Result<String, ApiError> {
        let fmt = ExportFormat::parse(format)?;
        let records = self.export_records()?;
        Ok(render_export(&records, fmt))
    }

    /// Export final subtitles (`export_subtitles` command).
    ///
    /// * `path = Some(p)` — write the rendered file (creating parent
    ///   directories) and return the written path as a string.
    /// * `path = None` — return the rendered content itself (no file written).
    pub fn export_subtitles(&self, format: &str, path: Option<&Path>) -> Result<String, ApiError> {
        let fmt = ExportFormat::parse(format)?;
        let content = self.export_to_string(fmt.as_str())?;
        match path {
            Some(path) => {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent).map_err(|e| {
                            ApiError::Io(format!(
                                "cannot create export directory {}: {e}",
                                parent.display()
                            ))
                        })?;
                    }
                }
                std::fs::write(path, content.as_bytes()).map_err(|e| {
                    ApiError::Io(format!("cannot write export {}: {e}", path.display()))
                })?;
                Ok(path.to_string_lossy().into_owned())
            }
            None => Ok(content),
        }
    }

    // -- settings ---------------------------------------------------------

    /// Load [`AppSettings`] from the `settings` table (defaults if absent).
    pub fn get_settings(&self) -> Result<AppSettings, ApiError> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_err)?;
        match raw {
            None => Ok(AppSettings::default()),
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| ApiError::Invalid(format!("settings JSON is invalid: {e}"))),
        }
    }

    /// Persist [`AppSettings`] as JSON under [`SETTINGS_KEY`].
    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), ApiError> {
        let json = serde_json::to_string(settings)
            .map_err(|e| ApiError::Invalid(format!("settings serialization failed: {e}")))?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![SETTINGS_KEY, json, now_ms()],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Read a raw `settings` value by key.
    pub fn get_setting_raw(&self, key: &str) -> Result<Option<String>, ApiError> {
        let conn = self.lock();
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(db_err)
    }

    /// Write a raw `settings` value by key.
    pub fn set_setting_raw(&self, key: &str, value: &str) -> Result<(), ApiError> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now_ms()],
        )
        .map_err(db_err)?;
        Ok(())
    }

    // -- models -----------------------------------------------------------

    /// Insert or update a model / language pack.
    pub fn upsert_model(&self, model: &ModelInfo) -> Result<(), ApiError> {
        let name = if model.name.trim().is_empty() {
            model.id.as_str()
        } else {
            model.name.as_str()
        };
        let path = model.path.clone().unwrap_or_default();
        let size = model.size_bytes.min(i64::MAX as u64) as i64;
        let downloaded_at = if model.state == "downloaded" {
            Some(now_ms())
        } else {
            None
        };
        let conn = self.lock();
        conn.execute(
            "INSERT INTO models \
             (id, kind, path, size_bytes, sha256, downloaded_at, is_active, name, state, progress, \
              quantization, description, speed, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14) \
             ON CONFLICT(id) DO UPDATE SET \
              kind = excluded.kind, path = excluded.path, size_bytes = excluded.size_bytes, \
              sha256 = excluded.sha256, is_active = excluded.is_active, name = excluded.name, \
              state = excluded.state, progress = excluded.progress, \
              quantization = excluded.quantization, description = excluded.description, \
              speed = excluded.speed, updated_at = excluded.updated_at, \
              downloaded_at = COALESCE(models.downloaded_at, excluded.downloaded_at)",
            params![
                model.id,
                model.kind,
                path,
                size,
                model.sha256,
                downloaded_at,
                model.is_active as i64,
                name,
                model.state,
                model.progress as f64,
                model.quantization,
                model.description,
                model.speed,
                now_ms()
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Fetch one model by id.
    pub fn get_model(&self, id: &str) -> Result<Option<ModelInfo>, ApiError> {
        let conn = self.lock();
        conn.query_row(
            &format!("SELECT {MODEL_COLS} FROM models WHERE id = ?1"),
            [id],
            row_to_model,
        )
        .optional()
        .map_err(db_err)
    }

    /// List all models ordered by `(kind, id)`.
    pub fn list_models(&self) -> Result<Vec<ModelInfo>, ApiError> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {MODEL_COLS} FROM models ORDER BY kind ASC, id ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], row_to_model).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Delete a model by id. Returns `true` if a row was removed.
    pub fn delete_model(&self, id: &str) -> Result<bool, ApiError> {
        let conn = self.lock();
        let n = conn
            .execute("DELETE FROM models WHERE id = ?1", [id])
            .map_err(db_err)?;
        Ok(n > 0)
    }

    /// Make `id` the single active model of its kind (clears `is_active` on
    /// the other models of that kind). `kind` may be empty to accept the stored
    /// kind; a mismatching kind returns [`ApiError::Invalid`].
    pub fn set_active_model(&self, kind: &str, id: &str) -> Result<(), ApiError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        let found: Option<String> = tx
            .query_row("SELECT kind FROM models WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(db_err)?;
        let Some(found_kind) = found else {
            return Err(ApiError::NotFound(format!("model {id} not found")));
        };
        if !kind.is_empty() && found_kind != kind {
            return Err(ApiError::Invalid(format!(
                "model {id} has kind {found_kind:?}, expected {kind:?}"
            )));
        }
        tx.execute(
            "UPDATE models SET is_active = 0 WHERE kind = ?1",
            [&found_kind],
        )
        .map_err(db_err)?;
        tx.execute("UPDATE models SET is_active = 1 WHERE id = ?1", [id])
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// The active model of `kind`, if any.
    pub fn active_model(&self, kind: &str) -> Result<Option<ModelInfo>, ApiError> {
        let conn = self.lock();
        conn.query_row(
            &format!("SELECT {MODEL_COLS} FROM models WHERE kind = ?1 AND is_active = 1 LIMIT 1"),
            [kind],
            row_to_model,
        )
        .optional()
        .map_err(db_err)
    }

    // -- providers --------------------------------------------------------

    /// Insert or update a cloud provider. Only `key_ref` is stored — API keys
    /// live in the system keyring, never in this database.
    pub fn upsert_provider(&self, provider: &ProviderConfig) -> Result<(), ApiError> {
        let name = if provider.name.trim().is_empty() {
            provider.id.as_str()
        } else {
            provider.name.as_str()
        };
        let models_json = match &provider.models {
            Some(models) => Some(serde_json::to_string(models).map_err(|e| {
                ApiError::Invalid(format!("provider models serialization failed: {e}"))
            })?),
            None => None,
        };
        let conn = self.lock();
        conn.execute(
            "INSERT INTO providers \
             (id, base_url, model, key_ref, is_active, name, has_key, models, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
             ON CONFLICT(id) DO UPDATE SET \
              base_url = excluded.base_url, model = excluded.model, key_ref = excluded.key_ref, \
              is_active = excluded.is_active, name = excluded.name, has_key = excluded.has_key, \
              models = excluded.models, updated_at = excluded.updated_at",
            params![
                provider.id,
                provider.base_url,
                provider.model,
                provider.key_ref,
                provider.is_active as i64,
                name,
                provider.has_key as i64,
                models_json,
                now_ms()
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Fetch one provider by id.
    pub fn get_provider(&self, id: &str) -> Result<Option<ProviderConfig>, ApiError> {
        let conn = self.lock();
        conn.query_row(
            &format!("SELECT {PROVIDER_COLS} FROM providers WHERE id = ?1"),
            [id],
            row_to_provider,
        )
        .optional()
        .map_err(db_err)
    }

    /// List all providers ordered by id.
    pub fn list_providers(&self) -> Result<Vec<ProviderConfig>, ApiError> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {PROVIDER_COLS} FROM providers ORDER BY id ASC"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], row_to_provider).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Delete a provider by id. Returns `true` if a row was removed.
    pub fn delete_provider(&self, id: &str) -> Result<bool, ApiError> {
        let conn = self.lock();
        let n = conn
            .execute("DELETE FROM providers WHERE id = ?1", [id])
            .map_err(db_err)?;
        Ok(n > 0)
    }

    /// Make `id` the single active provider. Unknown ids return
    /// [`ApiError::NotFound`].
    pub fn set_active_provider(&self, id: &str) -> Result<(), ApiError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM providers WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        if exists == 0 {
            return Err(ApiError::NotFound(format!("provider {id} not found")));
        }
        tx.execute(
            "UPDATE providers SET is_active = 0 WHERE is_active != 0",
            [],
        )
        .map_err(db_err)?;
        tx.execute("UPDATE providers SET is_active = 1 WHERE id = ?1", [id])
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    // -- terms ------------------------------------------------------------

    /// Glossary terms in insertion order.
    pub fn get_terms(&self) -> Result<Vec<Term>, ApiError> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT src, dst FROM terms ORDER BY id ASC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], term_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// Replace the whole glossary with `terms` (single transaction).
    pub fn save_terms(&self, terms: &[Term]) -> Result<(), ApiError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute("DELETE FROM terms", []).map_err(db_err)?;
        {
            let mut stmt = tx
                .prepare("INSERT INTO terms (src, dst) VALUES (?1, ?2)")
                .map_err(db_err)?;
            for term in terms {
                stmt.execute(params![term.src, term.dst]).map_err(db_err)?;
            }
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mk_sub(
        utterance_id: u64,
        speaker: Speaker,
        source: &str,
        text: &str,
        is_final: bool,
    ) -> Subtitle {
        Subtitle {
            utterance_id,
            source: source.into(),
            text: text.into(),
            is_final,
            speaker,
            lcp: 0.5,
            lang: Some("en".into()),
            latency_ms: Some(42),
        }
    }

    fn setup() -> (Storage, i64) {
        let s = Storage::open_in_memory().unwrap();
        let sid = s
            .start_session(
                "zh",
                Some("local:mock"),
                Some("hy-mt3"),
                Some("output:zoom"),
                None,
            )
            .unwrap();
        (s, sid)
    }

    fn fts_count(s: &Storage, query: &str) -> i64 {
        let conn = s.lock();
        conn.query_row(
            "SELECT COUNT(*) FROM subtitles_fts WHERE subtitles_fts MATCH ?1",
            [query],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn schema_tables_triggers_and_version() {
        let s = Storage::open_in_memory().unwrap();
        assert_eq!(s.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(s.journal_mode().unwrap().to_lowercase(), "memory");
        let conn = s.lock();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type IN ('table','trigger')")
            .unwrap();
        let names: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        for expected in [
            "sessions",
            "subtitles",
            "settings",
            "models",
            "providers",
            "terms",
            "subtitles_fts",
            "subtitles_ai",
            "subtitles_ad",
            "subtitles_au",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected} in {names:?}"
            );
        }
        // Foreign keys are enabled.
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
    }

    #[test]
    fn file_database_uses_wal_and_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nested").join("data").join("app.db");
        {
            let s = Storage::open(&db_path).unwrap();
            assert_eq!(s.journal_mode().unwrap().to_lowercase(), "wal");
            assert_eq!(s.path(), Some(db_path.as_path()));
            let mut cfg = AppSettings::default();
            cfg.target_lang = "ja".into();
            s.save_settings(&cfg).unwrap();
            let sid = s
                .start_session("ja", None, None, None, Some("Persisted"))
                .unwrap();
            s.upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "hello", "こんにちは", true),
                1000,
            )
            .unwrap();
            s.end_session(sid).unwrap();
        }
        // Reopen: data persists and migrations are not re-run.
        let s = Storage::open(&db_path).unwrap();
        assert_eq!(s.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(s.get_settings().unwrap().target_lang, "ja");
        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].translated_text, "こんにちは");
        assert!(s.latest_session().unwrap().unwrap().title.as_deref() == Some("Persisted"));
    }

    #[test]
    fn session_start_end_and_queries() {
        let s = Storage::open_in_memory().unwrap();
        let id = s
            .start_session(
                "zh",
                Some("local:mock"),
                Some("hy-mt3"),
                Some("output:zoom"),
                None,
            )
            .unwrap();
        let sess = s.session(id).unwrap().unwrap();
        assert_eq!(sess.id, id);
        assert_eq!(sess.target_lang, "zh");
        assert_eq!(sess.engine.as_deref(), Some("local:mock"));
        assert_eq!(sess.model_id.as_deref(), Some("hy-mt3"));
        assert_eq!(sess.audio_source.as_deref(), Some("output:zoom"));
        assert!(sess.ended_at.is_none());
        assert!(sess.started_at > 0);
        assert!(sess.title.as_deref().unwrap().starts_with("会议 "));

        s.end_session(id).unwrap();
        let ended = s.session(id).unwrap().unwrap();
        assert!(ended.ended_at.is_some());
        assert!(ended.ended_at.unwrap() >= ended.started_at);
        // Ending again is a no-op and keeps the original timestamp.
        s.end_session(id).unwrap();
        assert_eq!(s.session(id).unwrap().unwrap().ended_at, ended.ended_at);
        assert!(matches!(s.end_session(9999), Err(ApiError::NotFound(_))));
        assert!(s.session(9999).unwrap().is_none());

        let id2 = s
            .start_session("en", None, None, None, Some("Second"))
            .unwrap();
        let list = s.list_sessions(10).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, id2, "newest first");
        assert_eq!(list[1].id, id);
        assert_eq!(s.latest_session().unwrap().unwrap().id, id2);
    }

    #[test]
    fn crash_recovery_closes_open_sessions_and_drops_partials() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.db");
        let (s1, s2) = {
            let s = Storage::open(&db_path).unwrap();
            let s1 = s
                .start_session("zh", None, None, None, Some("First"))
                .unwrap();
            s.upsert_subtitle(s1, &mk_sub(1, Speaker::Their, "hello", "你好", false), 1000)
                .unwrap();
            s.upsert_subtitle(
                s1,
                &mk_sub(1, Speaker::Their, "hello.", "你好。", true),
                1050,
            )
            .unwrap();
            s.end_session(s1).unwrap();
            let s2 = s
                .start_session("zh", None, None, None, Some("Second"))
                .unwrap();
            s.upsert_subtitle(
                s2,
                &mk_sub(1, Speaker::Their, "partial", "草稿", false),
                2000,
            )
            .unwrap();
            s.upsert_subtitle(s2, &mk_sub(2, Speaker::Their, "done", "完成", true), 2100)
                .unwrap();
            (s1, s2)
        };

        // Reopen simulates a crash: the open session is recovered.
        let s = Storage::open(&db_path).unwrap();
        let sess2 = s.session(s2).unwrap().unwrap();
        assert_eq!(sess2.ended_at, Some(2100), "ended_at = last subtitle time");
        let sess1 = s.session(s1).unwrap().unwrap();
        assert!(sess1.ended_at.is_some());

        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 2, "session 2's partial row was dropped");
        assert!(page.items.iter().all(|r| r.is_final));
        assert!(page.items.iter().all(|r| r.translated_text != "草稿"));
        assert_eq!(fts_count(&s, "partial"), 0, "FTS index synced on delete");
        assert_eq!(fts_count(&s, "hello"), 1);

        // Nothing left to close on subsequent runs.
        assert_eq!(s.close_open_sessions().unwrap(), 0);
    }

    #[test]
    fn upsert_partial_updates_then_final_locks_row() {
        let (s, sid) = setup();
        let id1 = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "Hel", "〔中文〕Hel", false),
                1000,
            )
            .unwrap();
        let id2 = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "Hello", "〔中文〕Hello", false),
                1100,
            )
            .unwrap();
        assert_eq!(id1, id2, "partial revisions update the same row");
        assert_eq!(s.count_subtitles().unwrap(), 1);

        let id3 = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "Hello.", "〔中文〕Hello.", true),
                1200,
            )
            .unwrap();
        assert_eq!(id3, id1);

        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 1);
        let r = &page.items[0];
        assert_eq!(r.id, id1);
        assert_eq!(r.session_id, sid);
        assert_eq!(r.utterance_id, 1);
        assert_eq!(r.speaker, Speaker::Their);
        assert_eq!(r.source_text, "Hello.");
        assert_eq!(r.translated_text, "〔中文〕Hello.");
        assert!(r.is_final);
        assert_eq!(r.lang.as_deref(), Some("en"));
        assert_eq!(r.lcp, Some(0.5));
        assert_eq!(r.latency_ms, Some(42));
        assert_eq!(r.created_at, 1000, "created_at kept from initial insert");

        // Late partial after final is ignored.
        let id4 = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "ignored", "忽略", false),
                1300,
            )
            .unwrap();
        assert_eq!(id4, id1);
        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].translated_text, "〔中文〕Hello.");
        assert!(page.items[0].is_final);

        // Final without any previous partial inserts directly.
        let id5 = s
            .upsert_subtitle(sid, &mk_sub(2, Speaker::Mine, "Mine", "我的", true), 1400)
            .unwrap();
        assert_ne!(id5, id1);
        assert_eq!(s.count_subtitles().unwrap(), 2);
        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.items[0].id, id5, "newest first");
    }

    #[test]
    fn upsert_keys_include_speaker_and_validate_session() {
        let (s, sid) = setup();
        let a = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "hello", "你好", false),
                1000,
            )
            .unwrap();
        let b = s
            .upsert_subtitle(sid, &mk_sub(1, Speaker::Mine, "hi", "嗨", false), 1001)
            .unwrap();
        assert_ne!(
            a, b,
            "same utterance_id for different speakers are separate rows"
        );
        assert_eq!(s.count_subtitles().unwrap(), 2);
        let page = s.list_history(&HistoryQuery::default()).unwrap();
        let speakers: Vec<Speaker> = page.items.iter().map(|r| r.speaker).collect();
        assert!(speakers.contains(&Speaker::Their));
        assert!(speakers.contains(&Speaker::Mine));

        // Finalizing Mine's row must not touch Their's row.
        s.upsert_subtitle(sid, &mk_sub(1, Speaker::Mine, "hi!", "嗨！", true), 1002)
            .unwrap();
        let page = s.list_history(&HistoryQuery::default()).unwrap();
        let their = page
            .items
            .iter()
            .find(|r| r.speaker == Speaker::Their)
            .unwrap();
        let mine = page
            .items
            .iter()
            .find(|r| r.speaker == Speaker::Mine)
            .unwrap();
        assert!(!their.is_final);
        assert_eq!(their.translated_text, "你好");
        assert!(mine.is_final);
        assert_eq!(mine.translated_text, "嗨！");

        // Unknown session -> NotFound.
        let err = s
            .upsert_subtitle(9999, &mk_sub(1, Speaker::Their, "x", "y", true), 2000)
            .unwrap_err();
        assert!(matches!(err, ApiError::NotFound(_)));
    }

    #[test]
    fn finish_utterance_and_list_session() {
        let (s, sid) = setup();
        s.upsert_subtitle(sid, &mk_sub(1, Speaker::Their, "a", "甲", false), 1000)
            .unwrap();
        s.upsert_subtitle(sid, &mk_sub(2, Speaker::Their, "b", "乙", false), 2000)
            .unwrap();
        s.finish_utterance(sid, Speaker::Their, 1, "甲（定稿）")
            .unwrap();
        let rows = s.list_session(sid, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].utterance_id, 1, "chronological order");
        assert!(rows[0].is_final);
        assert_eq!(rows[0].translated_text, "甲（定稿）");
        assert!(!rows[1].is_final);
        // No-op for unmatched utterance / wrong speaker.
        s.finish_utterance(sid, Speaker::Mine, 2, "nope").unwrap();
        s.finish_utterance(sid, Speaker::Their, 99, "nope").unwrap();
        let rows = s.list_session(sid, 10).unwrap();
        assert!(!rows[1].is_final);
        // Limit 0 falls back to default page size.
        assert_eq!(s.list_session(sid, 0).unwrap().len(), 2);
    }

    #[test]
    fn history_search_filters_and_pagination() {
        let (s, sid) = setup();
        s.upsert_subtitle(
            sid,
            &mk_sub(1, Speaker::Their, "Hello world", "你好世界", true),
            1000,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(
                2,
                Speaker::Their,
                "今天天气很好",
                "The weather is nice today",
                true,
            ),
            2000,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(1, Speaker::Mine, "Good morning", "早上好", true),
            3000,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(3, Speaker::Their, "partial draft", "草稿", false),
            4000,
        )
        .unwrap();

        // Default: newest first, all rows, total counts everything.
        let all = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(all.total, 4);
        let created: Vec<i64> = all.items.iter().map(|r| r.created_at).collect();
        assert_eq!(created, vec![4000, 3000, 2000, 1000]);
        assert!(all.items[0].is_final == false);

        // finals_only.
        let finals = s
            .list_history(&HistoryQuery {
                finals_only: Some(true),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(finals.total, 3);
        let created: Vec<i64> = finals.items.iter().map(|r| r.created_at).collect();
        assert_eq!(created, vec![3000, 2000, 1000]);
        // finals_only=false behaves like None.
        let not_filtered = s
            .list_history(&HistoryQuery {
                finals_only: Some(false),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(not_filtered.total, 4);

        // limit / offset.
        let page = s
            .list_history(&HistoryQuery {
                finals_only: Some(true),
                limit: Some(2),
                offset: Some(0),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].created_at, 3000);
        assert_eq!(page.items[1].created_at, 2000);
        let page = s
            .list_history(&HistoryQuery {
                finals_only: Some(true),
                limit: Some(2),
                offset: Some(2),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].created_at, 1000);
        let past_end = s
            .list_history(&HistoryQuery {
                limit: Some(10),
                offset: Some(100),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(past_end.total, 4);
        assert!(past_end.items.is_empty());

        // Search: source via FTS (case-insensitive), translation, CJK substring
        // via LIKE fallback, multi-word, partial word, no match.
        let search = |q: &str| {
            s.list_history(&HistoryQuery {
                search: Some(q.into()),
                ..Default::default()
            })
            .unwrap()
        };
        let r = search("hello");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 1000);
        let r = search("weather");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 2000);
        let r = search("天气");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 2000);
        let r = search("早上");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 3000);
        let r = search("good morning");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 3000);
        let r = search("wor");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].created_at, 1000);
        assert_eq!(search("zzzz-not-there").total, 0);
        // Punctuation / quotes must not break FTS syntax.
        assert_eq!(search("\"hello\"").total, 1);
        assert_eq!(
            search("hello OR").total,
            0,
            "OR is quoted as a literal token, not an operator"
        );
        assert_eq!(search("--").total, 0);
        assert_eq!(search("   ").total, 4);

        // Search combined with finals_only.
        let r = s
            .list_history(&HistoryQuery {
                search: Some("draft".into()),
                finals_only: Some(true),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(r.total, 0);
        let r = s
            .list_history(&HistoryQuery {
                search: Some("draft".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(r.total, 1);

        // Unknown range -> Invalid.
        assert!(matches!(
            s.list_history(&HistoryQuery {
                range: Some("yesterday".into()),
                ..Default::default()
            }),
            Err(ApiError::Invalid(_))
        ));
    }

    #[test]
    fn history_range_filter_today_and_7d() {
        let (s, sid) = setup();
        let now = now_ms();
        let day = 24 * 60 * 60 * 1000i64;
        s.upsert_subtitle(
            sid,
            &mk_sub(1, Speaker::Their, "old", "旧", true),
            now - 30 * day,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(2, Speaker::Their, "recent", "近", true),
            now - 2 * day,
        )
        .unwrap();
        s.upsert_subtitle(sid, &mk_sub(3, Speaker::Their, "today", "今", true), now)
            .unwrap();

        let q = |range: &str| {
            s.list_history(&HistoryQuery {
                range: Some(range.into()),
                ..Default::default()
            })
            .unwrap()
        };
        assert_eq!(q("all").total, 3);
        assert_eq!(q("7d").total, 2);
        let today = q("today");
        assert_eq!(today.total, 1);
        assert_eq!(today.items[0].source_text, "today");

        // Custom range is inclusive on both ends.
        let custom = s
            .list_history(&HistoryQuery {
                range: Some("custom".into()),
                from_ms: Some(now - 3 * day),
                to_ms: Some(now - day),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(custom.total, 1);
        assert_eq!(custom.items[0].source_text, "recent");
        let open_ended = s
            .list_history(&HistoryQuery {
                range: Some("custom".into()),
                from_ms: Some(now - 3 * day),
                to_ms: None,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(open_ended.total, 2);
    }

    #[test]
    fn fts_triggers_track_insert_update_delete() {
        let (s, sid) = setup();
        let id = s
            .upsert_subtitle(
                sid,
                &mk_sub(1, Speaker::Their, "alpha draft", "草稿一", false),
                1000,
            )
            .unwrap();
        assert_eq!(fts_count(&s, "alpha"), 1);
        assert_eq!(fts_count(&s, "draft"), 1);

        // Update replaces old FTS terms.
        s.upsert_subtitle(
            sid,
            &mk_sub(1, Speaker::Their, "final alpha", "终稿", true),
            1100,
        )
        .unwrap();
        assert_eq!(fts_count(&s, "alpha"), 1);
        assert_eq!(
            fts_count(&s, "draft"),
            0,
            "old terms removed by update trigger"
        );
        assert_eq!(fts_count(&s, "final"), 1);
        let r = s
            .list_history(&HistoryQuery {
                search: Some("draft".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(r.total, 0);
        let r = s
            .list_history(&HistoryQuery {
                search: Some("终稿".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(r.total, 1);

        // Delete removes terms.
        assert!(s.delete_history_record(id).unwrap());
        assert!(!s.delete_history_record(id).unwrap());
        assert_eq!(fts_count(&s, "final"), 0);
        assert_eq!(s.count_subtitles().unwrap(), 0);
    }

    #[test]
    fn clear_history_deletes_everything_and_vacuums() {
        let (s, sid) = setup();
        let id1 = s
            .upsert_subtitle(sid, &mk_sub(1, Speaker::Their, "hello", "你好", true), 1000)
            .unwrap();
        s.upsert_subtitle(sid, &mk_sub(2, Speaker::Mine, "world", "世界", true), 2000)
            .unwrap();
        assert_eq!(s.count_subtitles().unwrap(), 2);
        assert!(s.delete_history_record(id1).unwrap());
        assert_eq!(s.count_subtitles().unwrap(), 1);

        s.clear_history().unwrap();
        assert_eq!(s.count_subtitles().unwrap(), 0);
        assert!(s
            .list_history(&HistoryQuery::default())
            .unwrap()
            .items
            .is_empty());
        assert_eq!(s.list_history(&HistoryQuery::default()).unwrap().total, 0);
        assert!(s.list_sessions(10).unwrap().is_empty());
        assert!(s.latest_session().unwrap().is_none());
        assert_eq!(fts_count(&s, "world"), 0);

        // Usable after clear.
        let sid2 = s.start_session("en", None, None, None, None).unwrap();
        s.upsert_subtitle(
            sid2,
            &mk_sub(1, Speaker::Their, "again", "再来", true),
            3000,
        )
        .unwrap();
        assert_eq!(s.count_subtitles().unwrap(), 1);
        assert_eq!(fts_count(&s, "again"), 1);
    }

    #[test]
    fn settings_roundtrip_defaults_and_partial_json() {
        let s = Storage::open_in_memory().unwrap();
        assert_eq!(s.get_settings().unwrap(), AppSettings::default());

        let mut cfg = AppSettings::default();
        cfg.target_lang = "ja".into();
        cfg.source_lang = Some("en".into());
        cfg.font_size = 32.0;
        cfg.overlay_opacity = 0.8;
        cfg.bg_opacity = 0.6;
        cfg.minimize_to_tray = false;
        cfg.engine_type = "cloud".into();
        cfg.cloud_asr_base_url = "https://example.test/v1".into();
        cfg.cloud_model = "gpt-4o-mini".into();
        cfg.export_format = "srt".into();
        cfg.text_align = "left".into();
        s.save_settings(&cfg).unwrap();
        assert_eq!(s.get_settings().unwrap(), cfg);
        assert_eq!(s.get_setting_raw(SETTINGS_KEY).unwrap().is_some(), true);

        // Second save overwrites.
        cfg.ui_lang = "en".into();
        s.save_settings(&cfg).unwrap();
        assert_eq!(s.get_settings().unwrap(), cfg);
        assert_eq!(s.get_settings().unwrap().ui_lang, "en");

        // Legacy / partial JSON falls back to defaults for missing keys.
        s.set_setting_raw(SETTINGS_KEY, r#"{"targetLang":"fr","fontSize":30.0}"#)
            .unwrap();
        let partial = s.get_settings().unwrap();
        assert_eq!(partial.target_lang, "fr");
        assert_eq!(partial.font_size, 30.0);
        assert_eq!(partial.minimize_to_tray, true);
        assert_eq!(partial.cache_prompt, true);
        assert_eq!(partial.overlay_opacity, 0.95);

        // Corrupt JSON surfaces an error instead of silently resetting.
        s.set_setting_raw(SETTINGS_KEY, "{not json").unwrap();
        assert!(matches!(s.get_settings(), Err(ApiError::Invalid(_))));

        // Raw key/value helpers.
        assert_eq!(s.get_setting_raw("missing").unwrap(), None);
        s.set_setting_raw("overlay_bounds", r#"{"x":1}"#).unwrap();
        assert_eq!(
            s.get_setting_raw("overlay_bounds").unwrap().as_deref(),
            Some(r#"{"x":1}"#)
        );
    }

    #[test]
    fn models_crud_and_active_selection() {
        let s = Storage::open_in_memory().unwrap();
        assert!(s.list_models().unwrap().is_empty());
        assert!(s.get_model("nope").unwrap().is_none());

        let mt_a = ModelInfo {
            id: "hy-mt3-q4".into(),
            kind: "mt".into(),
            name: "Hy-MT3 StreamRevise Q4_K_M".into(),
            size_bytes: 1_130_000_000,
            state: "downloaded".into(),
            progress: 1.0,
            path: Some("C:/models/hy.gguf".into()),
            sha256: Some("abc123".into()),
            is_active: true,
            quantization: Some("Q4_K_M".into()),
            description: Some("stream revise default".into()),
            speed: None,
        };
        let mt_b = ModelInfo {
            id: "hy-mt3-q8".into(),
            kind: "mt".into(),
            name: "Hy-MT3 StreamRevise Q8_0".into(),
            size_bytes: 2_200_000_000,
            state: "not_downloaded".into(),
            progress: 0.0,
            path: None,
            sha256: None,
            is_active: false,
            quantization: Some("Q8_0".into()),
            description: None,
            speed: Some(12_500_000.0),
        };
        let asr = ModelInfo {
            id: "tinyasr-en".into(),
            kind: "langpack".into(),
            name: "".into(), // empty name normalizes to id
            size_bytes: 35_500_000,
            state: "downloaded".into(),
            progress: 1.0,
            path: Some("C:/models/en.bin".into()),
            sha256: None,
            is_active: true,
            quantization: None,
            description: None,
            speed: None,
        };

        s.upsert_model(&mt_a).unwrap();
        s.upsert_model(&mt_b).unwrap();
        s.upsert_model(&asr).unwrap();
        assert_eq!(s.get_model("hy-mt3-q4").unwrap().unwrap(), mt_a);
        let got_asr = s.get_model("tinyasr-en").unwrap().unwrap();
        assert_eq!(got_asr.name, "tinyasr-en");
        assert_eq!(got_asr.id, asr.id);

        // list is ordered by kind then id.
        let ids: Vec<String> = s.list_models().unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, vec!["tinyasr-en", "hy-mt3-q4", "hy-mt3-q8"]);

        // Upsert existing updates fields.
        let mut updated = mt_a.clone();
        updated.progress = 0.5;
        updated.state = "downloading".into();
        updated.path = None;
        updated.description = None;
        s.upsert_model(&updated).unwrap();
        assert_eq!(s.get_model("hy-mt3-q4").unwrap().unwrap(), updated);

        // Active selection is per kind.
        s.set_active_model("mt", "hy-mt3-q8").unwrap();
        assert!(!s.get_model("hy-mt3-q4").unwrap().unwrap().is_active);
        assert!(s.get_model("hy-mt3-q8").unwrap().unwrap().is_active);
        assert!(
            s.get_model("tinyasr-en").unwrap().unwrap().is_active,
            "other kind untouched"
        );
        assert_eq!(s.active_model("mt").unwrap().unwrap().id, "hy-mt3-q8");
        assert_eq!(
            s.active_model("langpack").unwrap().unwrap().id,
            "tinyasr-en"
        );
        assert!(s.active_model("asr").unwrap().is_none());

        assert!(matches!(
            s.set_active_model("mt", "missing"),
            Err(ApiError::NotFound(_))
        ));
        assert!(matches!(
            s.set_active_model("asr", "hy-mt3-q4"),
            Err(ApiError::Invalid(_))
        ));
        // Empty kind accepts the stored kind.
        s.set_active_model("", "hy-mt3-q4").unwrap();
        assert!(s.get_model("hy-mt3-q4").unwrap().unwrap().is_active);
        assert!(!s.get_model("hy-mt3-q8").unwrap().unwrap().is_active);

        // Delete.
        assert!(s.delete_model("hy-mt3-q8").unwrap());
        assert!(!s.delete_model("hy-mt3-q8").unwrap());
        assert!(s.get_model("hy-mt3-q8").unwrap().is_none());
        assert_eq!(s.list_models().unwrap().len(), 2);
    }

    #[test]
    fn providers_crud_and_active_selection() {
        let s = Storage::open_in_memory().unwrap();
        let p1 = ProviderConfig {
            id: "openai".into(),
            name: "OpenAI".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: Some("gpt-4o-mini".into()),
            key_ref: "provider.openai".into(),
            is_active: true,
            has_key: true,
            models: Some(vec!["gpt-4o-mini".into(), "gpt-4o".into()]),
        };
        let p2 = ProviderConfig {
            id: "custom".into(),
            name: "".into(),
            base_url: "http://localhost:11434/v1".into(),
            model: None,
            key_ref: "provider.custom".into(),
            is_active: false,
            has_key: false,
            models: None,
        };
        s.upsert_provider(&p1).unwrap();
        s.upsert_provider(&p2).unwrap();
        assert_eq!(s.get_provider("openai").unwrap().unwrap(), p1);
        let got2 = s.get_provider("custom").unwrap().unwrap();
        assert_eq!(got2.name, "custom", "empty name normalized to id");
        assert_eq!(got2.models, None);
        assert_eq!(got2.has_key, false);

        let list = s.list_providers().unwrap();
        let ids: Vec<&str> = list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["custom", "openai"]);

        // Update.
        let mut p1b = p1.clone();
        p1b.model = Some("gpt-4o".into());
        p1b.models = None;
        s.upsert_provider(&p1b).unwrap();
        assert_eq!(s.get_provider("openai").unwrap().unwrap(), p1b);

        // Active selection is exclusive.
        s.set_active_provider("custom").unwrap();
        assert!(!s.get_provider("openai").unwrap().unwrap().is_active);
        assert!(s.get_provider("custom").unwrap().unwrap().is_active);
        assert!(matches!(
            s.set_active_provider("missing"),
            Err(ApiError::NotFound(_))
        ));
        assert!(s.get_provider("custom").unwrap().unwrap().is_active);

        // Delete.
        assert!(s.delete_provider("openai").unwrap());
        assert!(!s.delete_provider("openai").unwrap());
        assert_eq!(s.list_providers().unwrap().len(), 1);
    }

    #[test]
    fn terms_roundtrip_and_replace() {
        let s = Storage::open_in_memory().unwrap();
        assert!(s.get_terms().unwrap().is_empty());
        let terms = vec![
            Term {
                src: "EchoSub".into(),
                dst: "回声字幕".into(),
            },
            Term {
                src: "latency".into(),
                dst: "延迟".into(),
            },
        ];
        s.save_terms(&terms).unwrap();
        assert_eq!(s.get_terms().unwrap(), terms);

        // Saving replaces the whole glossary and preserves order.
        let terms2 = vec![
            Term {
                src: "CPU".into(),
                dst: "处理器".into(),
            },
            Term {
                src: "GPU".into(),
                dst: "显卡".into(),
            },
            Term {
                src: "VAD".into(),
                dst: "语音活动检测".into(),
            },
        ];
        s.save_terms(&terms2).unwrap();
        assert_eq!(s.get_terms().unwrap(), terms2);

        s.save_terms(&[]).unwrap();
        assert!(s.get_terms().unwrap().is_empty());
    }

    #[test]
    fn export_formats_and_file_writing() {
        let (s, sid) = setup();
        let base = 1_700_000_000_000i64;
        // Partial row must be excluded from exports.
        s.upsert_subtitle(
            sid,
            &mk_sub(3, Speaker::Their, "draft", "草稿", false),
            base + 5000,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(1, Speaker::Their, "Hello everyone", "大家好", true),
            base,
        )
        .unwrap();
        s.upsert_subtitle(
            sid,
            &mk_sub(2, Speaker::Mine, "我们先开始吧", "我们先开始吧。", true),
            base + 2000,
        )
        .unwrap();

        let records = s.export_records().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].utterance_id, 1, "oldest first");
        assert_eq!(records[1].utterance_id, 2);

        let txt = s.export_to_string("txt").unwrap();
        assert_eq!(
            txt,
            "[00:00:00] 对方: Hello everyone\n大家好\n\n[00:00:02] 我: 我们先开始吧\n我们先开始吧。\n"
        );
        let md = s.export_to_string("md").unwrap();
        assert!(md.starts_with("# EchoSub 字幕记录\n\n"));
        assert!(md.contains("- **[00:00:00] 对方**\n  - 原文：Hello everyone\n  - 译文：大家好"));
        assert!(md.contains("- **[00:00:02] 我**"));
        let srt = s.export_to_string("srt").unwrap();
        assert_eq!(
            srt,
            "1\n00:00:00,000 --> 00:00:02,000\nHello everyone\n大家好\n\n\
             2\n00:00:02,000 --> 00:00:05,000\n我们先开始吧\n我们先开始吧。\n"
        );
        let json_str = s.export_to_string("json").unwrap();
        let v: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["sourceText"], json!("Hello everyone"));
        assert_eq!(arr[0]["speaker"], json!("their"));
        assert_eq!(arr[1]["speaker"], json!("mine"));
        assert_eq!(arr[1]["isFinal"], json!(true));
        assert_eq!(arr[1]["createdAt"], json!(base + 2000));

        // Write to a nested path (directories created), returns the path string.
        let dir = tempfile::tempdir().unwrap();
        let out_path = dir.path().join("exports").join("nested").join("subs.srt");
        let returned = s.export_subtitles("srt", Some(&out_path)).unwrap();
        assert_eq!(returned, out_path.to_string_lossy().to_string());
        assert_eq!(std::fs::read_to_string(&out_path).unwrap(), srt);

        // path = None returns the rendered content.
        assert_eq!(s.export_subtitles("txt", None).unwrap(), txt);

        // Unknown format is rejected; extension lookup works.
        assert!(matches!(
            s.export_subtitles("vtt", Some(&out_path)),
            Err(ApiError::Invalid(_))
        ));
        assert!(!dir
            .path()
            .join("exports")
            .join("nested")
            .join("subs.vtt")
            .exists());
        assert_eq!(ExportFormat::parse("srt").unwrap().extension(), "srt");
    }

    #[test]
    fn batch_write_buffer_flushes_in_one_transaction() {
        let (s, sid) = setup();
        let mut buf = SubtitleWriteBuffer::new(3);
        assert!(buf.is_empty());
        assert_eq!(buf.capacity(), 3);
        assert!(!buf.should_flush(0, DEFAULT_FLUSH_INTERVAL_MS));
        assert_eq!(buf.flush(&s).unwrap(), 0);

        assert!(!buf.push(sid, mk_sub(1, Speaker::Their, "a", "甲", false), 1000));
        assert!(!buf.push(sid, mk_sub(1, Speaker::Their, "ab", "甲乙", true), 1000));
        assert!(!buf.is_full());
        assert_eq!(buf.len(), 2);
        assert!(!buf.should_flush(1199, 200));
        assert!(
            buf.should_flush(1200, 200),
            "200 ms elapsed since oldest pending"
        );
        assert!(buf.push(sid, mk_sub(2, Speaker::Mine, "b", "乙", false), 1300));
        assert!(buf.is_full());
        assert!(buf.should_flush(1300, 200));

        let n = buf.flush(&s).unwrap();
        assert_eq!(n, 3);
        assert!(buf.is_empty());
        assert!(!buf.should_flush(5000, 200));

        let page = s.list_history(&HistoryQuery::default()).unwrap();
        assert_eq!(page.total, 2, "partial->final collapsed inside the batch");
        let u1 = page.items.iter().find(|r| r.utterance_id == 1).unwrap();
        assert!(u1.is_final);
        assert_eq!(u1.translated_text, "甲乙");
        assert_eq!(u1.source_text, "ab");
        let u2 = page.items.iter().find(|r| r.utterance_id == 2).unwrap();
        assert!(!u2.is_final);
        assert_eq!(u2.speaker, Speaker::Mine);

        // Failed flush keeps the pending items for a retry.
        let mut bad = SubtitleWriteBuffer::new(2);
        bad.push(9999, mk_sub(1, Speaker::Their, "x", "y", true), 0);
        assert!(matches!(bad.flush(&s), Err(ApiError::NotFound(_))));
        assert_eq!(bad.len(), 1);
        assert_eq!(bad.pending().len(), 1);
        bad.clear();
        assert!(bad.is_empty());
    }
}
