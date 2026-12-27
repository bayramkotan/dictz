//! The Dictionary Center against the Python edition: the same answers
//! (`tests/data/center/`) give the same entries (`center_golden.json`), the
//! same licence table, built-in sources and language codes; and the steps
//! (sources file, install, setup archive, catalog build) work end to end.
#![cfg(feature = "center")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use dictz::center::adapters::{self, FileFetch};
use dictz::center::model::{normalize, Entry};
use dictz::center::sources::{builtin, clean, Sources};
use dictz::center::{install, langs, licenses, transfer};
use serde_json::{json, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("data")
}

fn fixtures() -> (Vec<dictz::center::sources::Source>, FileFetch) {
    let fx: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("center/fixtures.json")).unwrap(),
    )
    .unwrap();
    let sources = fx["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(clean)
        .collect();
    let mut map = HashMap::new();
    for (k, v) in fx["responses"].as_object().unwrap() {
        map.insert(k.clone(), root().join("center").join(v.as_str().unwrap()));
    }
    (sources, FileFetch { map })
}

/// A password for one test, another one every time.
fn made_up() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    format!("p{:x}", t.as_nanos())
}

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("dictz-center-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn adapters_match_the_python_golden_file() {
    let (sources, http) = fixtures();
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("parity/center_golden.json")).unwrap(),
    )
    .unwrap();
    let nobody = String::new(); // no sign-in
    for s in &sources {
        let got: Vec<Value> = adapters::read(s, &http, &nobody, &nobody)
            .unwrap()
            .iter()
            .map(Entry::to_value)
            .collect();
        assert_eq!(Value::Array(got), want[&s.id], "source {}", s.id);
    }
}

#[test]
fn licences_sources_languages_match_python() {
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("parity/licenses_golden.json")).unwrap(),
    )
    .unwrap();
    let got: Vec<Value> = licenses::all()
        .iter()
        .map(|l| json!({"id": l.id, "name": l.name, "url": l.url, "status": l.status, "attribution": l.attribution,
                        "share_alike": l.share_alike, "commercial": l.commercial}))
        .collect();
    assert_eq!(Value::Array(got), want);
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("parity/sources_golden.json")).unwrap(),
    )
    .unwrap();
    let got: Vec<Value> = builtin().iter().map(|s| s.to_value()).collect();
    assert_eq!(Value::Array(got), want);
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("parity/langs_golden.json")).unwrap(),
    )
    .unwrap();
    for (k, v) in want.as_object().unwrap() {
        assert_eq!(langs::norm(k), v.as_str().unwrap(), "{}", k);
    }
}

#[test]
fn archive_org_items_resolve() {
    let (_s, http) = fixtures();
    let files = adapters::resolve_archive_org("stardict-en-ru", &http).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(
        files[0]["url"],
        "https://archive.org/download/stardict-en-ru/stardict-en-ru/Mueller.tar.bz2"
    );
}

#[test]
fn sources_file() {
    let t = Tmp::new("src");
    let s = Sources::new(&t.0);
    assert_eq!(s.all().len(), builtin().len());
    let mine = s.add(
        &json!({"name": "My server", "type": "dictz-catalog", "url": "https://me.example/c.json"}),
    );
    assert_eq!(mine.id, "my-server");
    assert_eq!(
        s.add(&json!({"name": "My server", "url": "x"})).id,
        "my-server-2"
    );
    s.update(
        "freedict",
        &json!({"url": "https://mirror/fd.json", "enabled": false}),
    );
    assert!(!s.get("freedict").unwrap().enabled);
    s.remove("huzheng");
    assert!(Sources::new(&t.0).get("huzheng").is_none());
    s.set_default("my-server");
    assert_eq!(s.default_id(), "my-server");
    assert_eq!(s.all()[0].id, "my-server");
    let pw = made_up();
    s.set_secret("my-server", &pw, "");
    assert_eq!(s.secret("my-server"), (pw.clone(), String::new()));
    let out = t.0.join("list.json");
    assert_eq!(s.export(&out, false).unwrap(), 2);
    assert!(!std::fs::read_to_string(&out).unwrap().contains(&pw));
    s.reset();
    assert!(s.get("huzheng").is_some() && s.get("my-server").is_some());
}

fn tiny_tar_xz() -> Vec<u8> {
    // a one-word StarDict set, packed as .tar then .xz, plus an entry that
    // tries to leave the folder
    let mut idx = b"hello\0".to_vec();
    idx.extend_from_slice(&0u32.to_be_bytes());
    idx.extend_from_slice(&5u32.to_be_bytes());
    let ifo = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nbookname=Tiny\nwordcount=1\nidxfilesize={}\nsametypesequence=m\n",
        idx.len()
    );
    let mut tar = tar::Builder::new(Vec::new());
    for (name, data) in [
        ("tiny/tiny.ifo", ifo.as_bytes()),
        ("tiny/tiny.idx", &idx[..]),
        ("tiny/tiny.dict", b"world"),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        tar.append_data(&mut h, name, data).unwrap();
    }
    let raw = tar.into_inner().unwrap();
    let mut out = Vec::new();
    lzma_rs::xz_compress(&mut std::io::Cursor::new(raw), &mut out).unwrap();
    out
}

#[test]
fn install_from_a_local_file_and_uninstall() {
    let t = Tmp::new("inst");
    let data = tiny_tar_xz();
    std::fs::create_dir_all(t.0.join("srv")).unwrap();
    let f = t.0.join("srv/tiny.stardict.tar.xz");
    std::fs::write(&f, &data).unwrap();
    let url = format!("file://{}", f.display());
    let e = normalize(
        &json!({"id": "tiny", "name": "Tiny", "license": "CC0-1.0", "version": "1",
                              "files": [{"url": url, "size": data.len()}]}),
        "test",
        "",
    );
    let inst = install::Installer::new(
        &t.0.join("data"),
        dictz::center::net::Http::new(10.0, ""),
        "",
        true,
        false,
    );
    let mut stages = Vec::new();
    let rec = inst
        .install(&e, &mut |s, _, _| stages.push(s.to_string()), &|| false)
        .unwrap();
    assert!(stages.contains(&"unpack".to_string()));
    let files: Vec<String> = rec["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("tiny.ifo"));
    assert!(inst.installed().contains_key("test:tiny"));
    assert_eq!(inst.history()[0]["status"], "done");
    assert!(inst.record_for_path(Path::new(&files[0])).is_some());
    let newer = Entry {
        version: "2".into(),
        ..e.clone()
    };
    assert_eq!(inst.updates(&[newer]).len(), 1);
    assert!(inst.updates(std::slice::from_ref(&e)).is_empty());
    let folder = rec["folder"].as_str().unwrap().to_string();
    assert!(inst.uninstall("test:tiny", true).is_some());
    assert!(!Path::new(&folder).exists());
}

#[test]
fn unpack_skips_escapes() {
    let t = Tmp::new("zip");
    let z = t.0.join("a.zip");
    {
        let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for n in ["ok/x.dsl", "../bad.dsl", "/abs.dsl"] {
            w.start_file(n, o).unwrap();
            std::io::Write::write_all(&mut w, b"x").unwrap();
        }
        w.finish().unwrap();
    }
    let out = install::unpack(&z, "zip", &t.0.join("out")).unwrap();
    assert_eq!(out.len(), 1);
    assert!(out[0].ends_with("ok/x.dsl"));
}

#[test]
fn catalog_check_finds_problems() {
    let (n, p) = transfer::check_catalog(&json!({"dictionaries": [{"id": "a"}, {"id": "a"}]}));
    assert_eq!(n, 2);
    assert!(p.iter().any(|x| x.contains("twice")));
    assert!(p.iter().any(|x| x.contains("no files")));
}

#[test]
fn setup_archive_round_trip() {
    let t = Tmp::new("setup");
    let a = t.0.join("a");
    std::fs::create_dir_all(&a).unwrap();
    Sources::new(&a).add(&json!({"name": "Mine", "url": "https://me.example/c.json"}));
    let pw = made_up();
    Sources::new(&a).set_secret("mine", &pw, "");
    let out = t.0.join("s.zip");
    let m = transfer::export_setup(
        &out,
        &a,
        &[
            "dictionaries",
            "settings",
            "sources",
            "installed",
            "history",
        ],
    )
    .unwrap();
    assert_eq!(m["dictz-setup"], 1);
    assert!(!String::from_utf8_lossy(&std::fs::read(&out).unwrap()).contains(&pw));
    let b = t.0.join("b");
    let res = transfer::import_setup(&out, &b, false, transfer::PARTS).unwrap();
    assert!(res.sources >= 1);
    assert!(Sources::new(&b).get("mine").is_some());
    // a Python-made archive reads the same way
    assert!(transfer::read_manifest(&out).is_ok());
}

#[test]
fn download_queue_installs_in_the_background() {
    use dictz::center::install::{DownloadQueue, QueueEvent};
    use std::sync::{mpsc, Arc, Mutex};
    let t = Tmp::new("queue");
    let data = tiny_tar_xz();
    std::fs::create_dir_all(t.0.join("srv")).unwrap();
    let f = t.0.join("srv/q.stardict.tar.xz");
    std::fs::write(&f, &data).unwrap();
    let e = normalize(
        &json!({"id": "q", "name": "Q", "license": "CC0-1.0",
                              "files": [format!("file://{}", f.display())]}),
        "test",
        "",
    );
    let inst = Arc::new(install::Installer::new(
        &t.0.join("data"),
        dictz::center::net::Http::new(10.0, ""),
        "",
        true,
        false,
    ));
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let q = DownloadQueue::new(
        Arc::clone(&inst),
        2,
        Arc::new(move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        }),
    );
    q.add(e.clone());
    // queued once while the first waits or runs; a fast machine (the macOS
    // runner) can have finished it already, and then downloading the same
    // dictionary again is allowed — so one or two tasks, never two at once
    q.add(e);
    let mut installed = None;
    while let Ok(ev) = rx.recv_timeout(std::time::Duration::from_secs(20)) {
        if let QueueEvent::Installed(rec, _) = ev {
            installed = Some(rec);
            break;
        }
    }
    let rec = installed.expect("installed");
    assert_eq!(rec["files"].as_array().unwrap().len(), 1);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while q.active() > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    let n = q.snapshot().len();
    assert!(n == 1 || n == 2, "{n} tasks");
    assert!(q.snapshot().iter().all(|t| t.state == "done"));
    assert_eq!(q.active(), 0);
}

#[test]
fn file_links_same_as_python() {
    use dictz::center::net::local_path_text;
    let golden: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("parity/filelinks_golden.json")).unwrap(),
    )
    .unwrap();
    for g in golden.as_array().unwrap() {
        let url = g["url"].as_str().unwrap();
        let want = |k: &str| g[k].as_str().map(String::from);
        assert_eq!(local_path_text(url, false), want("posix"), "{}", url);
        assert_eq!(local_path_text(url, true), want("windows"), "{}", url);
    }
}

#[test]
fn own_files_of_a_dictionary() {
    let p = root().join("parity/sample.dsl");
    let got: Vec<String> = transfer::own_files(&p)
        .iter()
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(got, vec!["sample.dsl", "sample.dsl.files.zip"]);
}

#[test]
fn retired_builtin_addresses_move() {
    // the same case as tests/test_center.py::test_retired_builtin_addresses_move
    let t = Tmp::new("retired");
    let center = t.0.join("center");
    std::fs::create_dir_all(center.join("cache")).unwrap();
    let mut old: Vec<Value> = builtin().iter().map(|s| s.to_value()).collect();
    for s in old.iter_mut() {
        if s["id"] == "huzheng" {
            s["url"] = json!("https://download.huzheng.org/");
            s["enabled"] = json!(false);
        }
        if s["id"] == "dictz-data" {
            s["url"] = json!("https://my.example.org/catalog.json");
        }
    }
    old.push(
        json!({"id": "freemdict", "name": "FreeMdict cloud", "type": "nextcloud-share",
        "url": "https://cloud.freemdict.com/index.php/s/pgKcDcbSDTCzXCs", "builtin": true}),
    );
    old.push(json!({"id": "mine", "name": "Mine", "type": "local", "url": "/x"}));
    std::fs::write(
        center.join("sources.json"),
        json!({"version": 1, "default": "freemdict", "removed": [], "sources": old}).to_string(),
    )
    .unwrap();
    std::fs::write(center.join("cache/huzheng.json"), r#"{"ok": false}"#).unwrap();
    std::fs::write(center.join("cache/freemdict.json"), r#"{"ok": false}"#).unwrap();
    let src = Sources::new(&t.0);
    let hz = src.get("huzheng").unwrap();
    assert_eq!(hz.url, "https://stardict.uber.space/");
    assert!(!hz.enabled);
    assert!(!center.join("cache/huzheng.json").exists());
    assert_eq!(
        src.get("dictz-data").unwrap().url,
        "https://my.example.org/catalog.json"
    );
    // a built-in that was dropped goes, with its cache; the default falls back
    assert!(src.get("freemdict").is_none());
    assert!(src.get("mine").is_some());
    assert!(!center.join("cache/freemdict.json").exists());
    assert_eq!(src.data()["default"], "dictz-data");
}

/// .7z through an installed unpacker (0.3.1), like the Python edition.
#[test]
fn unpack_7z_through_an_installed_tool() {
    let Some(sz) = dictz::audioplay::which("7z") else {
        eprintln!("no 7z here");
        return;
    };
    let root = std::env::temp_dir().join(format!("dictz-7z-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src").join("pack");
    std::fs::create_dir_all(src.join("inner")).unwrap();
    std::fs::write(src.join("a.ifo"), "x").unwrap();
    std::fs::write(src.join("inner").join("b.dsl"), "#NAME x").unwrap();
    let arch = root.join("pack.7z");
    let ok = std::process::Command::new(sz)
        .args(["a", "-y"])
        .arg(&arch)
        .arg("pack")
        .current_dir(root.join("src"))
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok);
    let dest = root.join("out");
    let got = dictz::center::install::unpack(&arch, "7z", &dest).unwrap();
    let mut names: Vec<String> = got
        .iter()
        .map(|p| {
            p.strip_prefix(&dest)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    names.sort();
    assert_eq!(names, ["pack/a.ifo", "pack/inner/b.dsl"]);
    assert!(std::fs::read_dir(&dest)
        .unwrap()
        .flatten()
        .all(|e| !e.file_name().to_string_lossy().starts_with(".unpack-")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn starters_match_the_python_edition() {
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root().join("parity").join(f)).unwrap())
            .unwrap()
    };
    let every: Vec<dictz::center::model::Entry> = read("center_golden.json")
        .as_object()
        .unwrap()
        .values()
        .flat_map(|v| v.as_array().unwrap().clone())
        .map(|e| serde_json::from_value(e).unwrap())
        .collect();
    let golden = read("starter_golden.json");
    for (k, want) in golden.as_object().unwrap() {
        let (own, ls) = k.split_once('|').unwrap();
        let ls: Vec<String> = ls.split(' ').map(String::from).collect();
        let got: Vec<String> = dictz::center::model::starter(&every, &ls, own)
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(serde_json::json!(got), *want, "{k}");
    }
}

fn small(id: &str, source: &str, extra: Value) -> Entry {
    let mut v = json!({"id": id, "name": "Tiny", "format": "stardict", "source_lang": "en",
                       "target_lang": ["tr"]});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    normalize(&v, source, "")
}

#[test]
fn the_same_dictionary_once() {
    use dictz::center::model::unique;
    let a = small("1", "a", json!({"date": "2024-01-01"}));
    let b = small("2", "b", json!({"name": "TINY!", "date": "2025-01-01"}));
    let c = small("3", "c", json!({"date": "2025-01-01", "headwords": 5}));
    let d = small("4", "c", json!({"target_lang": ["de"]}));
    let all = [&a, &b, &c, &d];
    assert_eq!(unique(&all, |_| false), [false, false, true, true]);
    assert_eq!(unique(&all, |e| e.id == "a:1"), [true, false, false, true]);
    let two = [small("1", "a", json!({})), small("2", "a", json!({}))];
    assert_eq!(unique(&[&two[0], &two[1]], |_| false), [true, true]);
}

#[test]
fn preview_leaves_nothing_behind() {
    use dictz::center::{net::Http, preview};
    let t = Tmp::new("preview");
    let src = t.0.join("tiny.dsl");
    let mut text = String::from("#NAME \"Tiny\"\n\n");
    for c in "abcdefgh".chars() {
        text += &format!("word{c}\n\tmeaning {c}\n");
    }
    std::fs::write(&src, text).unwrap();
    let url = format!("file://{}", src.display());
    let e = small("1", "a", json!({"format": "dsl", "files": [{"url": url}]}));
    let data = t.0.join("data");
    let look = |word: &str| {
        let h = Http::new(5.0, "");
        preview::preview(&data, h, &e, word, 3, &mut |_, _, _| {}, &|| false).unwrap()
    };
    let got = look("");
    assert_eq!(got.words, 8);
    let words: Vec<&str> = got.articles.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(words, ["wordc", "worde", "wordg"]);
    assert!(look("wordb").articles[0].1.contains("meaning b"));
    assert!(!dictz::center::sources::center_dir(&data)
        .join("preview")
        .exists());
}

#[test]
fn address_type_goes_by_the_host() {
    for (url, kind) in [
        ("https://github.com/a/b", "github-folder"),
        ("github.com/a/b/releases", "github-releases"),
        ("https://www.github.com/a/b", "github-folder"),
        ("https://evil.example/github.com/a", "http-index"),
        ("https://github.com.evil.example/a", "http-index"),
        ("https://notgithub.com/a", "http-index"),
        ("https://ia800.us.archive.org/x/", "archive-org"),
        ("https://x.example/?archive.org", "http-index"),
        ("https://t.me/dicts", "telegram"),
        ("https://at.me/dicts", "http-index"),
        ("https://library.kiwix.org/", "kiwix"),
        ("https://user@github.com:443/a/b", "github-folder"),
    ] {
        assert_eq!(dictz::center::sources::guess_type(url), kind, "{url}");
    }
}

/// A little web server: `answer(path)` = where to redirect ("" = "ok"); what
/// it was asked with, lower case, is in the list.
fn server(
    answer: impl Fn(&str) -> String + Send + 'static,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { continue };
            let (mut got, mut b) = (Vec::new(), [0u8; 1024]);
            while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut b) {
                    Ok(n) if n > 0 => got.extend_from_slice(&b[..n]),
                    _ => break,
                }
            }
            let text = String::from_utf8_lossy(&got).to_lowercase();
            let to = answer(text.split(' ').nth(1).unwrap_or(""));
            log.lock().unwrap().push(text);
            let head = if to.is_empty() {
                "HTTP/1.1 200 OK\r\n".to_string()
            } else {
                format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n")
            };
            let _ = write!(c, "{head}Content-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    (url, seen)
}

#[test]
fn sign_in_stays_with_its_server() {
    use dictz::center::net::{Fetch, Http};
    let (url2, seen2) = server(|_| String::new());
    let away = format!("{url2}/x");
    let (url1, seen1) = server(move |p| match p {
        "/here" => "/there".into(),
        "/away" => away.clone(),
        "/round" => "/round".into(),
        _ => String::new(),
    });
    let http = Http::new(5.0, "none");
    let h = [
        ("X-Api-Key".to_string(), "k".to_string()),
        ("Authorization".to_string(), "Basic x".to_string()),
    ];
    assert_eq!(http.get(&format!("{url1}/here"), &h).unwrap(), b"ok");
    {
        let s = seen1.lock().unwrap();
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|t| t.contains("x-api-key: k")), "{s:?}");
    }
    assert_eq!(http.get(&format!("{url1}/away"), &h).unwrap(), b"ok");
    {
        let s = seen2.lock().unwrap();
        assert!(!s[0].contains("x-api-key") && !s[0].contains("authorization"));
        assert!(s[0].contains("user-agent: dictz/"), "{s:?}");
    }
    // a circle ends with an error, not in an endless loop or a false "ok"
    assert!(http.get(&format!("{url1}/round"), &h).is_err());
}
