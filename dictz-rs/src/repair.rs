//! `dictz doctor --fix`: what is broken in the data folder, and putting it
//! right (0.4.3) — dictionaries whose file moved, damaged article stores,
//! leftovers of removed dictionaries. The data half of the Python edition's
//! `dictz/core/repair.py`; this edition has no parts to install.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::index::{DictionaryRow, IndexStore};
use crate::registry::{norm_path, path_id};
use crate::{articles, fulltext};

/// One thing that is wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// moved | missing | damaged | duplicate | leftover | database
    pub kind: &'static str,
    /// The dictionary or file.
    pub name: String,
    /// Where or how big.
    pub detail: String,
    /// What fixing does ("" = only the user can).
    pub fix: String,
    /// The new path, the id or the file to delete.
    pub target: String,
}

/// Where a moved file is looked for besides the dictionary folders: its own
/// folder, else the closest folder above it that is still there — never the
/// whole home folder or disk.
fn near(path: &Path) -> Option<PathBuf> {
    let mut d = path.parent()?;
    while !d.is_dir() {
        d = d.parent()?;
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    (d.parent().is_some() && !home.starts_with(d)).then(|| d.to_path_buf())
}

/// The one file with the same name in the dictionary folders.
fn find_moved(path: &Path, folders: &[PathBuf], known: &HashSet<String>) -> Option<PathBuf> {
    let mut hits: BTreeMap<String, PathBuf> = BTreeMap::new();
    for f in folders {
        for p in crate::query::scan_folder(f, true) {
            let n = norm_path(&p);
            if p.file_name() == path.file_name() && !known.contains(&n) {
                hits.insert(n, p);
            }
        }
    }
    if hits.len() == 1 {
        hits.into_values().next()
    } else {
        None
    }
}

fn damaged(db: &Path) -> bool {
    let check = || -> rusqlite::Result<String> {
        Connection::open_with_flags(
            db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
    };
    check().map(|s| s != "ok").unwrap_or(true)
}

fn start(path: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(65536).read_to_end(&mut out);
    }
    out
}

/// The dictionary of `before` that `r` repeats: as many words, and the same
/// name or the same file (0.4.4).
fn twin<'a>(r: &DictionaryRow, before: &'a [DictionaryRow]) -> Option<&'a DictionaryRow> {
    if !r.enabled || r.word_count == 0 {
        return None;
    }
    let base = |x: &DictionaryRow| {
        let n = x.name.trim_end();
        let cut = n
            .strip_suffix(')')
            .and_then(|s| s.rsplit_once(" ("))
            .filter(|(_, k)| !k.is_empty() && k.chars().all(|c| c.is_ascii_digit()))
            .map_or(n, |(b, _)| b);
        cut.trim().to_lowercase()
    };
    before.iter().find(|b| {
        b.enabled
            && b.word_count == r.word_count
            && b.path.exists()
            && (base(b) == base(r) || start(&b.path) == start(&r.path))
    })
}

/// Everything wrong with the data folder, in list order. `deep` also reads
/// the databases through.
pub fn check_data(
    data_dir: &Path,
    rows: &[DictionaryRow],
    folders: &[PathBuf],
    deep: bool,
) -> Vec<Problem> {
    let mut out = Vec::new();
    let known: HashSet<String> = rows.iter().map(|r| norm_path(&r.path)).collect();
    for (i, r) in rows.iter().enumerate() {
        let id = path_id(&r.path);
        if r.path.exists() {
            if let Some(t) = twin(r, &rows[..i]) {
                out.push(Problem {
                    kind: "duplicate",
                    name: r.name.clone(),
                    detail: format!("the same as {}", t.name),
                    fix: "switch it off".into(),
                    target: r.name.clone(),
                });
            }
            let store = articles::store_path(data_dir, &id);
            if deep && store.is_file() && damaged(&store) {
                out.push(Problem {
                    kind: "damaged",
                    name: r.name.clone(),
                    detail: store.display().to_string(),
                    fix: "read the dictionary again".into(),
                    target: id,
                });
            }
            continue;
        }
        let mut places = folders.to_vec();
        places.extend(near(&r.path));
        let found = find_moved(&r.path, &places, &known);
        out.push(Problem {
            kind: if found.is_some() { "moved" } else { "missing" },
            name: r.name.clone(),
            detail: r.path.display().to_string(),
            fix: found
                .as_ref()
                .map(|f| format!("use {}", f.display()))
                .unwrap_or_default(),
            target: found.map(|f| f.display().to_string()).unwrap_or_default(),
        });
    }
    let ids: HashSet<String> = rows.iter().map(|r| path_id(&r.path)).collect();
    for dir in [articles::STORE_DIR, fulltext::INDEX_DIR] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(data_dir.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "db"))
            .filter(|p| {
                !p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            })
            .collect();
        files.sort();
        for f in files {
            let stem = f
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if ids.contains(&stem) {
                continue;
            }
            let size = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
            out.push(Problem {
                kind: "leftover",
                name: format!("{dir}/{stem}.db"),
                detail: format!("{:.1} MB", size as f64 / 1048576.0),
                fix: "delete".into(),
                target: f.display().to_string(),
            });
        }
    }
    if deep {
        for db in [crate::paths::INDEX_DB, crate::paths::HISTORY_DB] {
            let p = data_dir.join(db);
            if p.is_file() && damaged(&p) {
                out.push(Problem {
                    kind: "database",
                    name: db.into(),
                    detail: p.display().to_string(),
                    fix: "set it aside and start a new one".into(),
                    target: p.display().to_string(),
                });
            }
        }
    }
    out
}

/// Put one problem of the dictionaries right. A dictionary that must be read
/// again afterwards is opened by the caller (`moved`, `damaged`); a broken
/// database is set aside with [`set_aside`]. `false` = not possible.
pub fn fix_data(data_dir: &Path, index: &IndexStore, p: &Problem) -> bool {
    let drop_stores = |id: &str| {
        let _ = std::fs::remove_file(articles::store_path(data_dir, id));
        let _ = std::fs::remove_file(fulltext::index_path(data_dir, id));
    };
    match p.kind {
        "moved" => {
            let new = Path::new(&p.target);
            let old = path_id(Path::new(&p.detail));
            index.relocate(&p.name, new);
            crate::groups::Groups::open(Some(data_dir)).replace_id(&old, &path_id(new));
            drop_stores(&old);
            true
        }
        "damaged" => {
            drop_stores(&p.target);
            index.forget_stamp(&p.name);
            true
        }
        "duplicate" => index.set_enabled(&p.name, false).is_ok(),
        "leftover" => std::fs::remove_file(&p.target).is_ok(),
        _ => false,
    }
}

/// A broken database gets the ending `.broken`; a new one is made at the next
/// start. The database must not be open.
pub fn set_aside(p: &Problem) -> bool {
    std::fs::rename(&p.target, format!("{}.broken", p.target)).is_ok()
}
