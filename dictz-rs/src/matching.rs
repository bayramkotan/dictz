//! Looser ways to find a headword, like GoldenDict's: ignore punctuation and
//! whitespace ("ice-cream" finds "ice cream" and "icecream"), and wildcards
//! (`*` = any run of letters, `?` = one letter) in the search box.
//!
//! Mirrors `dictz/core/matching.py`: the same punctuation set and the same
//! matcher, so both editions find the same words.

/// Punctuation and symbols left out of a "loose" key (whitespace is left out too).
pub const PUNCTUATION: &str = concat!(
    "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
    "¡¿«»‹›“”„‟‘’‚‛′″·•…‐‑‒–—―§¶†‡°",
    "、。，．・：；！？「」『』（）【】《》〈〉〔〕［］｛｝〜～",
    "،؛؟٪۔",
    "־׳״",
);

/// `s` lower-cased without whitespace and punctuation.
pub fn loose_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !PUNCTUATION.contains(*c))
        .collect()
}

/// `/pattern/` typed in the search box is a regular expression (0.4.3).
pub fn regex_of(s: &str) -> Option<&str> {
    let s = s.trim();
    if s.chars().count() > 2 {
        s.strip_prefix('/').and_then(|r| r.strip_suffix('/'))
    } else {
        None
    }
}

/// Headwords in which `pattern` is found, without regard to case, in
/// candidate order. An unfinished or wrong pattern matches nothing.
pub fn regex_matches(pattern: &str, words: &[String], limit: usize) -> Vec<String> {
    let Ok(rx) = regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
    else {
        return Vec::new();
    };
    words
        .iter()
        .filter(|w| rx.is_match(w))
        .take(limit)
        .cloned()
        .collect()
}

/// The text has `*` or `?`.
pub fn has_wildcard(s: &str) -> bool {
    s.contains('*') || s.contains('?')
}

/// `pattern` (`*`, `?`) matches all of `word`; both already lower-cased.
pub fn wildcard_match(pattern: &str, word: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let w: Vec<char> = word.chars().collect();
    let (mut pi, mut wi) = (0usize, 0usize);
    let (mut star, mut mark): (Option<usize>, usize) = (None, 0);
    while wi < w.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == w[wi]) {
            pi += 1;
            wi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = wi;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            wi = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Headwords matching `pattern` (case-insensitive), in candidate order.
pub fn wildcard_matches(
    pattern: &str,
    words: &[String],
    lowered: &[String],
    limit: usize,
) -> Vec<String> {
    let pat = pattern.trim().to_lowercase();
    let only_stars = pat.trim_matches(|c| c == '*' || c == '?').is_empty()
        && pat.contains('*')
        && !pat.contains('?');
    if pat.is_empty() || only_stars {
        return Vec::new(); // "*" alone would list the whole dictionary
    }
    let mut out = Vec::new();
    for (w, low) in words.iter().zip(lowered) {
        if wildcard_match(&pat, low) {
            out.push(w.clone());
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

/// Headwords equal to `word` once case, whitespace and punctuation are
/// ignored (the word itself left out), in candidate order.
pub fn loose_matches(word: &str, words: &[String], limit: usize) -> Vec<String> {
    let key = loose_key(word);
    if key.is_empty() {
        return Vec::new();
    }
    let klen = key.chars().count();
    let mut out = Vec::new();
    for w in words {
        if w != word && w.chars().count() >= klen && loose_key(w) == key {
            out.push(w.clone());
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose() {
        assert_eq!(loose_key("Ice-Cream"), "icecream");
        assert_eq!(loose_key(" o’clock "), "oclock");
        let words: Vec<String> = ["ice cream", "icecream", "ice-cream", "ices"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            loose_matches("ice-cream", &words, 10),
            vec!["ice cream", "icecream"]
        );
    }

    #[test]
    fn wildcard() {
        assert!(wildcard_match("ab*", "abc"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(wildcard_match("*ing", "going"));
        assert!(!wildcard_match("a?c", "abbc"));
        assert!(wildcard_match("a*b*c", "axxbyyc"));
        let words: Vec<String> = ["Apple", "apply", "maple"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
        assert_eq!(
            wildcard_matches("APPL?", &words, &low, 10),
            vec!["Apple", "apply"]
        );
        assert!(wildcard_matches("*", &words, &low, 10).is_empty());
    }
}
