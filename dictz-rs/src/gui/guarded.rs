//! The window goes on after an error (0.4.4): a panic while a frame is drawn
//! loses that frame, not the program.

use super::app::DictzApp;
use eframe::egui;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

pub struct Guarded {
    app: DictzApp,
    panics: Vec<Instant>,
}

impl Guarded {
    pub fn new(app: DictzApp) -> Self {
        Self {
            app,
            panics: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn app(&mut self) -> &mut DictzApp {
        &mut self.app
    }

    fn after_panic(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.panics
            .retain(|t| now.duration_since(*t) < Duration::from_secs(10));
        self.panics.push(now);
        match self.panics.len() {
            // the same error in every frame: away with what draws it
            3 => {
                let _ = catch_unwind(AssertUnwindSafe(|| self.app.calm_down()));
            }
            // not even the start page can be drawn
            n if n > 40 => {
                let _ = catch_unwind(AssertUnwindSafe(|| self.app.last_words()));
                std::process::exit(101);
            }
            _ => {}
        }
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

impl eframe::App for Guarded {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if catch_unwind(AssertUnwindSafe(|| self.app.update(ctx, frame))).is_err() {
            self.after_panic(ctx);
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        let _ = catch_unwind(AssertUnwindSafe(|| self.app.on_exit(gl)));
    }
}
