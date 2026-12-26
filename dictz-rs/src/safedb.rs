//! Databases of dictz's own that open again after a power cut (0.4.4).
//!
//! A damaged file is put aside as `NAME.broken` (one is kept) and a new one is
//! made: the index is built again from the dictionaries, of the history and the
//! favourites everything that can still be read is copied over. Before 0.4.4
//! dictz did not start any more. Same as `dictz/storage/safedb.py`.

use crate::DictzError;
use rusqlite::{Connection, ErrorCode};
use std::path::{Path, PathBuf};

fn beside(path: &Path, tail: &str) -> PathBuf {
    let mut n = path.as_os_str().to_os_string();
    n.push(tail);
    PathBuf::from(n)
}

/// Is the file itself broken (not: locked, disk full, no permission)?
fn damaged(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

/// `dictz_index.db` → `dictz_index.db.broken`.
fn put_aside(path: &Path) -> std::io::Result<PathBuf> {
    let broken = beside(path, ".broken");
    for s in ["-wal", "-shm", "-journal"] {
        let _ = std::fs::rename(beside(path, s), beside(&broken, s));
    }
    std::fs::rename(path, &broken)?;
    Ok(broken)
}

/// A thorough look (after a crash): `false` = damaged.
pub fn check(path: &Path) -> bool {
    if !path.is_file() {
        return true;
    }
    let ask = || -> rusqlite::Result<String> {
        Connection::open(path)?.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
    };
    match ask() {
        Ok(s) => s == "ok",
        Err(e) => !damaged(&e),
    }
}

/// `connect()`; when the file is damaged it is put aside and `connect()` makes
/// a new one. `thorough`: look at the whole file first (after a crash). Returns
/// the damaged file too (`None` = all was well).
pub fn open_or_renew(
    path: &Path,
    thorough: bool,
    connect: impl Fn() -> rusqlite::Result<Connection>,
) -> Result<(Connection, Option<PathBuf>), DictzError> {
    if !thorough || check(path) {
        match connect() {
            Ok(c) => return Ok((c, None)),
            Err(e) if !damaged(&e) => return Err(e.into()),
            Err(_) => {}
        }
    }
    let broken = put_aside(path)?;
    Ok((connect()?, Some(broken)))
}

/// The rows of `sql` that can still be read, up to the damaged place.
pub fn rows_left<T>(
    broken: &Path,
    sql: &str,
    row: impl Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Vec<T> {
    let mut out = Vec::new();
    let Ok(con) = Connection::open(broken) else {
        return out;
    };
    if let Ok(mut st) = con.prepare(sql) {
        if let Ok(mut rows) = st.query([]) {
            while let Ok(Some(r)) = rows.next() {
                match row(r) {
                    Ok(t) => out.push(t),
                    Err(_) => break,
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::history::HistoryStore;
    use crate::index::IndexStore;

    #[test]
    fn damaged_files_open_again() {
        let dir = std::env::temp_dir().join(format!("dictz-safedb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (ix, hs) = (dir.join("i.db"), dir.join("h.db"));
        for f in [&ix, &hs] {
            std::fs::write(f, b"no database at all ".repeat(300)).unwrap();
        }
        IndexStore::open(&ix).unwrap();
        HistoryStore::open(&hs)
            .unwrap()
            .record("house", "")
            .unwrap();
        assert!(dir.join("i.db.broken").is_file() && dir.join("h.db.broken").is_file());
        assert_eq!(
            HistoryStore::open(&hs).unwrap().recent(5).unwrap(),
            ["house"]
        );
        // damaged in the middle: what is before the place stays
        {
            let h = HistoryStore::open(&hs).unwrap();
            for i in 0..4000 {
                h.record(&format!("word{i}"), "").unwrap();
            }
            h.add_favorite("çay").unwrap();
        }
        let mut b = std::fs::read(&hs).unwrap();
        let n = b.len();
        b[n / 2..n / 2 + 9000].fill(0xA5);
        std::fs::write(&hs, b).unwrap();
        let h = HistoryStore::open_after_crash(&hs, true).unwrap();
        assert!(h.is_favorite("çay").unwrap());
        assert!(h.recent(9999).unwrap().len() > 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
