//! `dictz serve`: the dictionaries as a small local web service (0.4.3).
//!
//! Same addresses and answers as the Python edition (`dictz/core/serve.py`,
//! which lists them). Read only, on this computer alone unless `--host` says
//! otherwise; a request whose `Host` is a foreign name is refused.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::html::to_text;
use crate::query::QueryManager;

const PAGE: &str = include_str!("serve.html");
const JSON: &str = "application/json; charset=utf-8";
const MAX_CONNECTIONS: usize = 64;

/// Base forms of a word.
pub type Forms = Box<dyn Fn(&str) -> Vec<String> + Send>;

/// Status, content type, body.
pub type Answer = (u16, &'static str, Vec<u8>);

/// `Host` header check: this computer by any of its names, or a plain IP
/// address when the service was opened to the network on purpose.
pub fn host_allowed(host: &str, bound: &str) -> bool {
    let name = if host.ends_with(']') {
        host
    } else {
        host.rsplit_once(':').map_or(host, |(h, _)| h)
    };
    let name = name.trim_matches(|c| c == '[' || c == ']').to_lowercase();
    let local = ["127.0.0.1", "localhost", "::1"];
    if local.contains(&name.as_str()) {
        return true;
    }
    if local.contains(&bound) {
        return false;
    }
    name == bound.to_lowercase()
        || name
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        || name.contains(':')
}

fn unquote(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = b
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if plus && b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime_of(file: &str) -> Option<&'static str> {
    Some(match file.rsplit('.').next()?.to_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "png" => "image/png",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" | "opus" | "spx" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        _ => return None,
    })
}

/// Answers requests from one [`QueryManager`].
pub struct Service {
    /// The dictionaries.
    pub qm: QueryManager,
    /// Where the full-text indexes are.
    pub data_dir: Option<PathBuf>,
    /// The did-you-mean threshold.
    pub cutoff: f64,
    /// Base forms (morphology settings).
    pub forms: Option<Forms>,
}

fn js(v: Value, status: u16) -> Answer {
    (status, JSON, v.to_string().into_bytes())
}

impl Service {
    /// The answer for a request target (`/api/lookup?q=word`).
    pub fn answer(&mut self, target: &str) -> Answer {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let arg = |k: &str| {
            query.split('&').find_map(|p| {
                let (a, v) = p.split_once('=').unwrap_or((p, ""));
                (unquote(a, true) == k).then(|| unquote(v, true))
            })
        };
        let q = arg("q").unwrap_or_default().trim().to_string();
        let limit = match arg("limit").and_then(|l| l.trim().parse::<i64>().ok()) {
            Some(n) if n != 0 => n.clamp(1, 500) as usize,
            _ => 50,
        };
        match path {
            "/" => return (200, "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
            "/api/lookup" => return js(self.lookup(&q, limit), 200),
            "/api/suggest" => {
                let words: Vec<String> = self
                    .qm
                    .suggest(&q, limit)
                    .into_iter()
                    .map(|s| s.word)
                    .collect();
                return js(json!({"query": q, "words": words}), 200);
            }
            "/api/search" => {
                let mode = arg("mode").unwrap_or_default();
                return js(self.search(&q, &mode, limit), 200);
            }
            "/api/dicts" => return js(self.dicts(), 200),
            _ => {}
        }
        if let Some((name, file)) = path.strip_prefix("/media/").and_then(|r| r.split_once('/')) {
            let file = unquote(file, false);
            if let (Some(m), Some(mime), false) = (
                self.qm.media(&unquote(name, false)),
                mime_of(&file),
                file.contains("://"),
            ) {
                if let Some(data) = m.read(&file) {
                    return (200, mime, data);
                }
            }
        }
        js(json!({"error": "not found"}), 404)
    }

    fn lookup(&mut self, q: &str, limit: usize) -> Value {
        let mut entries = self.qm.search_in(q, true, None, Some(limit));
        if entries.is_empty() {
            for f in self.forms.as_ref().map(|f| f(q)).unwrap_or_default() {
                let left = limit.saturating_sub(entries.len());
                entries.extend(self.qm.search_in(&f, true, None, Some(left)));
                if entries.len() >= limit {
                    break;
                }
            }
        }
        let mut near = Vec::new();
        if entries.is_empty() && !q.is_empty() {
            near = self
                .qm
                .phrase_parts(q, self.forms.as_ref().map(|f| f as &dyn Fn(&str) -> _));
            if near.is_empty() {
                near = self
                    .qm
                    .fuzzy(q, 10, self.cutoff)
                    .into_iter()
                    .map(|(w, _)| w)
                    .collect();
            }
        }
        let rows: Vec<Value> = entries
            .iter()
            .map(|e| {
                json!({"dictionary": e.dictionary_id, "headword": e.headword,
                       "html": e.definition, "text": to_text(&e.definition)})
            })
            .collect();
        json!({"query": q, "entries": rows, "suggestions": near})
    }

    fn search(&self, q: &str, mode: &str, limit: usize) -> Value {
        let mut hits = Vec::new();
        if let (Some(dir), false) = (&self.data_dir, q.is_empty()) {
            let rows: Vec<(String, String)> = self
                .qm
                .active_names()
                .into_iter()
                .map(|n| (self.qm.dict_id(&n), n))
                .collect();
            let mode = if crate::fulltext::MODES.contains(&mode) {
                mode
            } else {
                "all"
            };
            hits = crate::fulltext::search(dir, &rows, q, mode, limit, &mut |_, _, _| true)
                .unwrap_or_default();
        }
        let hits: Vec<Value> = hits
            .iter()
            .map(|h| json!({"dictionary": h.dictionary, "headword": h.headword, "snippet": h.snippet}))
            .collect();
        json!({"query": q, "hits": hits})
    }

    fn dicts(&self) -> Value {
        let rows: Vec<Value> = self
            .qm
            .active_names()
            .into_iter()
            .map(|n| {
                let (f, t) = self.qm.langs(&n).unwrap_or_default();
                let words = self
                    .qm
                    .dictionary(&n)
                    .map(|d| d.metadata().word_count)
                    .unwrap_or(0);
                json!({"name": n, "from": f, "to": t, "words": words})
            })
            .collect();
        json!({"dictionaries": rows})
    }
}

fn handle(mut s: TcpStream, service: &Mutex<Service>, bound: &str) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(20)))?;
    s.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut head: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut buf)?;
        if n == 0 || head.len() > 64 * 1024 {
            return Ok(());
        }
        head.extend_from_slice(&buf[..n]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    let host = lines
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.trim())
        .unwrap_or("");
    let (status, mime, body) = if method != "GET" {
        (405, "text/plain", b"only GET\n".to_vec())
    } else if !host_allowed(host, bound) {
        (403, "text/plain", b"wrong host\n".to_vec())
    } else {
        service
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .answer(target)
    };
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Method Not Allowed",
    };
    write!(
        s,
        "HTTP/1.1 {status} {reason}\r\nServer: dictz\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(&body)?;
    s.flush()
}

/// Answer requests until the program ends. A thread reads each request, the
/// dictionaries answer one at a time.
pub fn run(listener: TcpListener, service: Service, bound: &str) {
    let service = Arc::new(Mutex::new(service));
    let open = Arc::new(AtomicUsize::new(0));
    for s in listener.incoming().flatten() {
        if open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        open.fetch_add(1, Ordering::Relaxed);
        let (service, open, bound) = (service.clone(), open.clone(), bound.to_string());
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = handle(s, &service, &bound);
            }));
            open.fetch_sub(1, Ordering::Relaxed);
        });
    }
}
