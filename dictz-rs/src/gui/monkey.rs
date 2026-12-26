//! The whole window used at random: clicks on whatever is clickable, typing,
//! shortcuts, resizing. Any panic fails the test and prints its seed; run it
//! longer with `DICTZ_MONKEY=20000 DICTZ_MONKEY_SEED=7 cargo test monkey`.

use super::app::DictzApp;
use super::guarded::Guarded;
use crate::settings::Preferences;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use eframe::App;
use std::path::PathBuf;

/// xorshift: the same seed gives the same clicks everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const WORDS: &[&str] = &[
    "house",
    "ho",
    "kedi",
    "çay",
    "solisitation",
    "zzz",
    "*a*",
    "İIıi",
    "\u{200f}",
    "مرحبا",
    "漢字",
    "👨‍👩‍👧",
    "<b>",
    "'\"",
    "s*y",
    "kalemler",
    "a\u{301}\u{301}",
];

fn dictionaries(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for (name, body) in [
        (
            "English-Turkish.dsl",
            "#NAME \"English-Turkish\"\n#INDEX_LANGUAGE \"English\"\n#CONTENTS_LANGUAGE \"Turkish\"\n\nhouse\n\t[b]house[/b] /haʊs/ [p]n.[/p]\n\t[m1]1. ev[/m]\n\t[m1]2. bina, <<home>>[/m]\n\t[m2][ex]a house — bir ev[/ex][/m]\n\nhome\n\t[m1]yuva, bkz. <<house>>[/m]\n\nsolicitation\n\t[m1]rica[/m]\n",
        ),
        (
            "Türkçe-İngilizce.dsl",
            "#NAME \"Türkçe-İngilizce\"\n#INDEX_LANGUAGE \"Turkish\"\n#CONTENTS_LANGUAGE \"English\"\n\nçay\n\t[m1]tea [s]yok.wav[/s] [s]yok.png[/s][/m]\n\nkedi\n\t[m1]cat 👨‍👩‍👧 مرحبا 漢字[/m]\n\nkalem\n\t[m1]pen[/m]\n",
        ),
    ] {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        files.push(p);
    }
    files
}

fn run(seed: u64, steps: usize) {
    let dir = std::env::temp_dir().join(format!("dictz-monkey-{}-{seed}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut prefs = Preferences::load(&dir.join(crate::settings::SETTINGS_FILE));
    prefs
        .set("general.single_instance", serde_json::json!(false))
        .ok();
    let ctx = egui::Context::default();
    let files = dictionaries(&dir);
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = DictzApp::new(&cc, dir.join("data"), prefs, files, None);
    let mut frame = eframe::Frame::_new_kittest();
    let mut size = Vec2::new(1280.0, 820.0);
    let mut events: Vec<Event> = Vec::new();
    let mut time = 0.0;
    let mut pass = |events: Vec<Event>, size: Vec2, app: &mut DictzApp| {
        time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.update(ctx, &mut frame));
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        // everything clickable now, in the uppermost layers too
        ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, ws)| ws.iter())
                .filter(|w| w.enabled && w.sense.senses_click())
                .map(|w| w.interact_rect)
                .filter(|w| w.is_positive())
                .collect::<Vec<Rect>>()
        })
    };
    let mut targets = Vec::new();
    for _ in 0..12 {
        targets = pass(Vec::new(), size, &mut app);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    for _ in 0..steps {
        match r.below(100) {
            0..=59 => {
                let p = if targets.is_empty() || r.below(12) == 0 {
                    Pos2::new(
                        r.below(size.x as usize) as f32,
                        r.below(size.y as usize) as f32,
                    )
                } else {
                    targets[r.below(targets.len())].center()
                };
                let button = if r.below(6) == 0 {
                    PointerButton::Secondary
                } else {
                    PointerButton::Primary
                };
                events.push(Event::PointerMoved(p));
                for pressed in [true, false] {
                    events.push(Event::PointerButton {
                        pos: p,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                    pass(std::mem::take(&mut events), size, &mut app);
                }
            }
            60..=74 => events.push(Event::Text(WORDS[r.below(WORDS.len())].into())),
            75..=91 => {
                let keys = [
                    Key::Enter,
                    Key::Escape,
                    Key::Tab,
                    Key::ArrowDown,
                    Key::ArrowUp,
                    Key::Backspace,
                    Key::Delete,
                    Key::F3,
                    Key::T,
                    Key::W,
                    Key::F,
                    Key::L,
                    Key::D,
                    Key::A,
                ];
                let key = keys[r.below(keys.len())];
                let modifiers = [Modifiers::NONE, Modifiers::COMMAND, Modifiers::ALT][r.below(3)];
                for pressed in [true, false] {
                    events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    });
                }
            }
            92..=95 => events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, r.below(21) as f32 - 10.0),
                modifiers: Modifiers::NONE,
            }),
            _ => size = Vec2::new(320.0 + r.below(1400) as f32, 200.0 + r.below(900) as f32),
        }
        targets = pass(std::mem::take(&mut events), size, &mut app);
        targets.extend(pass(Vec::new(), size, &mut app));
    }
    app.on_exit(None);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An error in a frame, and one in every frame: the window goes on.
#[test]
fn goes_on_after_a_panic() {
    let dir = std::env::temp_dir().join(format!("dictz-panic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    crate::crash::start(&dir, true);
    let prefs = Preferences::load(&dir.join(crate::settings::SETTINGS_FILE));
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let files = dictionaries(&dir);
    let mut g = Guarded::new(DictzApp::new(&cc, dir.join("data"), prefs, files, None));
    let mut frame = eframe::Frame::_new_kittest();
    let mut draw = |g: &mut Guarded| {
        let out = ctx.run(egui::RawInput::default(), |ctx| g.update(ctx, &mut frame));
        ctx.tessellate(out.shapes, out.pixels_per_point).len()
    };
    let whole = draw(&mut g).min(draw(&mut g));
    assert!(whole > 0);
    for n in [1, 6] {
        g.app().boom = n;
        for _ in 0..n {
            draw(&mut g);
        }
        assert_eq!(g.app().boom, 0);
        assert!(draw(&mut g) > 0);
    }
    let folder = dir.join(crate::crash::FOLDER);
    let said = crate::crash::summary(&folder);
    assert!(said.iter().any(|x| x.contains("panic app.rs:")), "{said:?}");
    assert!(!said.join("").contains("test panic"));
    drop(g);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn monkey() {
    let num = |k: &str, d: usize| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    // it opens web pages, file dialogs and makes shortcuts: only when asked for
    if std::env::var_os("DICTZ_MONKEY").is_none() {
        return;
    }
    let seed = num("DICTZ_MONKEY_SEED", 1) as u64;
    println!("seed {seed}");
    run(seed, num("DICTZ_MONKEY", 300));
}
