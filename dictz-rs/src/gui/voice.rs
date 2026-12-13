//! Read aloud with the AI voice (0.3.8) — the window's side of
//! [`crate::voices`]. Downloading a voice and making the sound run in a
//! thread of their own; the window takes the [`Event`]s each frame and plays
//! the WAV with its sound player (so volume, replay and stop work as for a
//! dictionary's own sounds).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use crate::voices;

/// What happened in a voice thread.
#[derive(Debug, Clone)]
pub enum Event {
    /// The WAV is ready: (file, what it says).
    Ready(PathBuf, String),
    /// A message for the status bar.
    Failed(String),
    /// Downloading a voice: (voice, done, total bytes).
    Progress(String, u64, u64),
    /// A voice was downloaded.
    Downloaded(String),
}

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicU64 = AtomicU64::new(0);
static CANCEL: AtomicBool = AtomicBool::new(false);
static DOWNLOADING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn push(e: Event) {
    if let Ok(mut v) = EVENTS.lock() {
        v.push(e);
    }
}

/// The events since the last call.
pub fn take() -> Vec<Event> {
    EVENTS
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

/// Is a voice thread at work (the window keeps repainting)?
pub fn busy() -> bool {
    RUNNING.load(Ordering::SeqCst) > 0
}

/// Is `key` being downloaded?
pub fn downloading(key: &str) -> bool {
    DOWNLOADING
        .lock()
        .map(|d| d.as_ref().is_some_and(|s| s.contains(key)))
        .unwrap_or(false)
}

/// Stop downloads (the window is closing).
pub fn stop() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// What a reading needs.
#[derive(Clone, Debug)]
pub struct Reading {
    pub key: String,
    pub folder: PathBuf,
    pub text: String,
    pub speed: f64,
    pub cache: PathBuf,
}

fn make(serial: u64, r: &Reading) {
    match voices::speak_file(&r.key, &r.folder, &r.text, r.speed, &r.cache) {
        Ok(wav) => {
            if serial == SERIAL.load(Ordering::SeqCst) {
                push(Event::Ready(wav, r.text.clone()));
            }
        }
        Err(e) => push(Event::Failed(e.to_string())),
    }
}

struct Running;

impl Running {
    fn start() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Read with a downloaded voice (the newest request wins).
pub fn say(r: Reading) {
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst) + 1;
    let guard = Running::start();
    std::thread::spawn(move || {
        let _g = guard;
        make(serial, &r);
    });
}

/// Download a voice; with `then`, read it afterwards.
pub fn download(key: &str, folder: &Path, then: Option<Reading>) {
    if let Ok(mut d) = DOWNLOADING.lock() {
        if !d.get_or_insert_with(HashSet::new).insert(key.to_string()) {
            return;
        }
    }
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst) + 1;
    let key = key.to_string();
    let folder = folder.to_path_buf();
    let guard = Running::start();
    std::thread::spawn(move || {
        let _g = guard;
        let mut last = 0u64;
        let r = voices::download(
            &key,
            &folder,
            |done, total| {
                // a few progress events, not one per block
                let pct = done * 100 / total.max(1);
                if pct != last || done >= total {
                    last = pct;
                    push(Event::Progress(key.clone(), done, total));
                }
            },
            || CANCEL.load(Ordering::SeqCst),
        );
        if let Ok(mut d) = DOWNLOADING.lock() {
            if let Some(s) = d.as_mut() {
                s.remove(&key);
            }
        }
        match r {
            Err(e) => push(Event::Failed(crate::i18n::tr_args(
                "Ses indirilemedi: {voice} — {error}",
                &[("voice", &key), ("error", &e.to_string())],
            ))),
            Ok(()) => {
                push(Event::Downloaded(key.clone()));
                if let Some(r) = then {
                    if serial == SERIAL.load(Ordering::SeqCst) {
                        make(serial, &r);
                    }
                }
            }
        }
    });
}
