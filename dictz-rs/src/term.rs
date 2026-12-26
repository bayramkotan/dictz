//! Text in a terminal (0.4.5): how wide it is, where it breaks, its colours.
//! The same as `dictz/core/term.py` (`term_golden.json`).

use std::sync::OnceLock;

use regex::Regex;

/// (text, style) pieces of a line.
pub type Span = (String, &'static str);
/// Pieces of one line.
pub type Line = Vec<Span>;

/// Signs that take no room: combining marks, joiners, direction marks.
const ZERO: &[(u32, u32)] = &[
    (0x300, 0x36F),
    (0x483, 0x489),
    (0x591, 0x5BD),
    (0x5BF, 0x5BF),
    (0x5C1, 0x5C2),
    (0x5C4, 0x5C5),
    (0x610, 0x61A),
    (0x64B, 0x65F),
    (0x670, 0x670),
    (0x6D6, 0x6DC),
    (0x6DF, 0x6E4),
    (0x6E7, 0x6E8),
    (0x6EA, 0x6ED),
    (0x93C, 0x93C),
    (0x941, 0x948),
    (0x94D, 0x94D),
    (0xE31, 0xE31),
    (0xE34, 0xE3A),
    (0xE47, 0xE4E),
    (0x1AB0, 0x1AFF),
    (0x1DC0, 0x1DFF),
    (0x200B, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0x20D0, 0x20F0),
    (0xFE00, 0xFE0F),
    (0xFE20, 0xFE2F),
    (0xFEFF, 0xFEFF),
    (0x1F3FB, 0x1F3FF),
    (0xE0100, 0xE01EF),
];
/// Signs that take two places: East Asian and emoji.
const WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F),
    (0x2E80, 0x303E),
    (0x3041, 0x33FF),
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xA000, 0xA4CF),
    (0xAC00, 0xD7A3),
    (0xF900, 0xFAFF),
    (0xFE30, 0xFE4F),
    (0xFF00, 0xFF60),
    (0xFFE0, 0xFFE6),
    (0x1F300, 0x1F64F),
    (0x1F680, 0x1F6FF),
    (0x1F900, 0x1F9FF),
    (0x20000, 0x3FFFD),
];

fn code(style: &str) -> &'static str {
    match style {
        "b" => "1",
        "dim" => "2",
        "head" | "num" => "1;38;5;75",
        "word" | "key" => "1;38;5;215",
        "pos" | "ok" => "38;5;114",
        "ipa" => "38;5;80",
        "ex" => "38;5;247",
        "sel" => "48;5;24;38;5;231;1",
        "bar" => "38;5;240",
        "err" => "1;38;5;203",
        "star" => "38;5;220",
        _ => "",
    }
}

/// Short names of parts of speech at the head of an article or a sense.
const POS: &[&str] = &[
    "n",
    "v",
    "vt",
    "vi",
    "adj",
    "adv",
    "prep",
    "conj",
    "pron",
    "interj",
    "det",
    "num",
    "aux",
    "art",
    "phr",
    "abbr",
    "pl",
    "sing",
    "is",
    "f",
    "sf",
    "zf",
    "zm",
    "ünl",
    "bağ",
    "ed",
    "m",
    "nt",
    "s",
    "subst",
    "a",
    "noun",
    "verb",
    "adjective",
    "adverb",
    "preposition",
    "conjunction",
    "pronoun",
    "interjection",
];

fn ipa() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:/[^/\s][^/]{0,60}/|\[[^\]\s][^\]]{0,60}\])").unwrap())
}

fn num() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:\d{1,2}[.)]|[a-z]\)|[IVX]{1,4}\.) ").unwrap())
}

fn letters() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[\p{L}\p{M}]+").unwrap())
}

/// A letter or a mark on one (Hindi vowel signs, Arabic points).
pub fn is_letter(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_alphabetic();
    }
    letters().is_match(ch.encode_utf8(&mut [0; 4]))
}

fn within(c: u32, table: &[(u32, u32)]) -> bool {
    table.iter().any(|(a, b)| (*a..=*b).contains(&c))
}

/// Places a character takes: 0, 1 or 2.
pub fn char_width(ch: char) -> usize {
    let c = ch as u32;
    if c < 0x300 {
        return usize::from(c >= 32 && !(0x7F..0xA0).contains(&c));
    }
    if within(c, ZERO) {
        0
    } else if within(c, WIDE) {
        2
    } else {
        1
    }
}

/// Places a text takes.
pub fn width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// At most `room` places; … when something is left out.
pub fn cut(text: &str, room: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if (c as u32) >= 32 { c } else { ' ' })
        .collect();
    if width(&text) <= room {
        return text;
    }
    if room == 0 {
        return String::new();
    }
    let (mut out, mut used) = (String::new(), 0);
    for ch in text.chars() {
        let w = char_width(ch);
        if used + w > room - 1 {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// Exactly `room` places.
pub fn pad(text: &str, room: usize) -> String {
    let mut text = cut(text, room);
    let left = room - width(&text);
    text.push_str(&" ".repeat(left));
    text
}

/// Places a line takes.
pub fn line_width(line: &[Span]) -> usize {
    line.iter().map(|(t, _)| width(t)).sum()
}

/// A line of exactly `room` places.
pub fn fit(line: &[Span], room: usize) -> Line {
    let mut out: Line = Vec::new();
    let mut left = room;
    for (text, st) in line {
        if left == 0 {
            break;
        }
        let part = cut(text, left);
        left -= width(&part);
        let whole = part == *text;
        out.push((part, st));
        if !whole {
            break;
        }
    }
    if left > 0 {
        out.push((" ".repeat(left), ""));
    }
    out
}

fn joined(line: Line) -> Line {
    let mut out: Line = Vec::new();
    for (text, st) in line {
        match out.last_mut() {
            Some(last) if last.1 == st => last.0.push_str(&text),
            _ => out.push((text, st)),
        }
    }
    out
}

fn pieces(line: &[Span]) -> Line {
    let mut out: Line = Vec::new();
    for (text, st) in line {
        let mut cur = String::new();
        for ch in text.chars() {
            if !cur.is_empty() && cur.ends_with(' ') != (ch == ' ') {
                out.push((std::mem::take(&mut cur), st));
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            out.push((cur, st));
        }
    }
    out
}

/// Break at spaces; the following lines start `hang` places in.
pub fn wrap(line: &[Span], room: usize, hang: usize) -> Vec<Line> {
    let room = room.max(8);
    let hang = hang.min(room / 2);
    let fresh = || -> Line {
        if hang > 0 {
            vec![(" ".repeat(hang), "")]
        } else {
            Vec::new()
        }
    };
    let mut out: Vec<Line> = Vec::new();
    let mut cur: Line = Vec::new();
    let mut used = 0;
    for (mut text, st) in pieces(line) {
        let mut w = width(&text);
        if used + w > room {
            if text.starts_with(' ') {
                out.push(std::mem::replace(&mut cur, fresh()));
                used = hang;
                continue;
            }
            if used > hang {
                if cur.len() > 1 && cur.last().is_some_and(|l| l.0.trim_matches(' ').is_empty()) {
                    cur.pop();
                }
                out.push(std::mem::replace(&mut cur, fresh()));
                used = hang;
            }
            // a word longer than the line (or Chinese, without spaces)
            while used + w > room {
                let mut head = String::new();
                for ch in text.chars() {
                    if used + width(&head) + char_width(ch) > room {
                        break;
                    }
                    head.push(ch);
                }
                if head.is_empty() {
                    break;
                }
                text = text[head.len()..].to_string();
                let mut full = std::mem::replace(&mut cur, fresh());
                full.push((head, st));
                out.push(full);
                used = hang;
                w = width(&text);
            }
            if text.is_empty() {
                continue;
            }
        } else if used == hang
            && hang > 0
            && text.starts_with(' ')
            && !out.is_empty()
            && cur.len() <= 1
        {
            continue; // no space at the head of a continued line
        }
        cur.push((text, st));
        used += w;
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out.into_iter().map(joined).collect()
}

/// One line of an article: sense number, pronunciation, part of speech,
/// example in their colours.
pub fn dress(text: &str) -> Line {
    let body = text.trim_start_matches(' ');
    let lead = text.len() - body.len();
    let number = num().find(body).map(|m| m.end());
    if lead >= 4 && number.is_none() {
        return vec![(text.to_string(), "ex")];
    }
    let mut out: Line = Vec::new();
    if lead > 0 {
        out.push((" ".repeat(lead), ""));
    }
    let mut pos = 0;
    if let Some(end) = number {
        out.push((body[..end].to_string(), "num"));
        pos = end;
    }
    let mut fresh = true; // in the head of the line a short word names the part of speech
    while pos < body.len() {
        let rest = &body[pos..];
        if let Some(m) = ipa().find(rest) {
            out.push((m.as_str().to_string(), "ipa"));
            pos += m.end();
            continue;
        }
        if let Some(m) = letters().find(rest) {
            let mut end = m.end();
            if rest[end..].starts_with('.') {
                end += 1;
            }
            let w = &rest[..end];
            let name = w.trim_end_matches('.').to_lowercase();
            if fresh && POS.contains(&name.as_str()) && (w.ends_with('.') || w.chars().count() > 3)
            {
                out.push((w.to_string(), "pos"));
            } else {
                fresh = false;
                out.push((w.to_string(), ""));
            }
            pos += end;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        out.push((ch.to_string(), ""));
        pos += ch.len_utf8();
    }
    joined(out)
}

/// `[♪ https://…/very/long.mp3]` → `♪`: a terminal cannot play the link.
pub fn short_sounds(text: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[♪ [^\]\n]*\]\x{1F50A}?").unwrap())
        .replace_all(text, "♪")
        .into_owned()
}

/// An article for `room` places: the headword once, everything wrapped.
pub fn article(headword: &str, text: &str, room: usize) -> Vec<Line> {
    let indent = 2;
    let mut out: Vec<Line> = Vec::new();
    let text = short_sounds(text);
    let mut lines: Vec<&str> = text.split('\n').collect();
    let mut first: Line = vec![(headword.to_string(), "word")];
    if !headword.is_empty()
        && lines[0]
            .to_lowercase()
            .starts_with(&headword.to_lowercase())
    {
        let rest: String = lines[0].chars().skip(headword.chars().count()).collect();
        if !rest
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || "'’-".contains(c))
        {
            let body = dress(rest.trim_start_matches(' '));
            if !body.is_empty() {
                first.push(("  ".into(), ""));
                first.extend(body);
            }
            lines.remove(0);
        }
    }
    out.extend(wrap(&first, room, indent));
    for ln in lines {
        if ln.trim().is_empty() {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(Vec::new());
            }
            continue;
        }
        let body = ln.trim_start_matches(' ');
        let lead = ln.len() - body.len();
        let hang = indent + lead + num().find(body).map_or(0, |m| width(m.as_str()));
        let mut spans: Line = vec![(" ".repeat(indent), "")];
        spans.extend(dress(ln));
        out.extend(wrap(&spans, room, hang));
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

/// The line with escape codes for its colours (`color` off: without).
pub fn paint(line: &[Span], color: bool) -> String {
    if !color {
        let all: String = line.iter().map(|(t, _)| t.as_str()).collect();
        return all.trim_end().to_string();
    }
    line.iter()
        .map(|(t, st)| match code(st) {
            "" => t.clone(),
            c => format!("\x1b[{c}m{t}\x1b[0m"),
        })
        .collect()
}
