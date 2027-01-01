//! 0.4.3: full-text search, converter, groups, web service — the same results
//! as the Python edition (`../tests/data/parity/tools_golden.json`), and the
//! repair.
#![cfg(feature = "center")]

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use dictz::convert::{self, Book};
use dictz::groups::Groups;
use dictz::index::IndexStore;
use dictz::media::MediaResolver;
use dictz::query::{open_dictionary, QueryManager};
use dictz::{fulltext, matching, repair, serve};
use serde_json::{json, Value};

fn parity() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity")
}

fn golden() -> Value {
    serde_json::from_str(&std::fs::read_to_string(parity().join("tools_golden.json")).unwrap())
        .unwrap()
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dictz-tools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn md5(data: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn files(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, base, out);
        } else {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy();
            out.push((rel.replace('\\', "/"), md5(&std::fs::read(&p).unwrap())));
        }
    }
}

#[test]
fn queries_and_texts() {
    let g = golden();
    for (k, want) in g["match"].as_object().unwrap() {
        let (mode, q) = k.split_once('|').unwrap();
        assert_eq!(
            fulltext::match_query(q, mode),
            want.as_str().unwrap(),
            "{k}"
        );
    }
    for (t, want) in g["index_text"].as_object().unwrap() {
        assert_eq!(fulltext::index_text(t), want.as_str().unwrap());
    }
    for (p, want) in g["regex_of"].as_object().unwrap() {
        assert_eq!(matching::regex_of(p), want.as_str());
    }
    for (k, want) in g["hosts"].as_object().unwrap() {
        let (h, b) = k.split_once('|').unwrap();
        assert_eq!(serve::host_allowed(h, b), want.as_bool().unwrap(), "{k}");
    }
    for p in g["meanings"].as_array().unwrap() {
        assert_eq!(json!(convert::meanings(p[0].as_str().unwrap())), p[1]);
    }
    for p in g["dsl_lines"].as_array().unwrap() {
        assert_eq!(json!(convert::dsl_lines(p[0].as_str().unwrap())), p[1]);
    }
    assert_eq!(
        std::fs::read(parity().join("../../../dictz/resources/serve.html")).unwrap(),
        include_bytes!("../src/serve.html")
    );
}

#[test]
fn converted_files_are_identical() {
    let g = golden();
    let mut books: Vec<Book> = Vec::new();
    for ext in ["tsv", "csv", "json", "txt"] {
        let want = &g["lists"][ext];
        let b = convert::read_list(want["text"].as_str().unwrap(), ext, "list").unwrap();
        assert_eq!(b.name, want["name"].as_str().unwrap());
        assert_eq!(b.source, want["from"].as_str().unwrap());
        assert_eq!(b.target, want["to"].as_str().unwrap());
        assert_eq!(json!(b.entries), want["entries"]);
        assert_eq!(json!(b.synonyms), want["synonyms"]);
        books.push(b);
    }
    let path = parity().join("sample.dsl");
    let mut d = open_dictionary(&path).unwrap();
    d.load().unwrap();
    let sample = convert::from_dictionary(d.as_ref(), Some(MediaResolver::for_dictionary(&path)));
    let mut all = vec![sample.clone()];
    all.extend(books);
    let without: HashSet<String> = ["apples".to_string()].into();
    let everything = [
        ("sample", sample.clone()),
        ("merged", convert::merge(all, "")),
        (
            "kept",
            convert::keep(
                convert::merge(vec![sample.clone()], ""),
                "^[a-m]",
                None,
                Some(&without),
            )
            .unwrap(),
        ),
        ("reversed", convert::reverse(&sample, "")),
    ];
    let work = temp("convert");
    let mut got: Vec<(String, String)> = Vec::new();
    for (key, b) in &everything {
        for fmt in convert::FORMATS {
            let dir = work.join(key).join(fmt);
            convert::write(b, &dir.join("x"), fmt, true).unwrap();
            let mut out = Vec::new();
            files(&dir, &dir, &mut out);
            got.extend(
                out.into_iter()
                    .map(|(f, h)| (format!("{key}/{fmt}/{f}"), h)),
            );
        }
    }
    let want = g["files"].as_object().unwrap();
    for (f, h) in &got {
        assert_eq!(want.get(f).and_then(Value::as_str), Some(h.as_str()), "{f}");
    }
    assert_eq!(got.len(), want.len());
    let _ = std::fs::remove_dir_all(work);
}

fn manager(data: &Path) -> QueryManager {
    let index = IndexStore::open(&data.join("dictz_index.db")).unwrap();
    let mut qm = QueryManager::new(Some(index));
    for f in ["sample.dsl", "sample.bgl", "stardict/sample.ifo"] {
        qm.add_dictionary(parity().join(f), false).unwrap();
    }
    qm
}

#[test]
fn search_groups_and_service() {
    let g = golden();
    let data = temp("search");
    let mut qm = manager(&data);
    let rows: Vec<(String, String)> = qm
        .loaded_names()
        .into_iter()
        .map(|n| (qm.dict_id(&n), n))
        .collect();
    for (k, want) in g["search"].as_object().unwrap() {
        let (mode, q) = k.split_once('|').unwrap();
        let hits = fulltext::search(&data, &rows, q, mode, 10, &mut |_, _, _| true).unwrap();
        let got: Vec<Value> = hits
            .iter()
            .map(|h| json!([h.dictionary, h.headword, h.snippet]))
            .collect();
        assert_eq!(json!(got), *want, "{k}");
    }
    for (q, want) in g["phrases"].as_object().unwrap() {
        assert_eq!(json!(qm.phrase_parts(q, None)), *want, "{q}");
    }
    for (p, want) in g["regex"].as_object().unwrap() {
        assert_eq!(json!(qm.regex_matches(p, 5)), *want, "{p}");
    }
    let mut gr = Groups::open(None);
    let id = |i: usize| rows[i].0.clone();
    gr.set("Tıp", &[id(0), id(1), id(0)]);
    gr.set("B", &[id(2)]);
    gr.set_active("Tıp");
    let text = gr
        .to_text()
        .replace(&id(0), "ID0")
        .replace(&id(1), "ID1")
        .replace(&id(2), "ID2");
    assert_eq!(text, g["groups"].as_str().unwrap());
    qm.set_group(Some(&gr.ids("Tıp")));
    let words: Vec<String> = qm.suggest("g", 20).into_iter().map(|s| s.word).collect();
    assert_eq!(json!(words), g["group_words"]);
    qm.set_group(None);
    let mut s = serve::Service {
        qm,
        data_dir: Some(data.clone()),
        cutoff: 60.0,
        forms: None,
    };
    for (t, want) in g["serve"].as_object().unwrap() {
        let (status, mime, body) = s.answer(t);
        assert_eq!(json!(status), want[0], "{t}");
        assert_eq!(json!(mime), want[1], "{t}");
        if mime.contains("json") {
            let v: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(v, want[2], "{t}");
        } else {
            assert_eq!(json!(md5(&body)), want[2], "{t}");
        }
    }
    let mut me = dictz::dictserve::Session::default();
    for c in g["dict"].as_array().unwrap() {
        let got = me
            .answer(&mut s, c[0].as_str().unwrap())
            .replace(env!("CARGO_PKG_VERSION"), "VERSION");
        assert_eq!(got, c[1].as_str().unwrap(), "{}", c[0]);
    }
    for c in g["of_day"].as_array().unwrap() {
        let e = s.qm.word_of_day(c[0].as_i64().unwrap());
        let got = e.map_or(Value::Null, |e| json!([e.dictionary_id, e.headword]));
        assert_eq!(got, c[1], "{}", c[0]);
    }
    let first = s.qm.loaded_names()[0].clone();
    s.qm.set_enabled(&first, false);
    for (w, want) in g["hidden"].as_object().unwrap() {
        assert_eq!(json!(s.qm.hidden_in(w)), *want, "{w}");
    }
    s.qm.set_enabled(&first, true);
    for (w, want) in g["chinese"].as_object().unwrap() {
        assert_eq!(json!(dictz::chinese::alternatives(w)), *want, "{w}");
    }
    s.qm.close_all();
    drop(s);
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn repair_moved_damaged_leftover() {
    let work = temp("repair");
    let data = work.join("data");
    std::fs::create_dir_all(work.join("a")).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::copy(parity().join("sample.dsl"), work.join("a/sample.dsl")).unwrap();
    let mut qm = QueryManager::new(Some(
        IndexStore::open(&data.join("dictz_index.db")).unwrap(),
    ));
    let name = qm.add_dictionary(work.join("a/sample.dsl"), false).unwrap();
    let old = qm.dict_id(&name);
    Groups::open(Some(&data)).set("G", std::slice::from_ref(&old));
    qm.close_all();
    std::fs::rename(work.join("a"), work.join("b")).unwrap();
    std::fs::write(data.join("articles/dead.db"), b"x").unwrap();
    let index = qm.index.take().unwrap();
    let rows = index.list_dictionaries(false).unwrap();
    let found = repair::check_data(&data, &rows, &[], true);
    let kinds: Vec<&str> = found.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, ["moved", "leftover"]);
    assert!(found.iter().all(|p| repair::fix_data(&data, &index, p)));
    let rows = index.list_dictionaries(false).unwrap();
    assert!(rows[0].path.ends_with("b/sample.dsl"));
    assert_ne!(rows[0].id, old);
    assert_eq!(Groups::open(Some(&data)).ids("G"), [rows[0].id.clone()]);
    assert_eq!(repair::check_data(&data, &rows, &[], true), []);
    let mut qm = QueryManager::new(Some(index));
    qm.restore_from_index();
    assert_eq!(qm.search("apple", true).len(), 1);
    drop(qm);
    let _ = std::fs::remove_dir_all(work);
}

/// 0.4.3: the picture course asks the same steps in both editions.
#[test]
fn course_plans() {
    use dictz::course;
    let g: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/../tests/data/parity/course_golden.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    for (key, want) in g["plans"].as_object().unwrap() {
        let k: Vec<&str> = key.split('|').collect();
        let n: usize = k[2].parse().unwrap();
        let unit = course::load().unit(k[1]).unwrap();
        let got: Vec<serde_json::Value> = course::plan(unit, n, k[0], 7 + n as u64, n != 1)
            .iter()
            .map(|s| {
                let o: Vec<&str> = s.options.iter().map(|o| o.id.as_str()).collect();
                serde_json::json!([s.ask.id(), s.word.id, o, s.letters])
            })
            .collect();
        assert_eq!(&serde_json::Value::Array(got), want, "{key}");
    }
    for (w, want) in g["letters"].as_object().unwrap() {
        assert_eq!(&serde_json::json!(course::letters(w)), want, "{w}");
    }
    for c in g["same"].as_array().unwrap() {
        let (a, b) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
        assert_eq!(course::same(a, b), c[2].as_bool().unwrap(), "{a} {b}");
    }
}

// ------------------------------------------------------------------ 0.4.4

#[test]
fn system_voice_like_python() {
    use dictz::sysvoice;
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(parity().join("sysvoice_golden.json")).unwrap(),
    )
    .unwrap();
    let extra: Vec<Value> = sysvoice::EXTRA
        .iter()
        .map(|(l, n, h)| json!([l, n, h]))
        .collect();
    assert_eq!(g["extra"], Value::Array(extra));
    let listing = g["listing"].as_str().unwrap();
    for x in g["mac_voice"].as_array().unwrap() {
        let l = x[0].as_str().unwrap();
        assert_eq!(x[1], sysvoice::mac_voice(listing, l), "{l}");
    }
    for x in g["command"].as_array().unwrap() {
        let s = |i: usize| x[0][i].as_str().unwrap();
        let (args, env) = sysvoice::command(
            s(0),
            s(1),
            s(2),
            s(3),
            x[0][4].as_f64().unwrap(),
            s(5),
            s(6),
        );
        let env: serde_json::Map<String, Value> =
            env.into_iter().map(|(k, v)| (k, Value::from(v))).collect();
        assert_eq!(x[1], json!([args, env]));
    }
}

#[test]
fn statistics_and_compact() {
    use dictz::stats;
    let d = temp("stats");
    let mut qm = QueryManager::new(Some(IndexStore::open(&d.join("dictz_index.db")).unwrap()));
    for f in ["sample.dsl", "sample.bgl", "stardict/sample.ifo"] {
        qm.add_dictionary(parity().join(f), true).unwrap();
    }
    let index = qm.index.as_ref().unwrap();
    let st = stats::build(&d, index, &index.list_dictionaries(false).unwrap());
    let r = st
        .dictionaries
        .iter()
        .find(|r| r.name == "dictz parity sample")
        .unwrap();
    assert_eq!(
        (r.format.as_str(), r.pair.as_str(), r.words, r.on),
        ("dsl", "EN → TR", 7, true)
    );
    let dsl = std::fs::metadata(parity().join("sample.dsl"))
        .unwrap()
        .len();
    assert!(r.files > dsl && r.data > 0 && st.databases > 0);
    let n: usize = stats::totals(&st, false).iter().map(|x| x.1).sum();
    assert_eq!(n, 3);
    let h: Vec<String> = [0, 5, 640 << 10, 1536 << 10, 23 << 20, 3 << 30]
        .into_iter()
        .map(stats::human)
        .collect();
    assert_eq!(h, ["0 KB", "1 KB", "640 KB", "1.5 MB", "23 MB", "3.0 GB"]);
    stats::compact(&d);
    assert!(!qm.search("apple", true).is_empty());
    drop(qm);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn zipped_sound_pack_and_own_media() {
    use dictz::sources::SoundFolders;
    use std::io::Write;
    let d = temp("sounds");
    std::fs::write(d.join("go.wav"), b"GO").unwrap();
    std::fs::write(d.join("broken.zip"), b"PK no zip").unwrap();
    let mut z = zip::ZipWriter::new(std::fs::File::create(d.join("en.zip")).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [
        ("a/House.mp3", "HOUSE"),
        ("a/read.txt", "no"),
        ("go.ogg", "OGG"),
    ] {
        z.start_file(n, o).unwrap();
        z.write_all(b.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    let f = SoundFolders::new(&[d.to_string_lossy().into_owned()]);
    assert_eq!(f.len(), 3);
    assert!(f.lookup("house").contains("en/House.mp3"));
    assert_eq!(f.read("0.mp3").unwrap(), b"HOUSE");
    f.lookup("go");
    let mut two = [f.read("1.ogg"), f.read("2.wav")].map(|x| x.unwrap_or_default());
    two.sort();
    assert_eq!(two, [b"GO".to_vec(), b"OGG".to_vec()]);
    let one = SoundFolders::new(&[d.join("en.zip").to_string_lossy().into_owned()]);
    assert_eq!(one.len(), 2);

    let pic = d.join("Elma ağacı!.PNG");
    let own = d.join("my");
    std::fs::write(&pic, b"one").unwrap();
    for _ in 0..2 {
        let tag = convert::take_media(&pic, &own).unwrap();
        assert_eq!(tag, "<img src=\"Elma_ağacı.png\">");
    }
    std::fs::write(&pic, b"two").unwrap();
    let tag = convert::take_media(&pic, &own).unwrap();
    assert_eq!(tag, "<img src=\"Elma_ağacı_2.png\">");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn speed_limit_and_voice_of_a_dictionary() {
    use dictz::{center::net::pause, voices};
    assert_eq!(pause(1 << 20, 1.0, 0), 0.0);
    assert_eq!(pause(1 << 20, 1.0, 512), 1.0);
    assert_eq!(pause(1 << 20, 9.0, 512), 0.0);
    let pair = Some(("EN", "TR"));
    assert_eq!(voices::lang_for("", pair, "house"), "en");
    assert_eq!(voices::lang_for("de", pair, "house"), "de");
    assert_eq!(voices::lang_for("off", pair, "house"), "");
    assert_eq!(voices::chosen(&[], "he"), "off");
    assert_eq!(
        voices::chosen(&["he = system-he".into()], "he"),
        "system-he"
    );
}

#[test]
fn the_language_of_a_text() {
    use dictz::voices::text_lang;
    let known = |w: &str| -> Vec<String> {
        match w.to_lowercase().as_str() {
            "the" => vec!["en".into()],
            "light" => vec!["en".into(), "fr".into()],
            "le" => vec!["fr".into()],
            _ => vec![],
        }
    };
    assert_eq!(text_lang("The light, le", known, ""), "en");
    assert_eq!(text_lang("привет", |_| vec![], ""), "ru");
    assert_eq!(text_lang("xyz", |_| vec![], "de"), "de");
    assert_eq!(text_lang("xyz", |_| vec![], ""), "");
}

#[test]
fn teaching_words_like_python() {
    use dictz::study::{self, Drill, Entry, Studied, StudyWord};
    let path = std::env::var("DICTZ_STUDY_GOLDEN").unwrap_or_else(|_| {
        format!(
            "{}/../tests/data/parity/study_golden.json",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let g: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    let entries =
        |w: &str| -> Vec<Entry> { serde_json::from_value(g["entries"][w].clone()).unwrap() };
    for f in g["facts"].as_array().unwrap() {
        let (word, lang, native) = (text(&f["word"]), text(&f["lang"]), text(&f["native"]));
        let x = study::facts(&word, &lang, &native, &entries(&word));
        let w = StudyWord {
            key: if lang.is_empty() {
                "*".into()
            } else {
                lang.clone()
            },
            lang: lang.clone(),
            word: word.clone(),
            ..Default::default()
        };
        let s = Studied::new(w, x);
        let x = &s.facts;
        let got = serde_json::json!({
            "word": word, "lang": lang, "native": native, "senses": x.senses, "examples": x.examples, "ipa": x.ipa,
            "forms": x.forms, "near": x.near, "source": x.source, "own": x.own, "of": x.lang, "meaning": s.meaning,
            "gap": s.gap(), "form": s.is_form(),
        });
        assert_eq!(&got, f);
    }
    for r in g["rounds"].as_array().unwrap() {
        let (lang, native) = (text(&r["lang"]), text(&r["native"]));
        let t = study::topics(&lang, &native);
        let t = t.iter().find(|t| r["group"] == t.id.as_str()).unwrap();
        assert_eq!(r["count"], t.words.len());
        let pool: Vec<Studied> = t.words[..t.words.len().min(14)]
            .iter()
            .map(|w| {
                let f = study::facts(&w.word, &lang, &native, &entries("house"));
                Studied::new(w.clone(), f)
            })
            .collect();
        let old: Vec<_> = pool[5..pool.len().min(10)]
            .iter()
            .cloned()
            .zip(0..)
            .collect();
        let seed = r["seed"].as_u64().unwrap();
        let mut dice = dictz::course::Dice::new(seed);
        let steps = study::plan(&pool[..5], &old, &pool, &native, &mut dice, seed == 3);
        let got: Vec<_> = steps
            .iter()
            .map(|s| {
                let o: Vec<_> = s.options.iter().map(|o| &o.word.word).collect();
                serde_json::json!([s.drill.id(), s.item.word.word, o, s.letters])
            })
            .collect();
        assert_eq!(serde_json::json!(got), r["steps"]);
        assert!(steps.iter().any(|s| s.drill == Drill::Card));
    }
    for l in g["lists"].as_array().unwrap() {
        let got: Vec<_> = study::lists(l[0].as_str().unwrap(), "tr")
            .iter()
            .map(|t| {
                let w = &t.words[7];
                serde_json::json!([t.id, t.words.len(), w.word, w.reading, w.meaning])
            })
            .collect();
        assert_eq!(serde_json::json!(got), l[1]);
    }
    for w in g["written"].as_array().unwrap() {
        assert_eq!(
            w[2],
            study::written(w[0].as_str().unwrap(), w[1].as_str().unwrap())
        );
    }
    for s in g["spots"].as_array().unwrap() {
        let got = study::spot(
            s[0].as_str().unwrap(),
            s[1].as_str().unwrap(),
            s[2].as_str().unwrap(),
        );
        assert_eq!(s[3], serde_json::json!(got));
    }
}
