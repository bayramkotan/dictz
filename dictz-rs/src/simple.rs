//! DictD (`.index` + `.dict` / `.dict.dz`) and XDXF (`.xdxf`, `.xdxf.dz`)
//! dictionaries (0.3.4, formats I). Same rules and output as
//! `dictz/parsers/simple.py`; `tests/parity.rs` compares them with
//! `tests/data/parity/simple_golden.json`.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::text::py_strip;
use crate::wordtable::WordTable;
use crate::{Dictionary, DictionaryMetadata, DictzError};

const B64: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What a reader found: title, description, languages and the articles.
#[derive(Debug, Default)]
pub struct Parsed {
    /// Title (`""` = the file's name).
    pub name: String,
    /// Description.
    pub description: String,
    /// Source language as written in the file.
    pub source: String,
    /// Target language.
    pub target: String,
    /// (headword, article) in file order, each headword once.
    pub entries: Vec<(String, String)>,
}

/// DictD's base-64 number (big-endian, `A` = 0); `None` when broken.
pub fn dictd_number(s: &str) -> Option<u64> {
    let mut n: u64 = 0;
    for c in s.chars() {
        let v = B64.find(c)? as u64;
        n = n.checked_mul(64)?.checked_add(v)?;
    }
    Some(n)
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('<') {
        match rest[a..].find('>') {
            Some(b) => {
                out.push_str(&rest[..a]);
                rest = &rest[a + b + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Tags out, entities decoded, whitespace collapsed.
fn text_of(fragment: &str) -> String {
    crate::html::decode_entities(&strip_tags(fragment))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn read_maybe_gz(path: &Path) -> Result<Vec<u8>, DictzError> {
    let raw = std::fs::read(path).map_err(DictzError::Io)?;
    let low = path.to_string_lossy().to_lowercase();
    if low.ends_with(".dz") || low.ends_with(".gz") {
        let mut out = Vec::new();
        flate2::read::MultiGzDecoder::new(&raw[..])
            .read_to_end(&mut out)
            .map_err(|e| DictzError::Malformed(format!("{}: {e}", path.display())))?;
        return Ok(out);
    }
    Ok(raw)
}

/// Read a DictD dictionary from its `.index`.
pub fn read_dictd(index: &Path) -> Result<Parsed, DictzError> {
    let full = index.to_string_lossy().to_string();
    let base = &full[..full.len().saturating_sub(".index".len())];
    let mut data = None;
    for ext in [".dict.dz", ".dict"] {
        let p = PathBuf::from(format!("{base}{ext}"));
        if p.exists() {
            data = Some(read_maybe_gz(&p)?);
            break;
        }
    }
    let data = data.ok_or_else(|| {
        DictzError::Malformed(format!(
            "{}: no .dict / .dict.dz next to it",
            index.display()
        ))
    })?;
    let mut p = Parsed {
        name: Path::new(base)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ..Default::default()
    };
    let idx = String::from_utf8_lossy(&std::fs::read(index).map_err(DictzError::Io)?).into_owned();
    let mut order: Vec<String> = Vec::new();
    let mut texts: std::collections::HashMap<String, Vec<String>> = Default::default();
    for line in idx.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let (Some(off), Some(size)) = (dictd_number(parts[1]), dictd_number(parts[2])) else {
            continue;
        };
        let word = py_strip(parts[0]).to_string();
        let a = (off as usize).min(data.len());
        let b = (off.saturating_add(size) as usize).min(data.len());
        let body = String::from_utf8_lossy(&data[a..b]).trim_end().to_string();
        if word.starts_with("00-database-") || word.starts_with("00database") {
            if word == "00-database-short" {
                if let Some(last) = body.split('\n').map(str::trim).rfind(|l| !l.is_empty()) {
                    p.name = last.to_string();
                }
            }
            continue;
        }
        if word.is_empty() {
            continue;
        }
        let list = texts.entry(word.clone()).or_default();
        if list.is_empty() {
            order.push(word);
        }
        list.push(body);
    }
    p.entries = order
        .into_iter()
        .map(|w| {
            let d = texts[&w].join("\n\n");
            (w, d)
        })
        .collect();
    Ok(p)
}

fn attr(tag: &str, name: &str) -> String {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let at = from + i;
        let word_start = at == 0
            || !tag[..at]
                .chars()
                .last()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let rest = tag[at + name.len()..].trim_start();
        if word_start {
            if let Some(r) = rest.strip_prefix('=') {
                if let Some(r) = r.trim_start().strip_prefix('"') {
                    if let Some(end) = r.find('"') {
                        return r[..end].to_string();
                    }
                }
            }
        }
        from = at + name.len();
    }
    String::new()
}

/// Read an XDXF dictionary.
pub fn read_xdxf(path: &Path) -> Result<Parsed, DictzError> {
    let s = String::from_utf8_lossy(&read_maybe_gz(path)?).replace("\r\n", "\n");
    let mut p = Parsed {
        name: path
            .file_name()
            .map(|f| {
                f.to_string_lossy()
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .unwrap_or_default(),
        ..Default::default()
    };
    if let Some(h) = s.find("<xdxf") {
        if let Some(e) = s[h..].find('>') {
            let tag = &s[h..h + e + 1];
            p.source = attr(tag, "lang_from");
            p.target = attr(tag, "lang_to");
        }
    }
    for key in ["full_name", "title"] {
        let open = format!("<{key}>");
        if let Some(a) = s.find(&open) {
            if let Some(b) = s[a..].find(&format!("</{key}>")) {
                let t = text_of(&s[a + open.len()..a + b]);
                if b > 0 && !t.is_empty() {
                    p.name = t;
                    break;
                }
            }
        }
    }
    if let Some(a) = s.find("<description>") {
        if let Some(b) = s[a..].find("</description>") {
            if b > 0 {
                p.description = text_of(&s[a + 13..a + b]);
            }
        }
    }
    let mut order: Vec<String> = Vec::new();
    let mut defs: std::collections::HashMap<String, Vec<String>> = Default::default();
    let mut pos = 0;
    while let Some(i) = s[pos..].find("<ar") {
        let a = pos + i;
        let after = s[a + 3..].chars().next();
        if !matches!(after, Some('>' | ' ' | '\n' | '\t')) {
            pos = a + 3;
            continue;
        }
        let Some(oe) = s[a..].find('>').map(|x| a + x) else {
            break;
        };
        let Some(close) = s[oe..].find("</ar>").map(|x| oe + x) else {
            break;
        };
        let inner = &s[oe + 1..close];
        pos = close + 5;
        let mut keys: Vec<String> = Vec::new();
        let mut body = String::new();
        let mut i = 0;
        loop {
            let k = inner[i..].find("<k").map(|x| i + x);
            let Some(k) = k else {
                body.push_str(&inner[i..]);
                break;
            };
            if !matches!(inner[k + 2..].chars().next(), Some('>' | ' ')) {
                body.push_str(&inner[i..k + 2]);
                i = k + 2;
                continue;
            }
            let Some(k_end) = inner[k..].find("</k>").map(|x| k + x) else {
                body.push_str(&inner[i..]);
                break;
            };
            body.push_str(&inner[i..k]);
            let open_end = inner[k..].find('>').map(|x| k + x + 1).unwrap_or(k_end);
            let w = text_of(&inner[open_end.min(k_end)..k_end]);
            if !w.is_empty() {
                keys.push(w);
            }
            i = k_end + 4;
        }
        let text = body.trim().to_string();
        for w in keys {
            let list = defs.entry(w.clone()).or_default();
            if list.is_empty() {
                order.push(w);
            }
            list.push(text.clone());
        }
    }
    p.entries = order
        .into_iter()
        .map(|w| {
            let mut d = defs[&w].join("\n\n");
            if crate::html::looks_like_html(&d) {
                d = d.replace('\n', "<br>");
            }
            (w, d)
        })
        .collect();
    Ok(p)
}

/// A DictD or XDXF dictionary, read whole into memory like Babylon.
pub struct SimpleDictionary {
    path: PathBuf,
    meta: DictionaryMetadata,
    words: WordTable,
    defs: Vec<String>,
    loaded: bool,
    reader: fn(&Path) -> Result<Parsed, DictzError>,
}

impl SimpleDictionary {
    /// A DictD dictionary (its `.index` file).
    pub fn dictd(path: impl AsRef<Path>) -> Self {
        Self::new(path.as_ref(), "dictd", read_dictd)
    }

    /// An XDXF dictionary (`.xdxf` or `.xdxf.dz`).
    pub fn xdxf(path: impl AsRef<Path>) -> Self {
        Self::new(path.as_ref(), "xdxf", read_xdxf)
    }

    /// A slob (Aard 2, 0.4.3).
    pub fn slob(path: impl AsRef<Path>) -> Self {
        Self::new(path.as_ref(), "slob", crate::slob::read_slob)
    }

    fn new(path: &Path, format: &str, reader: fn(&Path) -> Result<Parsed, DictzError>) -> Self {
        let meta = DictionaryMetadata {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            file_path: path.to_path_buf(),
            format: format.into(),
            ..Default::default()
        };
        Self {
            path: path.to_path_buf(),
            meta,
            words: WordTable::new(),
            defs: Vec::new(),
            loaded: false,
            reader,
        }
    }
}

impl Dictionary for SimpleDictionary {
    fn load(&mut self) -> Result<(), DictzError> {
        if self.loaded {
            return Ok(());
        }
        if !self.path.exists() {
            return Err(DictzError::NotFound(self.path.display().to_string()));
        }
        let p = (self.reader)(&self.path)?;
        if !p.name.is_empty() {
            self.meta.name = p.name;
        }
        self.meta.description = p.description;
        self.meta.source_language = p.source;
        self.meta.target_language = p.target;
        for (w, d) in p.entries {
            if let Some(slot) = self.words.insert(&w) {
                debug_assert_eq!(slot, self.defs.len());
                self.defs.push(d);
            }
        }
        self.words.finish();
        self.meta.word_count = self.words.len();
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn metadata(&self) -> &DictionaryMetadata {
        &self.meta
    }

    fn metadata_mut(&mut self) -> &mut DictionaryMetadata {
        &mut self.meta
    }

    fn words(&self) -> &WordTable {
        &self.words
    }

    fn definition(&self, headword: &str) -> Option<String> {
        self.defs.get(self.words.slot(headword)?).cloned()
    }

    fn close(&mut self) {
        self.words.clear();
        self.defs.clear();
        self.loaded = false;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dictd_numbers() {
        assert_eq!(super::dictd_number("A"), Some(0));
        assert_eq!(super::dictd_number("BA"), Some(64));
        assert_eq!(super::dictd_number("b"), Some(27));
        assert_eq!(super::dictd_number("!"), None);
    }
}
