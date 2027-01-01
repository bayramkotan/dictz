//! Teaching words (0.4.7, Öğren → Kelimeler): the same module as the Python
//! edition's `dictz/core/study.py` — what the reader's own dictionaries say
//! about a word ([`facts`]), the groups of words ([`topics`], [`lists`]) and
//! the steps of a round ([`plan`]). `tests/data/parity/study_golden.json`
//! holds both to the same answers.

use std::io::Read;
use std::sync::OnceLock;

use regex::Regex;
use serde::Deserialize;

use crate::course::{self, is_mark, Dice, Progress};

/// The exercises of a group.
pub const DRILLS: [Drill; 6] = [
    Drill::Meaning,
    Drill::Word,
    Drill::Listen,
    Drill::Letters,
    Drill::Gap,
    Drill::Write,
];
/// New words of a round.
pub const NEW: usize = 5;
/// Old words of a round.
pub const OLD: usize = 8;
/// Words of a practice round.
pub const PRACTICE: usize = 10;

/// A word to be learnt; `key`: its progress is kept under it (a language, `*`
/// = the reader's own words).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StudyWord {
    /// The key of its progress.
    pub key: String,
    /// Its language ('' = ask the dictionary).
    pub lang: String,
    /// The word.
    pub word: String,
    /// How it is read.
    pub reading: String,
    /// What it means ('' = ask the dictionary).
    pub meaning: String,
    /// Its picture ('' = none).
    pub pic: String,
    /// The meaning fits the topic: no dictionary's is better.
    pub sure: bool,
}

impl StudyWord {
    /// The key of its card in [`Progress`].
    pub fn id(&self) -> String {
        format!("{}|{}", self.key, self.word)
    }
}

/// What the dictionaries say about a word.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// (text, part of speech)
    pub senses: Vec<(String, String)>,
    /// (sentence, translation)
    pub examples: Vec<(String, String)>,
    /// How it is read.
    pub ipa: String,
    /// Its other forms.
    pub forms: Vec<String>,
    /// Related words.
    pub near: Vec<String>,
    /// The dictionary the meanings come from.
    pub source: String,
    /// The word's language.
    pub lang: String,
    /// Explained in the reader's own language.
    pub own: bool,
}

/// An article of a word.
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    /// The dictionary's name.
    pub title: String,
    /// The article's headword.
    pub headword: String,
    /// The article.
    pub html: String,
    /// The dictionary's languages.
    pub pair: Option<(String, String)>,
}

struct Re {
    tag: Regex,
    brk: Regex,
    semi: Regex,
    space: Regex,
    hr: Regex,
    pos: Regex,
    li: Regex,
    aside: Regex,
    ex: Regex,
    dsl: Regex,
    form: Regex,
    link: Regex,
    ipa: Regex,
    tags: Regex,
    tagged: Regex,
}

fn re() -> &'static Re {
    static R: OnceLock<Re> = OnceLock::new();
    R.get_or_init(|| {
        let r = |s: &str| Regex::new(s).expect("checked by the tests");
        Re {
            tag: r(r"<[^>]*>"),
            brk: r(r"(?i)<br\s*/?>|</(?:p|div|li)>"),
            semi: r(r"(?:\s*;\s*)+"),
            space: r(r"\s+"),
            hr: r(r"<hr\s*/?>"),
            pos: r(r#"(?s)<i class="dz-pos">(.*?)</i>"#),
            li: r(r"(?s)<li>(.*?)</li>"),
            aside: r(r#"(?s)<div class="dz-(?:ex|forms|ety)[^"]*">.*?</div>"#),
            ex: r(
                r#"(?s)<div class="dz-ex"><i>(.*?)</i>(?:\s*<span class="dz-tr">(.*?)</span>)?|<span class="ex">(.*?)</span>"#,
            ),
            dsl: r(r#"(?s)<span class="ex">.*?</span>"#),
            form: r(r"<b>([^<]{2,40})</b>\s*<i>[^<]+</i>"),
            link: r(r#"href="bword://([^"]{2,40})""#),
            ipa: r(r#"class="(?:dz-ipa|dsl_t)"[^>]*>([^<]{2,60})<"#),
            tags: r(r#"class="dz-tag">([^<]*)<"#),
            tagged: r(r#"<small class="dz-tag">[^<]*</small>"#),
        }
    })
}

const ROUGH: [&str; 20] = [
    "slang",
    "vulgar",
    "offensive",
    "derogatory",
    "obsolete",
    "archaic",
    "dated",
    "argo",
    "kaba",
    "eskimiş",
    "derb",
    "vulgär",
    "abwertend",
    "veraltet",
    "injurieux",
    "désuet",
    "груб",
    "жарг",
    "устар",
    "бран",
];
const NAME: [&str; 18] = [
    "özel ad",
    "proper",
    "eigenname",
    "nachname",
    "vorname",
    "prénom",
    "patronyme",
    "nombre propio",
    "nome proprio",
    "nome próprio",
    "eigennaam",
    "nazwa własna",
    "собствен",
    "власна",
    "固有",
    "专有",
    "고유",
    "علم",
];
const NO_SPACES: [&str; 6] = ["zh", "ja", "th", "lo", "km", "my"];

/// A piece of an article as one line of text.
pub fn plain(html: &str) -> String {
    let r = re();
    let s = r.brk.replace_all(html, " ; ");
    let mut s = r.tag.replace_all(&s, "").into_owned();
    for (a, b) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        s = s.replace(a, b);
    }
    let s = r.semi.replace_all(&s, "; ");
    r.space
        .replace_all(&s, " ")
        .trim_matches([';', ' ', '\t', '\n'])
        .to_string()
}

fn low(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn lows(s: &str) -> String {
    low(s).into_iter().collect()
}

fn part(c: char) -> bool {
    c.is_alphanumeric() || is_mark(c)
}

/// Where `word` stands in `text` as a word of its own (start, end; letters).
pub fn spot(text: &str, word: &str, lang: &str) -> Option<(usize, usize)> {
    let (a, b) = (low(text), low(word));
    if b.is_empty() || a.len() < b.len() {
        return None;
    }
    let orig: Vec<char> = text.chars().collect();
    let joined =
        NO_SPACES.contains(&lang) || word.chars().all(|c| ('\u{2e80}'..='\u{9fff}').contains(&c));
    (0..=a.len() - b.len()).find_map(|i| {
        let j = i + b.len();
        let free = || !((i > 0 && part(orig[i - 1])) || (j < a.len() && part(orig[j])));
        (a[i..j] == b[..] && (joined || free())).then_some((i, j))
    })
}

/// Letters `from` … `to` of `s`.
pub fn cut(s: &str, from: usize, to: usize) -> String {
    s.chars().skip(from).take(to.saturating_sub(from)).collect()
}

fn shorten(s: &str, n: usize, keep: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", cut(s, 0, keep).trim_end())
    }
}

fn rough(part: &str) -> bool {
    re().tags.captures_iter(part).any(|c| {
        let t = c[1].to_lowercase();
        ROUGH.iter().any(|r| t.contains(r))
    })
}

/// The numbered meanings; slang, bad and old ones only when there is no other.
fn senses(html: &str, word: &str) -> Vec<(String, String)> {
    let r = re();
    if html.contains("dz-senses") {
        let (mut out, mut rest) = (Vec::new(), Vec::new());
        for block in r.hr.split(html) {
            let pos = r
                .pos
                .captures(block)
                .map_or(String::new(), |m| plain(&m[1]));
            for li in r.li.captures_iter(block) {
                let bare = r.aside.replace_all(&li[1], "");
                let text = plain(&r.tagged.replace_all(&bare, ""));
                if !text.is_empty() {
                    let to = if rough(&li[1]) { &mut rest } else { &mut out };
                    to.push((shorten(&text, 200, 199), pos.clone()));
                }
            }
        }
        if !out.is_empty() || !rest.is_empty() {
            return if out.is_empty() { rest } else { out };
        }
    }
    let bare = r.dsl.replace_all(html, "");
    let mut text = plain(&r.aside.replace_all(&bare, ""));
    if low(&text).starts_with(&low(word)) {
        text = text.chars().skip(word.chars().count()).collect();
    }
    let text = text.trim_start_matches([';', ':', ',', '.', ' ', '\t']);
    if text.is_empty() {
        Vec::new()
    } else {
        vec![(shorten(text, 200, 199), String::new())]
    }
}

/// What `entries` (in the reader's order) say about `word`. Dictionaries of
/// another language are left out; the one that explains in `native` is first.
pub fn facts(word: &str, lang: &str, native: &str, entries: &[Entry]) -> Facts {
    let r = re();
    let mut ranked = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let (src, to) = e.pair.as_ref().map_or(Default::default(), |(a, b)| {
            (a.to_lowercase(), b.to_lowercase())
        });
        if !lang.is_empty() && !src.is_empty() && src != lang {
            continue;
        }
        let pos = r
            .pos
            .captures(&e.html)
            .map_or(String::new(), |m| m[1].to_lowercase());
        // `Bird` does not explain `bird`
        let other = e.headword != word || NAME.iter().any(|n| pos.contains(n));
        let by = if to == native {
            0
        } else if to.is_empty() || to == lang {
            2
        } else if to == "en" {
            4
        } else {
            6
        };
        ranked.push((
            by + usize::from(src.is_empty()) + if other { 10 } else { 0 },
            i,
            e,
            src,
            to,
        ));
    }
    ranked.sort_by_key(|x| (x.0, x.1));
    let mut f = Facts {
        lang: lang.into(),
        ..Default::default()
    };
    let mut found: Vec<(usize, String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let me = low(word);
    for (_, _, e, src, to) in &ranked {
        let html = e.html.as_str();
        if f.senses.is_empty() {
            f.senses = senses(html, word);
            f.senses.truncate(6);
            if !f.senses.is_empty() {
                f.source = e.title.clone();
                f.own = to == native;
                f.lang = if lang.is_empty() { src } else { lang }.to_string();
            }
        }
        if f.ipa.is_empty() {
            f.ipa = r
                .ipa
                .captures_iter(html)
                .map(|m| plain(&m[1]))
                .find(|x| !x.is_empty() && !x.contains('…') && !x.contains("..."))
                .unwrap_or_default();
        }
        for m in r.form.captures_iter(html) {
            let x = plain(&m[1]);
            let l = low(&x);
            if l != me
                && l.iter().take(2).eq(me.iter().take(2))
                && !x.contains('.')
                && !f.forms.contains(&x)
            {
                f.forms.push(x);
            }
        }
        for m in r.link.captures_iter(html) {
            let x = plain(&m[1]);
            if low(&x) != me && !x.contains("://") && !x.contains('%') && !f.near.contains(&x) {
                f.near.push(x);
            }
        }
        // the first meanings teach a word; slang and bad words do not
        let mut parts: Vec<&str> =
            r.li.captures_iter(html)
                .filter_map(|m| m.get(1).map(|x| x.as_str()))
                .collect();
        if parts.is_empty() {
            parts.push(html);
        }
        for (n, part) in parts.into_iter().enumerate() {
            if rough(part) {
                continue;
            }
            for m in r.ex.captures_iter(part) {
                let text = plain(m.get(1).or(m.get(3)).map_or("", |x| x.as_str()));
                let tr = if to == native {
                    plain(m.get(2).map_or("", |x| x.as_str()))
                        .trim_start_matches(['—', '–', '-', ' '])
                        .to_string()
                } else {
                    String::new()
                };
                let size = text.chars().count();
                let key: String = low(&text)
                    .into_iter()
                    .filter(|c| c.is_alphanumeric())
                    .collect();
                if !(8..=170).contains(&size) || !seen.insert(key) {
                    continue;
                }
                let at = spot(&text, word, lang);
                if at.is_none() && !f.forms.iter().any(|x| spot(&text, x, lang).is_some()) {
                    continue;
                }
                let rank = usize::from(tr.is_empty()) * 8
                    + 2 * n.min(3)
                    + 2 * usize::from(at.is_none())
                    + usize::from(size > 100);
                found.push((rank, text, tr));
            }
        }
    }
    found.sort_by_key(|x| x.0);
    f.examples = found.into_iter().take(4).map(|x| (x.1, x.2)).collect();
    f.forms.truncate(6);
    f.near.truncate(8);
    f
}

/// `text` without `word`: "A camel is a desert animal" would answer its own
/// question.
fn unsaid(mut text: String, word: &str, lang: &str) -> String {
    while text.chars().count() > word.chars().count() + 2 {
        let Some((i, j)) = spot(&text, word, lang) else {
            break;
        };
        text = format!("{}…{}", cut(&text, 0, i), cut(&text, j, usize::MAX));
    }
    text
}

/// A meaning in a few words, cut at a whole part.
pub fn brief(s: &str) -> String {
    let mut out = re().space.replace_all(s, " ").trim().to_string();
    if out.chars().count() > 64 {
        let parts: Vec<&str> = out
            .split_inclusive([';', '；', '。'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let mut short = parts[0].to_string();
        for p in &parts[1..] {
            if short.chars().count() + p.chars().count() > 60 {
                break;
            }
            short = format!("{short} {p}");
        }
        out = short;
    }
    shorten(&out, 90, 88)
        .trim_end_matches([';', '；', '。', '.', ',', ' '])
        .to_string()
}

/// A word with its facts, ready to be taught.
#[derive(Debug, Clone)]
pub struct Studied {
    /// The word.
    pub word: StudyWord,
    /// What the dictionaries say.
    pub facts: Facts,
    /// Its meaning in a few words.
    pub meaning: String,
}

impl Studied {
    /// A word and what is known about it.
    pub fn new(word: StudyWord, facts: Facts) -> Self {
        let mut said = facts.senses.first().map_or(String::new(), |s| s.0.clone());
        if !facts.own {
            let lang = if word.lang.is_empty() {
                &facts.lang
            } else {
                &word.lang
            };
            said = unsaid(said, &word.word, lang);
        }
        let meaning = if !word.meaning.is_empty() && word.sure {
            word.meaning.clone()
        } else if word.meaning.is_empty() || (facts.own && !said.is_empty()) {
            brief(&said)
        } else {
            brief(&word.meaning)
        };
        Self {
            word,
            facts,
            meaning,
        }
    }
    /// The language to read it in.
    pub fn lang(&self) -> &str {
        if self.word.lang.is_empty() {
            &self.facts.lang
        } else {
            &self.word.lang
        }
    }
    /// How it is read.
    pub fn reading(&self) -> &str {
        if self.word.reading.is_empty() {
            &self.facts.ipa
        } else {
            &self.word.reading
        }
    }
    /// A sentence to take the word out of: before, the word, after, its
    /// translation. The word must not stand in it twice.
    pub fn gap(&self) -> Option<(String, String, String, String)> {
        self.facts.examples.iter().find_map(|(text, tr)| {
            let (a, b) = spot(text, &self.word.word, self.lang())?;
            let after = cut(text, b, usize::MAX);
            (!lows(&after).contains(&lows(&self.word.word)))
                .then(|| (cut(text, 0, a), cut(text, a, b), after, tr.clone()))
        })
    }
    /// Only a form of another word (`filled`: "past of fill").
    pub fn is_form(&self) -> bool {
        let w = self.word.word.to_lowercase();
        let meaning = self.meaning.to_lowercase();
        let hit = meaning
            .split(|c: char| !c.is_alphabetic())
            .filter(|x| !x.is_empty())
            .take(6)
            .any(|x| {
                let latin: String = x.chars().take_while(|c| c.is_ascii_lowercase()).collect();
                let y = if latin.len() >= 3 { latin.as_str() } else { x };
                y.chars().count() > 2 && y != w && w.starts_with(y) && !x.starts_with(&w)
            });
        hit
    }
}

// ------------------------------------------------------------ the steps

/// What a step asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drill {
    /// A new word with all that is known about it.
    Card,
    /// The word: what does it mean?
    Meaning,
    /// The meaning: which word?
    Word,
    /// The word is heard: which one?
    Listen,
    /// The meaning: put the letters in order.
    Letters,
    /// A sentence without the word.
    Gap,
    /// The meaning: write the word.
    Write,
}

impl Drill {
    /// Its name in the golden file.
    pub fn id(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Meaning => "meaning",
            Self::Word => "word",
            Self::Listen => "listen",
            Self::Letters => "letters",
            Self::Gap => "gap",
            Self::Write => "write",
        }
    }
}

const LATIN: [&str; 16] = [
    "en", "tr", "de", "fr", "es", "it", "pt", "nl", "pl", "az", "uz", "tk", "id", "ms", "sw", "kmr",
];

/// Can someone whose keyboard writes `native` write `lang`?
pub fn typable(lang: &str, native: &str) -> bool {
    let both = |s: &[&str]| s.contains(&lang) && s.contains(&native);
    lang == native
        || LATIN.contains(&lang)
        || both(&["ru", "uk", "kk", "ky"])
        || both(&["ar", "fa", "ur", "ckb"])
}

/// Is `drill` possible for `w`?
pub fn fits(drill: Drill, w: &Studied, native: &str, voice: bool) -> bool {
    let word = &w.word.word;
    match drill {
        Drill::Card => true,
        Drill::Listen => voice && !w.lang().is_empty(),
        Drill::Gap => w.gap().is_some(),
        Drill::Letters => !w.meaning.is_empty() && course::buildable(word),
        Drill::Write => {
            !w.meaning.is_empty()
                && typable(w.lang(), native)
                && !word.contains(' ')
                && word.chars().count() < 16
        }
        _ => !w.meaning.is_empty(),
    }
}

/// One step of a round.
#[derive(Debug, Clone)]
pub struct Step {
    /// What it asks.
    pub drill: Drill,
    /// The word.
    pub item: Studied,
    /// To choose from.
    pub options: Vec<Studied>,
    /// The mixed letters.
    pub letters: Vec<String>,
    /// Asked once more after a mistake.
    pub again: bool,
}

/// A step for `w`, its wrong answers from `pool`.
pub fn step(drill: Drill, w: &Studied, pool: &[Studied], dice: &mut Dice, again: bool) -> Step {
    let mut s = Step {
        drill,
        item: w.clone(),
        options: Vec::new(),
        letters: Vec::new(),
        again,
    };
    match drill {
        Drill::Letters => {
            let right = course::letters(&w.word.word);
            s.letters = dice.mixed(&right);
            for _ in 0..6 {
                if s.letters != right {
                    break;
                }
                s.letters = dice.mixed(&right);
            }
        }
        Drill::Card | Drill::Write => {}
        _ => {
            let mut out = vec![w.clone()];
            for o in dice.mixed(pool) {
                if out.len() == 4 {
                    break;
                }
                if o.meaning.is_empty() || (o.lang() != w.lang() && drill != Drill::Meaning) {
                    continue;
                }
                if out.iter().all(|x| {
                    low(&x.word.word) != low(&o.word.word) && low(&x.meaning) != low(&o.meaning)
                }) {
                    out.push(o);
                }
            }
            s.options = dice.mixed(&out);
        }
    }
    s
}

/// A round: old words (with their box) by their box; new ones are shown two
/// at a time and asked at once, then in two harder turns.
pub fn plan(
    fresh: &[Studied],
    old: &[(Studied, u32)],
    pool: &[Studied],
    native: &str,
    dice: &mut Dice,
    voice: bool,
) -> Vec<Step> {
    use Drill::{Card, Gap, Letters, Listen, Meaning, Word, Write};
    let mut out = Vec::new();
    let ask = |wanted: &[Drill], w: &Studied, dice: &mut Dice, out: &mut Vec<Step>| {
        if let Some(d) = wanted.iter().find(|d| fits(**d, w, native, voice)) {
            out.push(step(*d, w, pool, dice, false));
        }
    };
    for (i, (w, b)) in old.iter().enumerate() {
        let wanted: &[Drill] = match (b, i % 2 == 0) {
            (0 | 1, true) => &[Meaning],
            (0 | 1, false) => &[Listen, Meaning],
            (2, true) => &[Word],
            (2, false) => &[Listen, Word],
            (3, true) => &[Gap, Letters, Word],
            (3, false) => &[Letters, Gap, Word],
            (_, true) => &[Write, Letters, Word],
            (_, false) => &[Gap, Write, Letters, Word],
        };
        ask(wanted, w, dice, &mut out);
    }
    for two in fresh.chunks(2) {
        for w in two {
            out.push(step(Card, w, pool, dice, false));
        }
        for w in two.iter().rev() {
            ask(&[Meaning], w, dice, &mut out);
        }
    }
    for (i, w) in dice.mixed(fresh).iter().enumerate() {
        let wanted: &[Drill] = if i % 2 == 0 { &[Listen, Word] } else { &[Word] };
        ask(wanted, w, dice, &mut out);
    }
    for (i, w) in dice.mixed(fresh).iter().enumerate() {
        let wanted = if i % 2 == 0 {
            [Gap, Letters, Write, Word]
        } else {
            [Letters, Write, Gap, Word]
        };
        ask(&wanted, w, dice, &mut out);
    }
    out
}

/// 2: the word; 1: but for an accent or the like; 0: another one.
pub fn written(typed: &str, word: &str) -> u8 {
    let (a, b) = (typed.trim(), word.trim());
    if a.is_empty() {
        0
    } else if low(a) == low(b) {
        2
    } else {
        u8::from(course::same(a, b))
    }
}

// ------------------------------------------------------------ the groups

/// Whose words a group has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// The reader's own.
    #[default]
    Mine,
    /// A topic.
    Topic,
    /// A word list.
    List,
}

/// Words that belong together.
#[derive(Debug, Clone, Default)]
pub struct Group {
    /// `mine:…`, `topic:…` or `list:…`.
    pub id: String,
    /// Whose words.
    pub kind: Kind,
    /// Turkish (translated by `i18n`), or a list's level.
    pub title: String,
    /// Its words.
    pub words: Vec<StudyWord>,
    /// Its picture ('' = none).
    pub pic: String,
    /// Of a list: "En sık kelimeler", HSK …
    pub family: String,
    /// Where a list comes from.
    pub source: String,
}

fn side(lang: &str) -> Option<usize> {
    ["en", "tr"].iter().position(|l| *l == lang)
}

fn added(
    m: &course::More,
    have: &mut std::collections::HashSet<String>,
    lang: &str,
    at: usize,
    known: bool,
) -> Vec<StudyWord> {
    m.words
        .iter()
        .filter(|p| have.insert(p[at].to_lowercase()))
        .map(|p| StudyWord {
            key: lang.into(),
            lang: lang.into(),
            word: p[at].clone(),
            meaning: if known {
                p[1 - at].clone()
            } else {
                String::new()
            },
            sure: known,
            ..Default::default()
        })
        .collect()
}

fn of_course(w: &course::Word, key: &str, lang: &str, native: &str) -> StudyWord {
    StudyWord {
        key: key.into(),
        lang: lang.into(),
        word: w.of(lang).into(),
        reading: w.reading(lang).into(),
        meaning: w.of(native).into(),
        pic: w.pic.clone(),
        sure: true,
    }
}

/// The course's topics with the words `more` adds (English ↔ Turkish).
pub fn topics(lang: &str, native: &str) -> Vec<Group> {
    let c = course::load();
    let at = side(lang);
    let known = at.is_some_and(|a| side(native) == Some(1 - a));
    let mut out = Vec::new();
    for u in &c.units {
        let mut words: Vec<StudyWord> = u
            .words
            .iter()
            .map(|w| of_course(w, lang, lang, native))
            .collect();
        let mut title = &u.title;
        if let (Some(a), Some(m)) = (at, c.more.iter().find(|m| m.id == u.id)) {
            title = &m.title;
            let mut have = words.iter().map(|w| w.word.to_lowercase()).collect();
            words.extend(added(m, &mut have, lang, a, known));
        }
        out.push(Group {
            id: format!("topic:{}", u.id),
            kind: Kind::Topic,
            title: title.clone(),
            words,
            pic: u.pic.clone(),
            ..Default::default()
        });
    }
    if let Some(a) = at {
        for m in &c.more {
            if c.units.iter().all(|u| u.id != m.id) {
                out.push(Group {
                    id: format!("topic:{}", m.id),
                    kind: Kind::Topic,
                    title: m.title.clone(),
                    words: added(m, &mut Default::default(), lang, a, known),
                    pic: m.pic.clone(),
                    ..Default::default()
                });
            }
        }
    }
    out
}

#[derive(Deserialize)]
struct RawList {
    id: String,
    lang: String,
    group: String,
    level: String,
    source: String,
    licence: String,
}

fn in_zip(name: &str) -> String {
    let zip = std::io::Cursor::new(include_bytes!("course/wordlists.zip").as_slice());
    let mut s = String::new();
    if let Ok(mut z) = zip::ZipArchive::new(zip) {
        if let Ok(mut f) = z.by_name(name) {
            let _ = f.read_to_string(&mut s);
        }
    }
    s
}

/// The word lists of `lang`.
pub fn lists(lang: &str, native: &str) -> Vec<Group> {
    static INDEX: OnceLock<Vec<RawList>> = OnceLock::new();
    let index =
        INDEX.get_or_init(|| serde_json::from_str(&in_zip("index.json")).unwrap_or_default());
    let c = course::load();
    let mut known = std::collections::HashMap::new();
    if c.has(lang) {
        for w in c.units.iter().flat_map(|u| &u.words) {
            known.insert(w.of(lang).to_lowercase(), w);
        }
    }
    index
        .iter()
        .filter(|m| m.lang == lang)
        .map(|m| Group {
            id: format!("list:{}", m.id),
            kind: Kind::List,
            title: m.level.clone(),
            words: in_zip(&format!("{}.tsv", m.id))
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| {
                    let mut p = l.split('\t').map(str::trim);
                    let word = p.next().unwrap_or("");
                    let reading = p.next().unwrap_or("");
                    let meaning = p.next().unwrap_or("");
                    let w = known.get(&word.to_lowercase());
                    StudyWord {
                        key: lang.into(),
                        lang: lang.into(),
                        word: word.into(),
                        reading: reading.into(),
                        meaning: match w {
                            Some(w) if meaning.is_empty() => w.of(native).into(),
                            _ => meaning.into(),
                        },
                        pic: w.map_or(String::new(), |w| w.pic.clone()),
                        sure: false,
                    }
                })
                .collect(),
            family: m.group.clone(),
            source: format!("{} · {}", m.source, m.licence),
            ..Default::default()
        })
        .collect()
}

/// A word kept under `key` as a word to be learnt.
pub fn word_of(key: &str, word: &str, native: &str) -> StudyWord {
    let lang = if key == "*" { "" } else { key };
    let c = course::load();
    if !lang.is_empty() && c.has(lang) {
        if let Some(w) = c
            .units
            .iter()
            .flat_map(|u| &u.words)
            .find(|w| w.of(lang) == word)
        {
            return of_course(w, key, lang, native);
        }
        if let Some(a) = side(lang).filter(|a| side(native) == Some(1 - a)) {
            if let Some(p) = c.more.iter().flat_map(|m| &m.words).find(|p| p[a] == word) {
                return StudyWord {
                    key: key.into(),
                    lang: lang.into(),
                    word: word.into(),
                    meaning: p[1 - a].clone(),
                    sure: true,
                    ..Default::default()
                };
            }
        }
    }
    StudyWord {
        key: key.into(),
        lang: lang.into(),
        word: word.into(),
        ..Default::default()
    }
}

/// (known: box 4 and up, on the way, not seen yet)
pub fn standing(p: &Progress, words: &[StudyWord]) -> (usize, usize, usize) {
    let (mut known, mut way) = (0, 0);
    for w in words {
        if let Some(c) = p.cards.get(&w.id()).filter(|c| c.s > 0) {
            if c.b >= 4 {
                known += 1;
            } else {
                way += 1;
            }
        }
    }
    (known, way, words.len() - known - way)
}

/// (key, word) missed most: in the first box again, or wrong more often than
/// right.
pub fn hard_words(p: &Progress, lang: &str) -> Vec<(String, String)> {
    let mut out: Vec<(f64, String, String)> = Vec::new();
    for (k, c) in &p.cards {
        let Some((key, word)) = k.split_once('|') else {
            continue;
        };
        if c.s == 0 || word.is_empty() || (key != lang && key != "*") {
            continue;
        }
        let part = c.r as f64 / c.s as f64;
        if c.b == 0 || (c.s > 2 && part < 0.5) {
            out.push((part, key.into(), word.into()));
        }
    }
    out.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| (&a.1, &a.2).cmp(&(&b.1, &b.2)))
    });
    out.into_iter().map(|x| (x.1, x.2)).collect()
}

/// (key, word) whose time has come, the longest waiting first.
pub fn due_words(p: &Progress, lang: &str, now: f64) -> Vec<(String, String)> {
    let mut out: Vec<(i64, String, String)> = p
        .cards
        .iter()
        .filter(|(_, c)| c.s > 0 && c.d as f64 <= now * 1000.0)
        .filter_map(|(k, c)| {
            let (key, word) = k.split_once('|')?;
            (!word.is_empty() && (key == lang || key == "*"))
                .then(|| (c.d, key.to_string(), word.to_string()))
        })
        .collect();
    out.sort();
    out.into_iter().map(|x| (x.1, x.2)).collect()
}

/// A word's last step is done: move it between the boxes, once. Practised
/// before its time it only moves when it was missed.
pub fn settle(p: &mut Progress, w: &StudyWord, slips: u32, now: f64) {
    let early = p
        .cards
        .get(&w.id())
        .is_some_and(|c| c.s > 0 && c.d as f64 > now * 1000.0);
    if slips > 0 || !early {
        p.taught(&w.key, &w.word, slips, now);
    }
}
