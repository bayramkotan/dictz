//! Plain-text articles made readable (0.3.1; first in dictz-mobile 0.3.0 /
//! 0.3.2): a dictionary that has no HTML gets its pronunciations, parts of
//! speech, sense numbers, labels, examples and remarks marked with the
//! `dz-*` classes the dictz-data dictionaries use, so both desktop editions
//! (and the phone) colour them like the rest. Same output as
//! `dictz/core/prettytext.py`.

/// Grammar abbreviations a plain-text dictionary writes as words of their own.
const ABBREVIATIONS: &[&str] = &[
    "n", "v", "vt", "vi", "adj", "adv", "prep", "conj", "pron", "interj", "int", "num", "art",
    "aux", "pl", "sing", "sg", "abbr", "attr", "pred", "phr", "esp", "usu", "fig", "colloq", "inf",
    "obs", "arch", "dial", "tech", "med", "bot", "zool", "chem", "phys", "math", "mus", "law",
    "mil", "naut", "isim", "sıfat", "fiil", "zarf", "edat", "bağlaç", "zamir", "ünlem", "mec",
    "esk", "hlk", "argo", "subst", "adjektiv", "verb", "adverb", "präp", "konj", "nm", "nf", "vtr",
    "vpr", "loc",
];

/// Letters that only IPA uses: a `/…/` or `[…]` holding one is a pronunciation.
const IPA_CHARS: &str = "ˈˌːˑəɚɝɪʊʃʒθðŋɑɒɔæɛɜʌɐɹɾɻʔɡχɣβɲʎʁøœɯɨʉɘɵɤʏʝçɕʑʂʐɳɭʋɰʕħɦ";

/// A plain-text article as HTML with its parts marked (0.3.0 on the phone, "tek renk" no
/// more): `/haʊs/` and `[haʊs]` → `dz-ipa` (a pill in the app), `<n>` /
/// `<adj>` → `dz-pos`, a sense number at the start of a line → `dz-num`,
/// `Syn:` / `See also:` → `dz-lab`, a line starting with "e.g." or a quote →
/// `dz-ex`. Everything else is escaped as before.
pub fn pretty_text(defi: &str) -> String {
    let esc = |t: &str| crate::text::xml_escape(t);
    let mut out: Vec<String> = Vec::new();
    for line in defi.split('\n') {
        let mut html = String::new();
        let cs: Vec<char> = line.chars().collect();
        let mut i = 0;
        // a sense number: "1.", "2)", "a)", "IV."
        let lead = cs.iter().take_while(|c| c.is_whitespace()).count();
        let mut j = lead;
        while j < cs.len()
            && j - lead < 4
            && (cs[j].is_ascii_digit() || (j == lead && cs[j].is_ascii_lowercase()))
        {
            j += 1;
        }
        if j > lead
            && j < cs.len()
            && (cs[j] == '.' || cs[j] == ')')
            && cs.get(j + 1).is_some_and(|c| c.is_whitespace())
        {
            let n: String = cs[lead..=j].iter().collect();
            html.push_str(&esc(&cs[..lead].iter().collect::<String>()));
            html.push_str(&format!("<b class=\"dz-num\">{}</b>", esc(&n)));
            i = j + 1;
        }
        let rest: String = cs[i..].iter().collect();
        let low = rest.trim_start().to_lowercase();
        for lab in ["syn:", "ant:", "see also:", "see:", "cf.", "syn.", "ant."] {
            if low.starts_with(lab) {
                let at = rest.len() - rest.trim_start().len();
                let n = at + lab.len();
                html.push_str(&esc(&rest[..at]));
                html.push_str(&format!("<b class=\"dz-lab\">{}</b>", esc(&rest[at..n])));
                i += rest[..n].chars().count();
                break;
            }
        }
        let example = [
            "e.g.",
            "eg.",
            "ex.",
            "ex:",
            "example:",
            "örnek:",
            "beispiel:",
            "z.b.",
            "\u{201c}",
            "\"",
            "\u{00ab}",
        ]
        .iter()
        .any(|m| low.starts_with(m));
        while i < cs.len() {
            let c = cs[i];
            let at_word = i == 0 || cs[i - 1].is_whitespace() || ";:,(".contains(cs[i - 1]);
            // "2)" / "3." inside a line (after a space or ";")
            if at_word && c.is_ascii_digit() {
                let mut k = i;
                while k < cs.len() && k - i < 2 && cs[k].is_ascii_digit() {
                    k += 1;
                }
                if k < cs.len()
                    && (cs[k] == ')' || cs[k] == '.')
                    && cs.get(k + 1).is_some_and(|x| x.is_whitespace())
                    && i > 0
                {
                    let n: String = cs[i..=k].iter().collect();
                    html.push_str(&format!("<b class=\"dz-num\">{}</b>", esc(&n)));
                    i = k + 1;
                    continue;
                }
            }
            // n. / adj. / vt. … as a word of its own
            if at_word && c.is_alphabetic() {
                let mut k = i;
                while k < cs.len() && k - i < 7 && cs[k].is_alphabetic() {
                    k += 1;
                }
                if k < cs.len()
                    && cs[k] == '.'
                    && cs
                        .get(k + 1)
                        .is_none_or(|x| x.is_whitespace() || ",;".contains(*x))
                {
                    let w: String = cs[i..k].iter().collect::<String>().to_lowercase();
                    if ABBREVIATIONS.contains(&w.as_str()) {
                        let t: String = cs[i..=k].iter().collect();
                        html.push_str(&format!("<i class=\"dz-pos\">{}</i>", esc(&t)));
                        i = k + 1;
                        continue;
                    }
                }
            }
            // a short remark in parentheses
            if c == '(' {
                if let Some(k) = cs[i + 1..].iter().take(80).position(|&x| x == ')') {
                    let whole: String = cs[i..i + 2 + k].iter().collect();
                    if !whole.chars().any(|x| IPA_CHARS.contains(x)) {
                        html.push_str(&format!("<span class=\"dz-paren\">{}</span>", esc(&whole)));
                        i += k + 2;
                        continue;
                    }
                }
            }
            let close = match c {
                '/' => Some('/'),
                '[' => Some(']'),
                '<' => Some('>'),
                _ => None,
            };
            if let Some(close) = close {
                if let Some(k) = cs[i + 1..].iter().take(60).position(|&x| x == close) {
                    let inner: String = cs[i + 1..i + 1 + k].iter().collect();
                    let whole: String = cs[i..i + 2 + k].iter().collect();
                    if c != '<' && !inner.is_empty() && inner.chars().any(|x| IPA_CHARS.contains(x))
                    {
                        html.push_str(&format!("<span class=\"dz-ipa\">{}</span>", esc(&whole)));
                        i += k + 2;
                        continue;
                    }
                    if c == '<'
                        && !inner.is_empty()
                        && inner.chars().count() <= 14
                        && inner
                            .chars()
                            .all(|x| x.is_alphabetic() || " ,.".contains(x))
                    {
                        html.push_str(&format!("<i class=\"dz-pos\">{}</i>", esc(inner.trim())));
                        i += k + 2;
                        continue;
                    }
                }
            }
            html.push_str(&esc(&c.to_string()));
            i += 1;
        }
        out.push(if example {
            format!("<div class=\"dz-ex\"><i>{html}</i></div>")
        } else {
            html
        });
    }
    // no <br> right after a block
    let mut s = String::new();
    for (n, l) in out.iter().enumerate() {
        if n > 0 && !out[n - 1].ends_with("</div>") {
            s.push_str("<br>");
        }
        s.push_str(l);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::pretty_text;

    #[test]
    fn plain_text_parts() {
        let h = pretty_text("house /haʊs/ <n>\n1. a building\n2) a family\ne.g. a big house\nSyn: home\n[x] and a/b");
        assert!(h.contains("<span class=\"dz-ipa\">/haʊs/</span>"), "{h}");
        assert!(h.contains("<i class=\"dz-pos\">n</i>"), "{h}");
        assert!(h.contains("<b class=\"dz-num\">1.</b> a building"), "{h}");
        assert!(h.contains("<b class=\"dz-num\">2)</b>"), "{h}");
        assert!(
            h.contains("<div class=\"dz-ex\"><i>e.g. a big house</i></div>Syn")
                || h.contains("<div class=\"dz-ex\"><i>e.g. a big house</i></div><b"),
            "{h}"
        );
        assert!(h.contains("<b class=\"dz-lab\">Syn:</b> home"), "{h}");
        assert!(h.contains("[x] and a/b"), "{h}");
        assert_eq!(pretty_text("a < b & c"), "a &lt; b &amp; c");
        let h = pretty_text("ev n. house (building); 2) home adj. homely");
        assert!(h.contains("<i class=\"dz-pos\">n.</i>"), "{h}");
        assert!(
            h.contains("<span class=\"dz-paren\">(building)</span>"),
            "{h}"
        );
        assert!(h.contains("<b class=\"dz-num\">2)</b>"), "{h}");
        assert!(h.contains("<i class=\"dz-pos\">adj.</i>"), "{h}");
        // not inside words, not a number in a sentence
        let h = pretty_text("in 1990 a van. was here");
        assert!(!h.contains("dz-num") && !h.contains("dz-pos"), "{h}");
    }
}
