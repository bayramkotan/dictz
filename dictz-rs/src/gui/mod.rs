//! The dictz desktop application (egui).
//!
//! Same layout and features as the Python edition's Qt window: menu bar,
//! toolbar with back/forward, live search with suggestions, tabbed articles,
//! a sidebar with dictionaries / favorites / history, dictionary manager,
//! dictionary bar, “found in” panel, find in page, detailed preferences,
//! background loading, light/dark themes, zoom and keyboard shortcuts.

mod app;
mod audio;
mod center;
mod dictbadge;
mod fonts;
mod guarded;
mod keys;
mod langflags;
#[cfg(test)]
mod monkey;
mod prefs_window;
mod render;
mod services;
pub mod system;
mod themes;
mod uiicons;
mod voice;
mod window;

use std::path::PathBuf;

use crate::paths::PREFS_FILE;
use crate::settings::{Preferences, SETTINGS_FILE};

/// Single instance: pass the request to the running dictz. `true` = done.
fn hand_over(data_dir: &std::path::Path, files: &[PathBuf], popup: &Option<String>) -> bool {
    use crate::instance::send;
    use serde_json::json;
    use std::time::Duration;
    let t = Duration::from_secs(2);
    if send(data_dir, &json!({"cmd": "ping"}), Duration::from_secs(1)).is_none() {
        return false;
    }
    if !files.is_empty() {
        let files: Vec<String> = files
            .iter()
            .map(|f| {
                std::path::absolute(f)
                    .unwrap_or_else(|_| f.clone())
                    .display()
                    .to_string()
            })
            .collect();
        send(data_dir, &json!({"cmd": "open", "files": files}), t);
    }
    match popup {
        Some(w) => send(data_dir, &json!({"cmd": "popup", "word": w}), t),
        None => send(data_dir, &json!({"cmd": "show"}), t),
    };
    true
}

/// Start the GUI, adding `files` (dictionaries) first; `popup` opens the
/// scan popup with that word (empty = clipboard). Blocks until the window is
/// closed.
pub fn run(
    data_dir: PathBuf,
    files: Vec<PathBuf>,
    popup: Option<String>,
    autostart: bool,
) -> Result<(), String> {
    let _ = std::fs::create_dir_all(&data_dir);
    let mut prefs = Preferences::load(&data_dir.join(SETTINGS_FILE));
    // held until the window closes (this function blocks until then)
    let mut _lock = None;
    if prefs.bool("general.single_instance") {
        match crate::instance::InstanceLock::acquire(&data_dir) {
            Some(l) => _lock = Some(l),
            None => {
                // another dictz (either edition) runs — maybe still starting or
                // busy: hand the request over when it answers, never open a
                // second window
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
                while std::time::Instant::now() < deadline {
                    let ping = crate::instance::send(
                        &data_dir,
                        &serde_json::json!({"cmd": "ping"}),
                        std::time::Duration::from_secs(1),
                    );
                    if ping.is_some() && (autostart || hand_over(&data_dir, &files, &popup)) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
                return Ok(());
            }
        }
        // an older dictz without the lock may still run
        if autostart {
            // already running: a log-in start changes nothing
            if crate::instance::send(
                &data_dir,
                &serde_json::json!({"cmd": "ping"}),
                std::time::Duration::from_secs(1),
            )
            .is_some()
            {
                return Ok(());
            }
        } else if hand_over(&data_dir, &files, &popup) {
            return Ok(());
        }
    }
    prefs.migrate_from_ini(&data_dir.join(PREFS_FILE));
    crate::crash::start(&data_dir, _lock.is_some());
    without_driver();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("dictz")
        .with_app_id("dictz")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([640.0, 420.0])
        .with_drag_and_drop(true)
        .with_icon(app_icon());
    if prefs.bool("general.always_on_top") {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions {
        viewport,
        persist_window: prefs.bool("general.remember_window"),
        ..Default::default()
    };
    let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            "dictz",
            options,
            Box::new(move |cc| {
                let mut a = app::DictzApp::new(cc, data_dir, prefs, files, popup);
                if autostart {
                    a.start_in_tray();
                }
                Ok(Box::new(guarded::Guarded::new(a)))
            }),
        )
    }));
    match opened {
        Ok(Ok(())) => {
            crate::crash::close();
            Ok(())
        }
        Ok(Err(e)) => {
            drop(_lock);
            start_again(e.to_string())
        }
        Err(_) => {
            drop(_lock);
            start_again(crate::crash::news().join("\n"))
        }
    }
}

/// After a start that failed: Mesa's software OpenGL instead of the graphics
/// driver. Windows has no such thing; there the message says what helps.
fn without_driver() {
    #[cfg(target_os = "linux")]
    if crate::crash::is_off("gpu") {
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    }
}

/// The window did not open: once more in a new process (it leaves out the
/// graphics driver, see `crash`), then a message instead of silence.
fn start_again(error: String) -> Result<(), String> {
    const AGAIN: &str = "DICTZ_START_AGAIN";
    if std::env::var_os(AGAIN).is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let again = std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env(AGAIN, "1")
                .spawn();
            if again.is_ok() {
                return Ok(());
            }
        }
    }
    let text = format!(
        "{}\n\n{error}\n\n{}",
        crate::i18n::tr("dictz penceresini açamadı."),
        crate::i18n::tr("Ekran kartı sürücüsünü güncellemek çoğu zaman yeter. dictz'in Python sürümü ekran kartı olmadan da çalışır.")
    );
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("dictz")
        .set_description(text)
        .show();
    Err(error)
}

/// 64×64 window icon (the same pixels as the Python edition's).
fn app_icon() -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: crate::icon::app_icon_rgba(128),
        width: 128,
        height: 128,
    }
}
