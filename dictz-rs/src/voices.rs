//! Read aloud with an AI voice (0.3.8): the same Piper voices as isnady, run
//! on this computer by sherpa-onnx (the `voice` feature), offline once a
//! language's voice is downloaded. Same catalog, rules and answers as the
//! Python edition (`dictz/core/voices.py`, `voices_golden.json`).
//!
//! A dictionary's word is read in the dictionary's language — an English
//! headword with an English voice, a Turkish one with a Turkish voice —
//! whether or not the dictionary has sound files. The language comes from
//! the dictionary's pair, or, when it is not known, from the word's script.
//!
//! A voice is a `vits-piper-<voice>.tar.bz2` of the sherpa-onnx
//! `tts-models` release, unpacked into `<data folder>/voices/<voice>/` (or
//! `voice.folder`), shared by both editions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::sysvoice;

/// The catalog (`dictz/resources/voices.json`, copied here by make_samples.py).
pub const CATALOG_JSON: &str = include_str!("voices.json");

const ALIASES: &[(&str, &str)] = &[
    ("nb", "no"),
    ("nn", "no"),
    ("iw", "he"),
    ("in", "id"),
    ("zh-cn", "zh"),
    ("pt-br", "pt"),
];

/// What keeps a word from being read; the message is meant for the reader.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceError(pub String);

impl std::fmt::Display for VoiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for VoiceError {}

fn err(msg: impl Into<String>) -> VoiceError {
    VoiceError(msg.into())
}

// ------------------------------------------------------------ the catalog

/// The parsed catalog.
pub fn catalog() -> &'static Value {
    static CAT: OnceLock<Value> = OnceLock::new();
    CAT.get_or_init(|| {
        let mut cat: Value = serde_json::from_str(CATALOG_JSON).expect("voices.json");
        // the computer's own voices (0.4.4): one for every language
        if let Some(l) = cat["languages"].as_object_mut() {
            for (lang, name, hello) in sysvoice::EXTRA {
                l.entry(lang.to_string())
                    .or_insert_with(|| json!({"name": name, "hello": hello, "default": "off"}));
            }
        }
        let langs: Vec<String> = cat["languages"]
            .as_object()
            .map(|l| l.keys().cloned().collect())
            .unwrap_or_default();
        if let Some(v) = cat["voices"].as_object_mut() {
            for l in langs {
                v.insert(
                    format!("{}{l}", sysvoice::PREFIX),
                    json!({"lang": l, "name": "system", "country": "", "quality": "", "speakers": 1, "bytes": 0}),
                );
            }
        }
        cat
    })
}

fn language_entry(lang: &str) -> Option<&'static Value> {
    catalog()["languages"].get(lang)
}

fn voice_entry(key: &str) -> Option<&'static Value> {
    catalog()["voices"].get(key)
}

fn vstr(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn vint(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Every language with a voice, by code.
pub fn languages() -> Vec<String> {
    let mut v: Vec<String> = catalog()["languages"]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The language's name in itself (Türkçe, English, العربية).
pub fn language_name(lang: &str) -> String {
    language_entry(lang)
        .map(|e| vstr(e, "name"))
        .unwrap_or_else(|| lang.to_string())
}

/// What Preferences → Read aloud's ▶ says: “Merhaba! Türkçe.”
pub fn sample(lang: &str) -> String {
    match language_entry(lang) {
        Some(e) => format!("{}! {}.", vstr(e, "hello"), vstr(e, "name")),
        None => lang.to_string(),
    }
}

/// One of the computer's own voices (nothing to download).
pub fn is_system(key: &str) -> bool {
    key.starts_with(sysvoice::PREFIX)
}

/// The voice a language reads with until another is chosen.
pub fn default_voice(lang: &str) -> String {
    language_entry(lang)
        .map(|e| vstr(e, "default"))
        .unwrap_or_default()
}

/// The voices of a language, its default first, then by name.
pub fn voices_for(lang: &str) -> Vec<String> {
    let mut keys: Vec<String> = catalog()["voices"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(_, v)| vstr(v, "lang") == lang)
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();
    keys.sort_by_key(|k| (is_system(k), k.clone()));
    let first = default_voice(lang);
    let mut out = Vec::new();
    if keys.contains(&first) {
        out.push(first.clone());
    }
    out.extend(keys.into_iter().filter(|k| *k != first));
    out
}

/// The language of a voice ("" when it is not one).
pub fn voice_lang_of(key: &str) -> String {
    voice_entry(key)
        .map(|v| vstr(v, "lang"))
        .unwrap_or_default()
}

/// Bytes of a voice's download.
pub fn voice_bytes(key: &str) -> u64 {
    voice_entry(key).map(|v| vint(v, "bytes")).unwrap_or(0)
}

fn capitalize(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// `Ryan · United States · 67 MB` (`· high` for the high-quality ones).
pub fn describe(key: &str) -> String {
    let Some(v) = voice_entry(key) else {
        return key.to_string();
    };
    if is_system(key) {
        return "the computer's own voice".into();
    }
    let raw = vstr(v, "name");
    let name = catalog()["names"]
        .get(&raw)
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            raw.replace('_', " ")
                .split_whitespace()
                .map(capitalize)
                .collect::<Vec<_>>()
                .join(" ")
        });
    let mut parts = vec![name, vstr(v, "country"), megabytes(vint(v, "bytes"))];
    if vstr(v, "quality") == "high" {
        parts.push("high".into());
    }
    let speakers = vint(v, "speakers");
    if speakers > 1 {
        parts.push(format!("{speakers} speakers"));
    }
    parts.join(" · ")
}

/// `67 MB` (rounded like Python's `round`, half to even).
pub fn megabytes(size: u64) -> String {
    let mb = (size as f64 / 1_000_000.0).round_ties_even() as u64;
    format!("{} MB", mb.max(1))
}

/// Where a voice is downloaded from.
pub fn archive_url(key: &str) -> String {
    format!(
        "{}vits-piper-{}.tar.bz2",
        catalog()["repository"].as_str().unwrap_or(""),
        key
    )
}

// ------------------------------------------------------------ which language

fn alias(c: &str) -> Option<&'static str> {
    ALIASES.iter().find(|(a, _)| *a == c).map(|(_, b)| *b)
}

/// A dictionary's language (`EN`, `tr`, `nb`) → the code of the voices, ""
/// when none reads it.
pub fn lang_code(code: &str) -> String {
    let low = code.trim().to_lowercase();
    let c = alias(&low).map(str::to_string).unwrap_or(low);
    let chars: Vec<char> = c.chars().collect();
    let c = match alias(&c) {
        Some(a) => a.to_string(),
        None if chars.len() > 2 && (chars[2] == '-' || chars[2] == '_') => {
            chars[..2].iter().collect()
        }
        None => c,
    };
    if language_entry(&c).is_some() {
        c
    } else {
        String::new()
    }
}

fn any_in(word: &str, f: impl Fn(char) -> bool) -> bool {
    word.chars().any(f)
}

fn arabic_script(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// The language of a word from its letters, for a dictionary whose pair is
/// not known.
pub fn guess_lang(word: &str) -> String {
    let s = |x: &str| x.to_string();
    if any_in(word, arabic_script) {
        if any_in(word, |c| "ٹڈڑںےۓھ".contains(c)) {
            return s("ur");
        }
        return if any_in(word, |c| "پچژگکی".contains(c)) {
            s("fa")
        } else {
            s("ar")
        };
    }
    if any_in(word, |c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
        if any_in(word, |c| "іїєґІЇЄҐ".contains(c)) {
            return s("uk");
        }
        if any_in(word, |c| "әғқңөұүһӘҒҚҢӨҰҮҺ".contains(c)) {
            return s("kk");
        }
        return if any_in(word, |c| "ђћџљњјЂЋЏЉЊЈ".contains(c)) {
            s("sr")
        } else {
            s("ru")
        };
    }
    if any_in(word, |c| ('\u{10A0}'..='\u{10FF}').contains(&c)) {
        return s("ka");
    }
    if any_in(word, |c| ('\u{3040}'..='\u{30FF}').contains(&c)) {
        return s("ja");
    }
    if any_in(word, |c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
        return s("zh");
    }
    if any_in(word, |c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        return s("hi");
    }
    if any_in(word, |c| ('\u{0D00}'..='\u{0D7F}').contains(&c)) {
        return s("ml");
    }
    if any_in(word, |c| "ğışĞİŞ".contains(c)) {
        return s("tr");
    }
    // read by the computer's own voice, when it is chosen (0.4.4)
    [
        ("ko", '\u{AC00}'..='\u{D7AF}'),
        ("he", '\u{0590}'..='\u{05FF}'),
        ("el", '\u{0370}'..='\u{03FF}'),
        ("th", '\u{0E00}'..='\u{0E7F}'),
        ("bn", '\u{0980}'..='\u{09FF}'),
        ("ta", '\u{0B80}'..='\u{0BFF}'),
        ("te", '\u{0C00}'..='\u{0C7F}'),
    ]
    .into_iter()
    .find(|(_, r)| any_in(word, |c| r.contains(&c)))
    .map(|(l, _)| l.to_string())
    .unwrap_or_default()
}

/// The language a longer text is read in: by its letters, else the source
/// language of the dictionaries that know its first words (`langs_of(word)` →
/// their codes), else `fallback` (0.4.5).
pub fn text_lang(text: &str, langs_of: impl Fn(&str) -> Vec<String>, fallback: &str) -> String {
    let lang = guess_lang(text);
    if !lang.is_empty() {
        return lang;
    }
    let mut votes: Vec<(String, usize)> = Vec::new();
    let words = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c| ".,;:!?\"'()[]«»“”‘’…".contains(c)))
        .filter(|w| w.chars().count() > 1);
    for w in words.take(12) {
        let mut seen: Vec<String> = Vec::new();
        for l in langs_of(w).iter().map(|l| lang_code(l)) {
            if l.is_empty() || seen.contains(&l) {
                continue;
            }
            match votes.iter_mut().find(|v| v.0 == l) {
                Some(v) => v.1 += 1,
                None => votes.push((l.clone(), 1)),
            }
            seen.push(l);
        }
    }
    let most = votes.iter().map(|v| v.1).max().unwrap_or(0);
    match votes.into_iter().find(|v| v.1 == most) {
        Some(v) => v.0,
        None => lang_code(fallback),
    }
}

/// The language a dictionary's word is read in: the pair's source language
/// when a voice reads it, else the word's script; "" = not read.
pub fn voice_lang(pair: Option<(&str, &str)>, word: &str) -> String {
    if let Some((from, _)) = pair {
        let l = lang_code(from);
        if !l.is_empty() {
            return l;
        }
    }
    guess_lang(word)
}

/// [`voice_lang`], or what is set for the dictionary (`dct view --voice`):
/// a language, or "off" = not read ("").
pub fn lang_for(own: &str, pair: Option<(&str, &str)>, word: &str) -> String {
    if own == "off" {
        return String::new();
    }
    let l = lang_code(own);
    if l.is_empty() {
        voice_lang(pair, word)
    } else {
        l
    }
}

fn dropped(c: char) -> bool {
    matches!(c, '\u{0640}' | '\u{06D6}'..='\u{06ED}' | '\u{200C}'..='\u{200F}')
}

/// The text as a voice should read it: tags, braces, brackets and
/// parentheses (DSL marks, grammar notes, transcriptions), tatweel and
/// Quranic marks left out; `|` and `/` read as pauses.
pub fn spoken_text(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = match c {
            '<' => Some('>'),
            '{' => Some('}'),
            '[' => Some(']'),
            '(' => Some(')'),
            _ => None,
        };
        if let Some(close) = close {
            if let Some(j) = chars[i + 1..].iter().position(|&x| x == close) {
                // `<[^>]+>` needs one character inside; the others may be empty
                if c != '<' || j > 0 {
                    out.push(' ');
                    i += j + 2;
                    continue;
                }
            }
        }
        if dropped(c) {
            out.push(' ');
        } else {
            match c {
                '|' | '/' => out.push_str(", "),
                '_' => out.push(' '),
                _ => out.push(c),
            }
        }
        i += 1;
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let collapsed = collapsed.replace(" ,", ",");
    let trimmed = collapsed.trim_matches(|c: char| c == ' ' || c == ',' || c == ';');
    let cut: String = trimmed.chars().take(limit).collect();
    cut.trim().to_string()
}

// ------------------------------------------------------------ the chosen voices

/// `voice.voices` lines (`en = en_GB-alan-medium`) → {lang: voice}.
pub fn overrides(lines: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in lines {
        let Some((lang, key)) = line.split_once('=') else {
            continue;
        };
        let lang = lang.trim().to_lowercase();
        let key = key.trim().to_string();
        if language_entry(&lang).is_none() {
            continue;
        }
        if key == "off" || voice_lang_of(&key) == lang {
            out.insert(lang, key);
        }
    }
    out
}

/// The voice a language reads with ("off" = not read, "" = no voice).
pub fn chosen(lines: &[String], lang: &str) -> String {
    match overrides(lines).get(lang) {
        Some(k) if !k.is_empty() => k.clone(),
        _ => default_voice(lang),
    }
}

/// `voice.voices` with `lang`'s voice set (the default one leaves no line).
pub fn set_choice(lines: &[String], lang: &str, key: &str) -> Vec<String> {
    let mut o = overrides(lines);
    if key.is_empty() || key == default_voice(lang) {
        o.remove(lang);
    } else {
        o.insert(lang.to_string(), key.to_string());
    }
    o.into_iter().map(|(k, v)| format!("{k} = {v}")).collect()
}

// ------------------------------------------------------------ the files

/// The voices folder: `voice.folder`, else `<data folder>/voices`.
pub fn folder(setting: &str, data_dir: &Path) -> PathBuf {
    let s = setting.trim();
    let p = if s.is_empty() {
        data_dir.join("voices")
    } else {
        crate::paths::expand_user(s)
    };
    let _ = std::fs::create_dir_all(&p);
    p
}

fn model(key: &str, where_: &Path) -> PathBuf {
    where_.join(key).join(format!("{key}.onnx"))
}

/// Is a voice downloaded and unpacked?
pub fn installed(key: &str, where_: &Path) -> bool {
    if is_system(key) {
        return sysvoice::available();
    }
    let d = where_.join(key);
    let m = model(key, where_);
    m.metadata().map(|x| x.len() > 1_000_000).unwrap_or(false)
        && d.join("tokens.txt").is_file()
        && (where_.join(ESPEAK).is_dir() || d.join(ESPEAK).is_dir())
}

/// The folder of espeak-ng's data, shared by every voice.
pub const ESPEAK: &str = "espeak-ng-data";

/// One `espeak-ng-data` for every voice, in the voices folder (0.3.9).
///
/// espeak-ng (which turns letters into sounds) is opened once per program
/// with the folder of the first voice read; when that voice was deleted,
/// every other voice went wrong. Every archive carries the same copy, so the
/// first becomes the folder's and the others are dropped (17 MB each).
pub fn share_espeak(key: &str, where_: &Path) -> PathBuf {
    let shared = where_.join(ESPEAK);
    let own = where_.join(key).join(ESPEAK);
    if own.is_dir() {
        if shared.is_dir() {
            let _ = std::fs::remove_dir_all(&own);
        } else if std::fs::rename(&own, &shared).is_err() {
            return own;
        }
    }
    shared
}

/// The downloaded voices.
pub fn installed_voices(where_: &Path) -> Vec<String> {
    let mut v: Vec<String> = catalog()["voices"]
        .as_object()
        .map(|o| {
            o.keys()
                .filter(|k| !is_system(k) && installed(k, where_))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Bytes in the voices folder.
pub fn size_on_disk(where_: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(rd) = std::fs::read_dir(p) else {
            return 0;
        };
        rd.flatten()
            .map(|e| {
                let p = e.path();
                if p.is_dir() {
                    walk(&p)
                } else {
                    e.metadata().map(|m| m.len()).unwrap_or(0)
                }
            })
            .sum()
    }
    walk(where_)
}

/// Delete a voice.
pub fn remove(key: &str, where_: &Path) {
    if is_system(key) {
        return;
    }
    #[cfg(feature = "voice")]
    engine::forget(&where_.join(key));
    let _ = std::fs::remove_dir_all(where_.join(key));
}

/// Unpack `vits-piper-<key>/…` of a downloaded archive into `where/<key>/`.
#[cfg(feature = "center")]
pub fn unpack(archive: &Path, key: &str, where_: &Path) -> Result<(), VoiceError> {
    use std::io::Read;

    let tmp = where_.join(format!("{key}.unpack"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| err(e.to_string()))?;
    let prefix = format!("vits-piper-{key}/");
    let run = || -> Result<(), VoiceError> {
        let f = std::fs::File::open(archive).map_err(|e| err(e.to_string()))?;
        let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(f)));
        for entry in tar.entries().map_err(|e| err(e.to_string()))? {
            let mut entry = entry.map_err(|e| err(e.to_string()))?;
            let name = entry
                .path()
                .map_err(|e| err(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            let kind = entry.header().entry_type();
            if !name.starts_with(&prefix)
                || name.split('/').any(|p| p == "..")
                || !(kind.is_file() || kind.is_dir())
            {
                continue;
            }
            let rel = &name[prefix.len()..];
            if rel.is_empty() {
                continue;
            }
            let target = tmp.join(rel);
            if kind.is_dir() {
                std::fs::create_dir_all(&target).map_err(|e| err(e.to_string()))?;
                continue;
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| err(e.to_string()))?;
            }
            let mut out = std::fs::File::create(&target).map_err(|e| err(e.to_string()))?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = entry.read(&mut buf).map_err(|e| err(e.to_string()))?;
                if n == 0 {
                    break;
                }
                std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| err(e.to_string()))?;
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(err(format!("{key}: {e}")));
    }
    if !tmp.join(format!("{key}.onnx")).is_file() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(err(format!("{key}: the archive has no {key}.onnx")));
    }
    let fin = where_.join(key);
    #[cfg(feature = "voice")]
    engine::forget(&fin);
    let _ = std::fs::remove_dir_all(&fin);
    std::fs::rename(&tmp, &fin).map_err(|e| err(e.to_string()))?;
    share_espeak(key, where_);
    Ok(())
}

/// Download and unpack a voice; `progress(done, total)` as it comes,
/// `cancelled()` → true stops it.
#[cfg(feature = "center")]
pub fn download(
    key: &str,
    where_: &Path,
    mut progress: impl FnMut(u64, u64),
    cancelled: impl Fn() -> bool,
) -> Result<(), VoiceError> {
    use std::io::{Read, Write};

    if voice_entry(key).is_none() || is_system(key) {
        return Err(err(format!("{key}: not a voice of dictz")));
    }
    let part = where_.join(format!("{key}.tar.bz2.part"));
    let fail = |e: VoiceError| {
        let _ = std::fs::remove_file(&part);
        e
    };
    let agent = crate::tls::agent_builder()
        .timeout_connect(std::time::Duration::from_secs(30))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent("dictz (https://github.com/bayramkotan/dictz)")
        .build();
    let resp = agent
        .get(&archive_url(key))
        .call()
        .map_err(|e| fail(err(e.to_string())))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or_else(|| voice_bytes(key));
    let mut reader = resp.into_reader();
    let mut out = std::fs::File::create(&part).map_err(|e| fail(err(e.to_string())))?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        if cancelled() {
            return Err(fail(err("cancelled")));
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| fail(err(e.to_string())))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| fail(err(e.to_string())))?;
        done += n as u64;
        progress(done, total);
    }
    drop(out);
    if done < total || done < 1_000_000 {
        return Err(fail(err(format!(
            "{key}: the download stopped at {} of {}",
            megabytes(done),
            megabytes(total)
        ))));
    }
    let r = unpack(&part, key, where_);
    let _ = std::fs::remove_file(&part);
    r
}

// ------------------------------------------------------------ reading

/// A 16-bit mono WAV.
pub fn wav_bytes(rate: u32, pcm: &[u8]) -> Vec<u8> {
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

/// Silence before a reading (0.3.9): a sound device waking up swallows the
/// first tenth of a second, and a single word is gone before it is heard.
pub const LEAD_SECONDS: f64 = 0.25;
/// Silence after a reading.
pub const TAIL_SECONDS: f64 = 0.35;
const ENDS: &str = ".!?…。！？؟।";

/// What the voice is given: a word or phrase ends like a sentence (`house` →
/// `house.`), so the voice says it whole and with a falling tone (0.3.9).
pub fn utterance(text: &str) -> String {
    let t = text.trim();
    match t.chars().last() {
        None => String::new(),
        Some(c) if ENDS.contains(c) => t.to_string(),
        Some(_) => format!("{t}."),
    }
}

/// `pcm` with [`LEAD_SECONDS`] of silence before and [`TAIL_SECONDS`] after.
pub fn padded(rate: u32, pcm: &[u8]) -> Vec<u8> {
    let lead = (rate as f64 * LEAD_SECONDS) as usize * 2;
    let tail = (rate as f64 * TAIL_SECONDS) as usize * 2;
    let mut v = vec![0u8; lead];
    v.extend_from_slice(pcm);
    v.resize(v.len() + tail, 0);
    v
}

/// The WAV's name in the media cache (the same text read again is not made
/// again; `2|` = the padded readings of 0.3.9, not the bare ones of 0.3.8).
pub fn cache_name(key: &str, speed: f64, text: &str) -> String {
    format!(
        "voice-{:016x}.wav",
        crate::dictident::fnv1a64(format!("2|{key}|{speed:.2}|{text}").as_bytes())
    )
}

/// Can this build read aloud?
pub fn available() -> bool {
    // it brought the program down last time (0.4.4): off until "try again"
    cfg!(feature = "voice") && !crate::crash::is_off("voice")
}

/// The WAV of `text` read by voice `key` (made once, kept in `cache`).
pub fn speak_file(
    key: &str,
    where_: &Path,
    text: &str,
    speed: f64,
    cache: &Path,
) -> Result<PathBuf, VoiceError> {
    let _ = std::fs::create_dir_all(cache);
    let target = cache.join(cache_name(key, speed, text));
    if !target.is_file() && is_system(key) {
        let tmp = target.with_extension("part.wav");
        sysvoice::speak(
            &key[sysvoice::PREFIX.len()..],
            &utterance(text),
            speed,
            &tmp,
        )?;
        std::fs::rename(&tmp, &target).map_err(|e| err(e.to_string()))?;
    }
    if !target.is_file() {
        let (rate, pcm) = synthesize(key, where_, &utterance(text), speed)?;
        let tmp = target.with_extension("part");
        std::fs::write(&tmp, wav_bytes(rate, &padded(rate, &pcm)))
            .map_err(|e| err(e.to_string()))?;
        std::fs::rename(&tmp, &target).map_err(|e| err(e.to_string()))?;
    }
    Ok(target)
}

/// Read `text`: (sample rate, 16-bit mono PCM).
#[cfg(feature = "voice")]
pub fn synthesize(
    key: &str,
    where_: &Path,
    text: &str,
    speed: f64,
) -> Result<(u32, Vec<u8>), VoiceError> {
    engine::synthesize(key, where_, text, speed)
}

/// Read `text` (this build has no AI voice).
#[cfg(not(feature = "voice"))]
pub fn synthesize(
    _key: &str,
    _where: &Path,
    _text: &str,
    _speed: f64,
) -> Result<(u32, Vec<u8>), VoiceError> {
    Err(err(
        "this build of dictz has no AI voice (the `voice` feature)",
    ))
}

#[cfg(feature = "voice")]
mod engine {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use sherpa_onnx::{
        GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsModelConfig,
        OfflineTtsVitsModelConfig,
    };

    use super::{err, installed, model, share_espeak, VoiceError};

    static LOADED: Mutex<Option<HashMap<PathBuf, Arc<OfflineTts>>>> = Mutex::new(None);
    static RUN: Mutex<()> = Mutex::new(());

    pub fn forget(dir: &Path) {
        if let Ok(mut l) = LOADED.lock() {
            if let Some(m) = l.as_mut() {
                m.remove(dir);
            }
        }
    }

    fn load(key: &str, where_: &Path) -> Result<Arc<OfflineTts>, VoiceError> {
        let dir = where_.join(key);
        let mut l = LOADED.lock().map_err(|_| err("voice lock"))?;
        let map = l.get_or_insert_with(HashMap::new);
        if let Some(t) = map.get(&dir) {
            return Ok(t.clone());
        }
        if !installed(key, where_) {
            return Err(err(format!("{key}: not downloaded")));
        }
        let s = |p: PathBuf| Some(p.to_string_lossy().into_owned());
        let cfg = OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                vits: OfflineTtsVitsModelConfig {
                    model: s(model(key, where_)),
                    tokens: s(dir.join("tokens.txt")),
                    data_dir: s(share_espeak(key, where_)),
                    ..Default::default()
                },
                num_threads: 2,
                ..Default::default()
            },
            ..Default::default()
        };
        let tts = crate::crash::doing("voice", || OfflineTts::create(&cfg))
            .ok_or_else(|| err(format!("{key}: the voice could not be loaded")))?;
        let tts = Arc::new(tts);
        map.insert(dir, tts.clone());
        Ok(tts)
    }

    pub fn synthesize(
        key: &str,
        where_: &Path,
        text: &str,
        speed: f64,
    ) -> Result<(u32, Vec<u8>), VoiceError> {
        let tts = load(key, where_)?;
        let _run = RUN.lock().map_err(|_| err("voice lock"))?;
        let cfg = GenerationConfig {
            sid: 0,
            speed: speed.clamp(0.5, 2.0) as f32,
            ..Default::default()
        };
        let audio = tts
            .generate_with_config(text, &cfg, None::<fn(&[f32], f32) -> bool>)
            .ok_or_else(|| err(format!("{key}: no sound came for “{text}”")))?;
        let samples = audio.samples();
        if audio.sample_rate() <= 0 || samples.is_empty() {
            return Err(err(format!("{key}: no sound came for “{text}”")));
        }
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        Ok((audio.sample_rate() as u32, pcm))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_defaults_are_voices_of_their_language() {
        for lang in languages() {
            let d = default_voice(&lang);
            if d == "off" {
                assert_eq!(voices_for(&lang), [format!("system-{lang}")]);
                continue; // only the computer reads it, when chosen
            }
            assert_eq!(voice_lang_of(&d), lang);
            assert_eq!(voices_for(&lang)[0], d);
        }
    }

    #[test]
    fn spoken_text_like_python() {
        assert_eq!(spoken_text("go (went, gone) [ɡəʊ]", 300), "go");
        assert_eq!(spoken_text("<b>book</b>|books", 300), "book, books");
        assert_eq!(spoken_text("a<>b", 300), "a<>b");
        assert_eq!(spoken_text("(open", 300), "(open");
    }
}
