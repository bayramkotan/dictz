//! Simplified ↔ traditional Chinese (0.4.4): 漢語 finds 汉语 and the other
//! way round, whichever writing a dictionary uses.
//!
//! The characters come from OpenCC (Apache 2.0): `chinese.txt`, first line
//! traditional-simplified pairs, second line groups "one simplified, then its
//! traditional ones" (发 → 發 髮). Same as the Python edition's
//! `dictz/core/chinese.py`.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Spellings tried for one word.
pub const MOST: usize = 8;

type Tables = (HashMap<char, char>, HashMap<char, Vec<char>>);

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut lines = include_str!("chinese.txt").lines();
        let pairs: Vec<char> = lines.next().unwrap_or("").chars().collect();
        let groups = lines.next().unwrap_or("").split(' ').filter_map(|g| {
            let mut c = g.chars();
            Some((c.next()?, c.collect()))
        });
        (
            pairs.chunks_exact(2).map(|p| (p[0], p[1])).collect(),
            groups.collect(),
        )
    })
}

/// `word` in simplified characters.
pub fn simplified(word: &str) -> String {
    let to = &tables().0;
    word.chars().map(|c| *to.get(&c).unwrap_or(&c)).collect()
}

/// Every traditional spelling, the usual one first, at most [`MOST`].
pub fn traditional(word: &str) -> Vec<String> {
    let to = &tables().1;
    let mut out = vec![String::new()];
    for c in word.chars() {
        let own = [c];
        let mut some: &[char] = to.get(&c).map_or(&own, |v| v);
        if out.len() * some.len() > MOST {
            some = &some[..1];
        }
        out = out
            .iter()
            .flat_map(|w| some.iter().map(move |x| format!("{w}{x}")))
            .collect();
    }
    out
}

/// `word` in the other writing; empty for a word without Chinese characters.
pub fn alternatives(word: &str) -> Vec<String> {
    let word = word.trim();
    if word.chars().count() > 40 || !word.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for w in std::iter::once(simplified(word)).chain(traditional(word)) {
        if w != word && !out.contains(&w) {
            out.push(w);
        }
    }
    out
}
