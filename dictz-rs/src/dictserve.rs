//! The DICT protocol (RFC 2229, 0.4.4): `dictz serve --dict-port 2628` lets
//! other programs ask the dictionaries — `dict`, GNOME Dictionary, KDE's
//! Kdict, Emacs, GoldenDict's "DICT servers". Same answers as the Python
//! edition (`dictz/core/dictserve.py`, which explains the databases).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::html::to_text;
use crate::serve::Service;

/// The usual port of DICT servers.
pub const DEFAULT_PORT: u16 = 2628;
/// How words can be matched: name, explanation.
pub const STRATEGIES: [(&str, &str); 4] = [
    ("exact", "the same word"),
    ("prefix", "words that start so"),
    ("re", "regular expression"),
    ("lev", "words close to it (did you mean)"),
];
const MOST: usize = 100;
const MAX_CONNECTIONS: usize = 64;

/// The atoms and "quoted strings" of a command line.
pub fn words_of(line: &str) -> Vec<String> {
    static RX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let rx = RX.get_or_init(|| {
        regex::Regex::new(r#""((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|(\S+)"#).unwrap()
    });
    rx.captures_iter(line)
        .map(|m| match m.get(1).or_else(|| m.get(2)) {
            Some(q) => {
                let mut out = String::new();
                let mut it = q.as_str().chars();
                while let Some(c) = it.next() {
                    out.push(if c == '\\' { it.next().unwrap_or(c) } else { c });
                }
                out
            }
            None => m[3].to_string(),
        })
        .collect()
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A text answer: lines that start with a dot get another one.
fn text<S: AsRef<str>>(lines: &[S], mime: bool) -> String {
    let mut out = String::new();
    if mime {
        out += "Content-type: text/plain; charset=utf-8\r\n\r\n";
    }
    for x in lines {
        let x = x.as_ref();
        if x.starts_with('.') {
            out.push('.');
        }
        out += x;
        out += "\r\n";
    }
    out + ".\r\n"
}

/// One connection.
#[derive(Default)]
pub struct Session {
    mime: bool,
    /// QUIT was said.
    pub closed: bool,
}

type Dbs = Vec<(String, String)>;

impl Session {
    /// The first line a client gets.
    pub fn greeting() -> String {
        format!(
            "220 dictz {} <mime> <dictz@local>\r\n",
            env!("CARGO_PKG_VERSION")
        )
    }

    fn dbs(s: &Service) -> Dbs {
        let names = s.qm.active_names();
        (1..).map(|i| format!("d{i}")).zip(names).collect()
    }

    fn asked(s: &Service, db: &str) -> Option<Dbs> {
        let mut dbs = Self::dbs(s);
        if db != "*" && db != "!" {
            dbs.retain(|x| x.0 == db);
            if dbs.is_empty() {
                return None;
            }
        }
        Some(dbs)
    }

    /// The whole answer to one command line.
    pub fn answer(&mut self, s: &mut Service, line: &str) -> String {
        let w = words_of(line);
        let cmd = w.first().map(|c| c.to_uppercase()).unwrap_or_default();
        match (cmd.as_str(), w.len()) {
            ("DEFINE", 3) => self.define(s, &w[1], &w[2]),
            ("MATCH", 4) => self.find(s, &w[1], &w[2], &w[3]),
            ("SHOW", 2..) => self.show(s, &w[1].to_uppercase(), &w[2..]),
            ("CLIENT", _) => "250 ok\r\n".into(),
            ("STATUS", _) => "210 dictz is ready\r\n".into(),
            ("OPTION", 2) if w[1].eq_ignore_ascii_case("mime") => {
                self.mime = true;
                "250 ok\r\n".into()
            }
            ("HELP", _) => {
                let lines = [
                    "DEFINE database word",
                    "MATCH database strategy word",
                    "SHOW DB",
                    "SHOW STRAT",
                    "SHOW INFO database",
                    "SHOW SERVER",
                    "OPTION MIME",
                    "CLIENT text",
                    "STATUS",
                    "HELP",
                    "QUIT",
                ];
                format!(
                    "113 help text follows\r\n{}250 ok\r\n",
                    text(&lines, self.mime)
                )
            }
            ("QUIT", _) => {
                self.closed = true;
                "221 bye\r\n".into()
            }
            ("DEFINE" | "MATCH" | "SHOW" | "OPTION", _) => "501 wrong parameters\r\n".into(),
            _ => "500 unknown command\r\n".into(),
        }
    }

    fn define(&self, s: &Service, db: &str, word: &str) -> String {
        let Some(dbs) = Self::asked(s, db) else {
            return "550 no such database\r\n".into();
        };
        let (mut out, mut n) = (String::new(), 0);
        for (ident, name) in dbs {
            let one = [name.clone()];
            let hits = s.qm.search_in(word, true, Some(&one), Some(MOST));
            for e in &hits {
                n += 1;
                let mut lines = vec![e.headword.clone()];
                lines.extend(to_text(&e.definition).split('\n').map(|x| {
                    if x.is_empty() {
                        String::new()
                    } else {
                        format!("  {x}")
                    }
                }));
                out += &format!(
                    "151 {} {ident} {}\r\n{}",
                    quote(&e.headword),
                    quote(&name),
                    text(&lines, self.mime)
                );
            }
            if !hits.is_empty() && db == "!" {
                break;
            }
        }
        if n == 0 {
            return "552 no match\r\n".into();
        }
        format!("150 {n} definitions retrieved\r\n{out}250 ok\r\n")
    }

    fn find(&self, s: &mut Service, db: &str, strat: &str, word: &str) -> String {
        let Some(dbs) = Self::asked(s, db) else {
            return "550 no such database\r\n".into();
        };
        let strat = if strat == "." {
            "prefix".to_string()
        } else {
            strat.to_lowercase()
        };
        if !STRATEGIES.iter().any(|x| x.0 == strat) {
            return "551 no such strategy\r\n".into();
        }
        let near = match strat.as_str() {
            "re" => s.qm.regex_matches(word, MOST),
            "lev" => {
                let hits = s.qm.fuzzy(word, 10, s.cutoff);
                hits.into_iter().map(|x| x.0).collect()
            }
            _ => Vec::new(),
        };
        let mut rows: Vec<String> = Vec::new();
        for (ident, name) in dbs {
            let one = [name];
            let got: Vec<String> = if strat == "exact" || strat == "prefix" {
                s.qm.search_in(word, strat == "exact", Some(&one), Some(MOST))
                    .into_iter()
                    .map(|e| e.headword)
                    .collect()
            } else {
                near.iter()
                    .filter(|x| !s.qm.search_in(x, true, Some(&one), Some(1)).is_empty())
                    .cloned()
                    .collect()
            };
            let before = rows.len();
            for x in got {
                let row = format!("{ident} {}", quote(&x));
                if !rows[before..].contains(&row) {
                    rows.push(row);
                }
            }
            if rows.len() > before && db == "!" {
                break;
            }
        }
        if rows.is_empty() {
            return "552 no match\r\n".into();
        }
        format!(
            "152 {} matches found\r\n{}250 ok\r\n",
            rows.len(),
            text(&rows, self.mime)
        )
    }

    fn show(&self, s: &Service, what: &str, rest: &[String]) -> String {
        let named = |rows: Vec<(String, String)>| -> String {
            let rows: Vec<String> = rows
                .iter()
                .map(|(i, n)| format!("{i} {}", quote(n)))
                .collect();
            text(&rows, self.mime)
        };
        match (what, rest) {
            ("DB" | "DATABASES", _) => {
                let dbs = Self::dbs(s);
                if dbs.is_empty() {
                    return "554 no databases present\r\n".into();
                }
                format!(
                    "110 {} databases present\r\n{}250 ok\r\n",
                    dbs.len(),
                    named(dbs)
                )
            }
            ("STRAT" | "STRATEGIES", _) => format!(
                "111 {} strategies available\r\n{}250 ok\r\n",
                STRATEGIES.len(),
                named(
                    STRATEGIES
                        .iter()
                        .map(|(i, n)| (i.to_string(), n.to_string()))
                        .collect()
                )
            ),
            ("INFO", [db]) => {
                let found = Self::asked(s, db).filter(|_| db != "*" && db != "!");
                let Some(name) = found.map(|d| d[0].1.clone()) else {
                    return "550 no such database\r\n".into();
                };
                let (f, t) = s.qm.langs(&name).unwrap_or_default();
                let words = s.qm.dictionary(&name).map(|d| d.metadata().word_count);
                let or = |x: String| if x.is_empty() { "?".to_string() } else { x };
                let lines = [
                    name,
                    format!("{} - {}", or(f), or(t)),
                    format!("{} words", words.unwrap_or(0)),
                ];
                format!(
                    "112 database information follows\r\n{}250 ok\r\n",
                    text(&lines, self.mime)
                )
            }
            ("SERVER", _) => {
                let lines = [
                    format!("dictz {}", env!("CARGO_PKG_VERSION")),
                    format!("{} dictionaries", Self::dbs(s).len()),
                ];
                format!(
                    "114 server information follows\r\n{}250 ok\r\n",
                    text(&lines, self.mime)
                )
            }
            _ => "501 wrong parameters\r\n".into(),
        }
    }
}

fn handle(s: TcpStream, service: &Mutex<Service>) -> std::io::Result<()> {
    // a silent client: five minutes are enough
    s.set_read_timeout(Some(Duration::from_secs(300)))?;
    s.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut out = s.try_clone()?;
    let mut lines = BufReader::new(s);
    let mut me = Session::default();
    out.write_all(Session::greeting().as_bytes())?;
    while !me.closed {
        let mut line = Vec::new();
        if (&mut lines).take(4096).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&line).into_owned();
        let text = {
            let mut service = service.lock().unwrap_or_else(|e| e.into_inner());
            me.answer(&mut service, &line)
        };
        out.write_all(text.as_bytes())?;
    }
    Ok(())
}

/// Answer clients until the program ends.
pub fn run(listener: TcpListener, service: Arc<Mutex<Service>>) {
    let open = Arc::new(AtomicUsize::new(0));
    for s in listener.incoming().flatten() {
        if open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        open.fetch_add(1, Ordering::Relaxed);
        let (service, open) = (service.clone(), open.clone());
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = handle(s, &service);
            }));
            open.fetch_sub(1, Ordering::Relaxed);
        });
    }
}
