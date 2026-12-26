//! Sorun bildir (0.4.4): what a problem report says about this computer, and
//! the page it is sent from. No word looked up, no path and no dictionary
//! name is in it; the user sees the text before anything is sent. Same as the
//! Python edition's `dictz/core/report.py`.

use std::collections::BTreeMap;

/// Where reports go.
pub const ISSUES: &str = "https://github.com/kotan-tech/dictz/issues/new";

/// The text under the user's own words. `rows`: format and on/off of each
/// dictionary; `problems`: the kinds `dct doctor` found.
pub fn build(
    system: &str,
    language: &str,
    rows: &[(String, bool)],
    problems: &[&str],
    extra: &[String],
) -> String {
    let count = |it: &mut dyn Iterator<Item = &str>| {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for k in it {
            *m.entry(k.to_string()).or_default() += 1;
        }
        m
    };
    let mut out = format!(
        "- dictz {} (rust)\n- {system}\n- interface: {language}\n- dictionaries: {}, on: {}",
        env!("CARGO_PKG_VERSION"),
        rows.len(),
        rows.iter().filter(|r| r.1).count()
    );
    for (k, n) in count(&mut rows.iter().map(|r| r.0.as_str())) {
        out += &format!(", {k}: {n}");
    }
    out.push('\n');
    for x in extra {
        out += &format!("- {x}\n");
    }
    for (k, n) in count(&mut problems.iter().copied()) {
        out += &format!("- doctor: {k} × {n}\n");
    }
    out
}

/// The operating system's name, as far as it is easy to know.
pub fn system() -> String {
    let mut name = std::env::consts::OS.to_string();
    if let Ok(t) = std::fs::read_to_string("/etc/os-release") {
        if let Some(l) = t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")) {
            name = l.trim_matches('"').to_string();
        }
    }
    format!("{name} {}", std::env::consts::ARCH)
}

fn quote(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The new-issue page with the text filled in.
pub fn issue_url(title: &str, text: &str) -> String {
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    format!(
        "{ISSUES}?title={}&body={}",
        quote(&cut(title, 120)),
        quote(&cut(text, 3000))
    )
}
