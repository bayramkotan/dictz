//! Staying up (0.4.4): what happens when something goes wrong in the window.
//!
//! * A panic while drawing or in a thread never ends the program: it is written
//!   to `crash/errors.log` and the status bar says so.
//! * `crash/session-rust.json` says what was going on. When the last session
//!   ended in a crash, the next start restores the tabs and leaves out the part
//!   that brought it down (`off`), until a newer version or "try again".
//!
//! The Python edition has the same (`dictz/core/crash.py`), with its own files.

use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The folder in dictz's data folder.
pub const FOLDER: &str = "crash";
/// The errors' file in it.
pub const ERRORS: &str = "errors.log";
const MAX_LOG: u64 = 200_000;
/// What can be left out after a crash.
pub const PARTS: [&str; 3] = ["gpu", "web", "voice"];
/// A session this old (seconds) has started well.
pub const SETTLED: f32 = 15.0;

/// What the files of the last session say: did it crash, the part to leave out
/// now ("" = none), and everything left out (part → version). `window`: what a
/// start that failed is blamed on, in this order. The same table is
/// tested in both editions.
pub fn decide(
    prev: &Value,
    native: bool,
    version: &str,
    window: &[&str],
) -> (bool, String, Map<String, Value>) {
    let text = |k: &str| prev[k].as_str().unwrap_or("").to_string();
    let mut off: Map<String, Value> = prev["off"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, v)| PARTS.contains(&k.as_str()) && v.as_str() == Some(version))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    if !prev.is_object() || prev["clean"].as_bool().unwrap_or(false) {
        return (false, String::new(), off);
    }
    let (doing, state) = (text("doing"), text("state"));
    // ended by the system or the user (log-off, power, task manager): nothing going on
    if !native && doing.is_empty() && state != "starting" {
        return (false, String::new(), off);
    }
    let mut new = String::new();
    if PARTS.contains(&doing.as_str()) {
        new = doing;
    } else if state == "starting" || prev["crashes"].as_i64().unwrap_or(0) >= 1 {
        new = window
            .iter()
            .find(|p| !off.contains_key(**p))
            .unwrap_or(&"")
            .to_string();
    }
    if !new.is_empty() {
        off.insert(new.clone(), Value::from(version));
    }
    (true, new, off)
}

#[derive(Default)]
struct Session {
    dir: PathBuf,
    /// `false`: another dictz owns the files.
    ours: bool,
    crashed: bool,
    switched_off: String,
    off: Map<String, Value>,
    crashes: i64,
    doing: String,
    state: &'static str,
    /// Errors the window has not shown yet.
    news: Vec<String>,
}

fn session() -> MutexGuard<'static, Session> {
    static S: OnceLock<Mutex<Session>> = OnceLock::new();
    S.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl Session {
    fn file(&self) -> PathBuf {
        self.dir.join("session-rust.json")
    }

    fn write(&self, clean: bool) {
        if !self.ours {
            return;
        }
        let tmp = self.dir.join("session-rust.tmp");
        let v = json!({
            "pid": std::process::id(), "version": env!("CARGO_PKG_VERSION"), "state": self.state,
            "doing": self.doing, "crashes": self.crashes, "off": self.off, "clean": clean,
        });
        if std::fs::write(&tmp, v.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, self.file());
        }
    }
}

/// Before the window. `alone`: this program holds the single-instance lock, so
/// an unfinished session file is not a running dictz's.
pub fn start(data_dir: &Path, alone: bool) {
    let mut s = session();
    s.dir = data_dir.join(FOLDER);
    let _ = std::fs::create_dir_all(&s.dir);
    let prev: Value = std::fs::read_to_string(s.file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    s.ours = alone;
    let mut look = prev.clone();
    if !alone && look.is_object() {
        look["clean"] = Value::Bool(true);
    }
    let (crashed, new, off) = decide(&look, false, env!("CARGO_PKG_VERSION"), &["gpu"]);
    s.crashed = crashed;
    s.switched_off = new;
    s.off = off;
    s.crashes = if crashed {
        prev["crashes"].as_i64().unwrap_or(0) + 1
    } else {
        0
    };
    s.state = "starting";
    s.write(false);
    drop(s);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        log(&format!("panicked at {place}:\n{what}\nthread {thread}"));
    }));
}

/// Into `errors.log`, and once to the window.
pub fn log(text: &str) {
    let mut s = session();
    let path = s.dir.join(ERRORS);
    if std::fs::metadata(&path)
        .map(|m| m.len() > MAX_LOG)
        .unwrap_or(false)
    {
        if let Ok(old) = std::fs::read(&path) {
            let half = old.len() - old.len().min(MAX_LOG as usize / 2);
            let _ = std::fs::write(&path, String::from_utf8_lossy(&old[half..]).as_bytes());
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
    {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "--- {at} rust {}\n{text}\n", env!("CARGO_PKG_VERSION"));
    }
    let line = text.lines().take(2).collect::<Vec<_>>().join(" ");
    s.news.push(line.chars().take(200).collect());
}

/// The errors since the last call.
pub fn news() -> Vec<String> {
    std::mem::take(&mut session().news)
}

/// The window has been up for a while.
pub fn settled() {
    let mut s = session();
    s.state = "running";
    s.write(false);
}

/// Run `f`, work in code that could take the program down.
pub fn doing<T>(part: &str, f: impl FnOnce() -> T) -> T {
    let set = |p: &str| {
        let mut s = session();
        if s.ours {
            s.doing = p.to_string();
            s.write(false);
        }
    };
    set(part);
    let r = f();
    set("");
    r
}

/// Is this part (`gpu`, `voice` …) left out since a crash?
pub fn is_off(part: &str) -> bool {
    session().off.contains_key(part)
}

/// The last session ended in a crash: (the part left out because of it, is
/// anything left out).
pub fn last_time() -> Option<(String, bool)> {
    let s = session();
    s.crashed
        .then(|| (s.switched_off.clone(), !s.off.is_empty()))
}

/// Everything on again at the next start.
pub fn try_again() {
    let mut s = session();
    s.off.clear();
    s.crashes = 0;
    s.write(false);
}

/// A normal end.
pub fn close() {
    let mut s = session();
    s.doing.clear();
    s.write(true);
}

/// The last errors for a problem report: kind and place only — a message could
/// hold a word looked up or a path.
pub fn summary(folder: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let text = std::fs::read(folder.join(ERRORS))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut place = String::new();
    for line in &lines[lines.len().saturating_sub(400)..] {
        let s = line.trim();
        let name = |p: &str| {
            p.replace('\\', "/")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string()
        };
        if s.starts_with("File \"") && s.contains("dictz") {
            let file = s.split('"').nth(1).unwrap_or("");
            let no = s
                .split_once(" line ")
                .map(|x| x.1.split(',').next().unwrap_or(""))
                .unwrap_or("");
            place = format!("{}:{no}", name(file));
        } else if let Some(p) = s.strip_prefix("panicked at ") {
            out.push(format!("panic {}", name(p).trim_end_matches(':')));
            place.clear();
        } else if !line.is_empty()
            && !line.starts_with([' ', '-'])
            && !line.starts_with("Traceback")
            && !place.is_empty()
        {
            let kind = line.split(':').next().unwrap_or("").trim();
            if !kind.is_empty()
                && kind
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '.' || c == '_')
            {
                out.push(format!("{kind} {place}"));
                place.clear();
            }
        }
    }
    let mut last: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    last.sort();
    for p in last {
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let (Some(ed), Ok(b)) = (stem.strip_prefix("last-"), std::fs::read(&p)) {
            let t = String::from_utf8_lossy(&b).into_owned();
            if let Some(first) = t.trim().lines().next() {
                out.push(format!(
                    "{ed}: {}",
                    first.chars().take(80).collect::<String>()
                ));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for x in &out[out.len().saturating_sub(8)..] {
        let x = format!("error: {x}");
        if !seen.contains(&x) {
            seen.push(x);
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_last_session_says() {
        // the same table as tests/test_crash.py
        let table: Value =
            serde_json::from_str(include_str!("../../tests/data/crash.json")).unwrap();
        for row in table.as_array().unwrap() {
            let (crashed, new, off) = decide(
                &row["prev"],
                row["native"].as_bool().unwrap(),
                "0.4.4",
                &["gpu", "web"],
            );
            let mut off: Vec<&String> = off.keys().collect();
            off.sort();
            assert_eq!(
                json!([crashed, new, off]),
                json!([row["crashed"], row["new"], row["off"]]),
                "{row}"
            );
        }
    }
}
