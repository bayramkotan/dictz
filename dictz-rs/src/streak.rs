//! The days in a row (0.4.5), the rules of `dictz/core/streak.py`: a day
//! counts when a lesson or a round of cards ends (five answers or more), or
//! after ten answers; a missed day is covered by a freeze, earned with every
//! seventh day of the row, two at most. `tests/data/streak.json` holds the
//! examples every edition is checked with.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

/// Answers in a finished round.
pub const ROUND: u32 = 5;
/// Answers without one.
pub const ANSWERS: u32 = 10;
const EVERY: u32 = 7;
const MOST: u32 = 2;
/// The rows that bring a badge.
pub const BADGES: [u32; 5] = [3, 7, 30, 100, 365];
const KEEP: i64 = 400;
/// Today's tasks and how many answers (or lessons) each one takes.
pub const TASKS: [(&str, u32); 3] = [("review", 5), ("looked", 3), ("lesson", 1)];

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + i64::from(leap(y)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn before_year(y: i64) -> i64 {
    let y = y - 1;
    y * 365 + y / 4 - y / 100 + y / 400
}

/// yyyy-mm-dd as a day number (1 = the first day of the year 1; 0 = not a day).
pub fn number(day: &str) -> i64 {
    let b = day.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return 0;
    }
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return 0;
    }
    let part = |r: std::ops::Range<usize>| day[r].parse::<i64>().unwrap_or(0);
    let (y, m, d) = (part(0..4), part(5..7), part(8..10));
    if y < 1 || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
        return 0;
    }
    before_year(y) + (1..m).map(|k| month_days(y, k)).sum::<i64>() + d
}

/// A day number as (year, month, day).
pub fn civil(n: i64) -> (i64, i64, i64) {
    let mut y = (n - 1).max(0) * 400 / 146_097 + 1;
    while before_year(y + 1) < n {
        y += 1;
    }
    while y > 1 && before_year(y) >= n {
        y -= 1;
    }
    let mut d = n - before_year(y);
    let mut m = 1;
    while m < 12 && d > month_days(y, m) {
        d -= month_days(y, m);
        m += 1;
    }
    (y, m, d)
}

/// A day number as yyyy-mm-dd.
pub fn iso(n: i64) -> String {
    let (y, m, d) = civil(n);
    format!("{y:04}-{m:02}-{d:02}")
}

/// What a day that was just done brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Event {
    /// The row with this day.
    pub streak: u32,
    /// 3, 7, 30 … when it was reached for the first time.
    pub badge: u32,
    /// A freeze was earned.
    pub freeze: bool,
    /// Days covered by freezes.
    pub saved: u32,
}

/// The row, its freezes and its calendar.
#[derive(Debug, Clone, Default)]
pub struct Streak {
    /// Days in a row up to `done_day`.
    pub streak: u32,
    /// The longest row.
    pub best: u32,
    /// Freezes kept.
    pub freezes: u32,
    /// The last day that counts (yyyy-mm-dd).
    pub done_day: String,
    /// Day → answers, -1 = covered by a freeze.
    pub days: BTreeMap<String, i64>,
    /// What of today's tasks is done.
    pub did: BTreeMap<String, u32>,
}

impl Streak {
    /// From a progress file; an older one has only `streak` and `last_day`.
    pub fn read(m: &Value) -> Self {
        let num = |k: &str| m[k].as_f64().unwrap_or(0.0).max(0.0) as u32;
        let empty = Map::new();
        let pairs = |k: &str| -> Vec<(String, i64)> {
            m[k].as_object()
                .unwrap_or(&empty)
                .iter()
                .filter_map(|(d, n)| n.as_f64().map(|n| (d.clone(), n as i64)))
                .collect()
        };
        let mut s = Streak {
            streak: num("streak"),
            best: num("best"),
            freezes: num("freezes").min(MOST),
            done_day: m["done_day"].as_str().unwrap_or("").to_string(),
            days: pairs("days").into_iter().collect(),
            did: pairs("did")
                .into_iter()
                .map(|(k, n)| (k, n.max(0) as u32))
                .collect(),
        };
        let last = number(m["last_day"].as_str().unwrap_or(""));
        if number(&s.done_day) == 0 {
            s.done_day.clear();
            if s.streak > 0 && last > 0 {
                s.done_day = iso(last);
                s.days = (0..i64::from(s.streak).min(KEEP))
                    .map(|i| (iso(last - i), 1))
                    .collect();
                s.freezes = (s.streak / EVERY).min(MOST);
            } else {
                s.streak = 0;
            }
        }
        s.best = s.best.max(s.streak);
        s
    }

    /// For the progress file.
    pub fn write(&self) -> Map<String, Value> {
        let v = json!({
            "streak": self.streak, "best": self.best, "freezes": self.freezes,
            "done_day": self.done_day, "days": self.days, "did": self.did,
        });
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    /// Whole days without a lesson since the last one that counts.
    pub fn missed(&self, today: i64) -> i64 {
        if self.done_day.is_empty() {
            0
        } else {
            (today - number(&self.done_day) - 1).max(0)
        }
    }

    /// Is the row unbroken?
    pub fn alive(&self, today: i64) -> bool {
        self.streak > 0 && self.missed(today) <= i64::from(self.freezes)
    }

    /// The days in a row, 0 when the row is broken.
    pub fn now(&self, today: i64) -> u32 {
        if self.alive(today) {
            self.streak
        } else {
            0
        }
    }

    /// The freezes left; the days missed so far are taken off.
    pub fn left(&self, today: i64) -> u32 {
        if self.alive(today) {
            self.freezes - self.missed(today) as u32
        } else {
            self.freezes
        }
    }

    /// Does today count already?
    pub fn done(&self, today: i64) -> bool {
        !self.done_day.is_empty() && iso(today) == self.done_day
    }

    /// A square of the calendar: answers of the day, -1 = covered, 0 = nothing.
    pub fn day(&self, n: i64, today: i64) -> i64 {
        let kept = self.days.get(&iso(n)).copied().unwrap_or(0);
        if kept == 0 && self.alive(today) && number(&self.done_day) < n && n < today {
            -1
        } else {
            kept
        }
    }

    /// The badge to aim for (0 = all are there).
    pub fn next_badge(&self) -> u32 {
        BADGES.into_iter().find(|b| *b > self.best).unwrap_or(0)
    }

    /// After an answer; `answers` = today's, this one included.
    pub fn answered(&mut self, today: i64, answers: u32) -> Option<Event> {
        if self.done(today) {
            self.days.insert(self.done_day.clone(), i64::from(answers));
            return None;
        }
        (answers >= ANSWERS)
            .then(|| self.mark(today, answers))
            .flatten()
    }

    /// A lesson or a round of cards has ended.
    pub fn round_over(&mut self, today: i64, answers: u32) -> Option<Event> {
        (answers >= ROUND)
            .then(|| self.mark(today, answers))
            .flatten()
    }

    fn mark(&mut self, today: i64, answers: u32) -> Option<Event> {
        let last = number(&self.done_day);
        let answers = i64::from(answers.max(1));
        if today <= last {
            if last - today > 1 {
                // the clock was wrong: go on from the right day
                self.days.retain(|d, _| number(d) < today);
                self.done_day = iso(today);
                self.days.insert(self.done_day.clone(), answers);
            }
            return None;
        }
        let mut event = Event::default();
        if self.alive(today) {
            event.saved = self.missed(today) as u32;
            for n in last + 1..today {
                self.days.insert(iso(n), -1);
            }
            self.freezes -= event.saved;
            self.streak += 1;
        } else {
            self.streak = 1;
        }
        event.streak = self.streak;
        self.done_day = iso(today);
        self.days.insert(self.done_day.clone(), answers);
        self.days.retain(|d, _| number(d) > today - KEEP);
        if self.streak.is_multiple_of(EVERY) && self.freezes < MOST {
            self.freezes += 1;
            event.freeze = true;
        }
        if self.streak > self.best {
            self.best = self.streak;
            if BADGES.contains(&self.streak) {
                event.badge = self.streak;
            }
        }
        Some(event)
    }

    /// (task, done, of) for today: old words, words looked up, a lesson.
    /// `due` / `looked`: the words still waiting; a task without words is
    /// left out.
    pub fn tasks(&self, due: usize, looked: usize) -> Vec<(&'static str, u32, u32)> {
        TASKS
            .iter()
            .filter_map(|(name, most)| {
                let got = self.did.get(*name).copied().unwrap_or(0);
                let of = match *name {
                    "lesson" => *most,
                    "review" => (got + due as u32).min(*most),
                    _ => (got + looked as u32).min(*most),
                };
                (of > 0).then_some((*name, got.min(of), of))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_numbers() {
        for (s, n) in [
            ("0001-01-01", 1),
            ("2000-02-29", 730_179),
            ("2026-12-29", 739_979),
        ] {
            assert_eq!((number(s), iso(n).as_str()), (n, s));
        }
        for n in (1..800_000).step_by(17) {
            assert_eq!(number(&iso(n)), n);
        }
        for s in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "+026-01-01",
            "20é6-01-0",
        ] {
            assert_eq!(number(s), 0, "{s}");
        }
    }

    #[test]
    fn the_same_as_the_python_edition() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/streak.json");
        let Ok(text) = std::fs::read_to_string(path) else {
            return; // the crate alone
        };
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() > 20);
        for c in cases {
            let name = &c["name"];
            let mut s = Streak::read(&c["file"]);
            for step in c["steps"].as_array().unwrap() {
                let day = number(step[1].as_str().unwrap());
                let n = step[2].as_u64().unwrap() as u32;
                let e = match step[0].as_str() {
                    Some("a") => s.answered(day, n),
                    _ => s.round_over(day, n),
                };
                let e = e.map_or(Value::Null, |e| {
                    json!([e.streak, e.badge, u32::from(e.freeze), e.saved])
                });
                assert_eq!(e, step[3], "{name} {step}");
            }
            let look = number(c["look"].as_str().unwrap());
            let squares: Vec<i64> = (0..14).map(|i| s.day(look - 13 + i, look)).collect();
            assert_eq!(json!(squares), c["squares"], "{name}");
            assert_eq!(
                json!([s.now(look), s.left(look), s.done(look), s.next_badge()]),
                json!([c["now"], c["left"], c["done"], c["next"]]),
                "{name}"
            );
            assert_eq!(Value::Object(s.write()), c["write"], "{name}");
        }
    }
}
