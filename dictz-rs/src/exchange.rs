//! Export and import of the history and the favourites (0.3.6) — the same
//! files byte for byte as the Python edition's `dictz/storage/exchange.py`
//! (`tests/data/parity/exchange_golden.json`).
//!
//! Formats by extension: `.txt`, `.csv`, `.tsv` (Anki), `.json`, `.html`,
//! `.md`; every one can be read back.

use regex::Regex;
use serde_json::{Map, Value};
use std::sync::OnceLock;

/// (extension, name) of every format.
pub const FORMATS: &[(&str, &str)] = &[
    ("txt", "Metin"),
    ("csv", "CSV"),
    ("tsv", "Anki (TSV)"),
    ("json", "JSON"),
    ("html", "HTML"),
    ("md", "Markdown"),
];

/// One word of the history or the favourites.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record {
    /// The word.
    pub word: String,
    /// Seconds since 1970 (UTC); 0 = not known.
    pub time: f64,
    /// How often it was looked up (history).
    pub count: Option<i64>,
    /// The favourite's note.
    pub note: Option<String>,
    /// The favourite's folder.
    pub folder: Option<String>,
    /// The article as text (`.tsv`, `.html` exports).
    pub definition: Option<String>,
}

/// The format from a file name (`txt` when unknown).
pub fn format_of(name: &str) -> &'static str {
    let ext = match name.rsplit_once('.') {
        Some((_, e)) => e.to_lowercase(),
        None => String::new(),
    };
    match ext.as_str() {
        "htm" => "html",
        "markdown" => "md",
        "text" => "txt",
        e => FORMATS
            .iter()
            .find(|(x, _)| *x == e)
            .map(|(x, _)| *x)
            .unwrap_or("txt"),
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `1765500000` → `"2025-12-12T00:40:00Z"`; 0 → "".
pub fn iso(t: f64) -> String {
    if t == 0.0 {
        return String::new();
    }
    let s = t.trunc() as i64;
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex"))
}

/// The time of an export file ("" or broken = 0).
pub fn parse_iso(s: &str) -> f64 {
    static R: OnceLock<Regex> = OnceLock::new();
    let s = s.trim();
    let r = re(
        &R,
        r"^(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d):(\d\d)(?::(\d\d))?)?Z?$",
    );
    let Some(c) = r.captures(s) else {
        return match s.parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => 0.0,
        };
    };
    let g = |i: usize| -> i64 { c.get(i).and_then(|m| m.as_str().parse().ok()).unwrap_or(0) };
    let (y, mo, d, h, mi, se) = (g(1), g(2), g(3), g(4), g(5), g(6));
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let mdays = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&mo)
        || d < 1
        || d > mdays[(mo - 1) as usize]
        || h > 23
        || mi > 59
        || se > 59
        || y < 1
    {
        return 0.0;
    }
    (days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se) as f64
}

/// Python's `html.escape` (quotes too).
pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            _ => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> String {
    crate::html::decode_entities(s)
}

pub(crate) fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title(kind: &str) -> &'static str {
    if kind == "favorites" {
        "favourites"
    } else {
        "history"
    }
}

/// The text of the export file.
pub fn export(kind: &str, records: &[Record], fmt: &str) -> String {
    let fav = kind == "favorites";
    let count = |r: &Record| r.count.filter(|c| *c != 0).unwrap_or(1);
    match fmt {
        "csv" => {
            let folder = |r: &Record| r.folder.clone().unwrap_or_default();
            let folders = fav && records.iter().any(|r| !folder(r).is_empty());
            let mut rows = vec![if folders {
                "word,added,note,folder".to_string()
            } else if fav {
                "word,added,note".to_string()
            } else {
                "word,last_looked_up,count".to_string()
            }];
            for r in records {
                let third = if fav {
                    r.note.clone().unwrap_or_default()
                } else {
                    count(r).to_string()
                };
                let mut cells = vec![r.word.clone(), iso(r.time), third];
                if folders {
                    cells.push(folder(r));
                }
                rows.push(
                    cells
                        .iter()
                        .map(|x| csv_cell(x))
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            rows.join("\n") + "\n"
        }
        "tsv" => {
            let mut out = vec![
                "#separator:tab".to_string(),
                "#html:true".to_string(),
                "#columns:Front\tBack".to_string(),
            ];
            for r in records {
                let src = r
                    .definition
                    .clone()
                    .filter(|d| !d.is_empty())
                    .or_else(|| r.note.clone())
                    .unwrap_or_default();
                let back = escape(&src).replace('\n', "<br>").replace('\t', " ");
                out.push(format!("{}\t{}", one_line(&r.word), back));
            }
            out.join("\n") + "\n"
        }
        "json" => {
            let mut items = Vec::new();
            for r in records {
                let mut m = Map::new();
                m.insert("word".into(), Value::from(r.word.clone()));
                m.insert("time".into(), Value::from(iso(r.time)));
                if fav {
                    if let Some(n) = r.note.as_ref().filter(|n| !n.is_empty()) {
                        m.insert("note".into(), Value::from(n.clone()));
                    }
                    if let Some(f) = r.folder.as_ref().filter(|f| !f.is_empty()) {
                        m.insert("folder".into(), Value::from(f.clone()));
                    }
                } else {
                    m.insert("count".into(), Value::from(count(r)));
                }
                if let Some(d) = r.definition.as_ref().filter(|d| !d.is_empty()) {
                    m.insert("definition".into(), Value::from(d.clone()));
                }
                items.push(Value::Object(m));
            }
            let mut top = Map::new();
            top.insert("dictz".into(), Value::from(kind));
            top.insert("version".into(), Value::from(1));
            top.insert("items".into(), Value::Array(items));
            let mut buf = Vec::new();
            let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
            serde::Serialize::serialize(&Value::Object(top), &mut ser).ok();
            String::from_utf8(buf).unwrap_or_default() + "\n"
        }
        "html" => {
            let t = format!("dictz — {}", title(kind));
            let mut out = vec![
                "<!doctype html>".to_string(),
                "<html><head><meta charset=\"utf-8\">".to_string(),
                format!("<title>{t}</title>"),
                "<style>body{font:15px/1.5 system-ui,sans-serif;max-width:46em;margin:2em auto;padding:0 1em}\
li{margin:.4em 0}time{color:#888;font-size:.85em;margin-left:.6em}\
.d{white-space:pre-wrap;color:#444;margin:.2em 0 0}</style>"
                    .to_string(),
                format!("</head><body><h1>{t}</h1>"),
                format!("<ol class=\"dictz-{kind}\">"),
            ];
            for r in records {
                let w = escape(&r.word);
                let mut line = format!(
                    "<li data-word=\"{w}\"><b>{w}</b><time>{}</time>",
                    iso(r.time)
                );
                if fav {
                    if let Some(n) = r.note.as_ref().filter(|n| !n.is_empty()) {
                        line += &format!(" <i>{}</i>", escape(n));
                    }
                }
                if let Some(d) = r.definition.as_ref().filter(|d| !d.is_empty()) {
                    line += &format!("<p class=\"d\">{}</p>", escape(d));
                }
                out.push(line + "</li>");
            }
            out.push("</ol>".into());
            out.push("</body></html>".into());
            out.join("\n") + "\n"
        }
        "md" => {
            let mut out = vec![format!("# dictz — {}", title(kind)), String::new()];
            for r in records {
                let mut line = format!("- **{}**", r.word);
                if r.time != 0.0 {
                    line += &format!(" ({})", iso(r.time));
                }
                if fav {
                    if let Some(n) = r.note.as_ref().filter(|n| !n.is_empty()) {
                        line += &format!(" — {}", one_line(n));
                    }
                }
                out.push(line);
            }
            out.join("\n") + "\n"
        }
        _ => records.iter().map(|r| one_line(&r.word) + "\n").collect(),
    }
}

pub(crate) fn csv_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut q = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if q {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            q = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
        i += 1;
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.into_iter()
        .filter(|r| r.iter().any(|x| !x.trim().is_empty()))
        .collect()
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "True" } else { "" }.to_string(),
        other => other.to_string(),
    }
}

/// Records from an export file; each word once (the first wins).
pub fn parse(text: &str, fmt: &str) -> Vec<Record> {
    let text = text.trim_start_matches('\u{feff}');
    let mut out: Vec<Record> = Vec::new();
    match fmt {
        "json" => {
            let data: Value = serde_json::from_str(text).unwrap_or(Value::Array(vec![]));
            let items = match &data {
                Value::Object(m) => m
                    .get("items")
                    .or_else(|| m.get("words"))
                    .cloned()
                    .unwrap_or(Value::Array(vec![])),
                other => other.clone(),
            };
            if let Value::Array(items) = items {
                for it in items {
                    match it {
                        Value::String(s) => out.push(Record {
                            word: s,
                            ..Default::default()
                        }),
                        Value::Object(m) => {
                            let Some(Value::String(w)) = m.get("word") else {
                                continue;
                            };
                            let mut r = Record {
                                word: w.clone(),
                                time: parse_iso(&m.get("time").map(value_text).unwrap_or_default()),
                                ..Default::default()
                            };
                            if let Some(Value::String(n)) = m.get("note") {
                                if !n.is_empty() {
                                    r.note = Some(n.clone());
                                }
                            }
                            if let Some(Value::String(f)) = m.get("folder") {
                                r.folder = Some(one_line(f)).filter(|f| !f.is_empty());
                            }
                            if let Some(c) = m.get("count").and_then(|c| c.as_i64()) {
                                if c > 0 {
                                    r.count = Some(c);
                                }
                            }
                            out.push(r);
                        }
                        _ => {}
                    }
                }
            }
        }
        "csv" | "tsv" => {
            let mut rows: Vec<Vec<String>> = csv_rows(text, if fmt == "csv" { ',' } else { '\t' })
                .into_iter()
                .filter(|r| !r[0].starts_with('#'))
                .collect();
            if let Some(first) = rows.first() {
                if ["word", "kelime", "front"].contains(&first[0].trim().to_lowercase().as_str()) {
                    rows.remove(0);
                }
            }
            for r in rows {
                let mut rec = Record {
                    word: r[0].clone(),
                    time: if fmt == "csv" && r.len() > 1 {
                        parse_iso(&r[1])
                    } else {
                        0.0
                    },
                    ..Default::default()
                };
                if fmt == "csv" && r.len() > 2 && !r[2].trim().is_empty() {
                    let t = r[2].trim();
                    if t.chars().all(|c| c.is_ascii_digit()) {
                        rec.count = t.parse().ok();
                    } else {
                        rec.note = Some(r[2].clone());
                    }
                }
                if fmt == "csv" && r.len() > 3 {
                    rec.folder = Some(one_line(&r[3])).filter(|f| !f.is_empty());
                }
                out.push(rec);
            }
        }
        "html" => {
            static LI: OnceLock<Regex> = OnceLock::new();
            static TIME: OnceLock<Regex> = OnceLock::new();
            static TAG: OnceLock<Regex> = OnceLock::new();
            let li = re(
                &LI,
                r#"(?is)<li\b[^>]*?data-word="([^"]*)"[^>]*>(.*?)</li>|<li\b[^>]*>(.*?)</li>"#,
            );
            let time = re(&TIME, r"<time>([^<]*)</time>");
            let tag = re(&TAG, r"<[^>]+>");
            for c in li.captures_iter(text) {
                let (mut word, body) = match c.get(1) {
                    Some(w) => (unescape(w.as_str()), c.get(2).map_or("", |m| m.as_str())),
                    None => (String::new(), c.get(3).map_or("", |m| m.as_str())),
                };
                let tm = time.captures(body);
                if word.is_empty() {
                    word = unescape(&tag.replace_all(body, ""));
                }
                out.push(Record {
                    word,
                    time: tm.map_or(0.0, |m| parse_iso(&m[1])),
                    ..Default::default()
                });
            }
        }
        "md" => {
            static MD: OnceLock<Regex> = OnceLock::new();
            let md = re(
                &MD,
                r"^\s*[-*+]\s+(?:\*\*(.+?)\*\*|(.+?))(?:\s+\((\d{4}-[^)]*)\))?(?:\s+—\s+(.*))?\s*$",
            );
            for line in text.lines() {
                if let Some(c) = md.captures(line) {
                    let word = c
                        .get(1)
                        .or_else(|| c.get(2))
                        .map_or(String::new(), |m| m.as_str().to_string());
                    let mut rec = Record {
                        word,
                        time: parse_iso(c.get(3).map_or("", |m| m.as_str())),
                        ..Default::default()
                    };
                    if let Some(n) = c.get(4) {
                        if !n.as_str().is_empty() {
                            rec.note = Some(n.as_str().to_string());
                        }
                    }
                    out.push(rec);
                }
            }
        }
        _ => {
            for line in text.lines() {
                if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
                    out.push(Record {
                        word: line.to_string(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.into_iter()
        .filter_map(|mut r| {
            r.word = one_line(&r.word);
            (!r.word.is_empty() && seen.insert(r.word.clone())).then_some(r)
        })
        .collect()
}
