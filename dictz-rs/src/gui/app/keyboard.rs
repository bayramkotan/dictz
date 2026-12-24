//! An on-screen keyboard for the search box (0.4.3): letters the computer's
//! own keyboard does not have. The layouts are in `src/keyboards.json` (a
//! copy of `dictz/resources/keyboards.json`); the Python edition has the same
//! window (`dictz/ui/keyboard.py`).

use std::sync::OnceLock;

use eframe::egui::{self, vec2, Align2, RichText};
use serde::Deserialize;

use super::{Action, DictzApp};
use crate::i18n::{current, tr, visual_ltr};

#[derive(Deserialize)]
struct Layout {
    id: String,
    name: String,
    rtl: bool,
    rows: Vec<Vec<String>>,
}

fn layouts() -> &'static [Layout] {
    static L: OnceLock<Vec<Layout>> = OnceLock::new();
    L.get_or_init(|| {
        serde_json::from_str(include_str!("../../keyboards.json"))
            .expect("keyboards.json is checked by the tests")
    })
}

/// The layout shown first: a Turkish reader has every letter but the Ottoman ones.
fn first_layout(interface: &str) -> usize {
    let want = if interface == "tr" { "ota" } else { interface };
    let at = |id: &str| layouts().iter().position(|l| l.id == id);
    at(want).or_else(|| at("ar")).unwrap_or(0)
}

/// State of the keyboard window.
#[derive(Default)]
pub(super) struct Keyboard {
    pub(super) open: bool,
    layout: Option<usize>,
    /// A letter was typed: the search box takes it as typing.
    pub(super) typed: bool,
}

impl DictzApp {
    pub(super) fn keyboard_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.keyboard.open {
            return;
        }
        let mut open = true;
        let mut at = *self
            .keyboard
            .layout
            .get_or_insert_with(|| first_layout(&current()));
        let mut typed: Option<String> = None;
        let (mut erase, mut enter) = (false, false);
        egui::Window::new(tr("Ekran klavyesi"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .default_pos(ctx.screen_rect().center_bottom() - vec2(0.0, 60.0))
            .pivot(Align2::CENTER_BOTTOM)
            .show(ctx, |ui| {
                egui::ComboBox::from_id_salt("keyboard-layout")
                    .selected_text(visual_ltr(&layouts()[at].name))
                    .show_ui(ui, |ui| {
                        for (i, l) in layouts().iter().enumerate() {
                            ui.selectable_value(&mut at, i, visual_ltr(&l.name));
                        }
                    });
                ui.add_space(4.0);
                let l = &layouts()[at];
                let widest = l.rows.iter().map(Vec::len).max().unwrap_or(1) as f32;
                let width = (widest * 43.0).max(330.0);
                for row in &l.rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.add_space((width - row.len() as f32 * 43.0).max(0.0) / 2.0);
                        let mut keys: Vec<&String> = row.iter().collect();
                        if l.rtl {
                            keys.reverse();
                        }
                        for c in keys {
                            let mark =
                                matches!(c.chars().next(), Some('\u{303}' | '\u{64b}'..='\u{652}'));
                            let shown = match c.as_str() {
                                "\u{200c}" => "ZWNJ".to_string(),
                                _ if mark => format!("◌{c}"),
                                _ => visual_ltr(c),
                            };
                            let size = if c == "\u{200c}" { 11.0 } else { 19.0 };
                            let b = egui::Button::new(RichText::new(shown).size(size))
                                .min_size(vec2(38.0, 36.0));
                            if ui.add(b).clicked() {
                                typed = Some(c.clone());
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let key = |ui: &mut egui::Ui, text: &str, w: f32| {
                        ui.add(
                            egui::Button::new(RichText::new(text).size(18.0))
                                .min_size(vec2(w, 34.0)),
                        )
                        .clicked()
                    };
                    if key(ui, " ", width - 130.0) {
                        typed = Some(" ".into());
                    }
                    erase = key(ui, "⌫", 54.0);
                    enter = key(ui, "⏎", 54.0);
                });
            });
        self.keyboard.layout = Some(at);
        self.keyboard.open = open;
        if let Some(c) = typed {
            self.search.push_str(&c);
            self.keyboard.typed = true;
        }
        if erase && self.search.pop().is_some() {
            self.keyboard.typed = true;
        }
        if enter {
            actions.push(Action::Explicit { new_tab: false });
        }
    }
}
