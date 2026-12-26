//! Lookup history and favorites — same schema and file as the Python
//! edition (`dictz/storage/history.py`).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::{safedb, DictzError};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    word        TEXT NOT NULL,
    dictionary  TEXT DEFAULT '',
    looked_up   REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_word ON history(word);
CREATE INDEX IF NOT EXISTS idx_history_time ON history(looked_up DESC);
CREATE TABLE IF NOT EXISTS favorites (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    word        TEXT NOT NULL UNIQUE,
    note        TEXT DEFAULT '',
    added_at    REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_fav_word ON favorites(word);
";

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The favourites' folder came with 0.4.4.
fn upgrade(conn: &Connection) -> rusqlite::Result<()> {
    let has = conn
        .prepare("PRAGMA table_info(favorites)")?
        .query_map([], |r| r.get::<_, String>(1))?
        .flatten()
        .any(|c| c == "folder");
    if !has {
        conn.execute(
            "ALTER TABLE favorites ADD COLUMN folder TEXT DEFAULT ''",
            [],
        )?;
    }
    Ok(())
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A favourite: word, time added, note, folder.
pub type Favorite = (String, f64, String, String);

/// History + favorites database.
pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    /// Open (and create) the database at `path`.
    pub fn open(path: &Path) -> Result<Self, DictzError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::open_after_crash(path, false)
    }

    /// Open; `thorough`: check the whole file first. A damaged file is put
    /// aside and what can be read of it is kept (`safedb`).
    pub fn open_after_crash(path: &Path, thorough: bool) -> Result<Self, DictzError> {
        let (conn, broken) = safedb::open_or_renew(path, thorough, || {
            let conn = Connection::open(path)?;
            conn.execute_batch(SCHEMA)?;
            upgrade(&conn)?;
            Ok(conn)
        })?;
        if let Some(b) = broken {
            let tx = conn.unchecked_transaction()?;
            for (w, n, at) in
                safedb::rows_left(&b, "SELECT word, note, added_at FROM favorites", |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, f64>(2)?,
                    ))
                })
            {
                tx.execute(
                    "INSERT OR IGNORE INTO favorites (word, note, added_at) VALUES (?1, ?2, ?3)",
                    params![w, n, at],
                )?;
            }
            for (f, w) in safedb::rows_left(
                &b,
                "SELECT folder, word FROM favorites WHERE folder <> ''",
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            ) {
                tx.execute(
                    "UPDATE favorites SET folder = ?1 WHERE word = ?2",
                    params![f, w],
                )?;
            }
            for (w, d, at) in
                safedb::rows_left(&b, "SELECT word, dictionary, looked_up FROM history", |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, f64>(2)?,
                    ))
                })
            {
                tx.execute(
                    "INSERT INTO history (word, dictionary, looked_up) VALUES (?1, ?2, ?3)",
                    params![w, d, at],
                )?;
            }
            tx.commit()?;
        }
        Ok(Self { conn })
    }

    /// In-memory database.
    pub fn open_in_memory() -> Result<Self, DictzError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        upgrade(&conn)?;
        Ok(Self { conn })
    }

    /// Record a lookup.
    pub fn record(&self, word: &str, dictionary: &str) -> Result<(), DictzError> {
        if word.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO history (word, dictionary, looked_up) VALUES (?1, ?2, ?3)",
            params![word, dictionary, now()],
        )?;
        Ok(())
    }

    /// Most recent distinct words, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<String>, DictzError> {
        let mut st = self.conn.prepare(
            "SELECT word FROM history GROUP BY word ORDER BY MAX(looked_up) DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Delete one word from the history.
    pub fn remove_history(&self, word: &str) -> Result<(), DictzError> {
        self.conn
            .execute("DELETE FROM history WHERE word = ?1", params![word])?;
        Ok(())
    }

    /// Number of recorded lookups.
    pub fn count(&self) -> Result<i64, DictzError> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0))?)
    }

    /// Keep only the newest `max_entries` lookups. Returns rows deleted.
    pub fn purge(&self, max_entries: i64) -> Result<usize, DictzError> {
        Ok(self.conn.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY looked_up DESC, id DESC LIMIT ?1)",
            params![max_entries],
        )?)
    }

    /// Delete all favorites.
    pub fn clear_favorites(&self) -> Result<(), DictzError> {
        self.conn.execute("DELETE FROM favorites", [])?;
        Ok(())
    }

    /// Delete all history.
    pub fn clear_history(&self) -> Result<(), DictzError> {
        self.conn.execute("DELETE FROM history", [])?;
        Ok(())
    }

    /// Add a favorite (no-op when present).
    pub fn add_favorite(&self, word: &str) -> Result<(), DictzError> {
        if word.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO favorites (word, note, added_at) VALUES (?1, '', ?2)",
            params![word, now()],
        )?;
        Ok(())
    }

    /// Remove a favorite.
    pub fn remove_favorite(&self, word: &str) -> Result<(), DictzError> {
        self.conn
            .execute("DELETE FROM favorites WHERE word = ?1", params![word])?;
        Ok(())
    }

    /// Toggle; returns the new state.
    pub fn toggle_favorite(&self, word: &str) -> Result<bool, DictzError> {
        if self.is_favorite(word)? {
            self.remove_favorite(word)?;
            Ok(false)
        } else {
            self.add_favorite(word)?;
            Ok(true)
        }
    }

    /// `true` when `word` is a favorite.
    pub fn is_favorite(&self, word: &str) -> Result<bool, DictzError> {
        let mut st = self
            .conn
            .prepare("SELECT 1 FROM favorites WHERE word = ?1")?;
        Ok(st.exists(params![word])?)
    }

    /// Favorites, newest first.
    pub fn favorites(&self, limit: usize) -> Result<Vec<String>, DictzError> {
        let mut st = self
            .conn
            .prepare("SELECT word FROM favorites ORDER BY added_at DESC LIMIT ?1")?;
        let rows = st.query_map(params![limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // ------------------------------------------------ folders (0.4.4)

    /// The folders of the favourites with their word counts, by name.
    pub fn folders(&self) -> Result<Vec<(String, i64)>, DictzError> {
        let mut st = self.conn.prepare(
            "SELECT folder, COUNT(*) FROM favorites WHERE COALESCE(folder, '') <> '' GROUP BY folder",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out: Vec<(String, i64)> = rows.collect::<Result<_, _>>()?;
        out.sort_by_key(|x| (x.0.to_lowercase(), x.0.clone()));
        Ok(out)
    }

    /// The favourites of one folder, newest first.
    pub fn favorites_in(&self, folder: &str, limit: usize) -> Result<Vec<String>, DictzError> {
        let mut st = self.conn.prepare(
            "SELECT word FROM favorites WHERE folder = ?1 ORDER BY added_at DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![folder, limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// The folder a favourite is in ("" = none).
    pub fn folder_of(&self, word: &str) -> Result<String, DictzError> {
        let mut st = self
            .conn
            .prepare("SELECT COALESCE(folder, '') FROM favorites WHERE word = ?1")?;
        let mut rows = st.query(params![word])?;
        Ok(match rows.next()? {
            Some(r) => r.get(0)?,
            None => String::new(),
        })
    }

    /// Put a favourite in a folder ("" = none).
    pub fn set_folder(&self, word: &str, folder: &str) -> Result<(), DictzError> {
        self.conn.execute(
            "UPDATE favorites SET folder = ?1 WHERE word = ?2",
            params![squeeze(folder), word],
        )?;
        Ok(())
    }

    /// Rename a folder; `new` empty = its words stay, without a folder.
    pub fn rename_folder(&self, old: &str, new: &str) -> Result<(), DictzError> {
        self.conn.execute(
            "UPDATE favorites SET folder = ?1 WHERE folder = ?2",
            params![squeeze(new), old],
        )?;
        Ok(())
    }

    // ------------------------------------------------ export / import (0.3.6)

    /// (word, last time, count) per word, the last looked-up first.
    pub fn history_items(&self, limit: usize) -> Result<Vec<(String, f64, i64)>, DictzError> {
        let mut st = self.conn.prepare(
            "SELECT word, MAX(looked_up) AS t, COUNT(*) AS n FROM history GROUP BY word \
             ORDER BY t DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Every favourite, the newest first.
    pub fn favorite_items(&self, limit: usize) -> Result<Vec<Favorite>, DictzError> {
        let mut st = self.conn.prepare(
            "SELECT word, added_at, COALESCE(note, ''), COALESCE(folder, '') FROM favorites \
             ORDER BY added_at DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Add the words (word, time, count) not in the history yet; how many.
    pub fn import_history(&self, records: &[(String, f64, i64)]) -> Result<usize, DictzError> {
        let mut have: std::collections::HashSet<String> = self
            .history_items(usize::MAX >> 1)?
            .into_iter()
            .map(|r| r.0)
            .collect();
        let t0 = now();
        let tx = self.conn.unchecked_transaction()?;
        let mut added = 0;
        for (w, t, n) in records.iter().rev() {
            if have.contains(w) {
                continue;
            }
            let t = if *t != 0.0 { *t } else { t0 };
            for _ in 0..(*n).max(1) {
                tx.execute(
                    "INSERT INTO history (word, dictionary, looked_up) VALUES (?1, '', ?2)",
                    params![w, t],
                )?;
            }
            have.insert(w.clone());
            added += 1;
        }
        tx.commit()?;
        Ok(added)
    }

    /// Add the favourites not there yet; a note or a folder fills an empty
    /// one. How many were added.
    pub fn import_favorites(&self, records: &[Favorite]) -> Result<usize, DictzError> {
        let t0 = now();
        let tx = self.conn.unchecked_transaction()?;
        let mut added = 0;
        for (w, t, note, folder) in records.iter().rev() {
            let t = if *t != 0.0 { *t } else { t0 };
            let n = tx.execute(
                "INSERT OR IGNORE INTO favorites (word, note, added_at, folder) VALUES (?1, ?2, ?3, ?4)",
                params![w, note, t, folder],
            )?;
            if n > 0 {
                added += 1;
                continue;
            }
            for (what, value) in [("note", note), ("folder", folder)] {
                if !value.is_empty() {
                    let sql = format!(
                        "UPDATE favorites SET {what} = ?1 WHERE word = ?2 AND COALESCE({what}, '') = ''"
                    );
                    tx.execute(&sql, params![value, w])?;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// A favourite's note ("" = none).
    pub fn get_note(&self, word: &str) -> Result<String, DictzError> {
        let mut st = self
            .conn
            .prepare("SELECT COALESCE(note, '') FROM favorites WHERE word = ?1")?;
        let mut rows = st.query(params![word])?;
        Ok(match rows.next()? {
            Some(r) => r.get(0)?,
            None => String::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_and_favorites() {
        let h = HistoryStore::open_in_memory().unwrap();
        h.record("a", "").unwrap();
        h.record("b", "").unwrap();
        h.record("a", "").unwrap();
        let r = h.recent(10).unwrap();
        assert_eq!(r.len(), 2);
        h.clear_history().unwrap();
        assert!(h.recent(10).unwrap().is_empty());
        assert!(h.toggle_favorite("x").unwrap());
        assert!(h.is_favorite("x").unwrap());
        assert_eq!(h.favorites(10).unwrap(), vec!["x".to_string()]);
        h.set_folder("x", " okul  işi ").unwrap();
        assert_eq!(h.folders().unwrap(), vec![("okul işi".to_string(), 1)]);
        assert_eq!(h.favorites_in("okul işi", 9).unwrap(), ["x"]);
        h.rename_folder("okul işi", "").unwrap();
        assert_eq!(h.folder_of("x").unwrap(), "");
        assert!(!h.toggle_favorite("x").unwrap());
    }
}
