//! Full-text search: find words inside the articles (0.4.3).
//!
//! Same files and rules as the Python edition (`dictz/storage/fulltext.py`,
//! which describes the format): one contentless FTS5 table per dictionary in
//! `fulltext/<id>.db`, its row numbers those of the article store.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::articles;
use crate::DictzError;

/// Written into every index; another version = built again.
pub const INDEX_VERSION: &str = "1";
/// Folder inside the data folder.
pub const INDEX_DIR: &str = "fulltext";
/// How the searched words are joined.
pub const MODES: &[&str] = &["all", "any", "phrase", "near", "regex"];
const NEAR: usize = 10;
/// Before a found word in a snippet.
pub const OPEN: char = '\u{2}';
/// After a found word in a snippet.
pub const CLOSE: char = '\u{3}';
const TOKENS: &str = "tokenize='unicode61 remove_diacritics 2'";

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// A space around every Chinese character and kana.
pub fn split_cjk(text: &str) -> String {
    if !text.chars().any(is_cjk) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if is_cjk(c) {
            out.push(' ');
            out.push(c);
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// The words of an article: tags gone (a tag inside a word does not split
/// it, a block does), entities decoded.
pub fn index_text(definition: &str) -> String {
    static DROP: OnceLock<Regex> = OnceLock::new();
    static INLINE: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    if !definition.contains('<') {
        return split_cjk(&crate::html::decode_entities(definition));
    }
    let drop = DROP.get_or_init(|| {
        Regex::new(r"(?is)<script\b.*?</script\b[^>]*>|<style\b.*?</style\b[^>]*>").expect("regex")
    });
    let inline = INLINE.get_or_init(|| {
        Regex::new(
            r"(?i)</?(?:b|i|u|em|strong|font|span|sub|sup|a|small|big|c|k|tt|s)(?:\s[^>]*)?>",
        )
        .expect("regex")
    });
    let tag = TAG.get_or_init(|| Regex::new(r"<[^>]*>").expect("regex"));
    let s = drop.replace_all(definition, " ");
    let s = inline.replace_all(&s, "");
    let s = tag.replace_all(&s, " ");
    split_cjk(&crate::html::decode_entities(&s))
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", split_cjk(s).trim().replace('"', "\"\""))
}

fn has_word(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

/// What the user typed → an FTS5 query ("" = nothing to search).
///
/// `"two words"` is a phrase, `wor*` a beginning, `-word` must not be there.
/// `mode` joins the rest: every word (`all`), one of them (`any`), the whole
/// text as it is (`phrase`), close together (`near`).
pub fn match_query(query: &str, mode: &str) -> String {
    static PART: OnceLock<Regex> = OnceLock::new();
    if mode == "phrase" {
        let q = query.replace('"', " ");
        let q = q.trim();
        return if has_word(q) {
            quoted(q)
        } else {
            String::new()
        };
    }
    let part = PART.get_or_init(|| Regex::new(r#"(-?)"([^"]*)"|(\S+)"#).expect("regex"));
    let mut want: Vec<String> = Vec::new();
    let mut drop: Vec<String> = Vec::new();
    for c in part.captures_iter(query) {
        let (minus, text, star) = match c.get(3) {
            None => (
                c.get(1).is_some_and(|m| !m.as_str().is_empty()),
                c.get(2).map_or("", |m| m.as_str()).to_string(),
                "",
            ),
            Some(m) => {
                let t = m.as_str();
                let minus = t.starts_with('-') && t.chars().count() > 1;
                let t = if minus { &t[1..] } else { t }.replace('"', "");
                let star = if t.ends_with('*') { "*" } else { "" };
                (minus, t.trim_end_matches('*').to_string(), star)
            }
        };
        if has_word(&text) {
            let w = quoted(&text) + star;
            if minus {
                drop.push(w);
            } else {
                want.push(w);
            }
        }
    }
    if want.is_empty() {
        return String::new();
    }
    let mut q = if mode == "near" && want.len() > 1 {
        format!("NEAR({}, {})", want.join(" "), NEAR)
    } else {
        want.join(if mode == "any" { " OR " } else { " AND " })
    };
    if !drop.is_empty() {
        q = format!("({q})");
        for d in drop {
            q += &format!(" NOT {d}");
        }
    }
    q
}

/// A found article.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The dictionary's name.
    pub dictionary: String,
    /// The article's headword.
    pub headword: String,
    /// Text around the found words, those between [`OPEN`] and [`CLOSE`].
    pub snippet: String,
}

/// `DATA/fulltext/<id>.db`.
pub fn index_path(data_dir: &Path, dict_id: &str) -> PathBuf {
    data_dir.join(INDEX_DIR).join(format!("{dict_id}.db"))
}

/// The dictionary's index exists and fits its article store.
pub fn is_ready(data_dir: &Path, dict_id: &str) -> bool {
    let (Some(meta), Some(store)) = (
        articles::read_meta(&index_path(data_dir, dict_id)),
        articles::read_meta(&articles::store_path(data_dir, dict_id)),
    ) else {
        return false;
    };
    meta.get("version").map(String::as_str) == Some(INDEX_VERSION)
        && meta.get("stamp") == store.get("stamp")
}

fn open_ro(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

/// The dictionary file of a store (ZIM articles are read from it).
fn source(data_dir: &Path, dict_id: &str) -> Option<std::path::PathBuf> {
    crate::registry::Registry::new(Some(data_dir.join("dictionaries.json")))
        .items
        .iter()
        .find(|e| e.id == dict_id)
        .map(|e| e.path.clone().into())
}

/// Index one dictionary's articles; returns their count, or `None` when
/// `progress(done, total)` answered `false` (stop). Written to a temporary
/// file and renamed: a stopped build leaves nothing half done.
pub fn build(
    data_dir: &Path,
    dict_id: &str,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Option<usize>, DictzError> {
    let store = articles::store_path(data_dir, dict_id);
    let meta = articles::read_meta(&store)
        .ok_or_else(|| DictzError::NotFound(store.display().to_string()))?;
    let total: usize = meta
        .get("word_count")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let source = source(data_dir, dict_id);
    let target = index_path(data_dir, dict_id);
    std::fs::create_dir_all(data_dir.join(INDEX_DIR))?;
    let tmp = data_dir
        .join(INDEX_DIR)
        .join(format!(".{dict_id}.db.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let res = (|| -> Result<Option<usize>, DictzError> {
        let src = open_ro(&store)?;
        let mut con = Connection::open(&tmp)?;
        con.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;")?;
        con.execute_batch(&format!(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE VIRTUAL TABLE body USING fts5(text, content='', {TOKENS});"
        ))?;
        let tx = con.transaction()?;
        let mut n = 0usize;
        {
            let mut ins = tx.prepare("INSERT INTO body (rowid, text) VALUES (?1, ?2)")?;
            let mut st = src.prepare("SELECT id, z, body FROM articles ORDER BY id")?;
            let mut rows = st.query([])?;
            if !progress(0, total.max(1)) {
                return Ok(None);
            }
            while let Some(r) = rows.next()? {
                let id: i64 = r.get(0)?;
                let z: i64 = r.get(1)?;
                let body = r.get_ref(2)?.as_bytes().unwrap_or_default();
                ins.execute(params![
                    id,
                    index_text(&articles::unpack(z, body, source.as_deref()))
                ])?;
                n += 1;
                if n.is_multiple_of(2000) && !progress(n, total.max(n)) {
                    return Ok(None);
                }
            }
        }
        for (k, v) in [
            ("version", INDEX_VERSION.to_string()),
            ("stamp", meta.get("stamp").cloned().unwrap_or_default()),
            ("count", n.to_string()),
        ] {
            tx.execute("INSERT INTO meta VALUES (?1, ?2)", params![k, v])?;
        }
        tx.commit()?;
        progress(n, total.max(n));
        Ok(Some(n))
    })();
    match res {
        Ok(Some(n)) => {
            std::fs::rename(&tmp, &target)?;
            Ok(Some(n))
        }
        other => {
            let _ = std::fs::remove_file(&tmp);
            other
        }
    }
}

/// SQLite's own snippets, so both editions show the same.
fn snippets(rows: &[(String, String)], query: &str) -> Result<Vec<String>, DictzError> {
    let mem = Connection::open_in_memory()?;
    mem.execute_batch(&format!(
        "CREATE VIRTUAL TABLE s USING fts5(text, {TOKENS});"
    ))?;
    for (i, (_, d)) in rows.iter().enumerate() {
        let text = index_text(d)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        mem.execute(
            "INSERT INTO s (rowid, text) VALUES (?1, ?2)",
            params![i as i64 + 1, text],
        )?;
    }
    let mut out = vec![String::new(); rows.len()];
    let mut st =
        mem.prepare("SELECT rowid, snippet(s, 0, ?1, ?2, '…', 18) FROM s WHERE s MATCH ?3")?;
    let got = st.query_map(params![OPEN.to_string(), CLOSE.to_string(), query], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    for g in got {
        let (i, s) = g?;
        if let Some(o) = out.get_mut((i - 1) as usize) {
            *o = join_cjk(&s);
        }
    }
    Ok(out)
}

/// Take back the spaces [`split_cjk`] put between characters.
fn join_cjk(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mark = |c: &char| *c == OPEN || *c == CLOSE;
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let before = out.iter().rev().find(|x| !mark(x)).copied();
            let after = chars[i + 1..].iter().take(3).find(|x| !mark(x)).copied();
            if let (Some(b), Some(a)) = (before, after) {
                if (is_cjk(b) && (is_cjk(a) || !a.is_alphanumeric()))
                    || (is_cjk(a) && !b.is_alphanumeric())
                {
                    continue;
                }
            }
        }
        out.push(c);
    }
    out.into_iter().collect()
}

/// Best articles of one dictionary for an FTS5 `query` ([`match_query`]).
pub fn search_one(
    data_dir: &Path,
    dict_id: &str,
    name: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Hit>, DictzError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let con = open_ro(&index_path(data_dir, dict_id))?;
    let ids: Vec<i64> = con
        .prepare("SELECT rowid FROM body WHERE body MATCH ?1 ORDER BY rank, rowid LIMIT ?2")?
        .query_map(params![query, limit as i64], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let source = source(data_dir, dict_id);
    let src = open_ro(&articles::store_path(data_dir, dict_id))?;
    let mut st = src.prepare("SELECT word, z, body FROM articles WHERE id = ?1")?;
    let mut rows: Vec<(String, String)> = Vec::new();
    for id in ids {
        let row = st
            .query_row([id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })
            .optional()?;
        if let Some((w, z, b)) = row {
            rows.push((w, articles::unpack(z, &b, source.as_deref())));
        }
    }
    let texts = snippets(&rows, query)?;
    Ok(rows
        .into_iter()
        .zip(texts)
        .map(|((w, _), s)| Hit {
            dictionary: name.to_string(),
            headword: w,
            snippet: s,
        })
        .collect())
}

/// The found part marked, with some words around it.
fn around(text: &[char], a: usize, b: usize) -> String {
    let (mut start, mut end) = (a.saturating_sub(60), (b + 80).min(text.len()));
    while start > 0 && !text[start - 1].is_whitespace() && a - start < 80 {
        start -= 1;
    }
    while end < text.len() && !text[end].is_whitespace() && end - b < 100 {
        end += 1;
    }
    let part = |x: usize, y: usize| text[x..y].iter().collect::<String>();
    format!(
        "{}{}{OPEN}{}{CLOSE}{}{}",
        if start > 0 { "…" } else { "" },
        part(start, a),
        part(a, b),
        part(b, end),
        if end < text.len() { "…" } else { "" }
    )
}

/// Articles whose text `rx` matches, in the dictionary's order. Reads every
/// article (no index can answer this), stops at `limit`; `None` when
/// `progress(done, total)` answered `false`.
pub fn search_regex(
    data_dir: &Path,
    dict_id: &str,
    name: &str,
    rx: &regex::Regex,
    limit: usize,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Option<Vec<Hit>>, DictzError> {
    let store = articles::store_path(data_dir, dict_id);
    let total: usize = articles::read_meta(&store)
        .and_then(|m| m.get("word_count").and_then(|n| n.parse().ok()))
        .unwrap_or(0);
    let source = source(data_dir, dict_id);
    let src = open_ro(&store)?;
    let mut st = src.prepare("SELECT word, z, body FROM articles ORDER BY id")?;
    let mut rows = st.query([])?;
    let (mut out, mut n) = (Vec::new(), 0usize);
    while let Some(r) = rows.next()? {
        if n.is_multiple_of(2000) && !progress(n, total.max(n + 1)) {
            return Ok(None);
        }
        n += 1;
        let body = r.get_ref(2)?.as_bytes().unwrap_or_default();
        let text = index_text(&articles::unpack(r.get(1)?, body, source.as_deref()));
        let text = join_cjk(&text.split_whitespace().collect::<Vec<_>>().join(" "));
        if let Some(m) = rx.find(&text).filter(|m| !m.is_empty()) {
            let a = text[..m.start()].chars().count();
            let b = a + m.as_str().chars().count();
            out.push(Hit {
                dictionary: name.to_string(),
                headword: r.get(0)?,
                snippet: around(&text.chars().collect::<Vec<_>>(), a, b),
            });
            if out.len() >= limit {
                break;
            }
        }
    }
    progress(total.max(1), total.max(1));
    Ok(Some(out))
}

/// Dictionaries the reader took out of this search (`no_fulltext`).
fn left_out(data_dir: &Path) -> Vec<String> {
    crate::registry::Registry::new(Some(data_dir.join("dictionaries.json")))
        .items
        .iter()
        .filter(|e| e.view.no_fulltext)
        .map(|e| e.id.clone())
        .collect()
}

/// Search dictionaries `(id, name)` in order, at most `limit` articles each.
/// A missing index is built first; `on_build(name, done, total)` answers
/// `false` to stop (then `None`). `regex`: a regular expression, read from
/// the articles themselves.
pub fn search(
    data_dir: &Path,
    rows: &[(String, String)],
    text: &str,
    mode: &str,
    limit: usize,
    on_build: &mut dyn FnMut(&str, usize, usize) -> bool,
) -> Option<Vec<Hit>> {
    let skip = if rows.len() > 1 {
        left_out(data_dir)
    } else {
        Vec::new()
    };
    let rows = rows.iter().filter(|r| !skip.contains(&r.0));
    let mut out = Vec::new();
    if mode == "regex" {
        let text = crate::text::py_strip(text);
        let Ok(rx) = regex::RegexBuilder::new(text)
            .case_insensitive(true)
            .build()
        else {
            return Some(out);
        };
        for (id, name) in rows.filter(|_| !text.is_empty()) {
            match search_regex(data_dir, id, name, &rx, limit, &mut |d, t| {
                on_build(name, d, t)
            }) {
                Ok(Some(hits)) => out.extend(hits),
                Ok(None) => return None,
                Err(_) => {}
            }
        }
        return Some(out);
    }
    let q = match_query(text, mode);
    if q.is_empty() {
        return Some(out);
    }
    for (id, name) in rows {
        if !is_ready(data_dir, id) {
            match build(data_dir, id, &mut |d, t| on_build(name, d, t)) {
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(_) => continue, // its article store is missing or unreadable
            }
        }
        out.extend(search_one(data_dir, id, name, &q, limit).unwrap_or_default());
    }
    Some(out)
}
