//! The commands of 0.4.5 that make the terminal a place to work in: the
//! full-screen dictionary, cards, spelling, rhymes, anagrams, examples. The
//! same as the Python edition's `dictz/cli_terminal.py`.

use std::collections::HashMap;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Subcommand;
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::{cursor, event, execute, terminal};
use serde_json::{json, Value};

use super::tools_cli::chosen;
use super::{cli_forms, enabled_names, entry_json, print_articles, print_json, Ctx, Out, ALIASES};
use crate::course::{self, Progress};
use crate::history::HistoryStore;
use crate::query::{QueryManager, RestoreOptions};
use crate::settings::Preferences;
use crate::term::{article, cut, is_letter, paint, width, Line};
use crate::tui::{Found, Screen, Source};
use crate::{html, sources, DictionaryEntry};

const EXAMPLES: &str = include_str!("cli_examples.json");

#[derive(Subcommand)]
pub enum TermCmd {
    /// the whole dictionary in the terminal: type, choose, read
    Tui {
        /// start with this word
        word: Vec<String>,
        /// only the dictionaries of this group
        #[arg(short = 'g', long, value_name = "GROUP")]
        group: Option<String>,
    },
    /// learn your favourites with cards, in the terminal
    Cards {
        /// only the favourites of this folder
        #[arg(long, value_name = "NAME")]
        folder: Option<String>,
        /// the words you looked up instead of the favourites
        #[arg(long)]
        looked: bool,
        /// every card, not only those whose time has come
        #[arg(long)]
        all: bool,
        /// only print the words whose time has come
        #[arg(long)]
        due: bool,
        /// at most N cards
        #[arg(short = 'n', long, default_value_t = 20, value_name = "N")]
        limit: usize,
    },
    /// find the words of a text that no dictionary knows
    Spell {
        /// a text file, or - for the input
        #[arg(default_value = "-")]
        file: String,
        /// only this dictionary (repeatable)
        #[arg(short = 'd', long = "dict", value_name = "NAME")]
        dict: Vec<String>,
        /// only the dictionaries of this group
        #[arg(short = 'g', long, value_name = "GROUP")]
        group: Option<String>,
        /// only the unknown words, one per line
        #[arg(short = 'w', long)]
        words: bool,
        #[arg(long)]
        json: bool,
    },
    /// words that end like this one
    Rhyme {
        word: String,
        #[arg(short = 'n', long, default_value_t = 30, value_name = "N")]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// words made of these letters (? = any letter)
    Anagram {
        letters: String,
        /// shorter words too (three letters or more)
        #[arg(short = 's', long)]
        short: bool,
        #[arg(short = 'n', long, default_value_t = 100, value_name = "N")]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// online sources: list, test, ask, add, remove, for LANG (Wikipedia, Wiktionary …)
    Online {
        /// test [WORD] | ask WORD | add KIND VALUE | remove KIND VALUE | for LANG … ; KIND = wiki, dict, lingualibre, forvo, program, website
        #[arg(default_value = "list", value_parser = ["list", "test", "ask", "add", "remove", "for", "on", "off"])]
        action: String,
        #[arg(value_name = "WORD|KIND|VALUE|LANG")]
        args: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// ready-made commands to copy, by topic or command
    Examples {
        /// a command or a topic
        topic: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

pub fn run(ctx: &mut Ctx, cmd: TermCmd, out: &Out) -> i32 {
    match cmd {
        TermCmd::Tui { word, group } => cmd_tui(ctx, &word.join(" "), group.as_deref(), out),
        TermCmd::Cards {
            folder,
            looked,
            all,
            due,
            limit,
        } => cmd_cards(ctx, folder.as_deref(), looked, (all, due), limit, out),
        TermCmd::Spell {
            file,
            dict,
            group,
            words,
            json,
        } => {
            let names = chosen(ctx, &dict, group.as_deref());
            cmd_spell(ctx, &file, names, words, json)
        }
        TermCmd::Rhyme { word, limit, json } => {
            print_words(rhymes(&word, &headwords(ctx), limit), json)
        }
        TermCmd::Anagram {
            letters,
            short,
            limit,
            json,
        } => print_words(anagrams(&letters, &headwords(ctx), short, limit), json),
        TermCmd::Online { action, args, json } => cmd_online(ctx, &action, &args, json, out),
        TermCmd::Examples { topic, json } => cmd_examples(topic.as_deref(), json, out),
    }
}

/// The arguments of a typed command: quotes keep spaces together, a backslash
/// is a backslash (Windows paths).
pub fn split_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quote, mut inside) = (String::new(), None, false);
    for ch in line.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
        } else if (ch == '\'' || ch == '"') && cur.is_empty() {
            quote = Some(ch);
            inside = true;
        } else if ch.is_whitespace() {
            if !cur.is_empty() || inside {
                out.push(std::mem::take(&mut cur));
            }
            inside = false;
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() || inside {
        out.push(cur);
    }
    out
}

// ------------------------------------------------------------------ keys and screen

/// Raw keys and the other screen; everything as before when it is dropped,
/// also after a panic.
struct Terminal {
    screen: bool,
}

impl Terminal {
    fn open(screen: bool) -> std::io::Result<Self> {
        terminal::enable_raw_mode()?;
        if screen {
            execute!(
                std::io::stdout(),
                terminal::EnterAlternateScreen,
                terminal::Clear(terminal::ClearType::All)
            )?;
        }
        Ok(Self { screen })
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let mut o = std::io::stdout();
        if self.screen {
            let _ = write!(o, "\x1b[0m");
            let _ = execute!(o, cursor::Show, terminal::LeaveAlternateScreen);
        }
        let _ = terminal::disable_raw_mode();
    }
}

/// The next key's name (as in `termio.py`), "" for anything else, `None` when
/// nothing came in time.
fn next_key(wait: Duration) -> std::io::Result<Option<String>> {
    if !event::poll(wait)? {
        return Ok(None);
    }
    let Event::Key(k) = event::read()? else {
        return Ok(Some(String::new()));
    };
    if k.kind == KeyEventKind::Release {
        return Ok(Some(String::new()));
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    // AltGr arrives as Ctrl+Alt on Windows: a letter like any other
    let plain = !ctrl || k.modifiers.contains(KeyModifiers::ALT);
    Ok(Some(match k.code {
        KeyCode::Char('h') if !plain => "backspace".into(),
        KeyCode::Char(c) if plain => c.to_string(),
        KeyCode::Char(c) => format!("ctrl-{}", c.to_ascii_lowercase()),
        KeyCode::Enter => "enter".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "backtab".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pgup".into(),
        KeyCode::PageDown => "pgdn".into(),
        KeyCode::F(1) => "f1".into(),
        _ => String::new(),
    }))
}

/// Draw, read, until the screen is done.
fn drive<S: Source>(screen: &mut Screen<S>, color: bool) -> std::io::Result<()> {
    let _t = Terminal::open(true)?;
    let mut last: Vec<String> = Vec::new();
    let mut size = (0, 0);
    let mut o = std::io::stdout();
    while !screen.done {
        let now = terminal::size()?;
        if now != size {
            size = now;
            last.clear();
        }
        let (lines, at) = screen.frame(size.0 as usize, size.1 as usize);
        let painted: Vec<String> = lines.iter().map(|x| paint(x, color)).collect();
        let mut text = String::from("\x1b[?25l");
        for (i, p) in painted.iter().enumerate() {
            if last.get(i) != Some(p) {
                text += &format!("\x1b[{};1H{p}\x1b[0m\x1b[K", i + 1);
            }
        }
        if let Some(at) = at {
            text += &format!("\x1b[1;{}H\x1b[?25h", at + 1);
        }
        o.write_all(text.as_bytes())?;
        o.flush()?;
        last = painted;
        let wait = if screen.dirty { 120 } else { 500 };
        match next_key(Duration::from_millis(wait))? {
            None => screen.search(),
            Some(k) => {
                screen.key(&k);
                while !screen.done {
                    match next_key(Duration::ZERO)? {
                        Some(k) => screen.key(&k),
                        None => break,
                    }
                }
            }
        }
    }
    Ok(())
}

/// A line typed after `prompt`: arrows, Tab (`complete`), the earlier lines.
/// `None` = the end (Ctrl+D, Ctrl+C).
pub fn read_line(
    prompt: &str,
    past: &[String],
    mut complete: impl FnMut(&str) -> Vec<String>,
) -> Option<String> {
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        return match std::io::stdin().read_line(&mut line) {
            Ok(n) if n > 0 => Some(line),
            _ => None,
        };
    }
    let t = Terminal::open(false).ok()?;
    let mut o = std::io::stdout();
    let (mut text, mut at): (Vec<char>, usize) = (Vec::new(), 0);
    let mut row = past.len(); // the shown earlier line
    let mut found: (Vec<String>, usize) = (Vec::new(), 0);
    let done = loop {
        let cols = terminal::size().map_or(80, |s| s.0 as usize);
        let room = cols.saturating_sub(width(prompt) + 1).max(8);
        let s = |t: &[char]| t.iter().collect::<String>();
        let mut start = 0;
        while width(&s(&text[start..at])) >= room {
            start += 1;
        }
        let _ = write!(
            o,
            "\r{prompt}{}\x1b[K\r\x1b[{}C",
            cut(&s(&text[start..]), room),
            width(prompt) + width(&s(&text[start..at]))
        );
        let _ = o.flush();
        let k = match next_key(Duration::from_secs(3600)) {
            Ok(Some(k)) => k,
            Ok(None) => continue,
            Err(_) => break None,
        };
        if k != "tab" {
            found.0.clear();
        }
        match k.as_str() {
            "enter" => break Some(s(&text)),
            "ctrl-c" => break None,
            "ctrl-d" if text.is_empty() => break None,
            "left" => at = at.saturating_sub(1),
            "right" => at = (at + 1).min(text.len()),
            "home" | "ctrl-a" => at = 0,
            "end" | "ctrl-e" => at = text.len(),
            "backspace" if at > 0 => {
                at -= 1;
                text.remove(at);
            }
            "delete" if at < text.len() => {
                text.remove(at);
            }
            "ctrl-u" => {
                text.drain(..at);
                at = 0;
            }
            "up" | "down" => {
                row = if k == "up" {
                    row.saturating_sub(1)
                } else {
                    (row + 1).min(past.len())
                };
                text = past.get(row).map_or(Vec::new(), |l| l.chars().collect());
                at = text.len();
            }
            "tab" => {
                if found.0.is_empty() {
                    found = (complete(&s(&text)), 0);
                } else {
                    found.1 = (found.1 + 1) % found.0.len();
                }
                if let Some(w) = found.0.get(found.1) {
                    text = w.chars().collect();
                    at = text.len();
                }
            }
            _ => {
                let mut one = k.chars();
                if let (Some(c), None) = (one.next(), one.next()) {
                    if c >= ' ' {
                        text.insert(at, c);
                        at += 1;
                    }
                }
            }
        }
    };
    drop(t);
    println!();
    done
}

// ------------------------------------------------------------------ tui

/// The opened dictionaries as a [`Source`].
struct Book {
    qm: QueryManager,
    prefs: Preferences,
    history: HistoryStore,
    data_dir: PathBuf,
    articles: Option<(String, Vec<Found>)>,
}

impl Source for Book {
    fn words(&mut self, text: &str) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = if self.prefs.bool("search.fuzzy") {
            let all = self.qm.suggest(text, 200);
            all.into_iter().map(|s| (s.word, s.fuzzy)).collect()
        } else {
            let names = self.qm.loaded_names();
            let hits = self.qm.index.as_ref().map(|i| {
                i.search_headword(text, 200, Some(&names))
                    .unwrap_or_default()
            });
            hits.unwrap_or_default()
                .into_iter()
                .map(|(w, _)| (w, false))
                .collect()
        };
        if out.is_empty() {
            out = cli_forms(&self.prefs, text)
                .into_iter()
                .filter(|f| !self.qm.found_in(f).is_empty())
                .map(|f| (f, true))
                .collect();
        }
        out
    }

    fn articles(&mut self, word: &str) -> Vec<Found> {
        if !matches!(&self.articles, Some((w, _)) if w == word) {
            let most = self.prefs.int("search.max_articles") as usize;
            let mut got = self.qm.search_in(word, true, None, Some(most));
            if got.is_empty() {
                for f in cli_forms(&self.prefs, word) {
                    got.extend(self.qm.search(&f, true));
                }
            }
            let out = got
                .into_iter()
                .map(|e| {
                    let langs = self
                        .qm
                        .langs(&e.dictionary_id)
                        .map(|(a, b)| format!("{} → {}", a.to_uppercase(), b.to_uppercase()))
                        .unwrap_or_default();
                    (
                        self.qm.title(&e.dictionary_id),
                        langs,
                        e.headword,
                        html::to_text(&e.definition),
                    )
                })
                .collect();
            self.articles = Some((word.to_string(), out));
        }
        self.articles.as_ref().unwrap().1.clone()
    }

    fn pieces(&mut self, text: &str) -> Vec<(String, String)> {
        let p = &self.prefs;
        let forms = |w: &str| cli_forms(p, w);
        self.qm
            .phrase_parts(text, Some(&forms))
            .into_iter()
            .map(|h| {
                let m = self.qm.meaning(&h, 200).0;
                (h, m)
            })
            .collect()
    }

    fn favourites(&mut self) -> Vec<String> {
        self.history.favorites(100_000).unwrap_or_default()
    }

    fn history(&mut self) -> Vec<String> {
        self.history.recent(1000).unwrap_or_default()
    }

    fn dictionaries(&mut self) -> Vec<(String, bool, i64)> {
        let rows = self.qm.index.as_ref().map(|i| i.list_dictionaries(false));
        rows.and_then(|r| r.ok())
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.name, r.enabled, r.word_count))
            .collect()
    }

    fn is_favourite(&mut self, word: &str) -> bool {
        self.history.is_favorite(word).unwrap_or(false)
    }

    fn toggle_favourite(&mut self, word: &str) -> bool {
        self.history.toggle_favorite(word).unwrap_or(false)
    }

    fn switch(&mut self, name: &str) {
        let on = !self
            .dictionaries()
            .iter()
            .find(|r| r.0 == name)
            .is_none_or(|r| r.1);
        if on && !self.qm.loaded_names().iter().any(|n| n == name) {
            let _ = self.qm.restore_with(
                &RestoreOptions {
                    names: Some(vec![name.to_string()]),
                    enabled_only: false,
                    reindex_changed: false,
                },
                |_, _, _| {},
            );
        }
        self.qm.set_enabled(name, on);
        self.articles = None;
    }

    fn record(&mut self, word: &str) {
        if self.prefs.bool("history.enabled") {
            let _ = self.history.record(word, "");
        }
    }

    fn random(&mut self) -> String {
        self.qm
            .random_entry(None)
            .map(|e| e.headword)
            .unwrap_or_default()
    }

    fn say(&mut self, word: &str) -> String {
        let pair = self
            .qm
            .found_in(word)
            .first()
            .and_then(|d| self.qm.langs(d));
        let lang = pair.map(|p| p.0).unwrap_or_default();
        say_quietly(&self.prefs, &self.data_dir, word, &lang)
    }
}

/// Say `word` while the terminal stays usable; "" or why not.
fn say_quietly(p: &Preferences, data_dir: &Path, word: &str, lang: &str) -> String {
    use crate::voices;
    let text = voices::spoken_text(word, 300);
    let mut lang = voices::lang_code(lang);
    if lang.is_empty() {
        lang = voices::guess_lang(&text);
    }
    if text.is_empty() || lang.is_empty() {
        return "No voice reads this language.".into();
    }
    let key = voices::chosen(&p.list("voice.voices"), &lang);
    if key == "off" {
        return format!("{lang} is switched off: dictz voice set {lang} default");
    }
    if !voices::available() {
        return "This build of dictz has no AI voice.".into();
    }
    let where_ = voices::folder(&p.str("voice.folder"), data_dir);
    if !voices::installed(&key, &where_) && !voices::is_system(&key) {
        return format!("No voice yet: dictz voice download {lang}");
    }
    let (p, cache) = (p.clone(), data_dir.join("media-cache"));
    std::thread::spawn(move || {
        if let Ok(wav) = voices::speak_file(&key, &where_, &text, p.float("voice.speed"), &cache) {
            super::play_wav(&p, &wav, true);
        }
    });
    String::new()
}

fn cmd_tui(ctx: &mut Ctx, word: &str, group: Option<&str>, out: &Out) -> i32 {
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        eprintln!("error: `dictz tui` needs a terminal; for scripts use `dictz lookup`");
        return 2;
    }
    let names = chosen(ctx, &[], group);
    let prefs = ctx.prefs().clone();
    ctx.history();
    let book = Book {
        qm: ctx.qm(names, true),
        prefs,
        history: ctx.history.take().unwrap(),
        data_dir: ctx.data_dir.clone(),
        articles: None,
    };
    let mut screen = Screen::new(book);
    if !word.is_empty() {
        screen.open(word);
    }
    if let Err(e) = drive(&mut screen, out.color) {
        eprintln!("error: {e}");
        return 1;
    }
    0
}

// ------------------------------------------------------------------ lookup's other shapes

fn read_text(file: &str) -> std::io::Result<String> {
    let mut data = Vec::new();
    if file == "-" {
        std::io::stdin().read_to_end(&mut data)?;
    } else {
        data = std::fs::read(file)?;
    }
    let text = String::from_utf8_lossy(&data);
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

/// "No such file or directory (os error 2)" → without the number, as Python says it.
pub fn plain_error(e: &std::io::Error) -> String {
    let s = e.to_string();
    s.split(" (os error").next().unwrap_or(&s).to_string()
}

/// `--file`: every line a word.
pub fn lookup_words(file: &str) -> std::io::Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for w in read_text(file)?.lines().map(str::trim) {
        if !w.is_empty() && !out.iter().any(|x| x == w) {
            out.push(w.to_string());
        }
    }
    Ok(out)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn csv_cell(s: &str) -> String {
    if s.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// `found`: (searched word, its articles).
pub fn write_entries(found: &[(String, Vec<DictionaryEntry>)], fmt: &str) {
    let mut o = std::io::stdout().lock();
    match fmt {
        "json" => {
            let mut rows = Vec::new();
            for (w, entries) in found {
                for e in entries {
                    let mut row = serde_json::Map::new();
                    row.insert("word".into(), json!(w));
                    if let Value::Object(m) = entry_json(e) {
                        row.extend(m);
                    }
                    rows.push(Value::Object(row));
                }
            }
            drop(o);
            print_json(&Value::Array(rows));
        }
        "tsv" | "csv" => {
            let row = |cells: [&str; 4]| -> String {
                if fmt == "tsv" {
                    cells.map(|c| c.replace('\t', " ")).join("\t")
                } else {
                    cells.map(csv_cell).join(",")
                }
            };
            let _ = writeln!(o, "{}", row(["word", "headword", "dictionary", "text"]));
            for (w, entries) in found {
                for e in entries {
                    let text = html::to_text(&e.definition);
                    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    let _ = writeln!(o, "{}", row([w, &e.headword, &e.dictionary_id, &text]));
                }
            }
        }
        "brief" => {
            let wide = found
                .iter()
                .map(|(w, _)| w.chars().count())
                .max()
                .unwrap_or(0);
            for (w, entries) in found {
                let text = entries
                    .iter()
                    .map(|e| html::gist(&e.definition, &e.headword, 100))
                    .find(|g| !g.is_empty())
                    .unwrap_or_else(|| "—".into());
                let other = match entries.first() {
                    Some(e) if e.headword.to_lowercase() != w.to_lowercase() => {
                        format!("{}: ", e.headword)
                    }
                    _ => String::new(),
                };
                let _ = writeln!(o, "{w:<wide$}  {other}{text}");
            }
        }
        _ => {
            for (w, entries) in found {
                let _ = if fmt == "md" {
                    writeln!(o, "# {w}\n")
                } else {
                    writeln!(o, "<h2>{}</h2>", esc(w))
                };
                for e in entries {
                    if fmt != "md" {
                        let (h, d) = (esc(&e.headword), esc(&e.dictionary_id));
                        let _ = writeln!(o, "<h3>{h} <small>{d}</small></h3>\n{}", e.definition);
                        continue;
                    }
                    let _ = writeln!(o, "## {}\n\n**{}**\n", e.dictionary_id, e.headword);
                    for ln in html::to_text(&e.definition).split('\n') {
                        if !ln.trim().is_empty() {
                            let lead = (ln.len() - ln.trim_start_matches(' ').len()) / 2;
                            let gap = "  ".repeat(lead.saturating_sub(1));
                            let _ = writeln!(o, "{gap}- {}", ln.trim());
                        }
                    }
                    let _ = writeln!(o);
                }
            }
        }
    }
}

/// Articles for eyes: wrapped to the terminal, in colours, page by page when
/// they are longer than the screen.
pub fn show_articles(entries: &[DictionaryEntry], out: &Out, pager: Option<bool>) {
    let Ok((cols, rows)) = terminal::size() else {
        return print_articles(entries, out);
    };
    let room = (cols as usize).clamp(24, 100);
    let mut text: Vec<String> = Vec::new();
    let mut last: Option<&str> = None;
    for e in entries {
        if last != Some(e.dictionary_id.as_str()) {
            last = Some(&e.dictionary_id);
            let name = cut(&e.dictionary_id, room - 6);
            let tail = "─".repeat(room - width(&name) - 4);
            let head: Line = vec![
                ("── ".into(), "bar"),
                (name, "head"),
                (format!(" {tail}"), "bar"),
            ];
            text.push(paint(&head, out.color));
        }
        for l in article(&e.headword, &html::to_text(&e.definition), room) {
            text.push(paint(&l, out.color));
        }
        text.push(String::new());
    }
    let body = text.join("\n");
    if pager != Some(false) && text.len() + 1 > rows as usize && through_pager(&body) {
        return;
    }
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{body}");
}

fn through_pager(body: &str) -> bool {
    use std::process::{Command, Stdio};
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let has_less = || crate::audioplay::find_program("less").map(|_| "less".to_string());
    let Some(cmd) = set("DICTZ_PAGER")
        .or_else(|| set("PAGER"))
        .or_else(has_less)
    else {
        return false;
    };
    let (sh, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let child = Command::new(sh)
        .args([flag, &cmd])
        .env("LESS", set("LESS").unwrap_or_else(|| "FRX".into()))
        .env("LESSCHARSET", "utf-8")
        .stdin(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(body.as_bytes());
        let _ = i.write_all(b"\n");
    }
    let _ = child.wait();
    true
}

// ------------------------------------------------------------------ cards

fn cmd_cards(
    ctx: &mut Ctx,
    folder: Option<&str>,
    looked: bool,
    (all, due): (bool, bool),
    limit: usize,
    out: &Out,
) -> i32 {
    let mut p = Progress::load(Some(&ctx.data_dir));
    let items = if looked {
        ctx.history().history_items(300).unwrap_or_default()
    } else {
        Vec::new()
    };
    let words = match folder {
        _ if looked => Ok(items.iter().map(|x| x.0.clone()).collect()),
        None => ctx.history().favorites(100_000),
        Some(f) => ctx.history().favorites_in(f, 100_000),
    }
    .unwrap_or_default();
    if words.is_empty() {
        eprintln!(
            "{}",
            if looked {
                "Nothing looked up yet."
            } else {
                "No favourites yet. Keep a word: dictz favorites add WORD"
            }
        );
        return 1;
    }
    let mut deck = if all {
        words
    } else if looked {
        p.looked_words(&items, course::now())
    } else {
        p.due_words("*", &words, course::now())
    };
    if due {
        println!("{}", deck.join("\n"));
        return i32::from(deck.is_empty());
    }
    deck.truncate(limit);
    if deck.is_empty() {
        println!("Nothing to repeat now. Every card: dictz cards --all");
        return 0;
    }
    let qm = ctx.qm(None, true);
    println!(
        "{} cards. Enter turns a card, then: y = knew it, n = did not, q = stop.",
        deck.len()
    );
    let (mut known, mut asked) = (0, 0);
    let line = || -> Option<String> {
        let _ = std::io::stdout().flush();
        let mut l = String::new();
        let n = std::io::stdin().read_line(&mut l).unwrap_or(0);
        let l = l.trim().to_lowercase();
        (n > 0 && l != "q").then_some(l)
    };
    for (i, word) in deck.iter().enumerate() {
        print!(
            "\n{}  {}  ",
            out.dim(&format!("{}/{}", i + 1, deck.len())),
            out.bold(word)
        );
        if line().is_none() {
            break;
        }
        let got = qm.search_in(word, true, None, Some(3));
        let text = got.first().map_or_else(
            || "(no dictionary that is on has it)".to_string(),
            |e| html::to_text(&e.definition),
        );
        for ln in text.split('\n').take(12) {
            println!("  {ln}");
        }
        print!("y/n? ");
        let Some(a) = line() else { break };
        let ok = ["y", "yes", "e", "evet", "+", "1"].contains(&a.as_str());
        p.grade("*", word, ok);
        if looked {
            p.looked_up();
        }
        asked += 1;
        known += i32::from(ok);
    }
    let event = p.round_over(false);
    let _ = p.save();
    println!("\n{known} of {asked} known");
    super::tools_cli::print_event(event);
    0
}

// ------------------------------------------------------------------ spelling, rhymes, anagrams

/// The words of a line; an apostrophe between letters belongs to the word.
pub fn tokens(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let (mut out, mut cur) = (Vec::new(), String::new());
    for (i, ch) in chars.iter().enumerate() {
        let joins = !cur.is_empty()
            && "'’".contains(*ch)
            && chars.get(i + 1).is_some_and(|c| is_letter(*c));
        if is_letter(*ch) || joins {
            cur.push(*ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn cmd_spell(
    ctx: &mut Ctx,
    file: &str,
    names: Option<Vec<String>>,
    only: bool,
    as_json: bool,
) -> i32 {
    let text = match read_text(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {}: {file}", plain_error(&e));
            return 2;
        }
    };
    let prefs = ctx.prefs().clone();
    let mut qm = ctx.qm(names, true);
    let mut known: HashMap<String, bool> = HashMap::new();
    let mut bad: Vec<(String, Vec<usize>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (no, line) in text.lines().enumerate() {
        for w in tokens(line) {
            if w.chars().count() < 2 {
                continue;
            }
            let low = w.to_lowercase();
            let ok = *known.entry(low.clone()).or_insert_with(|| {
                let has = |x: &str| !qm.found_in(x).is_empty();
                has(&w) || (low != w && has(&low)) || cli_forms(&prefs, &low).iter().any(|f| has(f))
            });
            if !ok {
                let i = *at.entry(w.clone()).or_insert_with(|| {
                    bad.push((w.clone(), Vec::new()));
                    bad.len() - 1
                });
                if bad[i].1.last() != Some(&(no + 1)) {
                    bad[i].1.push(no + 1);
                }
            }
        }
    }
    let rows: Vec<(String, Vec<usize>, Vec<String>)> = bad
        .into_iter()
        .map(|(w, lines)| {
            let near = if only {
                Vec::new()
            } else {
                let got = qm.fuzzy(&w.to_lowercase(), 3, 70.0);
                got.into_iter().map(|x| x.0).collect()
            };
            (w, lines, near)
        })
        .collect();
    if as_json {
        print_json(&Value::Array(
            rows.iter()
                .map(|(w, l, s)| json!({"word": w, "lines": l, "suggestions": s}))
                .collect(),
        ));
    } else if only {
        for r in &rows {
            println!("{}", r.0);
        }
    } else {
        let wide = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
        for (w, lines, near) in &rows {
            let first: Vec<String> = lines.iter().take(5).map(|n| n.to_string()).collect();
            let more = if lines.len() > 5 { "…" } else { "" };
            let tail = if near.is_empty() {
                String::new()
            } else {
                format!("  → {}", near.join(", "))
            };
            println!("{w:<wide$}  line {}{more}{tail}", first.join(", "));
        }
        eprintln!("{} unknown of {} different words", rows.len(), known.len());
    }
    i32::from(!rows.is_empty())
}

const VOWELS: &str = "aeiouyâäàáãåæéèêëíìîïıöôóòõøœüùúûýÿăąęėīūōēāаеёиоуыэюяіїєαεηιουωάέήίόύώ";

/// Words with the same end, from the last vowel on: the longest common end
/// first, then the shorter word.
pub fn rhymes(word: &str, words: &[String], limit: usize) -> Vec<String> {
    let w: Vec<char> = word.to_lowercase().chars().collect();
    let mut at = w
        .iter()
        .rposition(|c| VOWELS.contains(*c))
        .unwrap_or(w.len().saturating_sub(2));
    if at + 1 == w.len() && at > 0 {
        at -= 1; // ends in a vowel: the sound before it too
    }
    let end: String = w[at..].iter().collect();
    let mut out: Vec<(std::cmp::Reverse<usize>, usize, String, &String)> = Vec::new();
    for x in words {
        let low = x.to_lowercase();
        if !low.ends_with(&end) || low.contains(' ') || low.chars().eq(w.iter().copied()) {
            continue;
        }
        let same = low
            .chars()
            .rev()
            .zip(w.iter().rev())
            .take_while(|(a, b)| a == *b)
            .count();
        out.push((std::cmp::Reverse(same), low.chars().count(), low, x));
    }
    out.sort();
    unique(out.into_iter().map(|r| r.3), limit)
}

fn unique<'a>(words: impl Iterator<Item = &'a String>, limit: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    words
        .filter(|w| seen.insert(w.as_str()))
        .take(limit)
        .cloned()
        .collect()
}

/// Words made of exactly these letters, or (`short`) of some of them.
pub fn anagrams(letters: &str, words: &[String], short: bool, limit: usize) -> Vec<String> {
    let lower = letters.to_lowercase();
    let mut have: HashMap<char, usize> = HashMap::new();
    for c in lower.chars().filter(|c| is_letter(*c)) {
        *have.entry(c).or_default() += 1;
    }
    let blanks = letters.matches('?').count();
    let size = have.values().sum::<usize>() + blanks;
    let mut out: Vec<(std::cmp::Reverse<usize>, String, &String)> = Vec::new();
    for x in words {
        let low = x.to_lowercase();
        let n = low.chars().count();
        if n > size || (if short { n < 3 } else { n != size }) || low == lower {
            continue;
        }
        if n == 0 || !low.chars().all(is_letter) {
            continue;
        }
        let mut left = have.clone();
        let mut missing = 0;
        for c in low.chars() {
            match left.get_mut(&c) {
                Some(k) if *k > 0 => *k -= 1,
                _ => missing += 1,
            }
        }
        if missing <= blanks {
            out.push((std::cmp::Reverse(n), low, x));
        }
    }
    out.sort();
    unique(out.into_iter().map(|r| r.2), limit)
}

fn headwords(ctx: &mut Ctx) -> Vec<String> {
    let names = enabled_names(ctx);
    ctx.index().headwords(&names).unwrap_or_default()
}

fn print_words(words: Vec<String>, as_json: bool) -> i32 {
    if as_json {
        print_json(&json!(words));
    } else {
        let mut o = std::io::stdout().lock();
        for w in &words {
            let _ = writeln!(o, "{w}");
        }
    }
    i32::from(words.is_empty())
}

// ------------------------------------------------------------------ online sources

/// What `dictz online add` calls a source → its setting.
const ONLINE_KINDS: [(&str, &str); 6] = [
    ("wiki", "sources.wikipedia"),
    ("dict", "sources.dict_servers"),
    ("lingualibre", "sources.lingualibre"),
    ("forvo", "sources.forvo_langs"),
    ("program", "sources.programs"),
    ("website", "sources.websites"),
];

/// One source's answer: its articles and the seconds it took.
pub type Answer = (sources::Source, Vec<(String, String, String)>, f64);

/// Every source at once, in the settings' order.
pub fn ask_online(p: &Preferences, word: &str) -> Vec<Answer> {
    let timeout = p.int("sources.timeout").max(1) as u64;
    let all = sources::configured(&sources::Settings::from_prefs(p));
    std::thread::scope(|s| {
        let running: Vec<_> = all
            .into_iter()
            .map(|src| {
                s.spawn(move || {
                    let t = std::time::Instant::now();
                    let got = sources::fetch(&src, word, timeout);
                    (src, got, t.elapsed().as_secs_f64())
                })
            })
            .collect();
        running.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// The online articles of `word` (none when online is switched off).
pub fn online_entries(p: &Preferences, word: &str) -> Vec<DictionaryEntry> {
    if !p.bool("sources.online") {
        eprintln!("offline: sources.online is off (dictz online on)");
        return Vec::new();
    }
    ask_online(p, word)
        .into_iter()
        .flat_map(|a| a.1)
        .map(|(name, headword, definition)| DictionaryEntry {
            headword,
            definition,
            dictionary_id: name,
            score: 1.0,
        })
        .collect()
}

fn cmd_online(ctx: &mut Ctx, action: &str, rest: &[String], as_json: bool, out: &Out) -> i32 {
    let save = |ctx: &mut Ctx, key: &str, v: Value| {
        let _ = ctx.prefs().set(key, v);
        if let Err(e) = ctx.prefs().save() {
            super::die(format!("error: {e}"));
        }
    };
    match action {
        "on" | "off" => {
            save(ctx, "sources.online", json!(action == "on"));
            println!("online sources: {action}");
            return 0;
        }
        "add" | "remove" => {
            let kind = ONLINE_KINDS
                .iter()
                .find(|k| Some(k.0) == rest.first().map(String::as_str));
            let Some((_, key)) = kind.filter(|_| rest.len() > 1) else {
                let kinds = ONLINE_KINDS.map(|k| k.0).join(", ");
                eprintln!("error: usage: dictz online {action} KIND VALUE (KIND: {kinds})");
                return 2;
            };
            let value = rest[1..].join(" ");
            let old = ctx.prefs().list(key);
            let mut new = old.clone();
            if action == "remove" {
                new.retain(|x| *x != value && x.split(" | ").next() != Some(value.as_str()));
            } else if !new.contains(&value) {
                new.push(value.clone());
            }
            if new == old {
                println!(
                    "{}",
                    if action == "remove" {
                        "not there"
                    } else {
                        "already there"
                    }
                );
                return i32::from(action == "remove");
            }
            save(ctx, key, json!(new));
            println!(
                "{} {value}",
                if action == "remove" {
                    "removed"
                } else {
                    "added"
                }
            );
            return 0;
        }
        "for" => {
            if rest.is_empty() {
                eprintln!("error: usage: dictz online for LANG … (tr en)");
                return 2;
            }
            let new = sources::with_wikis(&ctx.prefs().list("sources.wikipedia"), rest);
            save(ctx, "sources.wikipedia", json!(new));
        }
        "ask" => {
            if rest.is_empty() {
                eprintln!("error: usage: dictz online ask WORD");
                return 2;
            }
            let got = online_entries(ctx.prefs(), &rest.join(" "));
            if as_json {
                let row = |e: &DictionaryEntry| json!({"dictionary": e.dictionary_id, "headword": e.headword, "text": html::to_text(&e.definition)});
                print_json(&Value::Array(got.iter().map(row).collect()));
            } else if !got.is_empty() && std::io::stdout().is_terminal() {
                show_articles(&got, out, None);
            } else {
                print_articles(&got, out);
            }
            return i32::from(got.is_empty());
        }
        _ => {}
    }
    let p = ctx.prefs().clone();
    let all = sources::configured(&sources::Settings::from_prefs(&p));
    if all.is_empty() {
        println!("no online sources yet; Wikipedia and Wiktionary of your languages: dictz online for en tr");
        return 0;
    }
    if action == "test" {
        let word = if rest.is_empty() {
            "water".to_string()
        } else {
            rest.join(" ")
        };
        let rows = ask_online(&p, &word);
        if as_json {
            let row =
                |a: &Answer| json!({"kind": a.0.kind, "name": a.0.name, "answers": a.1.len()});
            print_json(&Value::Array(rows.iter().map(row).collect()));
        } else {
            let t: Vec<Vec<String>> = rows
                .iter()
                .map(|(s, got, sec)| {
                    vec![
                        if got.is_empty() { "–" } else { "✓" }.to_string(),
                        s.name.clone(),
                        s.kind.clone(),
                        got.len().to_string(),
                        format!("{sec:.1} s"),
                    ]
                })
                .collect();
            println!(
                "{}",
                super::table(&t, &["", "source", "kind", "answers", "time"])
            );
        }
        return i32::from(rows.iter().any(|r| r.1.is_empty()));
    }
    if as_json {
        let row = |s: &sources::Source| json!({"kind": s.kind, "name": s.name, "target": s.target});
        print_json(&Value::Array(all.iter().map(row).collect()));
        return 0;
    }
    let t: Vec<Vec<String>> = all
        .into_iter()
        .map(|s| vec![s.kind, s.name, s.target])
        .collect();
    println!("{}", super::table(&t, &["kind", "name", "address"]));
    println!(
        "\nonline: {}",
        if p.bool("sources.online") {
            "on"
        } else {
            "off"
        }
    );
    0
}

// ------------------------------------------------------------------ examples

fn cmd_examples(topic: Option<&str>, as_json: bool, out: &Out) -> i32 {
    let all: Value = serde_json::from_str(EXAMPLES).unwrap_or_default();
    let mut topics: Vec<(String, Vec<Value>)> = Vec::new();
    let want = topic.map(|t| {
        let full = ALIASES.iter().find(|(a, _)| *a == t).map_or(t, |(_, c)| c);
        full.to_lowercase()
    });
    for t in all.as_array().into_iter().flatten() {
        let name = t["topic"].as_str().unwrap_or("").to_string();
        let mut rows = t["examples"].as_array().cloned().unwrap_or_default();
        if let Some(want) = want.as_ref().filter(|w| **w != name) {
            rows.retain(|e| {
                let cmd = e[0].as_str().unwrap_or("");
                cmd.split_whitespace().nth(1) == Some(want.as_str())
                    || format!("{cmd} ").contains(&format!("dct {want} "))
            });
        }
        if !rows.is_empty() {
            topics.push((name, rows));
        }
    }
    if topics.is_empty() {
        eprintln!(
            "error: no examples for {} (see `dictz examples`)",
            super::repr(topic.unwrap_or(""))
        );
        return 1;
    }
    if as_json {
        print_json(&Value::Array(
            topics
                .into_iter()
                .map(|(t, e)| json!({"topic": t, "examples": e}))
                .collect(),
        ));
        return 0;
    }
    for (i, (name, rows)) in topics.iter().enumerate() {
        println!("{}{}", if i > 0 { "\n" } else { "" }, out.head(name));
        for e in rows {
            println!(
                "  {}",
                out.dim(&format!("# {}", e[1].as_str().unwrap_or("")))
            );
            println!("  {}", out.bold(e[0].as_str().unwrap_or("")));
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_as_in_the_python_edition() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity/term_golden.json");
        let Ok(text) = std::fs::read_to_string(p) else {
            return; // not in the published crate
        };
        let g: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json!(tokens("Don't pay 3 euros’ for किताब, l’été—x2 'quoted'")),
            g["tokens"]
        );
        for row in g["split"].as_array().unwrap() {
            assert_eq!(json!(split_line(row[0].as_str().unwrap())), row[1]);
        }
        let words: Vec<String> = [
            "night",
            "light",
            "Knight",
            "right",
            "tonight",
            "delight",
            "fright",
            "late",
            "listen",
            "silent",
            "enlist",
            "tinsel",
            "Inlets",
            "net",
            "nest",
            "tile",
            "good night",
            "elma",
            "alma",
            "sarma",
            "dolma",
            "kalem",
            "çınar",
        ]
        .map(String::from)
        .to_vec();
        for (w, want) in g["rhymes"].as_object().unwrap() {
            assert_eq!(json!(rhymes(w, &words, 9)), *want, "{w}");
        }
        for row in g["anagrams"].as_array().unwrap() {
            let (q, short) = (row[0].as_str().unwrap(), row[1].as_bool().unwrap());
            assert_eq!(json!(anagrams(q, &words, short, 9)), row[2], "{q}");
        }
    }
}
