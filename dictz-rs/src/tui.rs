//! `dct tui` (0.4.5): the whole dictionary in a terminal.
//!
//! This file only thinks: keys go in ([`Screen::key`]), lines come out
//! ([`Screen::frame`]). What it knows comes from a [`Source`]. The same as
//! `dictz/core/tui.py` key by key (`term_golden.json`).

use crate::term::{article, cut, fit, pad, width, Line, Span};

/// The lists, in the order of Tab.
pub const TABS: [&str; 4] = ["words", "favourites", "history", "dictionaries"];
/// Narrower than this: the list or the article, not both.
const NARROW: usize = 64;
const HELP: [(&str, &str); 12] = [
    ("type", "search as you type; * and ? stand for any letters"),
    ("Up Down", "choose a word"),
    ("Enter", "read it; again: back to the list"),
    ("PgUp PgDn", "turn the pages of the article"),
    ("Tab", "words, favourites, history, dictionaries"),
    ("Ctrl+D", "keep the word (favourite), or let it go"),
    ("Ctrl+P", "hear it"),
    ("Ctrl+R", "a word by chance"),
    ("Ctrl+B Ctrl+N", "back and forward"),
    ("Ctrl+U", "empty the search line"),
    ("Space", "in dictionaries: switch on or off"),
    ("Esc", "one step back; at the start: leave"),
];

/// Dictionary, languages, headword, text.
pub type Found = (String, String, String, String);

/// What the screen asks for.
pub trait Source {
    /// Words for the search line, and whether each is only a guess.
    fn words(&mut self, text: &str) -> Vec<(String, bool)>;
    /// The articles of a word, dictionary by dictionary.
    fn articles(&mut self, word: &str) -> Vec<Found>;
    /// A sentence: headword and meaning of its words.
    fn pieces(&mut self, text: &str) -> Vec<(String, String)>;
    /// The kept words, newest first.
    fn favourites(&mut self) -> Vec<String>;
    /// The looked up words, newest first.
    fn history(&mut self) -> Vec<String>;
    /// Name, on, number of words.
    fn dictionaries(&mut self) -> Vec<(String, bool, i64)>;
    /// Is the word kept?
    fn is_favourite(&mut self, word: &str) -> bool;
    /// Keep the word or let it go; kept now?
    fn toggle_favourite(&mut self, word: &str) -> bool;
    /// Switch a dictionary on or off.
    fn switch(&mut self, name: &str);
    /// The word was read: into the history.
    fn record(&mut self, word: &str);
    /// A headword by chance, "" without dictionaries.
    fn random(&mut self) -> String;
    /// "" or what went wrong.
    fn say(&mut self, word: &str) -> String;
}

/// The state of the screen.
pub struct Screen<S: Source> {
    /// Where words and articles come from.
    pub source: S,
    text: Vec<char>,
    at: usize,
    tab: usize,
    items: Vec<(String, bool)>,
    sel: usize,
    top: usize,
    /// The keys turn the article.
    reading: bool,
    scroll: usize,
    word: String,
    note: String,
    help: bool,
    /// The user left.
    pub done: bool,
    trail: Vec<String>,
    step: Option<usize>,
    /// Typed since the last search.
    pub dirty: bool,
    rows: usize,
    shown: Option<(String, usize, Vec<Line>)>,
    length: usize,
}

fn thousands(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn span(text: impl Into<String>, style: &'static str) -> Span {
    (text.into(), style)
}

impl<S: Source> Screen<S> {
    /// An empty search line.
    pub fn new(source: S) -> Self {
        let mut s = Self {
            source,
            text: Vec::new(),
            at: 0,
            tab: 0,
            items: Vec::new(),
            sel: 0,
            top: 0,
            reading: false,
            scroll: 0,
            word: String::new(),
            note: String::new(),
            help: false,
            done: false,
            trail: Vec::new(),
            step: None,
            dirty: false,
            rows: 20,
            shown: None,
            length: 0,
        };
        s.list();
        s
    }

    fn typed_text(&self) -> String {
        self.text.iter().collect::<String>().trim().to_string()
    }

    // -------------------------------------------------------- what is listed
    fn list(&mut self) {
        let text = self.typed_text();
        match TABS[self.tab] {
            "words" => {
                self.items = if text.is_empty() {
                    Vec::new()
                } else {
                    self.source.words(&text)
                };
                if text.contains(' ') && self.items.iter().all(|i| i.1) {
                    self.items.clear(); // a sentence: its words, not a word that looks like it
                }
            }
            "dictionaries" => {
                let all = self.source.dictionaries();
                self.items = all.into_iter().map(|(n, on, _)| (n, !on)).collect();
            }
            name => {
                let low = text.to_lowercase();
                let all = if name == "favourites" {
                    self.source.favourites()
                } else {
                    self.source.history()
                };
                self.items = all
                    .into_iter()
                    .filter(|w| w.to_lowercase().contains(&low))
                    .map(|w| (w, false))
                    .collect();
            }
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
        self.top = 0;
        self.dirty = false;
        self.follow();
    }

    /// The article of the chosen word; of a dictionary: nothing.
    fn follow(&mut self) {
        self.scroll = 0;
        self.word = if TABS[self.tab] == "dictionaries" {
            String::new()
        } else if let Some(i) = self.items.get(self.sel) {
            i.0.clone()
        } else if self.tab == 0 {
            self.typed_text()
        } else {
            String::new()
        };
    }

    /// Now (the driver waits a moment while keys come fast).
    pub fn search(&mut self) {
        if self.dirty {
            self.sel = 0;
            self.list();
        }
    }

    /// Look `word` up and read it.
    pub fn open(&mut self, word: &str) {
        self.open_as(word, true);
    }

    fn open_as(&mut self, word: &str, trail: bool) {
        self.tab = 0;
        self.text = word.chars().collect();
        self.at = self.text.len();
        self.sel = 0;
        self.list();
        if !word.is_empty() && word != self.word {
            if let Some(i) = self.items.iter().position(|(w, _)| w == word) {
                self.sel = i;
                self.follow();
            }
        }
        self.read(trail);
    }

    fn read(&mut self, trail: bool) {
        if self.word.is_empty() {
            return;
        }
        self.reading = true;
        self.scroll = 0;
        let word = self.word.clone();
        if self.source.articles(&word).is_empty() {
            return;
        }
        self.source.record(&word);
        if trail && self.step.is_none_or(|i| self.trail[i] != word) {
            self.trail.truncate(self.step.map_or(0, |i| i + 1));
            self.trail.push(word);
            self.step = Some(self.trail.len() - 1);
        }
    }

    // -------------------------------------------------------- keys
    /// A key: a letter, or a name such as `enter`, `ctrl-d`.
    pub fn key(&mut self, k: &str) {
        self.note.clear();
        if self.help {
            self.help = false;
            if ["esc", "f1", "enter"].contains(&k) {
                return;
            }
        }
        if [
            "enter", "up", "down", "pgup", "pgdn", "ctrl-d", "ctrl-p", "tab", "right",
        ]
        .contains(&k)
        {
            self.search();
        }
        let page = self.rows.saturating_sub(1).max(1);
        let end = self.length.saturating_sub(page);
        let dicts = TABS[self.tab] == "dictionaries";
        match k {
            "esc" => {
                if self.reading {
                    self.reading = false;
                } else if self.tab > 0 {
                    self.tab = 0;
                    self.sel = 0;
                    self.list();
                } else if !self.text.is_empty() {
                    self.typed(Vec::new(), 0);
                } else {
                    self.done = true;
                }
            }
            "ctrl-c" | "ctrl-q" => self.done = true,
            "f1" => self.help = true,
            "tab" | "backtab" => {
                let by = if k == "tab" { 1 } else { TABS.len() - 1 };
                self.tab = (self.tab + by) % TABS.len();
                self.sel = 0;
                self.reading = false;
                self.list();
            }
            "enter" => {
                if dicts {
                    self.switch();
                } else if self.reading {
                    self.reading = false;
                } else {
                    self.read(true);
                }
            }
            "up" | "down" if !self.reading => {
                if !self.items.is_empty() {
                    self.sel = if k == "down" {
                        (self.sel + 1).min(self.items.len() - 1)
                    } else {
                        self.sel.saturating_sub(1)
                    };
                    self.follow();
                }
            }
            "up" => self.scroll = self.scroll.saturating_sub(1).min(end),
            "down" => self.scroll = (self.scroll + 1).min(end),
            "pgup" => self.scroll = self.scroll.saturating_sub(page).min(end),
            "pgdn" => self.scroll = (self.scroll + page).min(end),
            "home" if self.reading => self.scroll = 0,
            "end" if self.reading => self.scroll = end,
            "home" => self.at = 0,
            "end" => self.at = self.text.len(),
            "left" if !self.reading => self.at = self.at.saturating_sub(1),
            "right" if !self.reading => self.at = (self.at + 1).min(self.text.len()),
            "left" | "right" => {}
            "backspace" => {
                if self.at > 0 {
                    let mut t = self.text.clone();
                    t.remove(self.at - 1);
                    self.typed(t, self.at - 1);
                }
            }
            "delete" => {
                let mut t = self.text.clone();
                if self.at < t.len() {
                    t.remove(self.at);
                }
                self.typed(t, self.at);
            }
            "ctrl-u" => self.typed(Vec::new(), 0),
            "ctrl-w" => {
                let mut to = self.at;
                while to > 0 && self.text[to - 1] == ' ' {
                    to -= 1;
                }
                while to > 0 && self.text[to - 1] != ' ' {
                    to -= 1;
                }
                let mut t = self.text[..to].to_vec();
                t.extend_from_slice(&self.text[self.at..]);
                self.typed(t, to);
            }
            "ctrl-d" => {
                if !self.word.is_empty() && !dicts {
                    let on = self.source.toggle_favourite(&self.word);
                    self.note = format!("{}: {}", self.word, if on { "kept" } else { "let go" });
                    if TABS[self.tab] == "favourites" {
                        self.list();
                    }
                }
            }
            "ctrl-p" => {
                if !self.word.is_empty() {
                    self.note = self.source.say(&self.word);
                    if self.note.is_empty() {
                        self.note = format!("listen: {}", self.word);
                    }
                }
            }
            "ctrl-r" => {
                let word = self.source.random();
                if !word.is_empty() {
                    self.open(&word);
                }
            }
            "ctrl-b" | "ctrl-n" => {
                let to = match self.step {
                    Some(i) if k == "ctrl-n" => Some(i + 1),
                    Some(i) => i.checked_sub(1),
                    None if k == "ctrl-n" => Some(0),
                    None => None,
                };
                if let Some(word) = to.and_then(|i| self.trail.get(i).cloned()) {
                    self.step = to;
                    self.open_as(&word, false);
                }
            }
            " " if dicts => self.switch(),
            _ => {
                let mut one = k.chars();
                if let (Some(ch), None) = (one.next(), one.next()) {
                    if ch >= ' ' {
                        let mut t = self.text.clone();
                        t.insert(self.at, ch);
                        self.typed(t, self.at + 1);
                    }
                }
            }
        }
    }

    fn typed(&mut self, text: Vec<char>, at: usize) {
        self.text = text;
        self.at = at;
        self.reading = false;
        self.dirty = true;
        if self.text.is_empty() {
            self.search();
        }
    }

    fn switch(&mut self) {
        if let Some((name, _)) = self.items.get(self.sel).cloned() {
            self.source.switch(&name);
            self.list();
        }
    }

    // -------------------------------------------------------- drawing
    fn article(&mut self, room: usize) -> &[Line] {
        let key = format!("{}|{}", self.tab, self.word);
        if !matches!(&self.shown, Some((k, r, _)) if *k == key && *r == room) {
            let lines = self.draw_article(room);
            self.shown = Some((key, room, lines));
        }
        &self.shown.as_ref().unwrap().2
    }

    fn draw_article(&mut self, room: usize) -> Vec<Line> {
        if TABS[self.tab] == "dictionaries" {
            let rows = self.source.dictionaries();
            let on = rows.iter().filter(|r| r.1).count();
            let words: i64 = rows.iter().filter(|r| r.1).map(|r| r.2).sum();
            return vec![
                vec![span(format!("{on} of {} on", rows.len()), "head")],
                vec![],
                vec![span(
                    format!("{} words are searched.", thousands(words)),
                    "",
                )],
                vec![],
                vec![span("Space switches the chosen one on or off.", "dim")],
            ];
        }
        if self.word.is_empty() {
            return self.welcome();
        }
        let mut out: Vec<Line> = Vec::new();
        let mut last: Option<String> = None;
        let word = self.word.clone();
        for (name, langs, head, text) in self.source.articles(&word) {
            if last.as_deref() != Some(name.as_str()) {
                if !out.is_empty() {
                    out.push(Vec::new());
                }
                let title = cut(&name, room.saturating_sub(width(&langs) + 2));
                let gap = room.saturating_sub(width(&title) + width(&langs)).max(1);
                out.push(vec![
                    span(title, "head"),
                    span(" ".repeat(gap), ""),
                    span(langs, "dim"),
                ]);
                out.push(vec![span("─".repeat(room), "bar")]);
                last = Some(name);
            } else {
                out.push(Vec::new());
            }
            out.extend(article(&head, &text, room));
        }
        if !out.is_empty() {
            return out;
        }
        out.push(vec![
            span("Nothing found for ", ""),
            span(cut(&word, room.saturating_sub(20).max(1)), "b"),
        ]);
        out.push(Vec::new());
        let pieces = self.source.pieces(&word);
        let wide = pieces
            .iter()
            .map(|p| width(&p.0))
            .max()
            .unwrap_or(0)
            .min(18);
        for (w, meaning) in pieces {
            out.push(vec![
                span(pad(&w, wide), "word"),
                span("  ", ""),
                span(cut(&meaning, room.saturating_sub(wide + 2).max(1)), ""),
            ]);
        }
        out
    }

    fn welcome(&mut self) -> Vec<Line> {
        match TABS[self.tab] {
            "favourites" => {
                return vec![
                    vec![span("No favourites yet.", "")],
                    vec![],
                    vec![span("Ctrl+D keeps the word you read.", "dim")],
                ]
            }
            "history" => return vec![vec![span("Nothing looked up yet.", "")]],
            _ => {}
        }
        let rows: Vec<_> = self
            .source
            .dictionaries()
            .into_iter()
            .filter(|r| r.1)
            .collect();
        if rows.is_empty() {
            return vec![
                vec![span("No dictionaries yet.", "b")],
                vec![],
                vec![span("Leave with Esc and add some:", "")],
                vec![span("  dct add FILE", "key")],
                vec![span("  dct install --starter en tr", "key")],
            ];
        }
        let words: i64 = rows.iter().map(|r| r.2).sum();
        vec![
            vec![span("Type a word.", "b")],
            vec![],
            vec![span(
                format!("{} words in {} dictionaries", thousands(words), rows.len()),
                "dim",
            )],
            vec![
                span("Ctrl+R", "key"),
                span(" a word by chance   ", "dim"),
                span("F1", "key"),
                span(" all keys", "dim"),
            ],
        ]
    }

    /// The lines of the screen, each exactly `cols` wide, and the cursor's
    /// column in the search line (`None` = hidden).
    pub fn frame(&mut self, cols: usize, rows: usize) -> (Vec<Line>, Option<usize>) {
        let (cols, rows) = (cols.max(20), rows.max(6));
        let body = rows - 4;
        self.rows = body;
        let head = " dictz ";
        let room = cols - head.len() - 2;
        let wide = |t: &[char]| width(&t.iter().collect::<String>());
        let mut start = 0; // a long search line: the part around the cursor
        while wide(&self.text[start..self.at]) > room - 1 {
            start += 1;
        }
        let shown: String = self.text[start..].iter().collect();
        let line = if shown.is_empty() {
            span("search", "dim")
        } else {
            span(cut(&shown, room), "b")
        };
        let mut out = vec![fit(&[span(head, "sel"), span(" ", ""), line], cols)];
        let mut tabs: Line = vec![span(" ", "")];
        for (i, name) in TABS.iter().enumerate() {
            tabs.push(span(
                format!(" {name} "),
                if i == self.tab { "key" } else { "dim" },
            ));
        }
        let star = !self.word.is_empty() && self.source.is_favourite(&self.word);
        let mut second = fit(&tabs, if star { cols - 2 } else { cols });
        if star {
            second.push(span("★ ", "star"));
        }
        out.push(second);
        let narrow = cols < NARROW;
        let left = if narrow {
            cols
        } else {
            (cols / 3).clamp(22, 36)
        };
        let right = if narrow { cols } else { cols - left - 3 };
        let mut lines: Vec<Line> = Vec::new();
        if self.help {
            let wide = HELP.iter().map(|h| h.0.len()).max().unwrap_or(0) + 2;
            for (k, v) in HELP.iter().take(body) {
                lines.push(fit(
                    &[span("  ", ""), span(pad(k, wide), "key"), span(*v, "")],
                    cols,
                ));
            }
        } else {
            let scroll = self.scroll;
            let text = self.article(right);
            let length = text.len();
            let mut view: Vec<Line> = text
                .iter()
                .skip(scroll)
                .take(body)
                .map(|x| fit(x, right))
                .collect();
            view.resize(body, fit(&[], right));
            self.length = length;
            let listed = self.listed(left, body);
            if narrow {
                lines = if self.reading || self.items.is_empty() {
                    view
                } else {
                    listed
                };
            } else {
                let bar = if self.reading {
                    span(" ┃ ", "head")
                } else {
                    span(" │ ", "bar")
                };
                for (mut a, b) in listed.into_iter().zip(view) {
                    a.push(bar.clone());
                    a.extend(b);
                    lines.push(a);
                }
            }
        }
        lines.resize(body, fit(&[], cols));
        out.extend(lines);
        let state = if self.reading && self.length > self.scroll + body {
            format!("{} of {} lines ", self.scroll + body, self.length)
        } else {
            String::new()
        };
        out.push(if self.note.is_empty() {
            fit(&[span("─".repeat(cols), "bar")], cols)
        } else {
            fit(
                &[span(" ", ""), span(cut(&self.note, cols - 2), "ok")],
                cols,
            )
        });
        let first = if self.reading {
            [("↑↓", "turn"), ("Enter", "list")]
        } else {
            [("↑↓", "choose"), ("Enter", "read")]
        };
        let rest = [
            ("Tab", "lists"),
            ("^D", "keep"),
            ("^P", "hear"),
            ("F1", "help"),
            ("Esc", "back"),
        ];
        let mut foot: Line = vec![span(" ", "")];
        for (k, v) in first.iter().chain(&rest) {
            foot.push(span(*k, "key"));
            foot.push(span(format!(" {v}  "), "dim"));
        }
        let mut last = fit(&foot, cols.saturating_sub(width(&state)));
        if !state.is_empty() {
            last.push(span(state, "dim"));
        }
        out.push(last);
        let at = head.len() + 1 + wide(&self.text[start..self.at]);
        (out, (!self.reading && !self.help).then_some(at))
    }

    fn listed(&mut self, room: usize, body: usize) -> Vec<Line> {
        if self.sel < self.top {
            self.top = self.sel;
        }
        if self.sel >= self.top + body {
            self.top = self.sel + 1 - body;
        }
        let dicts = TABS[self.tab] == "dictionaries";
        let mut out: Vec<Line> = Vec::new();
        for (i, (w, off)) in self.items.iter().enumerate().skip(self.top).take(body) {
            let mark = match (dicts, off) {
                (true, true) => "○ ",
                (true, false) => "● ",
                (false, true) => "≈ ",
                (false, false) => "  ",
            };
            let style = if i == self.sel {
                "sel"
            } else if *off {
                "dim"
            } else {
                ""
            };
            out.push(vec![span(pad(&format!(" {mark}{w}"), room), style)]);
        }
        out.resize(body, fit(&[], room));
        out
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::term;

    const RUN: &str = "run /rʌn/ v. (ran, run)\n  1. to move quickly on foot, faster than walking\n      He runs every day before breakfast, even when it rains.\n  2. (of a machine) to work\nIV. noun a period of running\n\na) ＡＢＣ 走る走る走る走る走る走る走る走る走る走る e\u{301}clair \u{1f600}!";

    /// The same made-up dictionary as in `terminal_samples.py`.
    struct Fake {
        fav: Vec<String>,
        past: Vec<String>,
        dicts: Vec<(String, bool, i64)>,
    }

    fn all() -> Vec<(&'static str, Vec<Found>)> {
        let f = |d: &str, l: &str, h: &str, t: &str| {
            (d.to_string(), l.to_string(), h.to_string(), t.to_string())
        };
        let (tr, en) = ("EN → TR", "EN → EN");
        vec![
            (
                "apple",
                vec![f(
                    "Büyük Sözlük",
                    tr,
                    "apple",
                    "apple /ˈæp.əl/ n.\n  elma\n    an apple a day — günde bir elma",
                )],
            ),
            (
                "apply",
                vec![f(
                    "Büyük Sözlük",
                    tr,
                    "apply",
                    "apply v.\n  1. başvurmak\n  2. uygulamak",
                )],
            ),
            (
                "run",
                vec![
                    f("Büyük Sözlük", tr, "run", "run v.\n  koşmak"),
                    f("English Explained", en, "run", RUN),
                    f(
                        "English Explained",
                        en,
                        "run-up",
                        "the time before an event [♪ https://a.b/c.mp3]\u{1f50a}",
                    ),
                ],
            ),
            (
                "किताब",
                vec![f("हिन्दी", "HI → EN", "किताब", "किताब n.\n  book")],
            ),
        ]
    }

    impl Source for Fake {
        fn words(&mut self, text: &str) -> Vec<(String, bool)> {
            let pick = |start: &str, guess: bool| -> Vec<(String, bool)> {
                all()
                    .iter()
                    .filter(|(w, _)| w.starts_with(start))
                    .map(|(w, _)| (w.to_string(), guess))
                    .collect()
            };
            let out = pick(text, false);
            if out.is_empty() {
                let two: String = text.chars().take(2).collect();
                return all()
                    .iter()
                    .filter(|(w, _)| w.chars().take(2).collect::<String>() == two)
                    .map(|(w, _)| (w.to_string(), true))
                    .collect();
            }
            out
        }
        fn articles(&mut self, word: &str) -> Vec<Found> {
            all()
                .into_iter()
                .find(|(w, _)| *w == word)
                .map(|a| a.1)
                .unwrap_or_default()
        }
        fn pieces(&mut self, text: &str) -> Vec<(String, String)> {
            text.split_whitespace()
                .filter_map(|w| {
                    let a = self.articles(w);
                    let line = a.first()?.3.split('\n').nth(1)?.trim().to_string();
                    Some((w.to_string(), line))
                })
                .collect()
        }
        fn favourites(&mut self) -> Vec<String> {
            self.fav.clone()
        }
        fn history(&mut self) -> Vec<String> {
            self.past.clone()
        }
        fn dictionaries(&mut self) -> Vec<(String, bool, i64)> {
            self.dicts.clone()
        }
        fn is_favourite(&mut self, word: &str) -> bool {
            self.fav.iter().any(|w| w == word)
        }
        fn toggle_favourite(&mut self, word: &str) -> bool {
            let on = !self.is_favourite(word);
            if on {
                self.fav.insert(0, word.into());
            } else {
                self.fav.retain(|w| w != word);
            }
            on
        }
        fn switch(&mut self, name: &str) {
            for d in &mut self.dicts {
                if d.0 == name {
                    d.1 = !d.1;
                }
            }
        }
        fn record(&mut self, word: &str) {
            self.past.retain(|w| w != word);
            self.past.insert(0, word.into());
        }
        fn random(&mut self) -> String {
            "किताब".into()
        }
        fn say(&mut self, word: &str) -> String {
            if word == "run" {
                String::new()
            } else {
                "No voice reads this language.".into()
            }
        }
    }

    fn golden() -> Option<Value> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/data/parity/term_golden.json");
        let text = std::fs::read_to_string(p).ok()?; // not in the published crate
        Some(serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn text_as_in_the_python_edition() {
        let Some(g) = golden() else { return };
        for row in g["width"].as_array().unwrap() {
            let t = row[0].as_str().unwrap();
            assert_eq!(term::width(t) as u64, row[1].as_u64().unwrap(), "{t}");
            assert_eq!(term::cut(t, 3), row[2].as_str().unwrap());
            assert_eq!(term::pad(t, 6), row[3].as_str().unwrap());
        }
        for (i, w) in [24, 60].into_iter().enumerate() {
            let got = serde_json::to_value(term::article("run", RUN, w)).unwrap();
            assert_eq!(got, g["article"][i], "{w}");
        }
        assert_eq!(
            term::paint(&term::article("run", RUN, 60)[0], true),
            g["paint"].as_str().unwrap()
        );
    }

    #[test]
    fn screen_as_in_the_python_edition() {
        let Some(g) = golden() else { return };
        let mut s = Screen::new(Fake {
            fav: vec!["run".into()],
            past: vec!["apply".into(), "run".into()],
            dicts: vec![
                ("Büyük Sözlük".into(), true, 1500),
                ("English Explained".into(), true, 23),
                ("हिन्दी".into(), false, 1),
            ],
        });
        let mut size = (80, 14);
        for (n, f) in g["frames"].as_array().unwrap().iter().enumerate() {
            let keys = f["keys"].as_array().unwrap();
            if let Some(w) = keys.first().and_then(|k| k.as_u64()) {
                size = (w as usize, keys[1].as_u64().unwrap() as usize);
            } else {
                for k in keys {
                    match k.as_str().unwrap() {
                        "SEARCH" => s.search(),
                        k => s.key(k),
                    }
                }
            }
            let (lines, at) = s.frame(size.0, size.1);
            let got: Vec<String> = lines
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|(t, st)| format!("{st}:{t}"))
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .collect();
            let want: Vec<&str> = f["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap())
                .collect();
            assert_eq!(got, want, "frame {n}, keys {keys:?}");
            assert_eq!(at.map_or(-1, |a| a as i64), f["at"].as_i64().unwrap());
            assert_eq!(s.done, f["done"].as_bool().unwrap());
        }
    }
}
