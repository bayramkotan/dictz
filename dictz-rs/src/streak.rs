//! The days in a row (0.4.5), the rules of `dictz/core/streak.py`: a day
//! counts when a lesson or a round of cards ends (five answers or more), or
//! after ten answers; a missed day is covered by a freeze, earned with every
//! seventh day of the row, two at most. `tests/data/streak.json` holds the
//! examples every edition is checked with.
//!
//! 0.4.6: a flame that grows, whole days (all of the day's tasks done), a
//! medal for every month, awards in steps, and a way back: a row of three
//! days or more that broke at most three days ago (savers aside) comes back
//! with 25 answers on the day of the return.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

/// Answers in a finished round.
pub const ROUND: u32 = 5;
/// Answers without one.
pub const ANSWERS: u32 = 10;
const EVERY: u32 = 7;
/// Savers kept at most.
pub const MOST: u32 = 2;
/// The rows that bring a badge.
pub const BADGES: [u32; 10] = [3, 7, 14, 30, 50, 100, 180, 365, 500, 1000];
/// The days that make the flame grow.
pub const FLAMES: [u32; 5] = [1, 7, 30, 100, 365];
/// Days in a month: bronze, silver, gold.
pub const MONTH: [u32; 3] = [10, 15, 20];
/// Answers that bring a lost row back.
pub const BACK: u32 = 25;
/// Days a lost row waits.
const GRACE: i64 = 3;
/// The awards and their goals.
pub const AWARDS: [(&str, &[u32]); 6] = [
    ("row", &BADGES),
    ("days", &[10, 25, 50, 100, 200, 365, 730]),
    ("words", &[10, 50, 100, 250, 500, 1000]),
    ("looked", &[5, 25, 50, 100, 250]),
    ("answers", &[100, 500, 1000, 2500, 5000, 10000]),
    ("whole", &[1, 5, 10, 25, 50, 100]),
];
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

/// How big the flame of a row is: 0 (none) to 5.
pub fn flame(days: u32) -> usize {
    FLAMES.iter().filter(|n| days >= **n).count()
}

/// (step reached, the last goal, the next one or 0) of an award.
pub fn steps(name: &str, value: u32) -> (usize, u32, u32) {
    let goals = AWARDS.iter().find(|a| a.0 == name).map_or(&[][..], |a| a.1);
    let n = goals.iter().filter(|g| value >= **g).count();
    let last = if n > 0 { goals[n - 1] } else { 0 };
    (n, last, goals.get(n).copied().unwrap_or(0))
}

/// What the awards are counted from, in the order of [`AWARDS`].
pub type Values = Vec<(&'static str, u32)>;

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
    /// Days of a lost row that came back.
    pub back: u32,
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
    /// All answers so far.
    pub answers: u32,
    /// All days so far.
    pub total: u32,
    /// The whole days (yyyy-mm-dd).
    pub whole: Vec<String>,
    /// How many whole days there were.
    pub wholes: u32,
    /// The row that can still come back.
    pub lost: u32,
    /// Its last day.
    pub lost_day: String,
    /// The steps already celebrated; `None`: a file from before the awards.
    pub known: Option<BTreeMap<String, u32>>,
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
            ..Default::default()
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
        let done: Vec<u32> = s
            .days
            .values()
            .filter(|n| **n > 0)
            .map(|n| *n as u32)
            .collect();
        s.answers = match m.get("answers") {
            Some(_) => num("answers"),
            None => done.iter().sum(),
        };
        s.total = match m.get("total") {
            Some(_) => num("total"),
            None => s.best.max(done.len() as u32),
        };
        s.whole = m["whole"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|d| number(d) > 0)
            .map(String::from)
            .collect();
        s.whole.sort();
        s.whole.dedup();
        s.wholes = num("wholes").max(s.whole.len() as u32);
        let day = m["lost_day"].as_str().unwrap_or("");
        if number(day) > 0 && num("lost") > 0 {
            s.lost = num("lost");
            s.lost_day = day.to_string();
        }
        s.known = m["known"].is_object().then(|| {
            pairs("known")
                .into_iter()
                .map(|(k, n)| (k, n.max(0) as u32))
                .collect()
        });
        s
    }

    /// For the progress file.
    pub fn write(&self) -> Map<String, Value> {
        let v = json!({
            "streak": self.streak, "best": self.best, "freezes": self.freezes,
            "done_day": self.done_day, "days": self.days, "did": self.did,
            "answers": self.answers, "total": self.total, "whole": self.whole, "wholes": self.wholes,
            "lost": self.lost, "lost_day": self.lost_day,
        });
        match v {
            Value::Object(mut m) => {
                if let Some(known) = &self.known {
                    m.insert("known".into(), json!(known));
                }
                m
            }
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

    /// The marks this row is between: (the last one, the next one); 0 = the
    /// start, or nothing more to come.
    pub fn goal(&self, today: i64) -> (u32, u32) {
        let n = self.now(today);
        let last = BADGES.into_iter().rfind(|b| *b <= n);
        let next = BADGES.into_iter().find(|b| *b > n);
        (last.unwrap_or(0), next.unwrap_or(0))
    }

    /// Days until the next saver (0 = the pocket is full).
    pub fn to_saver(&self, today: i64) -> u32 {
        if self.left(today) < MOST {
            EVERY - self.now(today) % EVERY
        } else {
            0
        }
    }

    /// (days done, whole days, medal 0 … 3) of a month.
    pub fn month(&self, year: i64, month: i64) -> (u32, u32, usize) {
        let head = format!("{year:04}-{month:02}-");
        let done = self
            .days
            .iter()
            .filter(|(d, n)| **n > 0 && d.starts_with(&head))
            .count() as u32;
        let whole = self.whole.iter().filter(|d| d.starts_with(&head)).count();
        let medal = MONTH.iter().filter(|n| done >= **n).count();
        (done, whole as u32, medal)
    }

    /// The answers of a week, Monday first; `back` weeks ago.
    pub fn week(&self, today: i64, back: i64) -> [u32; 7] {
        let first = today - (today - 1) % 7 - 7 * back;
        std::array::from_fn(|i| {
            let n = self.days.get(&iso(first + i as i64)).copied().unwrap_or(0);
            n.max(0) as u32
        })
    }

    /// The days of a broken row that can still come back today (0 = none).
    pub fn rescue(&self, today: i64) -> u32 {
        if self.done(today) {
            return self.lost;
        }
        let late = self.missed(today) - i64::from(self.freezes);
        if self.streak >= BADGES[0] && late > 0 && late <= GRACE {
            self.streak
        } else {
            0
        }
    }

    /// After an answer; `answers` = today's, this one included.
    pub fn answered(&mut self, today: i64, answers: u32) -> Option<Event> {
        self.answers += 1;
        if self.done(today) {
            self.days.insert(self.done_day.clone(), i64::from(answers));
            return self.come_back(today, answers);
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
        let kept = i64::from(answers.max(1));
        if today <= last {
            if last - today > 1 {
                // the clock was wrong: go on from the right day
                self.days.retain(|d, _| number(d) < today);
                self.done_day = iso(today);
                self.days.insert(self.done_day.clone(), kept);
                self.whole.retain(|d| number(d) < today);
                self.lost = 0;
                self.lost_day.clear();
            }
            return None;
        }
        let mut event = Event::default();
        self.lost = self.rescue(today);
        self.lost_day.clear();
        if self.alive(today) {
            event.saved = self.missed(today) as u32;
            for n in last + 1..today {
                self.days.insert(iso(n), -1);
            }
            self.freezes -= event.saved;
            self.streak += 1;
        } else {
            if self.lost > 0 {
                self.lost_day.clone_from(&self.done_day);
            }
            self.streak = 1;
        }
        self.total += 1;
        self.done_day = iso(today);
        self.days.insert(self.done_day.clone(), kept);
        self.days.retain(|d, _| number(d) > today - KEEP);
        self.whole.retain(|d| number(d) > today - KEEP);
        self.come_back(today, answers)
            .or_else(|| Some(self.reached(event)))
    }

    fn reached(&mut self, mut event: Event) -> Event {
        event.streak = self.streak;
        if self.streak.is_multiple_of(EVERY) && self.freezes < MOST {
            self.freezes += 1;
            event.freeze = true;
        }
        if self.streak > self.best {
            let new = |b: &u32| self.best < *b && *b <= self.streak;
            event.badge = BADGES.into_iter().rfind(new).unwrap_or(0);
            self.best = self.streak;
        }
        event
    }

    /// Enough answers on the day of the return: the lost row goes on.
    fn come_back(&mut self, today: i64, answers: u32) -> Option<Event> {
        if self.lost == 0 || answers < BACK {
            return None;
        }
        let event = Event {
            back: self.lost,
            ..Default::default()
        };
        for n in number(&self.lost_day) + 1..today {
            self.days.insert(iso(n), -1);
        }
        self.streak = self.lost + 1;
        self.lost = 0;
        self.lost_day.clear();
        Some(self.reached(event))
    }

    /// Is today whole (every task done)? True once, when it has become so.
    pub fn fill(&mut self, today: i64, due: usize, looked: usize) -> bool {
        if !self.done(today) || self.whole.contains(&self.done_day) {
            return false;
        }
        if self.tasks(due, looked).iter().any(|(_, k, of)| k < of) {
            return false;
        }
        self.whole.push(self.done_day.clone());
        self.wholes += 1;
        true
    }

    /// What the awards are counted from.
    pub fn values(&self, words: u32, looked: u32) -> Values {
        vec![
            ("row", self.best),
            ("days", self.total),
            ("words", words),
            ("looked", looked),
            ("answers", self.answers),
            ("whole", self.wholes),
        ]
    }

    /// The awards that have just gone up: (name, the goal reached), once. A
    /// row older than the awards gets them without a celebration.
    pub fn news(&mut self, values: &Values) -> Vec<(&'static str, u32)> {
        let now = |k: &str, v: u32| steps(k, v).0 as u32;
        let old = match self.known.take() {
            Some(known) => known,
            None if self.total <= 1 => BTreeMap::new(),
            None => values
                .iter()
                .map(|(k, v)| (k.to_string(), now(k, *v)))
                .collect(),
        };
        let before = |k: &str| old.get(k).copied().unwrap_or(0);
        self.known = Some(
            values
                .iter()
                .map(|(k, v)| (k.to_string(), now(k, *v).max(before(k))))
                .collect(),
        );
        values
            .iter()
            .filter(|(k, v)| now(k, *v) > before(k))
            .map(|(k, v)| (*k, steps(k, *v).1))
            .collect()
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
                if step[0] == "f" {
                    s.did = BTreeMap::from([("lesson".to_string(), n)]);
                    assert_eq!(json!(s.fill(day, 0, 0)), step[3], "{name} {step}");
                    continue;
                }
                if step[0] == "n" {
                    let news = s.news(&s.values(n, n / 9));
                    assert_eq!(json!(news), step[3], "{name} {step}");
                    continue;
                }
                let e = match step[0].as_str() {
                    Some("a") => s.answered(day, n),
                    _ => s.round_over(day, n),
                };
                let e = e.map_or(Value::Null, |e| {
                    json!([e.streak, e.badge, u32::from(e.freeze), e.saved, e.back])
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
            let (y, m, _) = civil(look);
            assert_eq!(
                json!([
                    s.goal(look),
                    s.to_saver(look),
                    flame(s.now(look)),
                    s.month(y, m),
                    [s.week(look, 0), s.week(look, 1)],
                    s.rescue(look)
                ]),
                json!([
                    c["goal"],
                    c["saver"],
                    c["flame"],
                    c["month"],
                    c["weeks"],
                    c["rescue"]
                ]),
                "{name}"
            );
            let awards: Vec<Value> = s
                .values(60, 7)
                .iter()
                .map(|(k, v)| {
                    let (n, last, next) = steps(k, *v);
                    json!([k, v, n, last, next])
                })
                .collect();
            assert_eq!(json!(awards), c["awards"], "{name}");
            assert_eq!(Value::Object(s.write()), c["write"], "{name}");
        }
    }
}
