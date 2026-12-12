//! The Rust parsers must read the shared samples exactly like the Python
//! edition does. Golden files: `../tests/data/parity/*_golden.json`
//! (regenerate with `python tests/data/parity/make_samples.py`).

use std::path::PathBuf;

use dictz::query::open_dictionary;
use dictz::Dictionary as _;
use serde_json::Value;

fn parity_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("data")
        .join("parity")
}

fn check(sample: &str, golden: &str) {
    let dir = parity_dir();
    let g: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(golden)).unwrap()).unwrap();
    let mut d = open_dictionary(&dir.join(sample)).unwrap();
    d.load().unwrap();
    let m = d.metadata();
    let gm = &g["meta"];
    assert_eq!(m.name, gm["name"].as_str().unwrap());
    assert_eq!(m.author, gm["author"].as_str().unwrap());
    assert_eq!(m.description, gm["description"].as_str().unwrap());
    assert_eq!(m.source_language, gm["source"].as_str().unwrap());
    assert_eq!(m.target_language, gm["target"].as_str().unwrap());
    assert_eq!(m.word_count as u64, gm["count"].as_u64().unwrap());
    let ours: Vec<(String, String)> = d
        .entries()
        .into_iter()
        .map(|e| (e.headword, e.definition))
        .collect();
    let theirs: Vec<(String, String)> = g["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e[0].as_str().unwrap().to_string(),
                e[1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(ours.len(), theirs.len(), "entry count");
    for (a, b) in ours.iter().zip(&theirs) {
        assert_eq!(a, b);
    }
    check_synonyms(d.as_ref(), &g);
}

/// Synonyms, the words offered to the index and the lookups of the golden
/// file (StarDict `.syn`).
fn check_synonyms(d: &dyn dictz::Dictionary, g: &Value) {
    let syn: Vec<(String, String)> = g["synonyms"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    (
                        p[0].as_str().unwrap().to_string(),
                        p[1].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(d.synonyms(), syn);
    if let Some(sw) = g["search_words"].as_array() {
        let want: Vec<String> = sw.iter().map(|w| w.as_str().unwrap().to_string()).collect();
        assert_eq!(d.search_words(), want);
    }
    if let Some(l) = g["lookups"].as_object() {
        for (key, want) in l {
            let (q, exact) = key.rsplit_once('|').unwrap();
            let got: Vec<String> = d
                .lookup(q, exact == "1")
                .into_iter()
                .map(|e| e.headword)
                .collect();
            let want: Vec<String> = want
                .as_array()
                .unwrap()
                .iter()
                .map(|w| w.as_str().unwrap().to_string())
                .collect();
            assert_eq!(got, want, "{key}");
        }
    }
}

#[test]
fn stardict_synonyms_match_python_edition() {
    check("stardict/sample.ifo", "stardict_golden.json");
}

#[test]
fn stardict_store_written_by_python_has_the_synonyms() {
    use dictz::articles::StoredDictionary;
    let dir = parity_dir();
    let g: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("stardict_golden.json")).unwrap())
            .unwrap();
    let stored = StoredDictionary::open(
        &dir.join("articles_stardict_golden.db"),
        &dir.join("stardict").join("sample.ifo"),
    )
    .unwrap();
    check_synonyms(&stored, &g);
    assert_eq!(stored.lookup("went", true)[0].definition, "gitmek");
}

#[test]
fn dsl_matches_python_edition() {
    check("sample.dsl", "dsl_golden.json");
}

#[test]
fn babylon_matches_python_edition() {
    check("sample.bgl", "bgl_golden.json");
}

#[test]
fn fuzzy_matches_rapidfuzz() {
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("fuzzy_golden.json")).unwrap(),
    )
    .unwrap();
    for row in g.as_array().unwrap() {
        let (a, b, want) = (
            row[0].as_str().unwrap(),
            row[1].as_str().unwrap(),
            row[2].as_f64().unwrap(),
        );
        assert_eq!(dictz::fuzzy::ratio(a, b), want, "ratio({:?}, {:?})", a, b);
    }
}

#[test]
fn dsl_media_from_zip() {
    let dir = parity_dir();
    let r = dictz::media::MediaResolver::for_dictionary(&dir.join("sample.dsl"));
    let png = r
        .read("apple.png")
        .expect("apple.png in sample.dsl.files.zip");
    assert!(png.starts_with(b"\x89PNG"));
    let wav = r
        .read("apple.wav")
        .expect("apple.wav matched case-insensitively by base name");
    assert!(wav.starts_with(b"RIFF"));
}

#[test]
fn article_text_matches_python_edition() {
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("text_golden.json")).unwrap(),
    )
    .unwrap();
    for row in g.as_array().unwrap() {
        let (html, want) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
        assert_eq!(dictz::html::to_text(html), want, "to_text({:?})", html);
    }
}

#[test]
fn settings_schema_matches_python_edition() {
    use dictz::settings::SCHEMA;
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("settings_schema.json")).unwrap(),
    )
    .unwrap();
    let rows = g.as_array().unwrap();
    assert_eq!(rows.len(), SCHEMA.len(), "number of settings");
    for (row, s) in rows.iter().zip(SCHEMA) {
        assert_eq!(row["key"].as_str().unwrap(), s.key);
        assert_eq!(row["kind"].as_str().unwrap(), s.kind.as_str(), "{}", s.key);
        assert_eq!(row["label"].as_str().unwrap(), s.label, "{}", s.key);
        assert_eq!(row["help"].as_str().unwrap(), s.help, "{}", s.key);
        let d = s.default.value();
        if d.is_number() {
            assert_eq!(row["default"].as_f64(), d.as_f64(), "{}", s.key);
        } else {
            assert_eq!(row["default"], d, "{}", s.key);
        }
        assert_eq!(row.get("min").and_then(Value::as_f64), s.min, "{}", s.key);
        assert_eq!(row.get("max").and_then(Value::as_f64), s.max, "{}", s.key);
        let choices: Vec<(String, String)> = row
            .get("choices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|c| (c[0].as_str().unwrap().into(), c[1].as_str().unwrap().into()))
                    .collect()
            })
            .unwrap_or_default();
        let ours: Vec<(String, String)> = s
            .choices
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        assert_eq!(choices, ours, "{}", s.key);
    }
}

#[cfg(feature = "cli")]
#[test]
fn completion_scripts_match_python_edition() {
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let want = std::fs::read_to_string(parity_dir().join(format!("completion_{}.txt", shell)))
            .unwrap();
        assert_eq!(
            dictz::cli::completion_script(shell),
            want.as_str(),
            "{}",
            shell
        );
    }
}

#[cfg(feature = "cli")]
#[test]
fn cli_commands_match_python_edition() {
    let want: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("cli_commands.json")).unwrap(),
    )
    .unwrap();
    let theirs: Vec<(&str, &str)> = want
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c[0].as_str().unwrap(), c[1].as_str().unwrap()))
        .collect();
    let ours: Vec<(&str, &str)> = dictz::cli::COMMANDS.to_vec();
    assert_eq!(theirs, ours);
}

#[test]
fn shortcuts_match_python_edition() {
    let want: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("shortcuts.json")).unwrap(),
    )
    .unwrap();
    let theirs: Vec<(&str, &str)> = want
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c[0].as_str().unwrap(), c[1].as_str().unwrap()))
        .collect();
    assert_eq!(theirs, dictz::shortcuts::SHORTCUTS.to_vec());
}

#[test]
fn scan_text_and_hotkeys_match_python_edition() {
    let g: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("scan_golden.json")).unwrap(),
    )
    .unwrap();
    for case in g["clean"].as_array().unwrap() {
        let text = case[0].as_str().unwrap();
        let want = case[1].as_str();
        assert_eq!(
            dictz::scantext::clean_scan_text(text, 80).as_deref(),
            want,
            "{:?}",
            text
        );
    }
    let mut d = dictz::scantext::DoubleCopy::new(500.0);
    for case in g["double_copy_500"].as_array().unwrap() {
        let got = d.feed(case[0].as_str().unwrap(), case[1].as_f64().unwrap());
        assert_eq!(got, case[2].as_bool().unwrap(), "{:?}", case);
    }
    for case in g["hotkeys"].as_array().unwrap() {
        let text = case[0].as_str().unwrap();
        let want = &case[1];
        match dictz::hotkeys::parse_hotkey(text) {
            Ok(h) => {
                assert_eq!(want["ok"], true, "{}", text);
                let mods: Vec<&str> = want["mods"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|m| m.as_str().unwrap())
                    .collect();
                assert_eq!(h.mods, mods, "{}", text);
                assert_eq!(h.key, want["key"].as_str().unwrap(), "{}", text);
                assert_eq!(h.to_string(), want["text"].as_str().unwrap(), "{}", text);
            }
            Err(e) => {
                assert_eq!(want["ok"], false, "{}", text);
                assert_eq!(e, want["error"].as_str().unwrap(), "{}", text);
            }
        }
    }
    let icon = dictz::icon::app_icon_rgba(64);
    assert_eq!(
        format!("{:016x}", dictz::icon::fnv1a64(&icon)),
        g["icon_fnv1a64"].as_str().unwrap()
    );
}

#[test]
fn dictionary_identity_matches_python() {
    let g: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("dictident_golden.json")).unwrap(),
    )
    .unwrap();
    use dictz::dictident as di;
    for case in g["names"].as_array().unwrap() {
        let name = case[0].as_str().unwrap();
        assert_eq!(
            di::monogram(name),
            case[1].as_str().unwrap(),
            "monogram {:?}",
            name
        );
        assert_eq!(
            di::color(name),
            case[2].as_str().unwrap(),
            "color {:?}",
            name
        );
        let want: Vec<String> = case[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = di::languages_from_name(name)
            .map(|(a, b)| vec![a, b])
            .unwrap_or_default();
        assert_eq!(got, want, "languages {:?}", name);
    }
    for case in g["language_code"].as_array().unwrap() {
        let c = case[0].as_str().unwrap();
        assert_eq!(di::language_code(c), case[1].as_str().unwrap(), "{:?}", c);
    }
    for case in g["pair"].as_array().unwrap() {
        let (a, b, n) = (
            case[0].as_str().unwrap(),
            case[1].as_str().unwrap(),
            case[2].as_str().unwrap(),
        );
        let want: Vec<String> = case[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = di::language_pair(a, b, n)
            .map(|(x, y)| vec![x, y])
            .unwrap_or_default();
        assert_eq!(got, want, "{:?}", case);
    }
    let icon = di::bgl_icon(&parity_dir().join("sample.bgl")).unwrap_or_default();
    assert_eq!(
        format!("{:016x}", di::fnv1a64(&icon)),
        g["bgl_icon_fnv1a64"].as_str().unwrap()
    );
    let (_, ext) = di::icon_bytes(&parity_dir().join("sample.bgl")).unwrap();
    assert_eq!(ext, ".ico");
}

#[test]
fn dictionary_list_file_matches_python() {
    use dictz::registry::{fnv1a64, unique_name, Registry};
    let g: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("registry_golden.json")).unwrap(),
    )
    .unwrap();
    let text = g["file"].as_str().unwrap();
    let reg = Registry::from_text(text);
    assert_eq!(reg.items.len(), 3);
    assert_eq!(reg.items[1].name, "İngilizce–Türkçe Cep Sözlüğü (2)");
    assert!(!reg.items[1].enabled);
    assert!(reg.items[2].enabled, "missing enabled = true");
    assert_eq!(
        reg.to_text(),
        text,
        "dictionaries.json is written byte for byte like Python"
    );
    for case in g["unique"].as_array().unwrap() {
        let taken = case[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            unique_name(case[0].as_str().unwrap(), &taken),
            case[2].as_str().unwrap()
        );
    }
    for case in g["fnv1a64"].as_array().unwrap() {
        let s = case[0].as_str().unwrap();
        assert_eq!(
            format!("{:016x}", fnv1a64(s.as_bytes())),
            case[1].as_str().unwrap()
        );
    }
}

fn same_answers(parsed: &dyn dictz::Dictionary, stored: &dyn dictz::Dictionary) {
    let words: Vec<String> = parsed.words().sorted().to_vec();
    assert_eq!(stored.words().sorted(), &words[..]);
    assert_eq!(stored.synonyms(), parsed.synonyms());
    assert_eq!(stored.search_words(), parsed.search_words());
    let mut qs = vec![String::new(), "zzzz-none".into(), "a".into(), "A".into()];
    for (syn, _) in parsed.synonyms() {
        qs.push(syn.clone());
        qs.push(syn.to_uppercase());
    }
    for w in words.iter().step_by((words.len() / 15).max(1)) {
        qs.push(w.clone());
        qs.push(w.to_uppercase());
        qs.push(w.chars().take(2).collect());
    }
    let pairs = |v: Vec<dictz::DictionaryEntry>| -> Vec<(String, String)> {
        v.into_iter().map(|e| (e.headword, e.definition)).collect()
    };
    for q in &qs {
        for exact in [true, false] {
            assert_eq!(
                pairs(parsed.lookup(q, exact)),
                pairs(stored.lookup(q, exact)),
                "{q:?} exact={exact}"
            );
        }
    }
    assert_eq!(pairs(parsed.entries()), pairs(stored.entries()));
}

#[test]
fn article_store_written_by_python_reads_like_the_parser() {
    use dictz::articles::StoredDictionary;
    let src = parity_dir().join("sample.dsl");
    let stored = StoredDictionary::open(&parity_dir().join("articles_golden.db"), &src).unwrap();
    let parsed = dictz::query::QueryManager::open_file(&src).unwrap();
    assert_eq!(stored.metadata().format, "dsl");
    same_answers(parsed.as_ref(), &stored);
}

#[test]
fn article_store_built_by_rust_answers_like_the_parser() {
    use dictz::articles::{build, is_fresh, open_cached, StoredDictionary};
    let dir = std::env::temp_dir().join(format!("dictz-art-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sample in ["sample.dsl", "sample.bgl", "stardict/sample.ifo"] {
        let src = parity_dir().join(sample);
        let parsed = dictz::query::QueryManager::open_file(&src).unwrap();
        let store = dir.join(format!("{sample}.db"));
        let n = build(parsed.as_ref(), &store).unwrap();
        assert_eq!(n, parsed.words().len());
        assert!(is_fresh(&store, &src));
        let stored = StoredDictionary::open(&store, &src).unwrap();
        assert_eq!(stored.metadata().name, parsed.metadata().name);
        same_answers(parsed.as_ref(), &stored);
        // open_cached uses the fresh store and does not parse again
        let (_, built) = open_cached(&src, &dir, false).unwrap();
        assert!(built, "first open_cached builds articles/<id>.db");
        let (d, built) = open_cached(&src, &dir, false).unwrap();
        assert!(!built);
        same_answers(parsed.as_ref(), d.as_ref());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn audio_players_match_python_edition() {
    use dictz::audioplay::{pad_wav, player_command, wav, TAIL_MS};
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("audio_golden.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(g["tail_ms"].as_u64().unwrap(), TAIL_MS as u64);
    for c in g["installs"].as_array().unwrap() {
        let tools: Vec<&str> = c[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        let want: Vec<String> = c[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            dictz::audioplay::install_command(
                c[0].as_str().unwrap(),
                c[1].as_str().unwrap(),
                &tools
            ),
            want,
            "{c}"
        );
    }
    for c in g["commands"].as_array().unwrap() {
        let s = |i: usize| c[i].as_str().unwrap().to_string();
        let want: Vec<String> = c[6]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            player_command(
                &s(0),
                &s(1),
                &s(2),
                c[3].as_i64().unwrap(),
                c[4].as_f64().unwrap(),
                &s(5)
            ),
            want,
            "{c}"
        );
    }
    let hex = |v: &Value| -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    };
    for w in g["wavs"].as_array().unwrap() {
        assert_eq!(pad_wav(&hex(&w[0]), TAIL_MS).unwrap(), hex(&w[1]));
    }
    for w in g["not_wav"].as_array().unwrap() {
        assert!(pad_wav(&hex(w), TAIL_MS).is_none());
    }
    let pcm = &g["pcm"];
    let tail = (16000 * TAIL_MS / 1000) as usize * 2;
    let mut body = hex(&pcm[0]);
    body.extend(std::iter::repeat_n(0u8, tail));
    assert_eq!(wav(&body, 16000, 1, 2), hex(&pcm[1]));
}

/// Plain-text articles are marked the same way in both editions (0.3.1):
/// `dictz/core/prettytext.py` wrote `pretty_golden.json`.
#[test]
fn plain_text_marked_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let samples: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("pretty_samples.json")).unwrap())
            .unwrap();
    let golden: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("pretty_golden.json")).unwrap())
            .unwrap();
    assert_eq!(samples.len(), golden.len());
    for (s, g) in samples.iter().zip(&golden) {
        assert_eq!(&dictz::pretty::pretty_text(s), g, "sample {s:?}");
    }
}

/// A definition is HTML only with a real tag, in both editions (0.3.1).
#[test]
fn html_detected_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let cases: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("html_detect.json")).unwrap())
            .unwrap();
    for (s, want) in &cases {
        assert_eq!(
            dictz::html::looks_like_html(s),
            want.as_bool().unwrap(),
            "{s:?}"
        );
    }
}

/// The sound button's list (file, label) is the same in both editions (0.3.2).
#[test]
fn sounds_listed_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let samples: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("sounds_samples.json")).unwrap())
            .unwrap();
    let golden: Vec<Vec<(String, String)>> =
        serde_json::from_str(&std::fs::read_to_string(dir.join("sounds_golden.json")).unwrap())
            .unwrap();
    for (s, g) in samples.iter().zip(&golden) {
        assert_eq!(&dictz::html::article_sounds(s), g, "{s:?}");
    }
}

/// Languages, kinds and the From / To filter decide alike in both editions (0.3.3).
#[test]
fn kinds_and_pairs_like_python() {
    use dictz::dictident::{dict_kind, dict_langs, pair_matches};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let ks: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("kinds_samples.json")).unwrap())
            .unwrap();
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("kinds_golden.json")).unwrap())
            .unwrap();
    let st = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    for (s, want) in ks["samples"]
        .as_array()
        .unwrap()
        .iter()
        .zip(g["dicts"].as_array().unwrap())
    {
        let s: Vec<String> = s.as_array().unwrap().iter().map(st).collect();
        let p = dict_langs(&s[0], &s[1], &s[2], &s[3], &s[4]);
        let got = serde_json::json!([
            p.as_ref().map(|(a, b)| vec![a, b]),
            dict_kind(&s[2], p.as_ref(), &s[5])
        ]);
        assert_eq!(&got, want, "{s:?}");
    }
    for (c, want) in ks["cases"]
        .as_array()
        .unwrap()
        .iter()
        .zip(g["matches"].as_array().unwrap())
    {
        let pair = c[0].as_array().map(|p| (st(&p[0]), st(&p[1])));
        assert_eq!(
            pair_matches(
                pair.as_ref(),
                &st(&c[1]),
                &st(&c[2]),
                c[3].as_bool().unwrap()
            ),
            want.as_bool().unwrap(),
            "{c}"
        );
    }
}

/// DictD and XDXF read the same in both editions (0.3.4).
#[test]
fn dictd_and_xdxf_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("simple_golden.json")).unwrap())
            .unwrap();
    for (key, path) in [
        ("dictd", dir.join("dictd/sample.index")),
        ("xdxf", dir.join("sample.xdxf")),
    ] {
        assert!(dictz::query::is_dictionary_file(&path));
        let mut d = dictz::query::open_dictionary(&path).unwrap();
        d.load().unwrap();
        let m = d.metadata();
        let entries: Vec<serde_json::Value> = d
            .words()
            .sorted()
            .iter()
            .map(|w| serde_json::json!([w, d.definition(w).unwrap()]))
            .collect();
        let got = serde_json::json!({"name": m.name, "description": m.description, "source": m.source_language,
                                     "target": m.target_language, "entries": entries});
        assert_eq!(got, g[key], "{key}");
    }
}

/// MDict .mdx and .mdd read the same in both editions (0.3.5).
#[test]
fn mdict_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("mdict_golden.json")).unwrap())
            .unwrap();
    for f in ["sample.mdx", "old.mdx"] {
        let path = dir.join("mdict").join(f);
        assert!(dictz::query::is_dictionary_file(&path));
        let mut d = dictz::query::open_dictionary(&path).unwrap();
        d.load().unwrap();
        let entries: Vec<serde_json::Value> = d
            .words()
            .sorted()
            .iter()
            .map(|w| serde_json::json!([w, d.definition(w).unwrap()]))
            .collect();
        let got = serde_json::json!({"name": d.metadata().name, "description": d.metadata().description,
                                     "entries": entries});
        assert_eq!(got, g[f], "{f}");
    }
    let r = dictz::media::MediaResolver::for_dictionary(&dir.join("mdict/sample.mdx"));
    for (name, hex) in g["mdd"].as_object().unwrap() {
        let got: String = r
            .read(name)
            .unwrap_or_default()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(&got, hex.as_str().unwrap(), "{name}");
    }
}
