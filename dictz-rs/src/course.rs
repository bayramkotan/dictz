//! The picture course (0.4.3): 19 topics of everyday words in 28 languages,
//! the same module as the Python edition's `dictz/core/course.py` (the plans
//! are equal, number by number, for the same seed; checked by the parity
//! tests). `src/course/course.json` is a copy of
//! `dictz/resources/course/course.json`, `src/course/pics.zip` holds its
//! pictures (both made by `tests/data/parity/make_samples.py`).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::streak::{self, Event, Streak};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Lessons of a topic: the first half of its words, the second, all of them.
pub const LESSONS: usize = 3;
/// Days until a card of each box comes again.
pub const DAYS: [i64; 6] = [0, 1, 3, 7, 16, 35];
/// Words a day to choose from.
pub const GOALS: [u32; 4] = [10, 20, 30, 50];
/// Languages written from right to left.
pub const RTL: [&str; 4] = ["ar", "fa", "ur", "ckb"];

#[derive(Deserialize)]
struct RawLang {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct Raw {
    langs: Vec<RawLang>,
    units: Vec<Unit>,
    more: Vec<More>,
}

/// A topic's English and Turkish words without pictures (`study.rs`).
#[derive(Debug, Clone, Deserialize)]
pub struct More {
    /// The topic's id (one of the units, or a new one).
    pub id: String,
    /// Its name (Turkish, translated by `i18n`).
    pub title: String,
    /// Its picture.
    pub pic: String,
    /// English, Turkish.
    pub words: Vec<[String; 2]>,
}

/// One word: its picture, its name in each language and how it is read.
#[derive(Debug, Clone, Deserialize)]
pub struct Word {
    /// Its id.
    pub id: String,
    /// Its picture (a file name without .png).
    pub pic: String,
    #[serde(rename = "w")]
    names: Vec<String>,
    #[serde(rename = "r")]
    readings: BTreeMap<String, String>,
}

impl Word {
    /// What it is called in `lang`.
    pub fn of(&self, lang: &str) -> &str {
        &self.names[load().index(lang)]
    }
    /// How it is read in `lang` ('' when it needs none).
    pub fn reading(&self, lang: &str) -> &str {
        self.readings.get(lang).map_or("", String::as_str)
    }
}

/// A topic.
#[derive(Debug, Clone, Deserialize)]
pub struct Unit {
    /// Its id.
    pub id: String,
    /// Its picture (a file name without .png).
    pub pic: String,
    /// Its name (Turkish, translated by `i18n`).
    pub title: String,
    /// Its words.
    pub words: Vec<Word>,
}

impl Unit {
    /// The words lesson `n` teaches (0, 1: a half each; 2: all).
    pub fn lesson(&self, n: usize) -> &[Word] {
        let half = self.words.len().div_ceil(2);
        match n {
            0 => &self.words[..half],
            1 => &self.words[half..],
            _ => &self.words,
        }
    }
}

/// The languages and the topics.
pub struct Course {
    /// (id, own name)
    pub langs: Vec<(String, String)>,
    /// The topics in order.
    pub units: Vec<Unit>,
    /// More words, and topics, for English and Turkish.
    pub more: Vec<More>,
}

impl Course {
    fn index(&self, lang: &str) -> usize {
        self.langs.iter().position(|l| l.0 == lang).unwrap_or(0) // 0 = English
    }
    /// Is `lang` in the course?
    pub fn has(&self, lang: &str) -> bool {
        self.langs.iter().any(|l| l.0 == lang)
    }
    /// The language's own name.
    pub fn name<'a>(&'a self, lang: &'a str) -> &'a str {
        self.langs
            .iter()
            .find(|l| l.0 == lang)
            .map_or(lang, |l| l.1.as_str())
    }
    /// A topic by its id, number (from 1) or the beginning of its id.
    pub fn unit(&self, text: &str) -> Option<&Unit> {
        if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
            return text
                .parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|n| self.units.get(n));
        }
        let t = text.to_lowercase();
        self.units.iter().find(|u| u.id == t).or_else(|| {
            self.units
                .iter()
                .find(|u| !t.is_empty() && u.id.starts_with(&t))
        })
    }
}

/// The course, read once.
pub fn load() -> &'static Course {
    static C: OnceLock<Course> = OnceLock::new();
    C.get_or_init(|| {
        let raw: Raw = serde_json::from_str(include_str!("course/course.json"))
            .expect("course.json is checked by the tests");
        Course {
            langs: raw.langs.into_iter().map(|l| (l.id, l.name)).collect(),
            units: raw.units,
            more: raw.more,
        }
    })
}

/// The language the words of `lang` are explained in.
pub fn explained_in(lang: &str, interface: &str) -> String {
    let ui = if load().has(interface) {
        interface
    } else {
        "en"
    };
    if ui != lang {
        ui.into()
    } else if lang == "en" {
        "tr".into()
    } else {
        "en".into()
    }
}

// ------------------------------------------------------------ letters

pub(crate) fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{65f}' | '\u{900}'..='\u{903}'
        | '\u{93a}'..='\u{94f}' | '\u{962}' | '\u{963}' | '\u{fe0f}')
}

/// The letters of a word as tiles; a letter keeps its marks.
pub fn letters(word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in word.chars() {
        match out.last_mut() {
            Some(l) if is_mark(c) || l.ends_with('\u{94d}') => l.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

/// Good for "put the letters in order"?
pub fn buildable(word: &str) -> bool {
    !word.contains(' ') && (3..=10).contains(&letters(word).len())
}

// ------------------------------------------------------------ a lesson

/// Small and equal in both editions (not for secrets).
#[derive(Clone)]
pub struct Dice(u64);

impl Dice {
    /// Start from `seed`.
    pub fn new(seed: u64) -> Self {
        Dice(seed & 0x7FFF_FFFF)
    }
    /// 0 … n - 1.
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = (self.0 * 1_103_515_245 + 12345) & 0x7FFF_FFFF;
        (self.0 >> 8) as usize % n
    }
    /// `items` in another order.
    pub fn mixed<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        let mut out = items.to_vec();
        for i in (1..out.len()).rev() {
            let j = self.below(i + 1);
            out.swap(i, j);
        }
        out
    }
}

/// What a step asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// A new word.
    Meet,
    /// The word: which meaning?
    Picture,
    /// The meaning: which word?
    Word,
    /// The word is heard.
    Listen,
    /// Put the letters in order.
    Build,
    /// Pairs.
    Match,
}

impl Ask {
    /// Its id.
    pub fn id(self) -> &'static str {
        match self {
            Ask::Meet => "meet",
            Ask::Picture => "picture",
            Ask::Word => "word",
            Ask::Listen => "listen",
            Ask::Build => "build",
            Ask::Match => "match",
        }
    }
}

/// A step of a lesson.
#[derive(Debug, Clone)]
pub struct Step {
    /// What is asked.
    pub ask: Ask,
    /// The word it is about.
    pub word: Word,
    /// To choose from, or the pairs.
    pub options: Vec<Word>,
    /// The mixed letters (build).
    pub letters: Vec<String>,
    /// Asked once more after a mistake.
    pub again: bool,
}

/// One step about `word`.
pub fn step(ask: Ask, word: &Word, unit: &Unit, lang: &str, dice: &mut Dice, again: bool) -> Step {
    let mut s = Step {
        ask,
        word: word.clone(),
        options: Vec::new(),
        letters: Vec::new(),
        again,
    };
    match ask {
        Ask::Meet => {}
        Ask::Build => {
            let right = letters(word.of(lang));
            s.letters = dice.mixed(&right);
            for _ in 0..6 {
                if s.letters != right {
                    break;
                }
                s.letters = dice.mixed(&right);
            }
        }
        _ => {
            let mut options = vec![word.clone()];
            for o in dice.mixed(&unit.words) {
                if options.len() == 4 {
                    break;
                }
                if options
                    .iter()
                    .all(|x| x.id != o.id && x.of(lang) != o.of(lang))
                {
                    options.push(o);
                }
            }
            s.options = dice.mixed(&options);
        }
    }
    s
}

fn pairs(words: &[Word], lang: &str) -> Option<Step> {
    let mut seen = HashSet::new();
    let out: Vec<Word> = words
        .iter()
        .filter(|w| seen.insert(w.of(lang).to_string()))
        .take(5)
        .cloned()
        .collect();
    (out.len() > 1).then(|| Step {
        ask: Ask::Match,
        word: out[0].clone(),
        options: out,
        letters: Vec::new(),
        again: false,
    })
}

/// New words are met two at a time and asked at once, then come listening,
/// letters and pairs. Without a `voice` nothing is asked by ear.
pub fn plan(unit: &Unit, lesson: usize, lang: &str, seed: u64, voice: bool) -> Vec<Step> {
    let mut dice = Dice::new(seed);
    let words = unit.lesson(lesson);
    let ear = if voice { Ask::Listen } else { Ask::Picture };
    let spell = |w: &Word| {
        if buildable(w.of(lang)) {
            Ask::Build
        } else {
            Ask::Word
        }
    };
    let mut out = Vec::new();
    if lesson < 2 {
        for pair in words.chunks(2) {
            for w in pair {
                out.push(step(Ask::Meet, w, unit, lang, &mut dice, false));
            }
            for (ask, w) in [Ask::Picture, Ask::Word].into_iter().zip(pair) {
                out.push(step(ask, w, unit, lang, &mut dice, false));
            }
        }
        out.extend(pairs(words, lang));
        for (i, w) in dice.mixed(words).iter().enumerate() {
            let ask = if i % 2 == 0 { ear } else { spell(w) };
            out.push(step(ask, w, unit, lang, &mut dice, false));
        }
    } else {
        let mixed = dice.mixed(words);
        for (i, w) in mixed.iter().enumerate() {
            if i == mixed.len() / 2 {
                out.extend(pairs(&dice.mixed(words), lang));
            }
            let ask = match i % 4 {
                0 => ear,
                1 => spell(w),
                2 => Ask::Word,
                _ => Ask::Picture,
            };
            out.push(step(ask, w, unit, lang, &mut dice, false));
        }
        out.extend(pairs(&dice.mixed(words), lang));
    }
    out
}

const PLAIN: [(&str, &str); 23] = [
    ("a", "àáâãäåāăą"),
    ("c", "çćĉċč"),
    ("d", "ďđ"),
    ("e", "èéêëēĕėęěə"),
    ("g", "ĝğġģ"),
    ("h", "ĥħ"),
    ("i", "ìíîïĩīĭįı"),
    ("j", "ĵ"),
    ("k", "ķ"),
    ("l", "ĺļľł"),
    ("n", "ñńņň"),
    ("o", "òóôõöøōŏő"),
    ("r", "ŕŗř"),
    ("s", "śŝşšș"),
    ("t", "ţťŧț"),
    ("u", "ùúûüũūŭůűų"),
    ("w", "ŵ"),
    ("y", "ýÿŷ"),
    ("z", "źżž"),
    ("е", "ё"),
    ("ss", "ß"),
    ("oe", "œ"),
    ("ae", "æ"),
];

/// An answer typed by hand: case, accents, spaces and signs do not matter.
pub fn same(a: &str, b: &str) -> bool {
    fn key(s: &str) -> String {
        let mut out = String::new();
        for c in s.to_lowercase().replace("i\u{307}", "i").chars() {
            if let Some((p, _)) = PLAIN.iter().find(|(_, g)| g.contains(c)) {
                out.push_str(p);
            } else if c.is_alphanumeric() || is_mark(c) {
                out.push(c);
            }
        }
        out
    }
    key(a) == key(b)
}

/// 1 to 3 stars for a lesson.
pub fn stars_for(right: usize, asked: usize) -> u32 {
    let part = right as f64 / asked.max(1) as f64;
    if part >= 0.9 {
        3
    } else if part >= 0.65 {
        2
    } else {
        1
    }
}

// ------------------------------------------------------------ progress

/// Where a word stands.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Card {
    /// Box, when it is due (ms), times seen, times right.
    #[serde(default)]
    pub b: i64,
    /// When it is due (ms).
    #[serde(default)]
    pub d: i64,
    /// Times seen.
    #[serde(default)]
    pub s: i64,
    /// Times right.
    #[serde(default)]
    pub r: i64,
}

/// Leitner boxes, stars, days in a row (`learn.json`, the phone's format).
#[derive(Default)]
pub struct Progress {
    file: Option<PathBuf>,
    /// `en|apple` → its card.
    pub cards: BTreeMap<String, Card>,
    /// `en|fruit|0` → its best stars.
    pub stars: BTreeMap<String, u32>,
    /// The days in a row (0.4.5).
    pub row: Streak,
    /// What the day just done brought.
    pub event: Option<Event>,
    /// Words answered on `last_day`.
    pub today: u32,
    /// The last day played (yyyy-mm-dd).
    pub last_day: String,
    /// Words a day to aim for.
    pub goal: u32,
    /// The language learnt last.
    pub lang: String,
    /// Where new words come from (0.4.7, `study.rs`).
    pub group: String,
}

/// The local date of `now` (seconds) moved by `days`, as yyyy-mm-dd (SQLite
/// knows the time zone).
fn day(now: f64, days: i64) -> String {
    rusqlite::Connection::open_in_memory()
        .and_then(|c| {
            c.query_row(
                "SELECT date(?1, 'unixepoch', 'localtime', ?2)",
                (now as i64, format!("{days} days")),
                |r| r.get(0),
            )
        })
        .unwrap_or_default()
}

/// When the day of `now` (seconds) began.
fn midnight(now: f64) -> f64 {
    rusqlite::Connection::open_in_memory()
        .and_then(|c| {
            c.query_row(
                "SELECT CAST(strftime('%s', date(?1, 'unixepoch', 'localtime'), 'utc') AS REAL)",
                [now as i64],
                |r| r.get(0),
            )
        })
        .unwrap_or(now - 86400.0)
}

/// The number of today (1 = the first day of the year 1).
pub fn today() -> i64 {
    rusqlite::Connection::open_in_memory()
        .and_then(|c| {
            c.query_row(
                "SELECT CAST(julianday(date('now', 'localtime')) - 1721424.5 AS INTEGER)",
                [],
                |r| r.get(0),
            )
        })
        .unwrap_or(1)
}

/// Seconds since 1970.
pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Progress {
    /// Read `learn.json` of `folder` (None: nothing is kept).
    pub fn load(folder: Option<&Path>) -> Self {
        let file = folder.map(|f| f.join("learn.json"));
        let m: Value = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
        let num = |k: &str| m[k].as_u64().unwrap_or(0) as u32;
        let empty = Map::new();
        let last_day = text("last_day");
        let mut p = Progress {
            cards: m["cards"]
                .as_object()
                .unwrap_or(&empty)
                .iter()
                .filter_map(|(k, v)| {
                    serde_json::from_value(v.clone())
                        .ok()
                        .map(|c| (k.clone(), c))
                })
                .collect(),
            stars: m["stars"]
                .as_object()
                .unwrap_or(&empty)
                .iter()
                .filter_map(|(k, v)| v.as_u64().map(|n| (k.clone(), n as u32)))
                .collect(),
            row: Streak::read(&m),
            event: None,
            today: num("today"),
            last_day,
            goal: match num("goal") {
                0 => 20,
                n => n,
            },
            lang: text("lang"),
            group: text("group"),
            file,
        };
        p.new_day();
        p
    }

    /// Midnight has passed: today's counts begin again.
    pub fn new_day(&mut self) {
        self.begin(day(now(), 0));
    }

    fn begin(&mut self, today: String) {
        if self.last_day != today {
            self.last_day = today;
            self.today = 0;
            self.row.did.clear();
        }
    }

    /// Write it (through a part file).
    pub fn save(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d)?;
        }
        let part = file.with_extension("json.part");
        let mut m = json!({
            "lang": self.lang, "group": self.group, "goal": self.goal, "today": self.today, "last_day": self.last_day,
            "stars": self.stars, "cards": self.cards,
        });
        if let Some(m) = m.as_object_mut() {
            m.extend(self.row.write());
        }
        std::fs::write(&part, m.to_string())?;
        std::fs::rename(part, file)
    }

    /// Record an answer.
    pub fn grade(&mut self, lang: &str, word: &str, right: bool) {
        self.grade_at(lang, word, right, now());
    }

    /// Record an answer given at `now` (seconds).
    pub fn grade_at(&mut self, lang: &str, word: &str, right: bool, now: f64) {
        self.move_card(lang, word, right, false, now);
        self.tried(now);
    }

    /// A word taught in several steps is graded once (0.4.7): without a slip
    /// it moves up a box, with one it stays, with more it starts again.
    pub fn taught(&mut self, lang: &str, word: &str, slips: u32, now: f64) {
        self.move_card(lang, word, slips == 0, slips == 1, now);
    }

    fn move_card(&mut self, lang: &str, word: &str, right: bool, keep: bool, now: f64) {
        self.begin(day(now, 0));
        let c = self.cards.entry(format!("{lang}|{word}")).or_default();
        if c.s > 0 && c.d as f64 <= now * 1000.0 {
            *self.row.did.entry("review".into()).or_default() += 1;
        }
        c.s += 1;
        if right {
            c.r += 1;
            c.b = (c.b + 1).clamp(0, DAYS.len() as i64 - 1);
        } else if !keep {
            c.b = 0;
        }
        let wait = if right || keep {
            DAYS[c.b.clamp(0, DAYS.len() as i64 - 1) as usize].max(1) * 86400
        } else {
            120
        };
        c.d = ((now + wait as f64) * 1000.0) as i64;
    }

    /// An exercise of a word was done.
    pub fn tried(&mut self, now: f64) {
        let today = day(now, 0);
        self.begin(today.clone());
        self.today += 1;
        self.event = self
            .row
            .answered(streak::number(&today), self.today)
            .or(self.event);
    }

    /// "I know this one": not taught, only asked again much later.
    pub fn know(&mut self, lang: &str, word: &str, now: f64) {
        let c = self.cards.entry(format!("{lang}|{word}")).or_default();
        c.s += 1;
        c.r += 1;
        c.b = c.b.max(4);
        c.d = ((now + (DAYS[4] * 86400) as f64) * 1000.0) as i64;
    }

    /// A word looked up in a dictionary was asked.
    pub fn looked_up(&mut self) {
        *self.row.did.entry("looked".into()).or_default() += 1;
    }

    /// A lesson or a round has ended: what the day brought, once.
    pub fn round_over(&mut self, lesson: bool) -> Option<Event> {
        self.new_day();
        if lesson {
            *self.row.did.entry("lesson".into()).or_default() += 1;
        }
        let event = self.row.round_over(today(), self.today).or(self.event);
        self.event = None;
        event
    }

    /// The stars of a lesson (0 = not finished yet).
    pub fn stars_of(&self, lang: &str, unit: &str, lesson: usize) -> u32 {
        self.stars
            .get(&format!("{lang}|{unit}|{lesson}"))
            .copied()
            .unwrap_or(0)
    }

    /// Keep the best result of a lesson.
    pub fn finish(&mut self, lang: &str, unit: &str, lesson: usize, stars: u32) {
        if stars > self.stars_of(lang, unit, lesson) {
            self.stars.insert(format!("{lang}|{unit}|{lesson}"), stars);
        }
    }

    /// How many lessons of a topic are finished.
    pub fn done(&self, lang: &str, unit: &str) -> usize {
        (0..LESSONS)
            .filter(|i| self.stars_of(lang, unit, *i) > 0)
            .count()
    }

    /// The topic to go on with: the first one not finished.
    pub fn current(&self, lang: &str) -> usize {
        let units = &load().units;
        units
            .iter()
            .position(|u| self.done(lang, &u.id) < LESSONS)
            .unwrap_or(units.len() - 1)
    }

    /// How many words of `lang` are learnt.
    pub fn learnt(&self, lang: &str) -> usize {
        let p = format!("{lang}|");
        self.cards
            .iter()
            .filter(|(k, c)| k.starts_with(&p) && c.b >= 2)
            .count()
    }

    /// Days in a row, 0 when a day was missed.
    pub fn streak_now(&self) -> u32 {
        self.row.now(today())
    }

    /// What the awards are counted from: words learnt in every language,
    /// words looked up and learnt, and the row's own counts.
    pub fn values(&self) -> streak::Values {
        let (mut words, mut looked) = (0, 0);
        for (k, _) in self.cards.iter().filter(|(_, c)| c.b >= 2) {
            if k.starts_with("*|") {
                looked += 1;
            } else if !k.starts_with("fav|") {
                words += 1;
            }
        }
        self.row.values(words, looked)
    }

    /// The lesson to go on with: (topic, lesson).
    pub fn next_lesson(&self, lang: &str) -> (usize, usize) {
        let i = self.current(lang);
        let u = &load().units[i];
        let n = (0..LESSONS).find(|k| self.stars_of(lang, &u.id, *k) == 0);
        (i, n.unwrap_or(LESSONS - 1))
    }

    /// The words looked up (word, time, times; the newest first) whose time
    /// has come: the ones already asked first, then those of earlier days,
    /// then today's. Sentences are left out.
    pub fn looked_words(&self, items: &[(String, f64, i64)], now: f64) -> Vec<String> {
        let begin = midnight(now);
        let words = items.iter().filter(|(w, _, _)| {
            let n = w.chars().count();
            (n > 1 || w.as_str() > "\x7f") && n <= 40 && w.matches(' ').count() < 3
        });
        let (old, new): (Vec<_>, Vec<_>) = words.partition(|x| x.1 < begin);
        let all: Vec<String> = old.into_iter().chain(new).map(|x| x.0.clone()).collect();
        self.due_words("*", &all, now)
    }

    /// Of `words` (the favourites): those whose time has come, the longest
    /// waiting first, then the ones never asked, in their order (0.4.4).
    pub fn due_words(&self, lang: &str, words: &[String], now: f64) -> Vec<String> {
        let t = (now * 1000.0) as i64;
        let (mut old, mut new) = (Vec::new(), Vec::new());
        for w in words {
            match self.cards.get(&format!("{lang}|{w}")).filter(|c| c.s > 0) {
                None => new.push(w.clone()),
                Some(c) if c.d <= t => old.push((c.d, w.clone())),
                Some(_) => {}
            }
        }
        old.sort_by_key(|x| x.0);
        old.into_iter().map(|x| x.1).chain(new).collect()
    }

    /// The course's words whose time has come, the longest waiting first.
    pub fn due(&self, lang: &str) -> Vec<Word> {
        let t = (now() * 1000.0) as i64;
        let mut out: Vec<(i64, &Word)> = load()
            .units
            .iter()
            .flat_map(|u| &u.words)
            .filter_map(|w| {
                let c = self.cards.get(&format!("{lang}|{}", w.of(lang)))?;
                (c.s > 0 && c.d <= t).then_some((c.d, w))
            })
            .collect();
        out.sort_by_key(|x| x.0);
        out.into_iter().map(|x| x.1.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_has_every_language_and_the_ids_differ() {
        let c = load();
        assert_eq!((c.langs.len(), c.units.len()), (28, 19));
        let mut ids = HashSet::new();
        for u in &c.units {
            assert!(u.words.len() >= 8, "{}", u.id);
            for w in &u.words {
                assert_eq!(w.names.len(), c.langs.len(), "{}", w.id);
                assert!(w.names.iter().all(|n| !n.trim().is_empty()), "{}", w.id);
                assert!(ids.insert(&w.id));
            }
        }
    }

    #[test]
    fn boxes_stars_and_days() {
        let mut p = Progress::default();
        let t = 1_760_000_000.0;
        p.grade_at("en", "apple", true, t);
        p.grade_at("en", "apple", true, t + 86400.0);
        assert_eq!((p.cards["en|apple"].b, p.row.streak, p.today), (2, 0, 1));
        p.grade_at("en", "apple", false, t + 86400.0);
        assert_eq!(p.cards["en|apple"].b, 0);
        let some = ["yeni", "apple", "eski"].map(String::from);
        p.grade_at("fav", "eski", false, t);
        p.grade_at("fav", "apple", true, t);
        assert_eq!(p.due_words("fav", &some, t + 200.0), ["eski", "yeni"]);
        p.finish("en", "fruit", 0, 3);
        p.finish("en", "fruit", 0, 1);
        assert_eq!(
            (p.stars_of("en", "fruit", 0), p.done("en", "fruit")),
            (3, 1)
        );
    }

    #[test]
    fn a_day_counts_once_and_words_looked_up_come_the_next_day() {
        let mut p = Progress::default();
        for w in ["a", "b", "c", "d"] {
            p.grade("en", w, true);
        }
        assert_eq!((p.round_over(false), p.streak_now()), (None, 0));
        p.grade("en", "e", true);
        assert_eq!(p.round_over(true).map(|e| e.streak), Some(1));
        assert_eq!((p.round_over(true), p.streak_now()), (None, 1));
        assert_eq!(p.row.tasks(0, 2), [("looked", 0, 2), ("lesson", 1, 1)]);

        let mut p = Progress::default();
        let now = 1_790_000_000.0;
        let items = [
            ("today", 5.0),
            ("x", 9.0),
            ("how do you do", 90_000.0),
            ("猫", 90_000.0),
            ("solicitation", 100_000.0),
            ("asked", 200_000.0),
        ]
        .map(|(w, ago)| (w.to_string(), now - ago, 1));
        p.grade_at("*", "asked", false, now - 1000.0);
        assert_eq!(
            p.looked_words(&items, now),
            ["asked", "猫", "solicitation", "today"]
        );
    }
}
