//! Extra sources (0.3.6) — GoldenDict's *Sources* tabs: sound folders,
//! Wikipedia / MediaWiki, websites, DICT servers, programs, Lingua Libre and
//! Forvo. The same rules as the Python edition's `dictz/services/sources.py`
//! (`tests/data/parity/extra_sources_golden.json`).

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::center::net::is_host;
use crate::exchange::escape;
use crate::media::{media_kind, MediaKind};

/// Where the word goes in an address or a command.
pub const WORD: &str = "%GDWORD%";
/// Sound files of a sound folder.
pub const SOUND_EXTS: &[&str] = &[
    "mp3", "ogg", "oga", "opus", "wav", "flac", "m4a", "aac", "spx",
];

/// One network / program source.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// wiki | website | dict | program | lingualibre | forvo
    pub kind: String,
    /// The "dictionary" name its articles get.
    pub name: String,
    /// Address / command / language.
    pub target: String,
    /// DICT database, Forvo key.
    pub extra: String,
}

/// The settings the sources are made from (`sources.*`).
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// `sources.wikipedia`
    pub wikipedia: Vec<String>,
    /// `sources.dict_servers`
    pub dict_servers: Vec<String>,
    /// `sources.lingualibre`
    pub lingualibre: Vec<String>,
    /// `sources.forvo_key`
    pub forvo_key: String,
    /// `sources.forvo_langs`
    pub forvo_langs: Vec<String>,
    /// `sources.programs`
    pub programs: Vec<String>,
    /// `sources.websites`
    pub websites: Vec<String>,
}

impl Settings {
    /// Read from the preferences.
    pub fn from_prefs(p: &crate::settings::Preferences) -> Self {
        Self {
            wikipedia: p.list("sources.wikipedia"),
            dict_servers: p.list("sources.dict_servers"),
            lingualibre: p.list("sources.lingualibre"),
            forvo_key: p.str("sources.forvo_key"),
            forvo_langs: p.list("sources.forvo_langs"),
            programs: p.list("sources.programs"),
            websites: p.list("sources.websites"),
        }
    }
}

fn rx(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex"))
}

/// Python's `urllib.parse.quote(s, safe)`.
pub fn quote(s: &str, safe: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        let c = b as char;
        if b.is_ascii_alphanumeric() || "_.-~".contains(c) || (b < 128 && safe.contains(c)) {
            o.push(c);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// `%XX` decoded (UTF-8, broken bytes replaced).
pub fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn name_and_value(line: &str) -> (String, String) {
    if let Some((a, b)) = line.split_once(" | ") {
        return (a.trim().to_string(), b.trim().to_string());
    }
    if let Some((a, b)) = line.split_once('|') {
        if !a.contains("://") {
            return (a.trim().to_string(), b.trim().to_string());
        }
    }
    (String::new(), line.trim().to_string())
}

fn lines(v: &[String]) -> Vec<String> {
    v.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect()
}

fn is_lang_code(v: &str) -> bool {
    let (a, b) = match v.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (v, None),
    };
    let low = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase());
    (2..=3).contains(&a.len()) && low(a) && b.is_none_or(low)
}

/// `"en"` → ("Wikipedia (en)", "https://en.wikipedia.org/w").
pub fn wiki_base(entry: &str) -> (String, String) {
    let (name, v) = name_and_value(entry);
    if is_lang_code(&v) {
        let n = if name.is_empty() {
            format!("Wikipedia ({v})")
        } else {
            name
        };
        return (n, format!("https://{v}.wikipedia.org/w"));
    }
    let mut v = v.trim_end_matches('/').to_string();
    if let Some(s) = v.strip_suffix("/api.php") {
        v = s.to_string();
    }
    if !v.starts_with("http://") && !v.starts_with("https://") {
        v = format!("https://{v}");
    }
    let after = v.split_once("://").map(|x| x.1).unwrap_or("").to_string();
    let host = after.split('/').next().unwrap_or("").to_string();
    if !after.contains('/') {
        v.push_str("/w");
    }
    (if name.is_empty() { host } else { name }, v)
}

/// `"dict://dict.org/wn"` → (name, host, port, database).
pub fn dict_server(entry: &str) -> (String, String, u32, String) {
    let (name, v) = name_and_value(entry);
    let v = v.strip_prefix("dict://").unwrap_or(&v).to_string();
    let (hostport, db) = v.split_once('/').unwrap_or((&v, ""));
    let (host, port) = hostport.split_once(':').unwrap_or((hostport, ""));
    let p = if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
        port.parse().unwrap_or(2628)
    } else {
        2628
    };
    let db = if db.trim().is_empty() { "*" } else { db.trim() };
    (
        if name.is_empty() {
            host.to_string()
        } else {
            name
        },
        host.to_string(),
        p,
        db.to_string(),
    )
}

/// The network / program sources from the settings.
pub fn configured(s: &Settings) -> Vec<Source> {
    let src = |kind: &str, name: String, target: String, extra: String| Source {
        kind: kind.into(),
        name,
        target,
        extra,
    };
    let mut out = Vec::new();
    for e in lines(&s.wikipedia) {
        let (n, b) = wiki_base(&e);
        out.push(src("wiki", n, b, String::new()));
    }
    for e in lines(&s.dict_servers) {
        let (n, h, p, db) = dict_server(&e);
        if !h.is_empty() {
            out.push(src("dict", n, format!("{h}:{p}"), db));
        }
    }
    for e in lines(&s.lingualibre) {
        let l = e.to_lowercase();
        out.push(src(
            "lingualibre",
            format!("Lingua Libre ({l})"),
            l,
            String::new(),
        ));
    }
    let key = s.forvo_key.trim();
    if !key.is_empty() {
        for e in lines(&s.forvo_langs) {
            let l = e.to_lowercase();
            out.push(src("forvo", format!("Forvo ({l})"), l, key.to_string()));
        }
    }
    for e in lines(&s.programs) {
        let (n, cmd) = name_and_value(&e);
        if !cmd.is_empty() {
            let n = if n.is_empty() {
                split_command(&cmd).into_iter().next().unwrap_or_default()
            } else {
                n
            };
            out.push(src("program", n, cmd, String::new()));
        }
    }
    for e in lines(&s.websites) {
        let (n, url) = name_and_value(&e);
        if !url.is_empty() {
            let n = if n.is_empty() {
                let after = url.split_once("://").map(|x| x.1).unwrap_or(&url);
                after.split('/').next().unwrap_or("").to_string()
            } else {
                n
            };
            out.push(src("website", n, url, String::new()));
        }
    }
    out
}

/// The MediaWiki API address for `word`.
pub fn mediawiki_url(base: &str, word: &str) -> String {
    let q = quote(word, "");
    if is_host(base, "wikipedia.org") {
        format!("{base}/api.php?action=query&prop=extracts&exintro=1&redirects=1&format=json&formatversion=2&titles={q}")
    } else {
        format!("{base}/api.php?action=parse&page={q}&prop=text&redirects=1&format=json&formatversion=2&disableeditsection=1&disablelimitreport=1")
    }
}

/// A website's address for `word`.
pub fn website_url(template: &str, word: &str) -> String {
    if template.contains(WORD) {
        template.replace(WORD, &quote(word, ""))
    } else {
        format!("{template}{}", quote(word, ""))
    }
}

/// The Commons search for Lingua Libre recordings.
pub fn lingualibre_url(lang: &str, word: &str) -> String {
    let mut esc = String::new();
    for c in word.chars() {
        if "\\/.()[]{}*+?|^$".contains(c) {
            esc.push('\\');
        }
        esc.push(c);
    }
    let query = format!("\"{word}\" intitle:/LL-Q[0-9]+ \\({lang}\\)-[^-]+-{esc}\\.wav/i");
    format!(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&list=search&srnamespace=6&srlimit=20&srsearch={}",
        quote(&query, "")
    )
}

/// Forvo's API address.
pub fn forvo_url(key: &str, lang: &str, word: &str) -> String {
    format!(
        "https://apifree.forvo.com/key/{}/format/json/action/word-pronunciations/word/{}/language/{}",
        quote(key, ""),
        quote(word, ""),
        quote(lang, "")
    )
}

/// The article HTML of a MediaWiki answer ("" = no such page).
pub fn parse_mediawiki(text: &str, base: &str) -> String {
    static DROP: OnceLock<Regex> = OnceLock::new();
    static LINK: OnceLock<Regex> = OnceLock::new();
    static ROOT: OnceLock<Regex> = OnceLock::new();
    static PROTO: OnceLock<Regex> = OnceLock::new();
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(text) else {
        return String::new();
    };
    let mut body = String::new();
    if let Some(Value::Object(q)) = data.get("query") {
        if let Some(Value::Array(pages)) = q.get("pages") {
            if let Some(p) = pages.first() {
                let missing = p.get("missing").is_some_and(truthy);
                if !missing {
                    body = p
                        .get("extract")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
        }
    } else if let Some(Value::Object(p)) = data.get("parse") {
        body = match p.get("text") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(m)) => m
                .get("*")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            _ => String::new(),
        };
    }
    let drop = rx(
        &DROP,
        r#"(?is)<script\b.*?</script\b[^>]*>|<style\b.*?</style\b[^>]*>|<!--.*?--!?>|<span class="mw-editsection".*?</span>"#,
    );
    let body = drop.replace_all(&body, "").trim().to_string();
    if body.is_empty() {
        return body;
    }
    let origin = base.split('/').take(3).collect::<Vec<_>>().join("/");
    let link = rx(&LINK, r##"(href=)"/wiki/([^"#:]+(?:#[^"]*)?)""##);
    let body = link.replace_all(&body, |c: &regex::Captures| {
        let page = unquote(&c[2]).replace('_', " ");
        let page = page.split('#').next().unwrap_or("").to_string();
        format!("{}\"bword:{}\"", &c[1], escape(&page))
    });
    let root = rx(&ROOT, r#"(href=)"/"#);
    let body = root.replace_all(&body, |c: &regex::Captures| format!("{}\"{origin}/", &c[1]));
    let proto = rx(&PROTO, r#"((?:src|href)=)"//"#);
    proto.replace_all(&body, "${1}\"https://").into_owned()
}

/// Commons addresses of the Lingua Libre recordings of `word`.
pub fn parse_lingualibre(text: &str, lang: &str, word: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let Some(hits) = v
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(|s| s.as_array())
    else {
        return Vec::new();
    };
    let want_end = format!("-{}.wav", word.to_lowercase());
    let mut out: Vec<String> = Vec::new();
    for h in hits {
        let title = match h.get("title") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Null) | None => String::new(),
            Some(o) => o.to_string(),
        };
        let bare = title
            .strip_prefix("File:")
            .map(String::from)
            .unwrap_or_else(|| title.clone());
        let low = bare.to_lowercase();
        if low.starts_with("ll-q")
            && low.contains(&format!("({lang})-"))
            && low.ends_with(&want_end)
        {
            let u = format!(
                "https://commons.wikimedia.org/wiki/Special:FilePath/{}",
                quote(&bare.replace(' ', "_"), "/")
            );
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(o) => o.to_string(),
    }
}

/// (address, who) of each Forvo pronunciation.
pub fn parse_forvo(text: &str) -> Vec<(String, String)> {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let Some(items) = v.get("items").and_then(|i| i.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for it in items {
        let mut url = text_of(it.get("pathmp3"));
        if url.is_empty() {
            url = text_of(it.get("pathogg"));
        }
        if !url.starts_with("http") {
            continue;
        }
        let user = text_of(it.get("username"));
        let country = text_of(it.get("country"));
        let country = if country.is_empty() {
            String::new()
        } else {
            format!("({country})")
        };
        let who = [user, country]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let url = url.replacen("http://", "https://", 1);
        let url = if media_kind(&url) == MediaKind::Audio {
            url
        } else {
            format!("{url}#.mp3")
        };
        out.push((url, who));
    }
    out
}

/// (database, definition) from a DICT server's answer to `DEFINE`.
pub fn parse_dict_response(text: &str) -> Vec<(String, String)> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    let head = rx(&HEAD, r#"^151 "(?:[^"]*)" (\S+) "?([^"]*)"?"#);
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("151 ") {
            let db = match head.captures(line) {
                Some(c) => {
                    let d = c[2].trim().to_string();
                    if d.is_empty() {
                        c[1].to_string()
                    } else {
                        d
                    }
                }
                None => rest.to_string(),
            };
            let mut body: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && lines[i] != "." {
                let l = lines[i];
                body.push(if l.starts_with("..") { &l[1..] } else { l });
                i += 1;
            }
            out.push((db, body.join("\n").trim_matches('\n').to_string()));
        }
        i += 1;
    }
    out
}

/// Speaker links for a pronunciation source's article.
pub fn sound_article(urls: &[(String, String)]) -> String {
    urls.iter()
        .map(|(u, l)| {
            format!(
                "<p><a href=\"sound://{}\">🔊</a> {}</p>",
                escape(u),
                escape(l)
            )
        })
        .collect()
}

/// A website source's article: a link.
pub fn website_article(name: &str, url: &str, word: &str) -> String {
    format!(
        "<p><a href=\"{}\">{}: {}</a></p><p class=\"dz-ex\">{}</p>",
        escape(url),
        escape(name),
        escape(word),
        escape(url)
    )
}

/// A command line into arguments (quotes group, a backslash keeps a quote
/// or space).
pub fn split_command(cmd: &str) -> Vec<String> {
    let c: Vec<char> = cmd.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q: Option<char> = None;
    let mut have = false;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if let Some(qc) = q {
            if ch == qc {
                q = None;
            } else if ch == '\\' && qc == '"' && i + 1 < c.len() && "\"\\".contains(c[i + 1]) {
                i += 1;
                cur.push(c[i]);
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            q = Some(ch);
            have = true;
        } else if ch == '\\' && i + 1 < c.len() && "\"' ".contains(c[i + 1]) {
            i += 1;
            cur.push(c[i]);
        } else if ch.is_whitespace() {
            if !cur.is_empty() || have {
                out.push(std::mem::take(&mut cur));
            }
            have = false;
        } else {
            cur.push(ch);
        }
        i += 1;
    }
    if !cur.is_empty() || have {
        out.push(cur);
    }
    out
}

/// The program's arguments with %GDWORD% replaced (or the word added).
pub fn program_args(cmd: &str, word: &str) -> Vec<String> {
    let args = split_command(cmd);
    if !args.iter().any(|a| a.contains(WORD)) {
        let mut a = args;
        a.push(word.to_string());
        return a;
    }
    args.into_iter().map(|a| a.replace(WORD, word)).collect()
}

/// A sound file: its path, and its name inside when the path is a zip (packs
/// may stay zipped, 0.4.4).
type SoundFile = (PathBuf, Option<String>);

/// Sound files named after words (`house.mp3`), like GoldenDict's Sound Dirs.
#[derive(Default)]
pub struct SoundFolders {
    files: HashMap<String, Vec<SoundFile>>,
    by_key: std::sync::Mutex<Vec<(String, SoundFile)>>,
}

impl SoundFolders {
    /// The "dictionary" name of their articles.
    pub const NAME: &'static str = "Ses klasörleri";

    /// Every sound file under `folders` (with subfolders).
    pub fn new(folders: &[String]) -> Self {
        let mut files: HashMap<String, Vec<SoundFile>> = HashMap::new();
        for f in folders {
            let root = crate::paths::expand_user(f.trim());
            let mut all = Vec::new();
            if root.is_file() {
                add_zip(&root, &mut files);
                continue;
            }
            walk(&root, &mut all);
            all.sort();
            for p in all {
                let ext = p
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if SOUND_EXTS.contains(&ext.as_str()) {
                    let stem = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    files.entry(stem).or_default().push((p, None));
                } else if ext == "zip" {
                    add_zip(&p, &mut files);
                }
            }
        }
        Self {
            files,
            by_key: Default::default(),
        }
    }

    /// How many files.
    pub fn len(&self) -> usize {
        self.files.values().map(|v| v.len()).sum()
    }

    /// True when no file was found.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The article for `word` ("" = no file).
    pub fn lookup(&self, word: &str) -> String {
        let Some(hits) = self.files.get(&word.trim().to_lowercase()) else {
            return String::new();
        };
        let mut keys = self.by_key.lock().unwrap_or_else(|e| e.into_inner());
        let mut links = Vec::new();
        for hit in hits {
            let p = match &hit.1 {
                Some(inner) => std::path::Path::new(inner.as_str()),
                None => hit.0.as_path(),
            };
            let ext = p
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
                .unwrap_or_default();
            let key = match keys.iter().find(|(_, v)| v == hit) {
                Some((k, _)) => k.clone(),
                None => {
                    let k = format!("{}{}", keys.len(), ext);
                    keys.push((k.clone(), hit.clone()));
                    k
                }
            };
            let parent = match &hit.1 {
                Some(_) => hit.0.file_stem(),
                None => p.parent().and_then(|x| x.file_name()),
            }
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_default();
            let name = p
                .file_name()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_default();
            links.push((key, format!("{parent}/{name}")));
        }
        sound_article(&links)
    }

    /// The bytes of a file [`SoundFolders::lookup`] linked to.
    pub fn read(&self, key: &str) -> Option<Vec<u8>> {
        let keys = self.by_key.lock().unwrap_or_else(|e| e.into_inner());
        let (path, inner) = keys.iter().find(|(k, _)| k == key)?.1.clone();
        drop(keys);
        let Some(inner) = inner else {
            return std::fs::read(path).ok();
        };
        let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
        let f = z.by_name(&inner).ok()?;
        if f.size() > 64 << 20 {
            return None;
        }
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(f, 64 << 20), &mut out).ok()?;
        Some(out)
    }
}

fn add_zip(path: &std::path::Path, files: &mut HashMap<String, Vec<SoundFile>>) {
    let Ok(f) = std::fs::File::open(path) else {
        return;
    };
    let Ok(z) = zip::ZipArchive::new(std::io::BufReader::new(f)) else {
        return;
    };
    let mut names: Vec<String> = z.file_names().flatten().map(String::from).collect();
    names.sort();
    for n in names {
        let p = std::path::Path::new(&n);
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if n.ends_with('/') || !SOUND_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        files
            .entry(stem)
            .or_default()
            .push((path.to_path_buf(), Some(n)));
    }
}

fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

// ------------------------------------------------------------------ fetching

fn get(url: &str, timeout: u64) -> Option<String> {
    let t = std::time::Duration::from_secs(timeout.max(1));
    let agent = crate::tls::agent_builder()
        .timeout_connect(t)
        .timeout_read(t)
        .user_agent(&crate::center::net::user_agent())
        .build();
    let r = agent
        .get(url)
        .set("Accept", "application/json")
        .call()
        .ok()?;
    let mut s = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(r.into_reader(), 8 << 20), &mut s)
        .ok()?;
    Some(s)
}

fn dict_define(host: &str, port: u32, db: &str, word: &str, timeout: u64) -> Option<String> {
    use std::io::{Read, Write};
    use std::net::ToSocketAddrs;
    let t = std::time::Duration::from_secs(timeout.max(1));
    let addr = (host, port as u16).to_socket_addrs().ok()?.next()?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, t).ok()?;
    s.set_read_timeout(Some(t)).ok()?;
    let w = word.replace(['"', '\\'], "");
    s.write_all(format!("CLIENT dictz\r\nDEFINE {db} \"{w}\"\r\nQUIT\r\n").as_bytes())
        .ok()?;
    let mut buf = Vec::new();
    let _ = s.take(4 << 20).read_to_end(&mut buf);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn run_program(cmd: &str, word: &str, timeout: u64) -> String {
    let args = program_args(cmd, word);
    let Some((prog, rest)) = args.split_first() else {
        return String::new();
    };
    let mut c = std::process::Command::new(prog);
    c.args(rest)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let Ok(mut child) = c.spawn() else {
        return String::new();
    };
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed().as_secs() >= timeout.max(1) => {
                let _ = child.kill();
                break;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(30)),
            Err(_) => break,
        }
    }
    let mut out = Vec::new();
    if let Some(mut so) = child.stdout.take() {
        let _ = std::io::Read::read_to_end(&mut so, &mut out);
    }
    let _ = child.wait();
    String::from_utf8_lossy(&out).into_owned()
}

/// `sources.wikipedia` with Wikipedia and Wiktionary of these languages (0.4.5).
pub fn with_wikis(lines: &[String], langs: &[String]) -> Vec<String> {
    let mut out = lines.to_vec();
    for lang in langs.iter().map(|l| l.to_lowercase()) {
        let wiktionary = format!("Wiktionary ({lang}) | https://{lang}.wiktionary.org/w");
        for x in [lang, wiktionary] {
            if !out.contains(&x) {
                out.push(x);
            }
        }
    }
    out
}

/// `[(dictionary, headword, article)]` from one source (empty = nothing).
pub fn fetch(src: &Source, word: &str, timeout: u64) -> Vec<(String, String, String)> {
    let one = |body: String| {
        if body.is_empty() {
            Vec::new()
        } else {
            vec![(src.name.clone(), word.to_string(), body)]
        }
    };
    match src.kind.as_str() {
        "wiki" => one(get(&mediawiki_url(&src.target, word), timeout)
            .map(|t| parse_mediawiki(&t, &src.target))
            .unwrap_or_default()),
        "website" => one(website_article(
            &src.name,
            &website_url(&src.target, word),
            word,
        )),
        "lingualibre" => {
            let urls = get(&lingualibre_url(&src.target, word), timeout)
                .map(|t| parse_lingualibre(&t, &src.target, word))
                .unwrap_or_default();
            let labels: Vec<(String, String)> = urls
                .iter()
                .map(|u| {
                    let last = u.rsplit('/').next().unwrap_or("");
                    (u.clone(), unquote(last).replace('_', " "))
                })
                .collect();
            one(if urls.is_empty() {
                String::new()
            } else {
                sound_article(&labels)
            })
        }
        "forvo" => {
            let items = get(&forvo_url(&src.extra, &src.target, word), timeout)
                .map(|t| parse_forvo(&t))
                .unwrap_or_default();
            one(if items.is_empty() {
                String::new()
            } else {
                sound_article(&items)
            })
        }
        "dict" => {
            let (host, port) = src.target.rsplit_once(':').unwrap_or((&src.target, "2628"));
            let text = dict_define(
                host,
                port.parse().unwrap_or(2628),
                &src.extra,
                word,
                timeout,
            )
            .unwrap_or_default();
            parse_dict_response(&text)
                .into_iter()
                .filter(|(_, t)| !t.trim().is_empty())
                .map(|(db, t)| (format!("{}: {db}", src.name), word.to_string(), t))
                .collect()
        }
        "program" => one(run_program(&src.target, word, timeout).trim().to_string()),
        _ => Vec::new(),
    }
}
