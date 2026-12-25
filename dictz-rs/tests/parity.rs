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
    let theirs: Vec<(String, String)> = want
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c[0].as_str().unwrap().into(), c[1].as_str().unwrap().into()))
        .collect();
    assert_eq!(theirs, dictz::shortcuts::shortcuts());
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
        ("slob", dir.join("slob/sample-lzma2.slob")),
        ("slob", dir.join("slob/sample-zlib.slob")),
        ("slob", dir.join("slob/sample-bz2.slob")),
        ("slob", dir.join("slob/sample-none.slob")),
        ("abrv", dir.join("abrv/words.dsl")),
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

/// Article styles and what can be set for one dictionary.
#[test]
fn looks_like_python() {
    use dictz::look;
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity_dir().join("look_golden.json")).unwrap(),
    )
    .unwrap();
    let styles: serde_json::Map<String, Value> = look::STYLES
        .iter()
        .map(|s| {
            let v = serde_json::json!({"spacing": s.spacing, "head": s.head, "pad": s.pad,
                                       "serif": s.serif, "width": s.width});
            (s.name.to_string(), v)
        })
        .collect();
    assert_eq!(Value::Object(styles), g["styles"]);
    assert_eq!(serde_json::json!(look::SERIF), g["serif"]);
    assert_eq!(serde_json::json!(look::SCRIPTS), g["scripts"]);
    for c in g["views"].as_array().unwrap() {
        let v = look::View::from_value(&c[0]);
        assert_eq!(v.to_value(), c[1], "{}", c[0]);
        assert_eq!(v.is_empty(), c[1].as_object().unwrap().is_empty());
    }
}

/// ZIM (Kiwix) files: the same words, redirects, articles and pictures, also
/// through the article store, which keeps only where an article is.
#[test]
fn zim_like_python() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("simple_golden.json")).unwrap())
            .unwrap();
    for kind in ["zstd", "none"] {
        let path = dir.join(format!("zim/sample-{kind}.zim"));
        assert!(dictz::query::is_dictionary_file(&path));
        let mut d = dictz::query::open_dictionary(&path).unwrap();
        d.load().unwrap();
        let tmp = std::env::temp_dir().join(format!("dictz-zim-{kind}-{}", std::process::id()));
        let store = tmp.join("a.db");
        dictz::articles::build(d.as_ref(), &store).unwrap();
        let stored = dictz::articles::StoredDictionary::open(&store, &path).unwrap();
        for d in [d.as_ref(), &stored as &dyn dictz::Dictionary] {
            let m = d.metadata();
            let entries: Vec<serde_json::Value> = d
                .words()
                .sorted()
                .iter()
                .map(|w| serde_json::json!([w, d.definition(w).unwrap()]))
                .collect();
            let picture: String = dictz::media::MediaResolver::for_dictionary(&path)
                .read("img/apple.png")
                .unwrap()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let got = serde_json::json!({"name": m.name, "description": m.description, "source": m.source_language,
                "target": m.target_language, "author": m.author, "entries": entries,
                "synonyms": d.synonyms(), "picture": picture});
            assert_eq!(got, g["zim"], "{kind}");
            assert_eq!(d.lookup("malus", true)[0].headword, "Apple");
        }
    }
}

/// LZO blocks, the pictures inside a slob, abbreviation files (0.4.3).
#[test]
fn lzo_slob_pictures_abbreviations() {
    use base64_lite as b64;
    use md5::Digest;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("lzo_samples.json")).unwrap())
            .unwrap();
    for c in g.as_array().unwrap() {
        let packed = b64(c[0].as_str().unwrap());
        let out = dictz::mdict::lzo1x(&packed).unwrap();
        assert_eq!(out.len() as u64, c[1].as_u64().unwrap());
        let sum: String = md5::Md5::digest(&out)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(sum, c[2].as_str().unwrap());
        // a cut block is an error, never a crash
        for n in [0, 1, packed.len() / 2, packed.len() - 1] {
            assert!(dictz::mdict::lzo1x(&packed[..n]).is_none());
        }
    }
    let slob = dir.join("slob/sample-lzma2.slob");
    let r = dictz::media::MediaResolver::for_dictionary(&slob);
    assert_eq!(r.read("img/apple.png").map(|b| b.len()), Some(69));
    assert!(r.read("img/none.png").is_none());
    assert!(!dictz::query::is_dictionary_file(
        &dir.join("abrv/words_abrv.dsl")
    ));
}

fn base64_lite(s: &str) -> Vec<u8> {
    const A: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for v in s.chars().filter_map(|c| A.find(c)) {
        n = (n << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    out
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

// ------------------------------------------------------------------ 0.3.6

fn golden(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(parity_dir().join(name)).unwrap()).unwrap()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn morphology_matches_python_edition() {
    let g = golden("morph_golden.json");
    for case in g["builtin"].as_array().unwrap() {
        let w = case[0].as_str().unwrap();
        assert_eq!(dictz::morph::builtin_candidates(w), strs(&case[1]), "{w}");
    }
    for (name, cases) in g["hunspell"].as_object().unwrap() {
        let h =
            dictz::morph::Hunspell::new(&parity_dir().join("hunspell").join(format!("{name}.aff")));
        for case in cases.as_array().unwrap() {
            let w = case[0].as_str().unwrap();
            assert_eq!(h.stems(w), strs(&case[1]), "{name} {w}");
        }
    }
}

#[test]
fn transliteration_matches_python_edition() {
    let g = golden("translit_golden.json");
    for c in g["cases"].as_array().unwrap() {
        let (w, code) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
        assert_eq!(
            dictz::translit::transliterate(w, code),
            c[2].as_str().unwrap(),
            "{w} {code}"
        );
    }
    let codes: Vec<String> = ["ru", "el", "de", "ja-hira"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for c in g["alternatives"].as_array().unwrap() {
        let w = c[0].as_str().unwrap();
        assert_eq!(dictz::translit::alternatives(w, &codes), strs(&c[1]), "{w}");
    }
}

fn record(v: &Value) -> dictz::exchange::Record {
    dictz::exchange::Record {
        word: v["word"].as_str().unwrap().to_string(),
        time: v["time"].as_f64().unwrap_or(0.0),
        count: v.get("count").and_then(|c| c.as_i64()),
        note: v.get("note").and_then(|n| n.as_str()).map(String::from),
        folder: v.get("folder").and_then(|n| n.as_str()).map(String::from),
        definition: v
            .get("definition")
            .and_then(|n| n.as_str())
            .map(String::from),
    }
}

#[test]
fn export_import_matches_python_edition() {
    use dictz::exchange::{export, format_of, parse};
    let g = golden("exchange_golden.json");
    for e in g["exports"].as_array().unwrap() {
        let (kind, fmt) = (e[0].as_str().unwrap(), e[1].as_str().unwrap());
        let recs: Vec<_> = g[kind].as_array().unwrap().iter().map(record).collect();
        assert_eq!(
            export(kind, &recs, fmt),
            e[2].as_str().unwrap(),
            "{kind} {fmt}"
        );
        let back: Vec<_> = e[3].as_array().unwrap().iter().map(record).collect();
        assert_eq!(
            parse(e[2].as_str().unwrap(), fmt),
            back,
            "{kind} {fmt} parse"
        );
    }
    for e in g["inputs"].as_array().unwrap() {
        let fmt = e[0].as_str().unwrap();
        let back: Vec<_> = e[2].as_array().unwrap().iter().map(record).collect();
        assert_eq!(parse(e[1].as_str().unwrap(), fmt), back, "input {fmt}");
    }
    for e in g["format_of"].as_array().unwrap() {
        assert_eq!(format_of(e[0].as_str().unwrap()), e[1].as_str().unwrap());
    }
    // the history database: export and import again
    let h = dictz::history::HistoryStore::open_in_memory().unwrap();
    h.record("apple", "").unwrap();
    h.record("apple", "").unwrap();
    let items = h.history_items(10).unwrap();
    assert_eq!(items[0].2, 2);
    let h2 = dictz::history::HistoryStore::open_in_memory().unwrap();
    assert_eq!(h2.import_history(&items).unwrap(), 1);
    assert_eq!(
        h2.import_favorites(&[("kalem".into(), 0.0, "pen".into(), "okul".into())])
            .unwrap(),
        1
    );
    assert_eq!(h2.get_note("kalem").unwrap(), "pen");
    assert_eq!(h2.folder_of("kalem").unwrap(), "okul");
}

#[test]
fn sources_match_python_edition() {
    use dictz::sources::*;
    let g = golden("extra_sources_golden.json");
    let p = &g["prefs"];
    let set = Settings {
        wikipedia: strs(&p["sources.wikipedia"]),
        dict_servers: strs(&p["sources.dict_servers"]),
        lingualibre: strs(&p["sources.lingualibre"]),
        forvo_key: p["sources.forvo_key"].as_str().unwrap().into(),
        forvo_langs: strs(&p["sources.forvo_langs"]),
        programs: strs(&p["sources.programs"]),
        websites: strs(&p["sources.websites"]),
    };
    let ours: Vec<Vec<String>> = configured(&set)
        .into_iter()
        .map(|s| vec![s.kind, s.name, s.target, s.extra])
        .collect();
    let theirs: Vec<Vec<String>> = g["configured"]
        .as_array()
        .unwrap()
        .iter()
        .map(strs)
        .collect();
    assert_eq!(ours, theirs);
    let w = g["word"].as_str().unwrap();
    assert_eq!(
        vec![
            mediawiki_url("https://en.wikipedia.org/w", w),
            mediawiki_url("https://tr.wiktionary.org/w", w)
        ],
        strs(&g["mediawiki_url"])
    );
    assert_eq!(
        vec![
            website_url("https://x.org/?q=%GDWORD%&a=1", w),
            website_url("https://y.org/w/", w)
        ],
        strs(&g["website_url"])
    );
    assert_eq!(
        lingualibre_url("eng", "a.b(c)"),
        g["lingualibre_url"].as_str().unwrap()
    );
    assert_eq!(forvo_url("K Y", "en", w), g["forvo_url"].as_str().unwrap());
    for c in g["mediawiki"].as_array().unwrap() {
        assert_eq!(
            parse_mediawiki(c[0].as_str().unwrap(), c[1].as_str().unwrap()),
            c[2].as_str().unwrap()
        );
    }
    let ll = &g["lingualibre"];
    assert_eq!(
        parse_lingualibre(ll[0].as_str().unwrap(), "eng", "house"),
        strs(&ll[1])
    );
    let fv = &g["forvo"];
    let theirs: Vec<(String, String)> = fv[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x[0].as_str().unwrap().into(), x[1].as_str().unwrap().into()))
        .collect();
    assert_eq!(parse_forvo(fv[0].as_str().unwrap()), theirs);
    let dc = &g["dict"];
    let theirs: Vec<(String, String)> = dc[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x[0].as_str().unwrap().into(), x[1].as_str().unwrap().into()))
        .collect();
    assert_eq!(parse_dict_response(dc[0].as_str().unwrap()), theirs);
    for c in g["split"].as_array().unwrap() {
        let cmd = c[0].as_str().unwrap();
        assert_eq!(split_command(cmd), strs(&c[1]), "{cmd}");
        assert_eq!(program_args(cmd, "w x"), strs(&c[2]), "{cmd}");
    }
    assert_eq!(
        sound_article(&[
            ("https://a/b.ogg".into(), "b <1>".into()),
            ("3.mp3".into(), "x/3.mp3".into())
        ]),
        g["sound_article"].as_str().unwrap()
    );
    assert_eq!(
        website_article("G", "https://g/?q=a&b", "a&b"),
        g["website_article"].as_str().unwrap()
    );
}

#[test]
fn sound_folders_find_words() {
    let dir = std::env::temp_dir().join(format!("dictz-sf-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("en")).unwrap();
    std::fs::write(dir.join("en").join("House.mp3"), b"ID3x").unwrap();
    let sf = dictz::sources::SoundFolders::new(&[dir.display().to_string()]);
    let body = sf.lookup("house");
    assert!(body.contains("href=\"sound://0.mp3\""), "{body}");
    assert_eq!(sf.read("0.mp3").unwrap(), b"ID3x");
    assert!(sf.lookup("nothing").is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn anki_request_matches_python_edition() {
    let g = golden("anki_golden.json");
    let p = &g["prefs"];
    let s = dictz::anki::Settings {
        url: String::new(),
        deck: p["anki.deck"].as_str().unwrap().into(),
        model: p["anki.model"].as_str().unwrap().into(),
        front_field: p["anki.front_field"].as_str().unwrap().into(),
        back_field: p["anki.back_field"].as_str().unwrap().into(),
        tags: p["anki.tags"].as_str().unwrap().into(),
        allow_duplicates: p["anki.allow_duplicates"].as_bool().unwrap(),
    };
    assert_eq!(
        dictz::anki::note_back("pen\n<pencil> & co\n"),
        g["back"].as_str().unwrap()
    );
    assert_eq!(
        dictz::anki::note_request(&s, "Ice cream!", "x", Some(("a/ice.MP3", b"\x00\x01snd"))),
        g["with_sound"]
    );
    assert_eq!(
        dictz::anki::note_request(&s, "kalem", g["back"].as_str().unwrap(), None),
        g["request"]
    );
    for c in g["errors"].as_array().unwrap() {
        assert_eq!(
            dictz::anki::answer_error(c[0].as_str().unwrap()),
            c[1].as_str().map(String::from)
        );
    }
}

#[test]
fn changeable_shortcuts_match_python_edition() {
    use dictz::shortcuts::*;
    let g = golden("shortcuts_golden.json");
    let ours: Vec<Vec<String>> = ACTIONS
        .iter()
        .map(|(a, b, c)| vec![a.to_string(), b.to_string(), c.to_string()])
        .collect();
    let theirs: Vec<Vec<String>> = g["actions"].as_array().unwrap().iter().map(strs).collect();
    assert_eq!(ours, theirs);
    let lines = strs(&g["lines"]);
    let ov: Vec<(String, String)> = g["overrides"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().into()))
        .collect();
    assert_eq!(overrides(&lines), ov);
    let eff = effective(&lines);
    let theirs: Vec<(String, String)> = g["effective"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().into()))
        .collect();
    assert_eq!(eff, theirs);
    assert_eq!(to_lines(&eff), strs(&g["to_lines"]));
    let cf: Vec<(String, Vec<String>)> = g["conflicts"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), strs(v)))
        .collect();
    assert_eq!(conflicts(&eff), cf);
    let rows_theirs: Vec<(String, String)> = g["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x[0].as_str().unwrap().into(), x[1].as_str().unwrap().into()))
        .collect();
    assert_eq!(rows(&lines), rows_theirs);
}

// ------------------------------------------------------------------ 0.3.8

#[test]
fn voices_match_python_edition() {
    use dictz::voices;
    let g = golden("voices_golden.json");
    assert_eq!(
        std::fs::read(parity_dir().join("../../../dictz/resources/voices.json")).unwrap(),
        voices::CATALOG_JSON.as_bytes(),
        "dictz-rs/src/voices.json is the Python edition's catalog"
    );
    assert_eq!(strs(&g["languages"]), voices::languages());
    for n in g["names"].as_array().unwrap() {
        let l = n[0].as_str().unwrap();
        assert_eq!(n[1].as_str().unwrap(), voices::language_name(l));
        assert_eq!(n[2].as_str().unwrap(), voices::sample(l));
    }
    for n in g["voices_for"].as_array().unwrap() {
        assert_eq!(strs(&n[1]), voices::voices_for(n[0].as_str().unwrap()));
    }
    for n in g["describe"].as_array().unwrap() {
        assert_eq!(
            n[1].as_str().unwrap(),
            voices::describe(n[0].as_str().unwrap())
        );
    }
    assert_eq!(
        g["archive_url"].as_str().unwrap(),
        voices::archive_url("tr_TR-dfki-medium")
    );
    for n in g["lang_code"].as_array().unwrap() {
        assert_eq!(
            n[1].as_str().unwrap(),
            voices::lang_code(n[0].as_str().unwrap()),
            "{n}"
        );
    }
    for n in g["voice_lang"].as_array().unwrap() {
        let pair = n[0]
            .as_array()
            .map(|p| (p[0].as_str().unwrap(), p[1].as_str().unwrap()));
        assert_eq!(
            n[2].as_str().unwrap(),
            voices::voice_lang(pair, n[1].as_str().unwrap()),
            "{n}"
        );
    }
    for n in g["spoken"].as_array().unwrap() {
        assert_eq!(
            n[1].as_str().unwrap(),
            voices::spoken_text(n[0].as_str().unwrap(), 300),
            "{n}"
        );
    }
    let lines = strs(&g["lines"]);
    let ov: serde_json::Map<String, Value> = voices::overrides(&lines)
        .into_iter()
        .map(|(k, v)| (k, Value::from(v)))
        .collect();
    let mut want: Vec<(String, String)> = g["overrides"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect();
    want.sort();
    let mut got: Vec<(String, String)> = ov
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect();
    got.sort();
    assert_eq!(want, got);
    for n in g["chosen"].as_array().unwrap() {
        assert_eq!(
            n[1].as_str().unwrap(),
            voices::chosen(&lines, n[0].as_str().unwrap())
        );
    }
    let sc = g["set_choice"].as_array().unwrap();
    assert_eq!(
        strs(&sc[0]),
        voices::set_choice(&lines, "ru", "ru_RU-irina-medium")
    );
    assert_eq!(
        strs(&sc[1]),
        voices::set_choice(&lines, "en", "en_US-ryan-medium")
    );
    assert_eq!(strs(&sc[2]), voices::set_choice(&[], "tr", "off"));
    let cn = strs(&g["cache_name"]);
    assert_eq!(cn[0], voices::cache_name("tr_TR-dfki-medium", 1.0, "kalem"));
    assert_eq!(cn[1], voices::cache_name("en_US-ryan-medium", 1.25, "çay"));
    let wav = voices::wav_bytes(22050, &[1, 0, 0xff, 0x7f]);
    let hex: String = wav.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(g["wav"].as_str().unwrap(), hex);
    for n in g["utterance"].as_array().unwrap() {
        assert_eq!(
            n[1].as_str().unwrap(),
            voices::utterance(n[0].as_str().unwrap())
        );
    }
    let pd = g["padded"].as_array().unwrap();
    assert_eq!(
        pd[0].as_u64().unwrap() as usize,
        voices::padded(22050, &[1, 0]).len()
    );
    assert_eq!(
        pd[1].as_u64().unwrap() as usize,
        voices::padded(16000, &[1, 0]).len()
    );
}

#[cfg(feature = "center")]
#[test]
fn voice_archive_unpacks_safely() {
    use dictz::voices;
    let dir = std::env::temp_dir().join(format!("dictz-voice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = "tr_TR-dfki-medium";
    let archive = dir.join("a.tar.bz2");
    {
        let f = std::fs::File::create(&archive).unwrap();
        let bz = bzip2::write::BzEncoder::new(f, bzip2::Compression::fast());
        let mut tar = tar::Builder::new(bz);
        let mut add = |name: &str, data: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            tar.append_data(&mut h, name, data).unwrap();
        };
        add(
            &format!("vits-piper-{key}/{key}.onnx"),
            &vec![0u8; 1_100_000],
        );
        add(&format!("vits-piper-{key}/tokens.txt"), b"_ 0\n");
        add(&format!("vits-piper-{key}/espeak-ng-data/phontab"), b"x");
        tar.into_inner().unwrap().finish().unwrap();
    }
    let where_ = dir.join("voices");
    std::fs::create_dir_all(&where_).unwrap();
    voices::unpack(&archive, key, &where_).unwrap();
    assert!(voices::installed(key, &where_));
    assert_eq!(voices::installed_voices(&where_), vec![key.to_string()]);
    // one espeak-ng-data for every voice, kept when a voice is deleted (0.3.9)
    assert!(where_.join("espeak-ng-data").is_dir());
    assert!(!where_.join(key).join("espeak-ng-data").exists());
    voices::remove(key, &where_);
    assert!(!voices::installed(key, &where_));
    let _ = std::fs::remove_dir_all(&dir);
}
