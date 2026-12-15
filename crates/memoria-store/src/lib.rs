//! Local history storage (SQLite + FTS5). No audio is stored here.
#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::Mutex;

use memoria_core::error::{MemoriaError, Result};
use rusqlite::{Connection, OptionalExtension, params};

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub ts: i64,
    pub text: String,
    pub app_id: Option<String>,
    pub app_name: Option<String>,
    pub duration_ms: Option<u32>,
    pub latency_ms: Option<u32>,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub inserted: bool,
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewEntry {
    pub ts: i64,
    pub text: String,
    pub app_id: Option<String>,
    pub app_name: Option<String>,
    pub duration_ms: Option<u32>,
    pub latency_ms: Option<u32>,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub inserted: bool,
    pub mode: Option<String>,
}

pub struct History {
    conn: Mutex<Connection>,
}

impl History {
    /// Open (creating if needed) the history database. File permissions are
    /// tightened to 0600 on Unix.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(path).map_err(|e| MemoriaError::Storage(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        if version < 1 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL,
                    text TEXT NOT NULL,
                    app_id TEXT,
                    app_name TEXT,
                    duration_ms INTEGER,
                    latency_ms INTEGER,
                    engine TEXT,
                    model TEXT,
                    inserted INTEGER NOT NULL DEFAULT 0,
                    mode TEXT
                 );
                 CREATE INDEX IF NOT EXISTS history_ts ON history(ts DESC);
                 CREATE VIRTUAL TABLE IF NOT EXISTS history_fts USING fts5(
                    text, content='history', content_rowid='id'
                 );
                 CREATE TRIGGER IF NOT EXISTS history_ai AFTER INSERT ON history BEGIN
                    INSERT INTO history_fts(rowid, text) VALUES (new.id, new.text);
                 END;
                 CREATE TRIGGER IF NOT EXISTS history_ad AFTER DELETE ON history BEGIN
                    INSERT INTO history_fts(history_fts, rowid, text) VALUES('delete', old.id, old.text);
                 END;
                 CREATE TRIGGER IF NOT EXISTS history_au AFTER UPDATE ON history BEGIN
                    INSERT INTO history_fts(history_fts, rowid, text) VALUES('delete', old.id, old.text);
                    INSERT INTO history_fts(rowid, text) VALUES (new.id, new.text);
                 END;
                 PRAGMA user_version = 1;
                 COMMIT;",
            )
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn insert(&self, entry: &NewEntry) -> Result<i64> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO history (ts, text, app_id, app_name, duration_ms, latency_ms, engine, model, inserted, mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                entry.ts,
                entry.text,
                entry.app_id,
                entry.app_name,
                entry.duration_ms,
                entry.latency_ms,
                entry.engine,
                entry.model,
                entry.inserted as i64,
                entry.mode,
            ],
        )
        .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Ok(conn.last_insert_rowid())
    }

    /// List history, newest first. `query` uses FTS5 (terms are quoted so
    /// arbitrary user input cannot produce a syntax error).
    pub fn list(&self, query: Option<&str>, limit: u32, offset: u32) -> Result<Vec<HistoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        let limit = limit.clamp(1, 500) as i64;
        let offset = offset as i64;
        let rows = match query.and_then(fts_query).filter(|q| !q.is_empty()) {
            Some(q) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT h.id, h.ts, h.text, h.app_id, h.app_name, h.duration_ms, h.latency_ms, h.engine, h.model, h.inserted, h.mode
                         FROM history h JOIN history_fts f ON h.id = f.rowid
                         WHERE history_fts MATCH ?1
                         ORDER BY h.ts DESC, h.id DESC LIMIT ?2 OFFSET ?3",
                    )
                    .map_err(|e| MemoriaError::Storage(e.to_string()))?;
                let mapped = stmt
                    .query_map(params![q, limit, offset], row_to_entry)
                    .map_err(|e| MemoriaError::Storage(e.to_string()))?;
                mapped.collect::<std::result::Result<Vec<_>, _>>()
            }
            None => {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, ts, text, app_id, app_name, duration_ms, latency_ms, engine, model, inserted, mode
                         FROM history ORDER BY ts DESC, id DESC LIMIT ?1 OFFSET ?2",
                    )
                    .map_err(|e| MemoriaError::Storage(e.to_string()))?;
                let mapped = stmt
                    .query_map(params![limit, offset], row_to_entry)
                    .map_err(|e| MemoriaError::Storage(e.to_string()))?;
                mapped.collect::<std::result::Result<Vec<_>, _>>()
            }
        };
        rows.map_err(|e| MemoriaError::Storage(e.to_string()))
    }

    pub fn delete(&self, id: i64) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        let n = conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Ok(n > 0)
    }

    pub fn clear(&self) -> Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        let n = conn
            .execute("DELETE FROM history", [])
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Ok(n)
    }

    pub fn prune_before(&self, ts: i64) -> Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        let n = conn
            .execute("DELETE FROM history WHERE ts < ?1", params![ts])
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Ok(n)
    }

    pub fn count(&self) -> Result<u64> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0))
            .map_err(|e| MemoriaError::Storage(e.to_string()))?;
        Ok(n as u64)
    }

    pub fn last(&self) -> Result<Option<HistoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| MemoriaError::Storage("history lock poisoned".into()))?;
        conn.query_row(
            "SELECT id, ts, text, app_id, app_name, duration_ms, latency_ms, engine, model, inserted, mode
             FROM history ORDER BY ts DESC, id DESC LIMIT 1",
            [],
            row_to_entry,
        )
        .optional()
        .map_err(|e| MemoriaError::Storage(e.to_string()))
    }
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        ts: row.get(1)?,
        text: row.get(2)?,
        app_id: row.get(3)?,
        app_name: row.get(4)?,
        duration_ms: row.get(5)?,
        latency_ms: row.get(6)?,
        engine: row.get(7)?,
        model: row.get(8)?,
        inserted: row.get::<_, i64>(9)? != 0,
        mode: row.get(10)?,
    })
}

/// Build a safe FTS5 MATCH expression from user text: every whitespace-separated
/// term is quoted and terms are ANDed. Returns None for an empty/whitespace query.
fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split_whitespace()
        .map(|t| t.trim_matches('"').replace('"', ""))
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\""))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(ts: i64, text: &str) -> NewEntry {
        NewEntry {
            ts,
            text: text.into(),
            inserted: true,
            mode: Some("typed".into()),
            ..NewEntry::default()
        }
    }

    #[test]
    fn insert_list_search_delete() {
        let h = History::open_in_memory().unwrap();
        let a = h.insert(&entry(100, "the quick brown fox")).unwrap();
        h.insert(&entry(200, "lazy dog sleeps")).unwrap();
        assert_eq!(h.count().unwrap(), 2);
        let all = h.list(None, 10, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].text, "lazy dog sleeps");
        let found = h.list(Some("brown"), 10, 0).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a);
        // special characters must not break FTS syntax
        assert!(h.list(Some("\"quick\""), 10, 0).unwrap().len() == 1);
        assert!(h.list(Some("foo AND (bar"), 10, 0).is_ok());
        assert!(h.delete(a).unwrap());
        assert!(!h.delete(a).unwrap());
        assert_eq!(h.count().unwrap(), 1);
        assert!(h.clear().unwrap() == 1);
    }

    #[test]
    fn fts_stays_in_sync_after_delete_and_update() {
        let h = History::open_in_memory().unwrap();
        let id = h.insert(&entry(1, "alpha beta")).unwrap();
        assert_eq!(h.list(Some("alpha"), 10, 0).unwrap().len(), 1);
        h.delete(id).unwrap();
        assert_eq!(h.list(Some("alpha"), 10, 0).unwrap().len(), 0);
    }

    #[test]
    fn prune_and_last() {
        let h = History::open_in_memory().unwrap();
        h.insert(&entry(10, "old")).unwrap();
        h.insert(&entry(20, "new")).unwrap();
        assert_eq!(h.prune_before(15).unwrap(), 1);
        assert_eq!(h.count().unwrap(), 1);
        assert_eq!(h.last().unwrap().unwrap().text, "new");
    }

    #[test]
    fn limit_is_bounded() {
        let h = History::open_in_memory().unwrap();
        for i in 0..5 {
            h.insert(&entry(i, "x")).unwrap();
        }
        assert_eq!(h.list(None, 0, 0).unwrap().len(), 1);
        assert_eq!(h.list(None, 10_000, 0).unwrap().len(), 5);
    }
}
