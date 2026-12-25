//! Convert, merge, filter, turn around and make dictionaries (0.4.3).
//!
//! Same rules and byte-identical files as the Python edition
//! (`dictz/core/convert.py`, which describes the word-list formats).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{Captures, Regex, RegexBuilder};
use serde_json::{Map, Value};

use crate::exchange::{csv_cell, csv_rows};
use crate::html::{decode_entities, looks_like_html, to_text};
use crate::media::{safe_relative, MediaResolver};
use crate::query::QueryManager;
use crate::{Dictionary, DictzError};

/// What [`write`] can make.
pub const FORMATS: &[&str] = &["stardict", "dsl", "tsv", "csv", "json", "html", "txt"];
const HEAD_KEYS: &[&str] = &["name", "author", "description", "from", "to"];

/// A dictionary in memory.
#[derive(Debug, Clone, Default)]
pub struct Book {
    /// Its title.
    pub name: String,
    /// Its author.
    pub author: String,
    /// What it is.
    pub description: String,
    /// Language of the headwords.
    pub source: String,
    /// Language of the articles.
    pub target: String,
    /// (headword, article).
    pub entries: Vec<(String, String)>,
    /// (synonym, headword).
    pub synonyms: Vec<(String, String)>,
    /// Where its pictures and sounds are.
    pub media: Vec<MediaResolver>,
}

macro_rules! rx {
    ($pat:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($pat).expect("regex"))
    }};
}

/// The format a file name asks for.
pub fn format_for(path: &str) -> Option<&'static str> {
    match path.to_lowercase().rsplit_once('.')?.1 {
        "ifo" => Some("stardict"),
        "dsl" => Some("dsl"),
        "tsv" => Some("tsv"),
        "csv" => Some("csv"),
        "json" => Some("json"),
        "html" | "htm" => Some("html"),
        "txt" => Some("txt"),
        _ => None,
    }
}

/// `.tsv`, `.txt`, `.csv`, `.json`: a word list, not a dictionary file.
pub fn is_word_list(path: &str) -> bool {
    let p = path.to_lowercase();
    [".tsv", ".txt", ".csv", ".json"]
        .iter()
        .any(|e| p.ends_with(e))
}

// ------------------------------------------------------------------ reading

/// Everything in a loaded dictionary.
pub fn from_dictionary(d: &dyn Dictionary, media: Option<MediaResolver>) -> Book {
    let m = d.metadata();
    Book {
        name: m.name.clone(),
        author: m.author.clone(),
        description: m.description.clone(),
        source: m.source_language.clone(),
        target: m.target_language.clone(),
        entries: d
            .entries()
            .into_iter()
            .map(|e| (e.headword, e.definition))
            .collect(),
        synonyms: d.synonyms(),
        media: media.into_iter().collect(),
    }
}

fn unescape_tsv(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            let r = match it.peek() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('\\') => '\\',
                _ => {
                    out.push(c);
                    continue;
                }
            };
            it.next();
            out.push(r);
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_tsv(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn set_head(b: &mut Book, key: &str, value: &str) {
    let v = value.to_string();
    match key {
        "name" => b.name = v,
        "author" => b.author = v,
        "description" => b.description = v,
        "from" => b.source = v,
        _ => b.target = v,
    }
}

fn head(b: &Book) -> Vec<(&'static str, String)> {
    HEAD_KEYS
        .iter()
        .map(|&k| {
            let v = match k {
                "name" => &b.name,
                "author" => &b.author,
                "description" => &b.description,
                "from" => &b.source,
                _ => &b.target,
            };
            (k, one_line(v))
        })
        .collect()
}

fn add_entry(b: &mut Book, heads: &str, meaning: &str) {
    let words: Vec<&str> = heads
        .split('|')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect();
    let Some((first, rest)) = words.split_first() else {
        return;
    };
    if meaning.trim().is_empty() {
        return;
    }
    b.entries
        .push((first.to_string(), meaning.trim().to_string()));
    b.synonyms
        .extend(rest.iter().map(|w| (w.to_string(), first.to_string())));
}

/// A word list (`ext` without the dot).
pub fn read_list(text: &str, ext: &str, name: &str) -> Result<Book, DictzError> {
    let text = text.trim_start_matches('\u{feff}');
    let mut book = Book {
        name: name.to_string(),
        ..Default::default()
    };
    if ext == "json" {
        let data: Value =
            serde_json::from_str(text).map_err(|e| DictzError::Malformed(e.to_string()))?;
        let mut items: Vec<Value> = Vec::new();
        match data {
            Value::Object(m) => {
                if let Some(Value::Array(a)) = m.get("entries") {
                    for k in HEAD_KEYS {
                        if let Some(v) = m.get(*k).and_then(Value::as_str) {
                            if !v.is_empty() {
                                set_head(&mut book, k, v);
                            }
                        }
                    }
                    items = a.clone();
                } else {
                    items.extend(m.into_iter().map(|(k, v)| Value::Array(vec![k.into(), v])));
                }
            }
            Value::Array(a) => items = a,
            _ => {}
        }
        for it in items {
            let (w, d, syn) = match &it {
                Value::Array(a) if a.len() > 1 => (a[0].as_str(), a[1].as_str(), Vec::new()),
                Value::Object(m) => (
                    m.get("headword")
                        .or_else(|| m.get("word"))
                        .and_then(Value::as_str),
                    m.get("definition")
                        .or_else(|| m.get("meaning"))
                        .and_then(Value::as_str),
                    m.get("synonyms")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                ),
                _ => continue,
            };
            let (Some(w), Some(d)) = (w.map(str::trim), d.map(str::trim)) else {
                continue;
            };
            if w.is_empty() || d.is_empty() {
                continue;
            }
            book.entries.push((w.to_string(), d.to_string()));
            for s in syn
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                book.synonyms.push((s.to_string(), w.to_string()));
            }
        }
        return Ok(tidy(book));
    }
    let text = text.replace("\r\n", "\n");
    let mut body: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if let Some((key, value)) = line.strip_prefix("##").and_then(|l| l.split_once('=')) {
            let key = key.trim().to_lowercase();
            if HEAD_KEYS.contains(&key.as_str()) {
                set_head(&mut book, &key, value.trim());
                continue;
            }
        }
        if !line.starts_with('#') {
            body.push(line);
        }
    }
    if ext == "csv" {
        let mut rows = csv_rows(&body.join("\n"), ',');
        if rows.first().is_some_and(|r| {
            ["word", "headword", "kelime"].contains(&r[0].trim().to_lowercase().as_str())
        }) {
            rows.remove(0);
        }
        for r in rows {
            if r.len() > 1 {
                add_entry(&mut book, &r[0], &r[1]);
            }
        }
    } else {
        for line in body {
            if let Some((h, meaning)) = line.split_once('\t') {
                add_entry(&mut book, &unescape_tsv(h), &unescape_tsv(meaning));
            }
        }
    }
    Ok(tidy(book))
}

/// (headwords joined by `|`, article) of every entry — the rows of a word list.
pub fn rows(b: &Book) -> Vec<(String, String)> {
    let syn = synonyms_of(b);
    b.entries
        .iter()
        .map(|(w, d)| {
            let mut v = vec![w.as_str()];
            v.extend(syn.get(w.as_str()).into_iter().flatten());
            (v.join("|"), d.clone())
        })
        .collect()
}

/// A dictionary from the rows of a word list.
pub fn from_rows(name: &str, rows: &[(String, String)]) -> Book {
    let mut b = Book {
        name: name.to_string(),
        ..Default::default()
    };
    for (w, d) in rows {
        add_entry(&mut b, w, d);
    }
    tidy(b)
}

/// An article as HTML (plain text escaped).
pub fn as_html(definition: &str) -> String {
    if looks_like_html(definition) {
        return definition.to_string();
    }
    definition
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// One article per headword (the same headword again: a line between), no
/// synonym that is a headword, no broken or double synonym.
fn tidy(mut b: Book) -> Book {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<(String, String)> = Vec::with_capacity(b.entries.len());
    for (w, d) in b.entries {
        match seen.get(&w) {
            Some(&i) => {
                if d != out[i].1 {
                    out[i].1 = format!("{}<hr>{}", as_html(&out[i].1), as_html(&d));
                }
            }
            None => {
                seen.insert(w.clone(), out.len());
                out.push((w, d));
            }
        }
    }
    b.entries = out;
    let mut once: HashSet<(String, String)> = HashSet::new();
    b.synonyms
        .retain(|p| !seen.contains_key(&p.0) && seen.contains_key(&p.1) && once.insert(p.clone()));
    b
}

// ------------------------------------------------------------------ changes

/// One dictionary out of several. With more than one, every article says
/// which dictionary it came from.
pub fn merge(books: Vec<Book>, name: &str) -> Book {
    let mut out = Book {
        name: if name.is_empty() {
            books
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        } else {
            name.to_string()
        },
        ..Default::default()
    };
    let values = |f: fn(&Book) -> &String| {
        let mut v: Vec<String> = Vec::new();
        for b in &books {
            if !f(b).is_empty() && !v.contains(f(b)) {
                v.push(f(b).clone());
            }
        }
        v
    };
    out.author = values(|b| &b.author).join(", ");
    let one = |mut v: Vec<String>| {
        if v.len() == 1 {
            v.remove(0)
        } else {
            String::new()
        }
    };
    out.source = one(values(|b| &b.source));
    out.target = one(values(|b| &b.target));
    let single = books.len() == 1;
    if single {
        out.description = books[0].description.clone();
    }
    for b in books {
        let label = as_html(&b.name.replace('<', "(").replace('>', ")"));
        for (w, d) in b.entries {
            let d = if single {
                d
            } else {
                format!("<p><small>{label}</small></p>{}", as_html(&d))
            };
            out.entries.push((w, d));
        }
        out.synonyms.extend(b.synonyms);
        out.media.extend(b.media);
    }
    tidy(out)
}

/// Only the headwords that match a regular expression / are (not) in a list
/// (compared in lower case).
pub fn keep(
    mut b: Book,
    matching: &str,
    words: Option<&HashSet<String>>,
    without: Option<&HashSet<String>>,
) -> Result<Book, regex::Error> {
    let rx = if matching.is_empty() {
        None
    } else {
        Some(RegexBuilder::new(matching).case_insensitive(true).build()?)
    };
    b.entries.retain(|(w, _)| {
        let low = w.to_lowercase();
        rx.as_ref().is_none_or(|r| r.is_match(w))
            && words.is_none_or(|s| s.contains(&low))
            && without.is_none_or(|s| !s.contains(&low))
    });
    Ok(tidy(b))
}

/// The short meanings of an article (at most three words each): what a
/// turned-around dictionary gets as headwords.
pub fn meanings(definition: &str) -> Vec<String> {
    let number = rx!(r"^(?:\d{1,2}|[a-zA-Z]|[IVX]{1,4})[.)]\s*");
    let brackets = rx!(r"\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}|/[^/\s][^/]*/");
    let tail = rx!(r"(?:\s+[^\W\d_]{1,4}\.)+$");
    let label = rx!(r"^(?:[^\W\d_]{1,5}\.\s*)+");
    let mut out: Vec<String> = Vec::new();
    for line in to_text(definition).split('\n') {
        let s = brackets.replace_all(line, " ");
        let s = s
            .trim()
            .trim_start_matches(|c| "•-–—▶♪ ".contains(c))
            .trim();
        let s = number.replace(s, "");
        let s = label.replace(&s, "");
        for part in s.trim().split([',', ';', ':']) {
            let p = one_line(&number.replace(part.trim(), ""));
            let p = tail.replace(&p, "");
            let p = p.trim_matches(|c| " .!?\"'«»“”".contains(c));
            if !p.is_empty()
                && p.split_whitespace().count() <= 3
                && p.chars().count() <= 40
                && p.chars().any(char::is_alphabetic)
                && !out.iter().any(|o| o == p)
            {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// Meaning → headword(s). A machine-made list: good for bilingual word
/// lists, rough for long articles.
pub fn reverse(b: &Book, name: &str) -> Book {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut back: Vec<(String, Vec<&str>)> = Vec::new();
    for (w, d) in &b.entries {
        for m in meanings(d) {
            if m == *w {
                continue;
            }
            let i = *at.entry(m.clone()).or_insert_with(|| {
                back.push((m, Vec::new()));
                back.len() - 1
            });
            if !back[i].1.contains(&w.as_str()) {
                back[i].1.push(w);
            }
        }
    }
    Book {
        name: if name.is_empty() {
            format!("{} (reversed)", b.name)
        } else {
            name.to_string()
        },
        author: b.author.clone(),
        description: b.description.clone(),
        source: b.target.clone(),
        target: b.source.clone(),
        entries: back
            .into_iter()
            .map(|(m, ws)| {
                let links: Vec<String> = ws
                    .iter()
                    .map(|w| format!("<a href=\"bword://{}\">{}</a>", attr(w), as_html(w)))
                    .collect();
                (m, links.join("<br>"))
            })
            .collect(),
        ..Default::default()
    }
}

// ------------------------------------------------------------------ writing

fn attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// StarDict's order: ASCII letters without case, then the bytes.
fn sort_key(w: &str) -> (Vec<u8>, Vec<u8>) {
    (w.as_bytes().to_ascii_lowercase(), w.as_bytes().to_vec())
}

/// Suffix → content of the `.ifo` / `.idx` / `.dict` / `.syn` files.
pub fn stardict_files(b: &Book) -> Result<Vec<(&'static str, Vec<u8>)>, DictzError> {
    let mut entries: Vec<&(String, String)> = b
        .entries
        .iter()
        .filter(|(w, _)| !w.is_empty() && w.len() < 256)
        .collect();
    entries.sort_by_cached_key(|e| sort_key(&e.0));
    let number: HashMap<&str, u32> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.0.as_str(), i as u32))
        .collect();
    let (mut idx, mut data): (Vec<u8>, Vec<u8>) = Default::default();
    for (w, d) in &entries {
        let body = as_html(d).into_bytes();
        idx.extend_from_slice(w.as_bytes());
        idx.push(0);
        idx.extend_from_slice(&(data.len() as u32).to_be_bytes());
        idx.extend_from_slice(&(body.len() as u32).to_be_bytes());
        data.extend(body);
        if data.len() > u32::MAX as usize {
            return Err(DictzError::Malformed(
                "a StarDict file holds at most 4 GB".into(),
            ));
        }
    }
    let mut pairs: Vec<(&str, u32)> = b
        .synonyms
        .iter()
        .filter(|(s, _)| !s.is_empty() && s.len() < 256)
        .filter_map(|(s, w)| number.get(w.as_str()).map(|n| (s.as_str(), *n)))
        .collect();
    pairs.sort_by_cached_key(|(s, n)| (sort_key(s), *n));
    let mut syn: Vec<u8> = Vec::new();
    for (s, n) in &pairs {
        syn.extend_from_slice(s.as_bytes());
        syn.push(0);
        syn.extend_from_slice(&n.to_be_bytes());
    }
    let mut ifo = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nwordcount={}\n",
        entries.len()
    );
    if !pairs.is_empty() {
        ifo += &format!("synwordcount={}\n", pairs.len());
    }
    let name = one_line(&b.name);
    ifo += &format!(
        "idxfilesize={}\nbookname={}\n",
        idx.len(),
        if name.is_empty() { "dictz" } else { &name }
    );
    for (k, v) in [("author", &b.author), ("description", &b.description)] {
        if !v.trim().is_empty() {
            ifo += &format!("{k}={}\n", one_line(v));
        }
    }
    ifo += "sametypesequence=h\n";
    let mut out = vec![(".ifo", ifo.into_bytes()), (".idx", idx), (".dict", data)];
    if !syn.is_empty() {
        out.push((".syn", syn));
    }
    Ok(out)
}

fn dsl_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\[]{}()~@#^<>".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

fn group(c: Option<Captures<'_>>) -> String {
    c.map(|c| {
        let g = (1..c.len())
            .find_map(|i| c.get(i))
            .map_or("", |m| m.as_str());
        decode_entities(g)
    })
    .unwrap_or_default()
}

const BLOCKS: &[&str] = &[
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "table",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "dd",
    "dt",
    "dl",
    "br",
    "hr",
];

/// An article's lines in Lingvo DSL. A tag never runs over a line's end.
pub fn dsl_lines(definition: &str) -> Vec<String> {
    struct State {
        lines: Vec<String>,
        cur: String,
        stack: Vec<(String, String, String)>, // (html tag, DSL opening, DSL closing)
        indent: Vec<(String, usize)>,         // (open block tag, its depth)
    }
    impl State {
        fn flush(&mut self) {
            let plain = rx!(r"\[/?(?:b|i|u|sub|sup|c)[^\]]*\]").replace_all(&self.cur, "");
            if !plain.trim().is_empty() {
                let closing: String = self.stack.iter().rev().map(|t| t.2.as_str()).collect();
                let depth = self.indent.last().map_or(1, |i| i.1).min(9);
                self.lines
                    .push(format!("[m{depth}]{}{closing}[/m]", one_line(&self.cur)));
            }
            self.cur = self.stack.iter().map(|t| t.1.as_str()).collect();
        }
    }
    let src_rx = rx!(r#"(?i)(?:src|data)\s*=\s*"([^"]*)"|(?:src|data)\s*=\s*'([^']*)'"#);
    let href_rx = rx!(r#"(?i)href\s*=\s*"([^"]*)"|href\s*=\s*'([^']*)'"#);
    let color_rx = rx!(r#"(?i)color\s*[=:]\s*["']?\s*([a-zA-Z]+)"#);
    let pad_rx = rx!(r"(?i)(?:padding|margin)-left\s*:\s*(\d+)(?:\.\d+)?em");
    let tag_rx = rx!(r"^/?([a-zA-Z][a-zA-Z0-9]*)");
    let space = rx!(r"\s+");
    let html = as_html(definition);
    let mut st = State {
        lines: Vec::new(),
        cur: String::new(),
        stack: Vec::new(),
        indent: vec![(String::new(), 1)],
    };
    let mut skip = String::new();
    let mut i = 0;
    while i < html.len() {
        let lt = html[i..].find('<').map(|p| p + i);
        if lt != Some(i) {
            let end = lt.unwrap_or(html.len());
            if skip.is_empty() {
                let t = decode_entities(&html[i..end]);
                st.cur.push_str(&dsl_escape(&space.replace_all(&t, " ")));
            }
            i = end;
            continue;
        }
        let Some(gt) = html[i..].find('>').map(|p| p + i) else {
            break;
        };
        let raw = &html[i + 1..gt];
        i = gt + 1;
        let closing = raw.starts_with('/');
        let Some(m) = tag_rx.captures(raw) else {
            continue;
        };
        let tag = m[1].to_ascii_lowercase();
        if !skip.is_empty() {
            if closing && tag == skip {
                skip.clear();
            }
            continue;
        }
        if ["script", "style", "object", "audio"].contains(&tag.as_str()) {
            if closing {
                continue;
            }
            let src = group(src_rx.captures(raw));
            if !src.is_empty() && (tag == "object" || tag == "audio") {
                st.cur.push_str(&format!("[s]{src}[/s]"));
            }
            if !raw.ends_with('/') {
                skip = tag;
            }
            continue;
        }
        if tag == "td" || tag == "th" {
            st.cur.push(' ');
            continue;
        }
        if tag == "img" {
            let src = group(src_rx.captures(raw));
            if !src.is_empty() && !src.starts_with("data:") {
                st.cur.push_str(&format!("[s]{src}[/s]"));
            }
            continue;
        }
        if BLOCKS.contains(&tag.as_str()) {
            st.flush();
            if tag == "br" || tag == "hr" {
                continue;
            }
            if closing {
                if let Some(at) = (1..st.indent.len()).rev().find(|&k| st.indent[k].0 == tag) {
                    st.indent.truncate(at);
                }
                continue;
            }
            if (tag == "li" || tag == "p") && st.indent.last().is_some_and(|x| x.0 == tag) {
                st.indent.pop(); // one that was not closed
            }
            let step = usize::from(["li", "blockquote", "dd"].contains(&tag.as_str()));
            let depth = match pad_rx.captures(raw) {
                Some(c) => c[1].parse::<usize>().unwrap_or(9).max(1),
                None => st.indent.last().map_or(1, |x| x.1) + step,
            };
            st.indent.push((tag, depth));
            continue;
        }
        if closing {
            if let Some(at) = st.stack.iter().rposition(|t| t.0 == tag) {
                let mut open = st.stack.split_off(at);
                for t in open.iter().rev() {
                    st.cur.push_str(&t.2);
                }
                open.remove(0);
                for t in &open {
                    st.cur.push_str(&t.1);
                }
                st.stack.extend(open);
            }
            continue;
        }
        if raw.ends_with('/') {
            continue;
        }
        let simple = match tag.as_str() {
            "b" | "strong" => "b",
            "i" | "em" => "i",
            "u" | "ins" => "u",
            "sub" => "sub",
            "sup" => "sup",
            _ => "",
        };
        let (mut opening, mut close) = (String::new(), String::new());
        if !simple.is_empty() {
            opening = format!("[{simple}]");
            close = format!("[/{simple}]");
        } else if tag == "a" {
            let href = group(href_rx.captures(raw));
            if let Some(s) = href.strip_prefix("sound://") {
                st.cur.push_str(&format!("[s]{s}[/s]"));
                skip = "a".into();
                continue;
            }
            if href.starts_with("bword://") || href.starts_with("entry://") {
                opening = "[ref]".into();
                close = "[/ref]".into();
            } else if href.starts_with("http://") || href.starts_with("https://") {
                opening = "[url]".into();
                close = "[/url]".into();
            }
        } else if tag == "font" || tag == "span" {
            if let Some(c) = color_rx.captures(raw) {
                opening = format!("[c {}]", c[1].to_lowercase());
                close = "[/c]".into();
            }
        }
        st.cur.push_str(&opening);
        st.stack.push((tag, opening, close));
    }
    let rest: String = st.stack.iter().rev().map(|t| t.2.as_str()).collect();
    st.cur.push_str(&rest);
    st.stack.clear();
    st.flush();
    st.lines
}

fn lingvo(lang: &str) -> String {
    match lang.trim().to_uppercase().as_str() {
        "AR" => "Arabic",
        "DE" => "German",
        "EL" => "Greek",
        "EN" => "English",
        "ES" => "Spanish",
        "FA" => "Persian",
        "FR" => "French",
        "IT" => "Italian",
        "JA" => "Japanese",
        "KO" => "Korean",
        "LA" => "Latin",
        "NL" => "Dutch",
        "PL" => "Polish",
        "PT" => "Portuguese",
        "RU" => "Russian",
        "TR" => "Turkish",
        "UK" => "Ukrainian",
        "ZH" => "Chinese",
        _ => lang.trim(),
    }
    .to_string()
}

fn synonyms_of(b: &Book) -> HashMap<&str, Vec<&str>> {
    let mut m: HashMap<&str, Vec<&str>> = HashMap::new();
    for (s, w) in &b.synonyms {
        m.entry(w).or_default().push(s);
    }
    m
}

/// The whole dictionary in Lingvo DSL.
pub fn dsl_text(b: &Book) -> String {
    let mut out = format!(
        "#NAME \"{}\"\r\n#INDEX_LANGUAGE \"{}\"\r\n#CONTENTS_LANGUAGE \"{}\"\r\n\r\n",
        one_line(&b.name),
        lingvo(&b.source),
        lingvo(&b.target)
    );
    let syn = synonyms_of(b);
    for (w, d) in &b.entries {
        out += &dsl_escape(w);
        out += "\r\n";
        for s in syn.get(w.as_str()).into_iter().flatten() {
            out += &dsl_escape(s);
            out += "\r\n";
        }
        let mut lines = dsl_lines(d);
        if lines.is_empty() {
            lines.push("[m1]…[/m]".into());
        }
        for l in lines {
            out += &format!("\t{l}\r\n");
        }
    }
    out
}

/// The text of a `tsv`, `csv`, `json`, `html` or `txt` file.
pub fn text_file(b: &Book, fmt: &str) -> String {
    let info = head(b);
    let syn = synonyms_of(b);
    if fmt == "json" {
        let mut m = Map::new();
        for (k, v) in info {
            if !v.is_empty() {
                m.insert(k.into(), v.into());
            }
        }
        let entries: Vec<Value> = b
            .entries
            .iter()
            .map(|(w, d)| {
                let mut e = Map::new();
                e.insert("headword".into(), w.clone().into());
                e.insert("definition".into(), d.clone().into());
                if let Some(s) = syn.get(w.as_str()) {
                    e.insert("synonyms".into(), s.clone().into());
                }
                Value::Object(e)
            })
            .collect();
        m.insert("entries".into(), entries.into());
        return crate::groups::pretty_json(&Value::Object(m));
    }
    let heads = |w: &str| -> String {
        let mut v = vec![w];
        v.extend(syn.get(w).into_iter().flatten());
        v.join("|")
    };
    let mut out = String::new();
    match fmt {
        "tsv" => {
            for (k, v) in info.iter().filter(|(_, v)| !v.is_empty()) {
                out += &format!("## {k} = {v}\n");
            }
            for (w, d) in &b.entries {
                out += &format!("{}\t{}\n", escape_tsv(&heads(w)), escape_tsv(d));
            }
        }
        "csv" => {
            out += "word,definition\n";
            for (w, d) in &b.entries {
                out += &format!("{},{}\n", csv_cell(&heads(w)), csv_cell(d));
            }
        }
        "txt" => {
            for (w, d) in &b.entries {
                out += &heads(w).replace('|', ", ");
                out.push('\n');
                for l in to_text(d).split('\n') {
                    if !l.is_empty() {
                        out += &format!("  {l}");
                    }
                    out.push('\n');
                }
                out.push('\n');
            }
        }
        _ => {
            let title = attr(&b.name);
            out += &format!(
                "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
                 content=\"width=device-width,initial-scale=1\"><title>{title}</title>\n<style>\
                 :root{{color-scheme:light dark}}body{{max-width:44em;margin:2em auto;padding:0 1em;\
                 font:17px/1.55 Georgia,serif}}h2{{font-size:1.15em;margin:1.6em 0 .2em}}\
                 img{{max-width:100%}}</style></head>\n<body><h1>{title}</h1>\n"
            );
            for (w, d) in &b.entries {
                out += &format!(
                    "<article><h2>{}</h2>{}</article>\n",
                    attr(&heads(w).replace('|', ", ")),
                    as_html(d)
                );
            }
            out += "</body></html>\n";
        }
    }
    out
}

/// Pictures and sounds the articles use, each once.
pub fn media_names(b: &Book) -> Vec<String> {
    let r = rx!(r#"(?i)(?:\ssrc|\sdata)\s*=\s*(?:"([^"]*)"|'([^']*)')|sound://([^"'>]*)"#);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (_, d) in b.entries.iter().filter(|e| e.1.contains('<')) {
        for c in r.captures_iter(d) {
            let name = group(Some(c));
            let name = name.trim();
            let name = name.strip_prefix("sound://").unwrap_or(name);
            if !name.is_empty()
                && !["data:", "http://", "https://"]
                    .iter()
                    .any(|p| name.starts_with(p))
                && seen.insert(name.to_string())
            {
                out.push(name.to_string());
            }
        }
    }
    out
}

fn copy_media(b: &Book, folder: &Path) -> std::io::Result<usize> {
    if b.media.is_empty() {
        return Ok(0);
    }
    let mut n = 0;
    for name in media_names(b) {
        let Some(rel) = safe_relative(&name) else {
            continue;
        };
        let Some(data) = b.media.iter().find_map(|m| m.read(&name)) else {
            continue;
        };
        let target = folder.join(rel);
        if let Some(d) = target.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(target, data)?;
        n += 1;
    }
    Ok(n)
}

fn with_suffix(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_os_string();
    o.push(s);
    PathBuf::from(o)
}

/// Pictures and sounds a meaning can show; the first seven are pictures.
pub const MEDIA_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "mp3", "ogg", "wav", "flac", "m4a",
];

/// Copy a picture or a sound next to one's own dictionary (`res/<name>`) and
/// return what shows it in a meaning (0.4.4).
pub fn take_media(path: &Path, folder: &Path) -> std::io::Result<String> {
    let data = std::fs::read(path)?;
    let text = |o: Option<&std::ffi::OsStr>| {
        o.map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let ext = text(path.extension()).to_lowercase();
    let mut stem = String::new();
    for c in text(path.file_stem()).chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            stem.push(c);
        } else if !stem.ends_with('_') {
            stem.push('_');
        }
    }
    let stem = match stem.trim_matches('_') {
        "" => "file",
        s => s,
    };
    let res = folder.join("res");
    std::fs::create_dir_all(&res)?;
    let (mut name, mut n) = (format!("{stem}.{ext}"), 1);
    while res.join(&name).exists() && std::fs::read(res.join(&name))? != data {
        n += 1;
        name = format!("{stem}_{n}.{ext}");
    }
    std::fs::write(res.join(&name), &data)?;
    Ok(if MEDIA_EXTS[..7].contains(&ext.as_str()) {
        format!("<img src=\"{name}\">")
    } else {
        format!("<a href=\"sound://{name}\">🔊</a>")
    })
}

/// Write the dictionary; returns (the file, how many media files went along).
/// `target` without a fitting ending gets it (`words` → `words.ifo`).
pub fn write(
    b: &Book,
    target: &Path,
    fmt: &str,
    media: bool,
) -> Result<(PathBuf, usize), DictzError> {
    let mut target = target.to_path_buf();
    if format_for(&target.to_string_lossy()) != Some(fmt) {
        target = with_suffix(
            &target,
            &if fmt == "stardict" {
                ".ifo".to_string()
            } else {
                format!(".{fmt}")
            },
        );
    }
    let folder = target.parent().map(Path::to_path_buf).unwrap_or_default();
    if !folder.as_os_str().is_empty() {
        std::fs::create_dir_all(&folder)?;
    }
    let mut count = 0;
    match fmt {
        "stardict" => {
            let files = stardict_files(b)?;
            let base = target.with_extension("");
            // what an older one left would be read instead
            for old in [".idx.gz", ".dict.dz", ".syn", ".syn.dz"] {
                let _ = std::fs::remove_file(with_suffix(&base, old));
            }
            for (ext, data) in files {
                std::fs::write(with_suffix(&base, ext), data)?;
            }
            if media {
                count = copy_media(b, &folder.join("res"))?;
            }
        }
        "dsl" => {
            let mut raw = vec![0xff, 0xfe];
            for u in dsl_text(b).encode_utf16() {
                raw.extend_from_slice(&u.to_le_bytes());
            }
            std::fs::write(&target, raw)?;
            if media {
                count = copy_media(b, &with_suffix(&target, ".files"))?;
            }
        }
        _ => {
            std::fs::write(&target, text_file(b, fmt))?;
            if fmt == "html" && media {
                count = copy_media(b, &folder)?;
            }
        }
    }
    Ok((target, count))
}

/// Add a written dictionary to dictz; its languages come from the book (a
/// StarDict file cannot hold them). Returns its name in the list.
pub fn add_to(qm: &mut QueryManager, b: &Book, path: &Path) -> Result<String, DictzError> {
    let path = std::path::absolute(path)?;
    let name = qm.add_dictionary(&path, true)?;
    let (f, t) = (
        crate::dictident::language_code(&b.source),
        crate::dictident::language_code(&b.target),
    );
    if !f.is_empty() && !t.is_empty() {
        qm.set_langs(&name, f, t, "");
    }
    Ok(name)
}
