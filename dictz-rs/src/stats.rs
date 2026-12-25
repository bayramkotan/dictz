//! What the dictionaries hold and how much room they take (0.4.4):
//! `dct stats` and the window *Sözlükler → İstatistikler…*. Same numbers as
//! `dictz/core/stats.py`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::index::{DictionaryRow, IndexStore};

const DATABASES: [&str; 2] = ["dictz_index.db", "dictz_history.db"];

/// One dictionary.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    /// Its name.
    pub name: String,
    /// Its format.
    pub format: String,
    /// `EN → TR`, "" when not known.
    pub pair: String,
    /// Headwords.
    pub words: i64,
    /// Bytes of its own files.
    pub files: u64,
    /// Bytes of what dictz made from them.
    pub data: u64,
    /// Searched?
    pub on: bool,
}

/// All of them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Stats {
    /// In list order.
    pub dictionaries: Vec<Row>,
    /// Bytes of the index and the history.
    pub databases: u64,
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// The numbers of these dictionaries.
pub fn build(data_dir: &Path, index: &IndexStore, rows: &[DictionaryRow]) -> Stats {
    let dictionaries = rows
        .iter()
        .map(|r| {
            let fixed = index.langs_of(&r.name).unwrap_or_default();
            let pair = crate::dictident::dict_langs(
                &r.source_language,
                &r.target_language,
                &r.name,
                &fixed[2],
                &fixed[3],
            );
            Row {
                name: r.name.clone(),
                format: r.format.clone(),
                pair: pair.map(|(a, b)| format!("{a} → {b}")).unwrap_or_default(),
                words: r.word_count,
                files: crate::center::transfer::own_files(&r.path)
                    .iter()
                    .map(|p| size(p))
                    .sum(),
                data: size(&crate::articles::store_path(data_dir, &r.id))
                    + size(&crate::fulltext::index_path(data_dir, &r.id)),
                on: r.enabled,
            }
        })
        .collect();
    Stats {
        dictionaries,
        databases: DATABASES.iter().map(|n| size(&data_dir.join(n))).sum(),
    }
}

/// Dictionaries and words per format (`by_pair`: per language pair), the most
/// words first.
pub fn totals(st: &Stats, by_pair: bool) -> Vec<(String, usize, i64)> {
    let mut m: BTreeMap<&str, (usize, i64)> = BTreeMap::new();
    for d in &st.dictionaries {
        let e = m
            .entry(if by_pair { &d.pair } else { &d.format })
            .or_default();
        e.0 += 1;
        e.1 += d.words;
    }
    let mut v: Vec<_> = m
        .into_iter()
        .map(|(k, (n, w))| (k.to_string(), n, w))
        .collect();
    v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    v
}

/// `1.4 GB`, `23 MB`, `640 KB`.
pub fn human(size: u64) -> String {
    for (unit, div) in [("GB", 1u64 << 30), ("MB", 1 << 20)] {
        if size >= div {
            let v = size as f64 / div as f64;
            return if v < 10.0 {
                format!("{v:.1} {unit}")
            } else {
                format!("{v:.0} {unit}")
            };
        }
    }
    let kb = if size == 0 { 0 } else { (size >> 10).max(1) };
    format!("{kb} KB")
}

fn vacuum(f: &Path) -> rusqlite::Result<()> {
    let con = rusqlite::Connection::open(f)?;
    con.busy_timeout(std::time::Duration::from_secs(2))?;
    let free: i64 = con.query_row("PRAGMA freelist_count", [], |r| r.get(0))?;
    if free > 0 {
        con.execute_batch("VACUUM")?;
        // answers a row: not for execute_batch
        con.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    }
    Ok(())
}

/// Give the room of deleted rows back to the disk: (bytes, databases that
/// were in use). Nothing in them changes.
pub fn compact(data_dir: &Path) -> (u64, usize) {
    let mut files: Vec<PathBuf> = DATABASES.iter().map(|n| data_dir.join(n)).collect();
    for d in [crate::articles::STORE_DIR, crate::fulltext::INDEX_DIR] {
        let mut some: Vec<PathBuf> = std::fs::read_dir(data_dir.join(d))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "db"))
            .collect();
        some.sort();
        files.append(&mut some);
    }
    let (mut freed, mut busy) = (0, 0);
    for f in files.iter().filter(|f| f.is_file()) {
        let before = size(f);
        match vacuum(f) {
            Ok(()) => freed += before.saturating_sub(size(f)),
            Err(_) => busy += 1,
        }
    }
    (freed, busy)
}
