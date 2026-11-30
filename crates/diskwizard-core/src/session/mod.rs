//! SQLite-backed resumable session store (rusqlite, WAL mode, tuned pragmas
//! — BUILD-PLAN §5). Nodes are stored as JSON rows keyed by (session, record);
//! the scan state table carries stage checkpoints.

use crate::error::{Error, Result};
use crate::scan::FileNode;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct SessionStore {
    conn: Connection,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub device: String,
    pub created_at: i64,
}

impl SessionStore {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions(
                id TEXT PRIMARY KEY,
                device TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS nodes(
                session_id TEXT NOT NULL,
                record INTEGER NOT NULL,
                node_json TEXT NOT NULL,
                PRIMARY KEY(session_id, record)
             );
             CREATE TABLE IF NOT EXISTS scan_state(
                session_id TEXT PRIMARY KEY,
                stage TEXT NOT NULL,
                records_done INTEGER NOT NULL,
                records_total INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn create_session(&self, device: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO sessions(id, device, created_at) VALUES(?1, ?2, ?3)",
            params![id, device, now_ms()],
        )?;
        Ok(id)
    }

    /// Checkpoint a batch of nodes (upsert — resumable across re-walks).
    pub fn save_nodes(&self, session: &str, nodes: &[FileNode]) -> Result<usize> {
        let mut n = 0usize;
        for node in nodes {
            let json = serde_json::to_string(node).map_err(|e| {
                Error::Session(rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })?;
            self.conn.execute(
                "INSERT OR REPLACE INTO nodes(session_id, record, node_json) VALUES(?1, ?2, ?3)",
                params![session, node.record as i64, json],
            )?;
            n += 1;
        }
        Ok(n)
    }

    pub fn save_checkpoint(&self, session: &str, stage: &str, done: u64, total: u64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO scan_state(session_id, stage, records_done, records_total, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![session, stage, done as i64, total as i64, now_ms()],
        )?;
        Ok(())
    }

    pub fn load_nodes(&self, session: &str) -> Result<Vec<FileNode>> {
        let mut stmt = self
            .conn
            .prepare("SELECT node_json FROM nodes WHERE session_id = ?1")?;
        let rows = stmt.query_map(params![session], |row| row.get::<_, String>(0))?;
        let mut out = Vec::<FileNode>::new();
        for row in rows {
            let json: String = row?;
            match serde_json::from_str(&json) {
                Ok(node) => out.push(node),
                // A torn checkpoint row (corrupt JSON) is skipped, not fatal;
                // the rest of the batch survives.
                Err(_) => tracing::warn!(session, "skipping corrupt node row in session"),
            }
        }
        out.sort_by_key(|n| n.record);
        Ok(out)
    }

    pub fn load_checkpoint(&self, session: &str) -> Result<Option<(String, u64, u64)>> {
        let row = self
            .conn
            .query_row(
                "SELECT stage, records_done, records_total FROM scan_state WHERE session_id = ?1",
                params![session],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(s, d, t)| (s, d.max(0) as u64, t.max(0) as u64)))
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionInfo>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, device, created_at FROM sessions ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(SessionInfo {
                id: r.get(0)?,
                device: r.get(1)?,
                created_at: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Confidence;

    fn node(record: u64, name: &str) -> FileNode {
        FileNode {
            record,
            sequence: 1,
            parent_record: 5,
            name: name.into(),
            is_directory: false,
            deleted: false,
            size: 10,
            initialized: 10,
            runs: None,
            resident: Some((80, 10)),
            times: Default::default(),
            confidence: Confidence::High,
            category: "other".to_string(),
        }
    }

    #[test]
    fn save_load_and_checkpoint_roundtrip() {
        let dir = std::env::temp_dir().join(format!("dw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = dir.join("s.db");
        p.set_extension(format!("{}.db", uuid::Uuid::new_v4().simple()));
        {
            let store = SessionStore::open(&p).unwrap();
            let session = store.create_session("image:test").unwrap();
            store
                .save_nodes(&session, &[node(7, "a.txt"), node(8, "b.txt")])
                .unwrap();
            store.save_checkpoint(&session, "quick", 2, 8).unwrap();
        }
        let store = SessionStore::open(&p).unwrap();
        let sessions = store.list_sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        let nodes = store.load_nodes(&sessions[0].id).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].name, "a.txt");
        assert_eq!(nodes[0].resident, Some((80, 10)));
        let cp = store.load_checkpoint(&sessions[0].id).unwrap().unwrap();
        assert_eq!(cp.0, "quick");
        assert_eq!((cp.1, cp.2), (2, 8));
        std::fs::remove_dir_all(&dir).ok();
    }
}
