//! Öğren (0.4.3): the picture course as a window, like the Python edition's
//! `dictz/ui/learn_window.py` — the topics (a picture button each, with a
//! ring of its three lessons), a topic (its words and lessons) and a lesson,
//! one thing at a time. Keys: 1 … 4 choose, letters spell, Enter goes on,
//! Esc goes back. The course and the progress are in [`crate::course`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
};

use super::DictzApp;
use crate::course::{self, Ask, Dice, Progress, Step, Unit, Word};
use crate::i18n::{current, tr, tr_args, visual_ltr};
use crate::streak::Event;

#[path = "row.rs"]
mod row;
#[path = "study.rs"]
mod study;
#[path = "today.rs"]
mod today;

const HUES: [Color32; 7] = [
    Color32::from_rgb(0x3b, 0x6c, 0xf6),
    Color32::from_rgb(0x8b, 0x5c, 0xf6),
    Color32::from_rgb(0x0e, 0xa5, 0xb7),
    Color32::from_rgb(0x16, 0xa3, 0x4a),
    Color32::from_rgb(0xeb, 0x8a, 0x00),
    Color32::from_rgb(0xe5, 0x48, 0x7d),
    Color32::from_rgb(0xef, 0x6a, 0x3a),
];
const GOLD: Color32 = Color32::from_rgb(0xff, 0xc2, 0x33);
const GOOD: Color32 = Color32::from_rgb(0x2e, 0x9e, 0x6b);
const BAD: Color32 = Color32::from_rgb(0xd6, 0x45, 0x45);
const REVIEW: usize = 2; // the hue of "Tekrar zamanı"
const CARDS: usize = 5; // … and of the favourites' cards

fn mix(a: Color32, b: Color32, part: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * part).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The course's pictures as textures, read from the zip in the program on
/// first use.
#[derive(Default)]
struct Pictures {
    map: HashMap<String, Option<TextureHandle>>,
}

impl Pictures {
    fn get(&mut self, ctx: &egui::Context, pic: &str) -> Option<TextureHandle> {
        self.map
            .entry(pic.to_string())
            .or_insert_with(|| {
                let zip = std::io::Cursor::new(include_bytes!("../../course/pics.zip").as_slice());
                let mut data = Vec::new();
                zip::ZipArchive::new(zip)
                    .ok()?
                    .by_name(pic.trim_end_matches('~'))
                    .ok()?
                    .read_to_end(&mut data)
                    .ok()?;
                let mut img = image::load_from_memory(&data).ok()?;
                if pic.ends_with('~') {
                    img = img.grayscale();
                }
                let img = img.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                Some(
                    ctx.load_texture(
                        format!("course:{pic}"),
                        egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                        egui::TextureOptions::LINEAR
                            .with_mipmap_mode(Some(egui::TextureFilter::Linear)),
                    ),
                )
            })
            .clone()
    }
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Page {
    /// The words (0.4.7, study.rs): the first page, a group, a word, a round.
    #[default]
    Words,
    Group,
    Word,
    Round,
    RoundEnd,
    Topics,
    Topic,
    Lesson,
    End,
    /// A card of the favourites (0.4.4).
    Card,
    /// The day just done, and "Serim" (0.4.5, today.rs).
    Day,
    Row,
}

/// The answer to the open step.
#[derive(Default)]
struct Open {
    /// None = not answered yet.
    right: Option<bool>,
    picked: Option<usize>,
    built: Vec<usize>,
    /// Pairs: the pictures' order, the word chosen, what is done, a wrong tap.
    slots: Vec<usize>,
    left: Option<usize>,
    done: HashSet<usize>,
    wrong: Option<(usize, f64)>,
    slipped: bool,
    /// The word was read when the step opened.
    heard: bool,
}

/// State of the Öğren window.
#[derive(Default)]
pub(super) struct Learn {
    pub(super) open: bool,
    progress: Progress,
    pics: Pictures,
    page: Page,
    /// The topic (None in a review of the due words).
    unit: Option<usize>,
    hue: usize,
    lesson: usize,
    steps: Vec<Step>,
    at: usize,
    step: Open,
    dice: Option<Dice>,
    asked: usize,
    right: usize,
    missed: HashSet<String>,
    scroll: bool,
    /// The favourites whose time has come, and the cards being asked.
    mine: Vec<String>,
    mine_known: bool,
    deck: Vec<String>,
    deck_all: usize,
    /// The back of the card, once it is turned.
    back: Option<String>,
    turn: bool,
    /// Today (0.4.5): its number, when it was looked at, the words looked up
    /// that come next, the parts of today's lesson still to play and what the
    /// day brought.
    today: i64,
    checked: f64,
    loaded: bool,
    looked: Vec<String>,
    explained: HashMap<String, bool>,
    deck_looked: bool,
    parts: VecDeque<today::Part>,
    in_today: bool,
    event: Option<Event>,
    /// 0.4.6: today has just become whole, the awards that have just gone
    /// up, when their page opened, how many months back the calendar is.
    whole: bool,
    awards: Vec<(&'static str, u32)>,
    began: Option<f64>,
    months_back: i64,
    words: study::Words,
}

/// How a chunky button looks.
#[derive(Default, Clone)]
struct Look<'a> {
    text: &'a str,
    size: f32,
    pic: Option<&'a str>,
    icon: Option<&'a str>,
    hue: Option<Color32>,
    /// Right, wrong, chosen.
    tint: Option<Color32>,
    faded: bool,
    stars: Option<u32>,
}

fn star(p: &egui::Painter, at: Pos2, r: f32, color: Color32) {
    // ten triangles around the middle (egui fills only convex shapes)
    let point = |i: usize| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let q = if i & 1 == 0 { r } else { r * 0.52 };
        at + vec2(a.cos() * q, a.sin() * q)
    };
    for i in 0..10 {
        p.add(egui::Shape::convex_polygon(
            vec![at, point(i), point((i + 1) % 10)],
            color,
            Stroke::new(0.6_f32, color),
        ));
    }
    let outline: Vec<Pos2> = (0..10).map(point).collect();
    p.add(egui::Shape::closed_line(
        outline,
        Stroke::new(r * 0.24, color),
    ));
}

impl Learn {
    fn lang(&self) -> &str {
        &self.progress.lang
    }

    fn native(&self) -> String {
        course::explained_in(self.lang(), &current())
    }

    fn hue(&self) -> Color32 {
        HUES[self.hue % HUES.len()]
    }

    /// A button with a thick lower edge that sinks when it is pressed.
    fn chunky(&mut self, ui: &mut egui::Ui, size: egui::Vec2, look: Look) -> bool {
        const DEPTH: f32 = 4.0;
        let live = !look.faded;
        let (rect, r) = ui.allocate_exact_size(
            size,
            if live {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let v = ui.visuals();
        let (base, ink) = (v.extreme_bg_color, v.text_color());
        let (mut face, edge, mut text) = match (look.hue, look.tint) {
            (Some(h), _) => (h, mix(h, Color32::BLACK, 0.26), Color32::WHITE),
            (_, Some(t)) => (mix(base, t, 0.22), t, ink),
            _ => (base, mix(base, ink, 0.22), ink),
        };
        if r.hovered() && live && look.tint.is_none() {
            face = mix(
                face,
                if look.hue.is_some() {
                    Color32::WHITE
                } else {
                    ink
                },
                0.07,
            );
        }
        let mut edge = edge;
        if look.faded {
            let bg = v.window_fill;
            (face, edge, text) = (mix(bg, face, 0.4), mix(bg, edge, 0.4), mix(bg, text, 0.4));
        }
        let sunk = if r.is_pointer_button_down_on() && live {
            DEPTH - 1.0
        } else {
            0.0
        };
        let b = Rect::from_min_max(
            rect.min + vec2(1.0, 1.0 + sunk),
            rect.max - vec2(1.0, 1.0 + DEPTH - sunk),
        );
        let p = ui.painter();
        p.rect_filled(
            Rect::from_min_max(b.min + vec2(0.0, 4.0), b.max + vec2(0.0, DEPTH - sunk)),
            13.0,
            edge,
        );
        p.rect_filled(b, 13.0, face);
        if look.hue.is_none() {
            p.rect_stroke(
                b,
                13.0,
                Stroke::new(1.6_f32, edge),
                egui::StrokeKind::Inside,
            );
        }
        let p = ui.painter().clone();
        let font = FontId::proportional(look.size.max(1.0));
        if let Some(pic) = look.pic {
            let side = if look.text.is_empty() {
                b.width().min(b.height()) * 0.74
            } else {
                (b.height() - 10.0).min(40.0)
            };
            let at = if look.text.is_empty() {
                b.center()
            } else {
                pos2(b.left() + 10.0 + side / 2.0, b.center().y)
            };
            self.paint(ui, pic, Rect::from_center_size(at, vec2(side, side)), !live);
            if !look.text.is_empty() {
                p.text(
                    pos2(b.left() + side + 18.0, b.center().y),
                    Align2::LEFT_CENTER,
                    visual_ltr(look.text),
                    font,
                    text,
                );
            }
        } else if let Some(name) = look.icon {
            let side = b.width().min(b.height()) * 0.54;
            crate::gui::uiicons::paint(
                ui,
                name,
                Rect::from_center_size(b.center(), vec2(side, side)),
                text,
            );
        } else if let Some(n) = look.stars {
            p.text(
                pos2(b.left() + 18.0, b.center().y),
                Align2::LEFT_CENTER,
                look.text,
                font,
                text,
            );
            for i in 0..3 {
                let c = if i < n { GOLD } else { mix(face, text, 0.25) };
                star(
                    &p,
                    pos2(b.right() - 74.0 + i as f32 * 26.0, b.center().y),
                    10.0,
                    c,
                );
            }
        } else {
            // a long word gets a smaller letter
            let mut f = font;
            let shown = visual_ltr(look.text);
            loop {
                let w = p.layout_no_wrap(shown.clone(), f.clone(), text).size().x;
                if w <= b.width() - 12.0 || f.size < 9.0 {
                    break;
                }
                f.size -= 1.0;
            }
            p.text(b.center(), Align2::CENTER_CENTER, shown, f, text);
        }
        if live {
            r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        } else {
            false
        }
    }

    fn paint(&mut self, ui: &egui::Ui, pic: &str, rect: Rect, faded: bool) {
        if let Some(t) = self.pics.get(ui.ctx(), pic) {
            let tint = if faded {
                Color32::from_white_alpha(90)
            } else {
                Color32::WHITE
            };
            ui.painter().image(
                t.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                tint,
            );
        }
    }

    fn picture(&mut self, ui: &mut egui::Ui, pic: &str, side: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        self.paint(ui, pic, r, false);
    }

    // ------------------------------------------------------------ the topics

    /// The language, the two halves, words learnt and the day's goal.
    fn top_row(&mut self, ui: &mut egui::Ui, flags: &mut super::super::langflags::Flags) {
        let c = course::load();
        ui.horizontal(|ui| {
            let lang = self.lang().to_string();
            egui::ComboBox::from_id_salt("learn-lang")
                .selected_text(RichText::new(visual_ltr(c.name(&lang))).size(15.0))
                .height(420.0)
                .show_ui(ui, |ui| {
                    for (code, name) in &c.langs {
                        if *code == current() {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            if super::super::langflags::has(code) {
                                if let Some(t) = flags.get(ui.ctx(), code) {
                                    ui.image((t.id(), vec2(22.0, 16.0)));
                                }
                            } else {
                                ui.add_space(26.0);
                            }
                            if ui
                                .selectable_label(*code == lang, visual_ltr(name))
                                .clicked()
                            {
                                self.progress.lang = code.clone();
                                let _ = self.progress.save();
                                self.scroll = true;
                                self.home();
                            }
                        });
                    }
                })
                .response
                .on_hover_text(tr("Hangi dili öğrenmek istiyorsun?"));
            ui.add_space(10.0);
            self.halves(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let p = &self.progress;
                let t = |s: String| RichText::new(s).size(15.0).strong();
                ui.label(t(format!("{} / {}", p.today, p.goal)))
                    .on_hover_text(tr("Günlük hedef"));
                ui.add_space(12.0);
                ui.label(t(p.learnt(&lang).to_string()))
                    .on_hover_text(tr("öğrenildi"));
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                star(ui.painter(), r.center(), 7.5, GOLD);
            });
        });
    }

    fn topics(&mut self, ui: &mut egui::Ui, flags: &mut super::super::langflags::Flags) {
        let c = course::load();
        self.top_row(ui, flags);
        if self.page != Page::Topics {
            return;
        }
        ui.add_space(4.0);
        let lang = self.lang().to_string();
        let due = self.progress.due(&lang);
        let done = self.standing().1;
        self.today_card(ui, &due);
        if self.page != Page::Topics {
            return;
        }
        ui.add_space(2.0);
        // else they are in today's lesson
        if !due.is_empty() && done {
            let text = format!(
                "{} · {}",
                tr("Tekrar zamanı"),
                tr_args("{n} kelime seni bekliyor", &[("n", &due.len())])
            );
            let w = ui.available_width();
            if self.chunky(
                ui,
                vec2(w, 46.0),
                Look {
                    text: &text,
                    size: 15.0,
                    hue: Some(HUES[REVIEW]),
                    ..Default::default()
                },
            ) {
                self.review(&due);
                return;
            }
        }
        if !self.mine.is_empty() && done {
            let text = format!(
                "{} · {}",
                tr("Favorilerinden kartlar"),
                tr_args("{n} kelime", &[("n", &self.mine.len())])
            );
            let w = ui.available_width();
            if self.chunky(
                ui,
                vec2(w, 46.0),
                Look {
                    text: &text,
                    size: 15.0,
                    hue: Some(HUES[CARDS]),
                    ..Default::default()
                },
            ) {
                self.deck = self.mine.iter().take(20).cloned().collect();
                self.deck_all = self.deck.len();
                self.deck_looked = false;
                self.back = None;
                self.page = Page::Card;
                return;
            }
        }
        let now = self.progress.current(&lang);
        let scroll = std::mem::take(&mut self.scroll);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let cell = (ui.available_width() / 4.0 - 4.0).max(130.0);
                egui::Grid::new("learn-topics")
                    .spacing(vec2(4.0, 6.0))
                    .show(ui, |ui| {
                        for (i, u) in c.units.iter().enumerate() {
                            let r = self.topic_button(ui, i, u, i == now, cell);
                            if i == now && scroll {
                                r.scroll_to_me(Some(egui::Align::Center));
                            }
                            if r.clicked() {
                                self.unit = Some(i);
                                self.hue = i;
                                self.page = Page::Topic;
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
            });
    }

    fn topic_button(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        u: &Unit,
        now: bool,
        width: f32,
    ) -> egui::Response {
        let (rect, r) = ui.allocate_exact_size(vec2(width, 172.0), Sense::click_and_drag());
        let stars: Vec<u32> = (0..course::LESSONS)
            .map(|k| self.progress.stars_of(self.lang(), &u.id, k))
            .collect();
        let v = ui.visuals();
        let (bg, ink) = (v.window_fill, v.strong_text_color());
        let hue = HUES[i % HUES.len()];
        let mid = pos2(rect.center().x, rect.top() + 64.0);
        let ahead = !now && stars.iter().all(|s| *s == 0);
        let p = ui.painter().clone();
        for (k, s) in stars.iter().enumerate() {
            let from = -90.0 + k as f32 * 120.0 + 8.0;
            let arc: Vec<Pos2> = (0..=26)
                .map(|j| {
                    let a = (from + j as f32 * 4.0).to_radians();
                    mid + vec2(a.cos(), a.sin()) * 56.0
                })
                .collect();
            let color = if *s > 0 { GOLD } else { mix(bg, ink, 0.14) };
            p.circle_filled(arc[0], 3.2, color);
            p.circle_filled(arc[26], 3.2, color);
            p.add(egui::Shape::line(arc, Stroke::new(6.4_f32, color)));
        }
        let mut face = if ahead {
            mix(bg, hue, 0.34)
        } else {
            mix(hue, Color32::WHITE, 0.1)
        };
        if r.hovered() {
            face = mix(face, Color32::WHITE, 0.14);
        }
        let sunk = if r.is_pointer_button_down_on() {
            4.0
        } else {
            0.0
        };
        p.circle_filled(mid + vec2(0.0, 4.0), 44.0, mix(face, Color32::BLACK, 0.22));
        p.circle_filled(mid + vec2(0.0, sunk - 2.0), 44.0, face);
        self.paint(
            ui,
            &u.pic,
            Rect::from_center_size(mid + vec2(0.0, sunk - 2.0), vec2(54.0, 54.0)),
            false,
        );
        if stars.iter().all(|s| *s > 0) {
            p.circle_filled(mid + vec2(36.0, 34.0), 15.0, bg);
            star(&p, mid + vec2(36.0, 34.0), 9.0, GOLD);
        }
        p.text(
            pos2(mid.x, rect.top() + 136.0),
            Align2::CENTER_CENTER,
            tr(&u.title),
            FontId::proportional(14.5),
            if ahead { mix(bg, ink, 0.72) } else { ink },
        );
        if now {
            let g = p.layout_no_wrap(tr("Başla"), FontId::proportional(13.5), Color32::WHITE);
            let pill =
                Rect::from_center_size(pos2(mid.x, rect.top() + 158.0), g.size() + vec2(24.0, 6.0));
            p.rect_filled(pill, 11.0, hue);
            p.galley(pill.center() - g.size() / 2.0, g, Color32::WHITE);
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr_args("{n} kelime", &[("n", &u.words.len())]))
    }

    // ------------------------------------------------------------ cards from the favourites (0.4.4)

    /// A favourite, its article behind "Göster", known or not: the boxes of
    /// the course decide when it comes again.
    fn card(&mut self, ui: &mut egui::Ui) {
        let hue = HUES[CARDS];
        let Some(word) = self.deck.first().cloned() else {
            self.home();
            return;
        };
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = Self::back(ui);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
            let v = ui.visuals();
            let p = ui.painter();
            p.rect_filled(r, 8.0, mix(v.window_fill, v.text_color(), 0.13));
            let part = 1.0 - self.deck.len() as f32 / self.deck_all.max(1) as f32;
            if part > 0.0 {
                let w = (r.width() * part).max(16.0);
                p.rect_filled(Rect::from_min_size(r.min, vec2(w, 16.0)), 8.0, hue);
            }
        });
        if leave {
            self.parts.clear();
            self.end_cards();
            return;
        }
        let text = self.back.clone();
        let h = ui.available_height() - 66.0;
        let mut show = false;
        let mut known = None;
        ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
            ui.set_min_height(h);
            ui.vertical_centered(|ui| {
                ui.add_space(if text.is_some() { 16.0 } else { h * 0.4 });
                ui.label(RichText::new(visual_ltr(&word)).size(36.0).strong());
            });
            if let Some(t) = &text {
                ui.add_space(12.0);
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.label(RichText::new(t).size(16.0));
                    });
            }
        });
        let w = ui.available_width();
        fn look(text: &str, hue: Color32) -> Look<'_> {
            Look {
                text,
                size: 17.0,
                hue: Some(hue),
                ..Default::default()
            }
        }
        if text.is_none() {
            show = self.chunky(ui, vec2(w, 50.0), look(&tr("Göster"), hue));
        } else {
            ui.horizontal(|ui| {
                let half = vec2((w - ui.spacing().item_spacing.x) / 2.0, 50.0);
                if self.chunky(ui, half, look(&tr("Bilmedim"), BAD)) {
                    known = Some(false);
                }
                if self.chunky(ui, half, look(&tr("Bildim"), GOOD)) {
                    known = Some(true);
                }
            });
        }
        ui.input(|i| {
            let go = i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space);
            if text.is_none() {
                show |= go;
            } else if go || i.key_pressed(egui::Key::Num2) {
                known = Some(true);
            } else if i.key_pressed(egui::Key::Num1) {
                known = Some(false);
            }
        });
        if show {
            self.turn = true; // the window looks the word up
        }
        if let Some(k) = known {
            self.progress.grade("*", &word, k);
            if self.deck_looked {
                self.progress.looked_up();
            }
            self.deck.remove(0);
            self.back = None;
            if self.deck.is_empty() {
                self.end_cards();
            }
        }
    }

    fn end_cards(&mut self) {
        self.deck.clear();
        self.back = None;
        self.mine.clear();
        self.unit = None;
        self.over(false);
        self.go_on();
    }

    // ------------------------------------------------------------ a topic

    fn back(ui: &mut egui::Ui) -> bool {
        let sign = if crate::i18n::is_rtl(&current()) {
            "›"
        } else {
            "‹"
        };
        ui.add(egui::Button::new(RichText::new(sign).size(26.0)).frame(false))
            .on_hover_text(tr("Geri"))
            .clicked()
    }

    fn topic(&mut self, ui: &mut egui::Ui, say: &mut Vec<String>) {
        let u = &course::load().units[self.unit.unwrap_or(0)];
        let (lang, native) = (self.lang().to_string(), self.native());
        ui.horizontal(|ui| {
            if Self::back(ui) {
                self.home();
                self.scroll = true;
            }
            self.picture(ui, &u.pic, 50.0);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(tr(&u.title)).size(24.0).strong());
                ui.weak(tr_args("{n} kelime", &[("n", &u.words.len())]));
            });
        });
        ui.add_space(8.0);
        let w = (ui.available_width() / 4.0 - 6.0).max(110.0);
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 170.0)
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Grid::new("learn-words")
                    .spacing(vec2(6.0, 10.0))
                    .show(ui, |ui| {
                        for (i, x) in u.words.iter().enumerate() {
                            let r = ui
                                .allocate_ui_with_layout(
                                    vec2(w, 122.0),
                                    egui::Layout::top_down(egui::Align::Center),
                                    |ui| {
                                        ui.set_width(w);
                                        self.picture(ui, &x.pic, 60.0);
                                        ui.label(
                                            RichText::new(visual_ltr(x.of(&lang)))
                                                .size(17.0)
                                                .strong(),
                                        );
                                        if !x.reading(&lang).is_empty() {
                                            ui.label(RichText::new(x.reading(&lang)).weak());
                                        }
                                        ui.label(RichText::new(visual_ltr(x.of(&native))).weak());
                                    },
                                )
                                .response
                                .interact(Sense::click_and_drag())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.clicked() {
                                say.push(x.of(&lang).to_string());
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
            });
        ui.add_space(6.0);
        let stars: Vec<u32> = (0..course::LESSONS)
            .map(|k| self.progress.stars_of(&lang, &u.id, k))
            .collect();
        let now = stars.iter().position(|s| *s == 0).unwrap_or(2);
        let names = [
            tr_args("Ders {n}", &[("n", &1)]),
            tr_args("Ders {n}", &[("n", &2)]),
            tr("Hepsini tekrar et"),
        ];
        let w = ui.available_width();
        for (k, name) in names.iter().enumerate() {
            let hue = (k == now).then(|| self.hue());
            if self.chunky(
                ui,
                vec2(w, 46.0),
                Look {
                    text: name,
                    size: 16.0,
                    hue,
                    stars: Some(stars[k]),
                    ..Default::default()
                },
            ) {
                self.lesson = k;
                self.page = Page::Lesson;
                self.steps.clear(); // planned by the window: it knows the voice
            }
        }
    }

    // ------------------------------------------------------------ a lesson

    fn start(&mut self, steps: Vec<Step>, seed: u64) {
        self.steps = steps;
        self.dice = Some(Dice::new(seed + 1));
        self.at = 0;
        self.asked = 0;
        self.right = 0;
        self.missed.clear();
        self.page = Page::Lesson;
        self.open_step();
    }

    fn open_step(&mut self) {
        self.step = Open::default();
        let n = self.steps[self.at].options.len();
        if self.steps[self.at].ask == Ask::Match {
            let order: Vec<usize> = (0..n).collect();
            if let Some(d) = &mut self.dice {
                self.step.slots = d.mixed(&order);
            }
        }
    }

    /// The due words of every topic, one question each.
    fn review(&mut self, words: &[Word]) {
        let seed = seed();
        let mut dice = Dice::new(seed);
        let lang = self.lang().to_string();
        let steps = words
            .iter()
            .take(20)
            .enumerate()
            .filter_map(|(i, w)| {
                let unit = unit_of(w)?;
                let ask = match i % 3 {
                    0 => Ask::Picture,
                    2 if course::buildable(w.of(&lang)) => Ask::Build,
                    _ => Ask::Word,
                };
                Some(course::step(ask, w, unit, &lang, &mut dice, false))
            })
            .collect::<Vec<_>>();
        if steps.is_empty() {
            return;
        }
        self.unit = None;
        self.hue = REVIEW;
        self.start(steps, seed);
    }

    fn next(&mut self) {
        self.at += 1;
        if self.at < self.steps.len() {
            self.open_step();
            return;
        }
        let stars = course::stars_for(self.right, self.asked);
        if let Some(i) = self.unit {
            let lang = self.lang().to_string();
            self.progress
                .finish(&lang, &course::load().units[i].id, self.lesson, stars);
        }
        self.over(self.unit.is_some());
        self.page = Page::End;
    }

    fn answer(&mut self, ok: bool, say: &mut Vec<String>) {
        let s = self.steps[self.at].clone();
        let lang = self.lang().to_string();
        if !s.again {
            self.asked += 1;
            self.right += ok as usize;
        }
        self.progress.grade(&lang, s.word.of(&lang), ok);
        if !ok {
            self.missed.insert(s.word.id.clone());
            if let (Some(u), Some(d)) = (unit_of(&s.word), &mut self.dice) {
                self.steps
                    .push(course::step(s.ask, &s.word, u, &lang, d, true));
            }
        }
        if s.ask != Ask::Listen {
            say.push(s.word.of(&lang).to_string());
        }
        self.step.right = Some(ok);
    }

    fn pick(&mut self, i: usize, say: &mut Vec<String>) {
        let s = &self.steps[self.at];
        if self.step.right.is_some() || i >= s.options.len() {
            return;
        }
        let ok = s.options[i].id == s.word.id;
        self.step.picked = Some(i);
        self.answer(ok, say);
    }

    fn letter(&mut self, i: usize, say: &mut Vec<String>) {
        if self.step.right.is_some() {
            return;
        }
        match self.step.built.iter().position(|k| *k == i) {
            Some(k) => {
                self.step.built.remove(k);
            }
            None => self.step.built.push(i),
        }
        let s = &self.steps[self.at];
        if self.step.built.len() == s.letters.len() {
            let made: String = self
                .step
                .built
                .iter()
                .map(|k| s.letters[*k].as_str())
                .collect();
            let ok = made == s.word.of(self.lang());
            self.answer(ok, say);
        }
    }

    fn keys(&mut self, ui: &egui::Ui, say: &mut Vec<String>) {
        let s = self.steps[self.at].clone();
        let (go, back, typed) = ui.input(|i| {
            let typed: Vec<String> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            (
                i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Backspace),
                typed,
            )
        });
        if go && (s.ask == Ask::Meet || self.step.right.is_some()) {
            self.next();
            return;
        }
        match s.ask {
            Ask::Picture | Ask::Listen | Ask::Word => {
                if let Some(n) = typed.first().and_then(|t| t.parse::<usize>().ok()) {
                    if (1..=4).contains(&n) {
                        self.pick(n - 1, say);
                    }
                }
            }
            Ask::Build if self.step.right.is_none() => {
                if let (true, Some(last)) = (back, self.step.built.last().copied()) {
                    self.letter(last, say);
                }
                for t in typed {
                    let free =
                        s.letters.iter().enumerate().position(|(k, c)| {
                            !self.step.built.contains(&k) && course::same(c, &t)
                        });
                    if let Some(k) = free {
                        self.letter(k, say);
                    }
                }
            }
            _ => {}
        }
    }

    fn speaker(&mut self, ui: &mut egui::Ui, w: &Word, side: f32, say: &mut Vec<String>) {
        let hue = Some(self.hue());
        if self.chunky(
            ui,
            vec2(side, side + 3.0),
            Look {
                icon: Some("sound"),
                hue,
                ..Default::default()
            },
        ) {
            say.push(w.of(self.lang()).to_string());
        }
    }

    /// 🔊 and the word with how it is read, in the middle.
    fn word_row(&mut self, ui: &mut egui::Ui, w: &Word, size: f32, say: &mut Vec<String>) {
        let lang = self.lang().to_string();
        let shown = visual_ltr(w.of(&lang));
        let width = ui
            .painter()
            .layout_no_wrap(shown.clone(), FontId::proportional(size), Color32::WHITE)
            .size()
            .x
            .max(60.0);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - width - 62.0) / 2.0).max(0.0));
            self.speaker(ui, w, 50.0, say);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(shown).size(size).strong());
                if !w.reading(&lang).is_empty() {
                    ui.label(RichText::new(w.reading(&lang)).size(14.0).weak());
                }
            });
        });
    }

    fn option_look(&self, i: usize) -> (Option<Color32>, bool) {
        let s = &self.steps[self.at];
        if self.step.right.is_none() {
            return (None, false);
        }
        let right = s.options[i].id == s.word.id;
        let chosen = self.step.picked == Some(i);
        (
            if right {
                Some(GOOD)
            } else if chosen {
                Some(BAD)
            } else {
                None
            },
            !right && !chosen,
        )
    }

    fn play(&mut self, ui: &mut egui::Ui, say: &mut Vec<String>) {
        let hue = self.hue();
        let part =
            (self.at + self.step.right.is_some() as usize) as f32 / self.steps.len().max(1) as f32;
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = Self::back(ui);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
            let v = ui.visuals();
            let p = ui.painter();
            p.rect_filled(r, 8.0, mix(v.window_fill, v.text_color(), 0.13));
            let part = ui
                .ctx()
                .animate_value_with_time("learn-bar".into(), part, 0.3);
            if part > 0.0 {
                let w = (r.width() * part.min(1.0)).max(16.0);
                p.rect_filled(Rect::from_min_size(r.min, vec2(w, 16.0)), 8.0, hue);
                if w > 26.0 {
                    p.rect_filled(
                        Rect::from_min_size(r.min + vec2(9.0, 4.0), vec2(w - 18.0, 3.0)),
                        1.5,
                        Color32::from_white_alpha(90),
                    );
                }
            }
        });
        if leave {
            self.stop();
            return;
        }
        let s = self.steps[self.at].clone();
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr(match s.ask {
                Ask::Meet => "Yeni kelime",
                Ask::Picture => "Doğru resmi seç",
                Ask::Listen => "Duyduğunu seç",
                Ask::Word => "Doğru kelimeyi seç",
                Ask::Build => "Harfleri sırayla diz",
                Ask::Match => "Kelimeleri resimleriyle eşleştir",
            }))
            .size(18.0)
            .strong(),
        );
        ui.add_space(14.0);
        let (lang, native) = (self.lang().to_string(), self.native());
        ui.vertical_centered(|ui| match s.ask {
            Ask::Meet => {
                self.picture(ui, &s.word.pic, 210.0);
                ui.add_space(8.0);
                self.word_row(ui, &s.word, 38.0, say);
                ui.label(RichText::new(visual_ltr(s.word.of(&native))).size(20.0));
            }
            Ask::Picture | Ask::Listen => {
                if s.ask == Ask::Listen {
                    self.speaker(ui, &s.word, 90.0, say);
                } else {
                    self.word_row(ui, &s.word, 32.0, say);
                }
                ui.add_space(10.0);
                let cell = vec2(172.0, 146.0);
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 2.0 * cell.x - 10.0).max(0.0) / 2.0);
                        for i in row * 2..(row * 2 + 2).min(s.options.len()) {
                            let (tint, faded) = self.option_look(i);
                            let look = Look {
                                pic: Some(&s.options[i].pic),
                                tint,
                                faded,
                                ..Default::default()
                            };
                            if self.chunky(ui, cell, look) {
                                self.pick(i, say);
                            }
                        }
                    });
                }
            }
            Ask::Word => {
                self.picture(ui, &s.word.pic, 120.0);
                ui.label(
                    RichText::new(visual_ltr(s.word.of(&native)))
                        .size(19.0)
                        .strong(),
                );
                ui.add_space(8.0);
                let w = ui.available_width().min(460.0);
                for (i, o) in s.options.iter().enumerate() {
                    let (tint, faded) = self.option_look(i);
                    let look = Look {
                        text: o.of(&lang),
                        size: 18.0,
                        tint,
                        faded,
                        ..Default::default()
                    };
                    if self.chunky(ui, vec2(w, 48.0), look) {
                        self.pick(i, say);
                    }
                }
            }
            Ask::Build => {
                self.picture(ui, &s.word.pic, 120.0);
                ui.label(
                    RichText::new(visual_ltr(s.word.of(&native)))
                        .size(19.0)
                        .strong(),
                );
                ui.add_space(10.0);
                let made: String = self
                    .step
                    .built
                    .iter()
                    .map(|k| s.letters[*k].as_str())
                    .collect();
                let color = match self.step.right {
                    None => ui.visuals().strong_text_color(),
                    Some(true) => GOOD,
                    Some(false) => BAD,
                };
                ui.label(
                    RichText::new(if made.is_empty() {
                        " ".into()
                    } else {
                        visual_ltr(&made)
                    })
                    .size(34.0)
                    .strong()
                    .color(color),
                );
                let w = (s.letters.len() as f32 * 60.0 + 10.0).min(ui.available_width());
                let (r, _) = ui.allocate_exact_size(vec2(w.max(200.0), 12.0), Sense::hover());
                ui.painter().hline(
                    r.x_range(),
                    r.top(),
                    Stroke::new(2.5_f32, mix(ui.visuals().window_fill, color, 0.4)),
                );
                let mut order: Vec<usize> = (0..s.letters.len()).collect();
                if course::RTL.contains(&lang.as_str()) {
                    order.reverse();
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(
                        (ui.available_width() - s.letters.len() as f32 * 60.0).max(0.0) / 2.0,
                    );
                    for i in order {
                        let look = Look {
                            text: &s.letters[i],
                            size: 22.0,
                            faded: self.step.built.contains(&i),
                            ..Default::default()
                        };
                        if self.chunky(ui, vec2(54.0, 58.0), look) {
                            self.letter(i, say);
                        }
                    }
                });
            }
            Ask::Match => self.pairs(ui, &s, say),
        });
        self.footer(ui, &s);
    }

    fn pairs(&mut self, ui: &mut egui::Ui, s: &Step, say: &mut Vec<String>) {
        let lang = self.lang().to_string();
        let now = ui.input(|i| i.time);
        if self.step.wrong.is_some_and(|(_, t)| now - t > 0.45) {
            self.step.wrong = None;
        } else if self.step.wrong.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
        for row in 0..s.options.len() {
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 250.0 - 130.0).max(0.0) / 2.0);
                let done = self.step.done.contains(&row);
                let tint = if done {
                    Some(GOOD)
                } else {
                    (self.step.left == Some(row)).then(|| self.hue())
                };
                let look = Look {
                    text: s.options[row].of(&lang),
                    size: 18.0,
                    tint,
                    faded: done,
                    ..Default::default()
                };
                if self.chunky(ui, vec2(250.0, 66.0), look) {
                    self.step.left = Some(row);
                    say.push(s.options[row].of(&lang).to_string());
                }
                let i = self.step.slots[row];
                let done = self.step.done.contains(&i);
                let look = Look {
                    pic: Some(&s.options[i].pic),
                    tint: if done {
                        Some(GOOD)
                    } else {
                        self.step
                            .wrong
                            .is_some_and(|(k, _)| k == row)
                            .then_some(BAD)
                    },
                    faded: done,
                    ..Default::default()
                };
                if self.chunky(ui, vec2(120.0, 66.0), look) {
                    let Some(left) = self.step.left else {
                        return;
                    };
                    if left == i {
                        self.step.done.insert(i);
                        self.step.left = None;
                        if self.step.done.len() == s.options.len() {
                            self.asked += 1;
                            self.right += !self.step.slipped as usize;
                            self.step.right = Some(true);
                        }
                    } else {
                        self.step.slipped = true;
                        self.step.wrong = Some((row, now));
                        let w = &s.options[left];
                        if self.missed.insert(w.id.clone()) {
                            self.progress.grade(&lang, w.of(&lang), false);
                        }
                    }
                }
            });
        }
    }

    /// The green or red strip and "Devam".
    fn footer(&mut self, ui: &mut egui::Ui, s: &Step) {
        let right = self.step.right;
        if s.ask != Ask::Meet && right.is_none() {
            return;
        }
        let (lang, native) = (self.lang().to_string(), self.native());
        let at = self.at;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let color = match right {
                None => self.hue(),
                Some(true) => GOOD,
                Some(false) => BAD,
            };
            let w = ui.available_width();
            let look = Look {
                text: &tr("Devam"),
                size: 17.0,
                hue: Some(color),
                ..Default::default()
            };
            let go = self.chunky(ui, vec2(w, 48.0), look);
            if let Some(ok) = right {
                let first = if ok {
                    [tr("Harika!"), tr("Çok iyi!"), tr("Mükemmel!")][at % 3].clone()
                } else {
                    tr("Doğrusu")
                };
                let two = s.ask != Ask::Match;
                let (r, _) =
                    ui.allocate_exact_size(vec2(w, if two { 58.0 } else { 40.0 }), Sense::hover());
                let ink = ui.visuals().strong_text_color();
                let p = ui.painter();
                p.rect_filled(r, 12.0, mix(ui.visuals().window_fill, color, 0.22));
                let at = |y: f32| pos2(r.left() + 16.0, r.top() + y);
                p.text(
                    at(if two { 19.0 } else { 20.0 }),
                    Align2::LEFT_CENTER,
                    first,
                    FontId::proportional(17.0),
                    ink,
                );
                if two {
                    let text = format!(
                        "{}  =  {}",
                        visual_ltr(s.word.of(&lang)),
                        visual_ltr(s.word.of(&native))
                    );
                    p.text(
                        at(41.0),
                        Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(16.0),
                        ink,
                    );
                }
            }
            if go {
                self.next();
            }
        });
    }

    fn end(&mut self, ui: &mut egui::Ui, say: &mut Vec<String>) {
        let lang = self.lang().to_string();
        let words: Vec<Word> = match self.unit {
            Some(i) => course::load().units[i].lesson(self.lesson).to_vec(),
            None => {
                let mut seen = HashSet::new();
                self.steps
                    .iter()
                    .filter(|s| seen.insert(s.word.id.clone()))
                    .map(|s| s.word.clone())
                    .take(20)
                    .collect()
            }
        };
        ui.add_space(ui.available_height() * 0.16);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(200.0, 80.0), Sense::hover());
            let n = course::stars_for(self.right, self.asked);
            let off = mix(ui.visuals().window_fill, ui.visuals().text_color(), 0.16);
            for i in 0..3u32 {
                let big = i == 1;
                star(
                    ui.painter(),
                    r.center() + vec2(i as f32 * 62.0 - 62.0, if big { -6.0 } else { 6.0 }),
                    if big { 30.0 } else { 23.0 },
                    if i < n { GOLD } else { off },
                );
            }
            ui.label(RichText::new(tr("Dersi bitirdin!")).size(30.0).strong());
            ui.label(
                RichText::new(tr_args(
                    "{r} / {n} doğru",
                    &[("r", &self.right), ("n", &self.asked)],
                ))
                .size(16.0)
                .weak(),
            );
        });
        ui.add_space(12.0);
        let w = ui.available_width() / 4.0 - 8.0;
        for row in words.chunks(4) {
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - row.len() as f32 * (w + 8.0)).max(0.0) / 2.0);
                for x in row {
                    let look = Look {
                        text: x.of(&lang),
                        size: 15.0,
                        pic: Some(&x.pic),
                        tint: self.missed.contains(&x.id).then_some(BAD),
                        ..Default::default()
                    };
                    if self.chunky(ui, vec2(w, 48.0), look) {
                        say.push(x.of(&lang).to_string());
                    }
                }
            });
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let look = Look {
                text: &tr("Devam"),
                size: 17.0,
                hue: Some(self.hue()),
                ..Default::default()
            };
            let w = ui.available_width();
            if self.chunky(ui, vec2(w, 48.0), look) || enter {
                self.go_on();
            }
        });
    }
}

fn unit_of(w: &Word) -> Option<&'static Unit> {
    course::load()
        .units
        .iter()
        .find(|u| u.words.iter().any(|x| x.id == w.id))
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64 >> 8)
}

impl DictzApp {
    pub(super) fn open_learn(&mut self) {
        let l = &mut self.learn;
        if !l.open {
            l.progress = Progress::load(Some(&self.data_dir));
            l.loaded = true;
            l.today = course::today();
            l.steps.clear();
            if !course::load().has(&l.progress.lang) {
                l.progress.lang = if current() == "en" { "de" } else { "en" }.into();
            }
            l.home();
            l.scroll = true;
            l.mine_known = false;
        }
        l.open = true;
    }

    /// The flame in the toolbar: "Serim"; an open lesson goes on.
    pub(super) fn open_row(&mut self) {
        self.open_learn();
        if self.learn.steps.is_empty() && self.learn.page != Page::Round {
            self.learn.page = Page::Row;
        }
    }

    /// Is a voice for `lang` on this computer?
    fn can_hear(&self, lang: &str) -> bool {
        use crate::voices;
        if !self.prefs.bool("voice.enabled") || !voices::available() {
            return false;
        }
        let key = voices::chosen(&self.prefs.list("voice.voices"), lang);
        !key.is_empty() && key != "off" && voices::installed(&key, &self.voice_folder())
    }

    fn due_favorites(&self) -> Vec<String> {
        let words = self
            .history
            .as_ref()
            .and_then(|h| h.favorites(100_000).ok())
            .unwrap_or_default();
        self.learn.progress.due_words("*", &words, course::now())
    }

    /// The next words looked up, five at most, that a dictionary explains.
    fn looked_due(&mut self) -> Vec<String> {
        let items = self
            .history
            .as_ref()
            .and_then(|h| h.history_items(300).ok())
            .unwrap_or_default();
        let words = self.learn.progress.looked_words(&items, course::now());
        let mut out = Vec::new();
        for w in words.into_iter().take(15) {
            let known = self.learn.explained.get(&w).copied().unwrap_or_else(|| {
                let found = !self.search_with_fallback(&w, None).0.is_empty();
                self.learn.explained.insert(w.clone(), found);
                found
            });
            if known {
                out.push(w);
            }
            if out.len() == 5 {
                break;
            }
        }
        out
    }

    /// The back of a favourite's card: your note, then the articles as text.
    fn card_text(&mut self, word: &str) -> String {
        let mut parts = Vec::new();
        let note = self.history.as_ref().and_then(|h| h.get_note(word).ok());
        parts.extend(note.filter(|n| !n.is_empty()));
        for e in self.search_with_fallback(word, None).0.into_iter().take(4) {
            // without the names of its pictures and sounds
            let text: Vec<String> = crate::html::to_text(&e.definition)
                .trim()
                .lines()
                .map(crate::html::without_files)
                .collect();
            parts.push(format!(
                "{}\n{}",
                self.qm.title(&e.dictionary_id),
                text.join("\n").trim_end()
            ));
        }
        if parts.is_empty() {
            return tr("Bu kelime açık sözlüklerde yok.");
        }
        parts.join("\n\n").chars().take(6000).collect()
    }

    pub(super) fn learn_window(&mut self, ctx: &egui::Context) {
        if !self.learn.open {
            return;
        }
        let lang = self.learn.lang().to_string();
        let hear = self.can_hear(&lang);
        // a lesson was chosen: its steps, by ear when there is a voice
        if self.learn.page == Page::Lesson && self.learn.steps.is_empty() {
            let n = self.learn.lesson;
            if let Some(u) = self.learn.unit {
                let s = seed();
                let steps = course::plan(&course::load().units[u], n, &lang, s, hear);
                self.learn.start(steps, s);
            }
        }
        let mut open = true;
        let mut asked = Vec::new(); // 🔊 pressed: read, or offer the voice
        let mut quiet = Vec::new(); // read only when a voice is there
        let (mut told, mut softly) = (Vec::new(), Vec::new()); // the same with their language
        let screen = ctx.screen_rect();
        let size = vec2(
            (screen.width() - 40.0).clamp(480.0, 840.0),
            (screen.height() - 80.0).clamp(420.0, 700.0),
        );
        egui::Window::new(tr("Öğren"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .fixed_size(size)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                let l = &mut self.learn;
                ui.set_min_size(size);
                ui.set_max_size(size);
                match l.page {
                    Page::Words => l.words_page(ui, &mut self.flags),
                    Page::Group => l.group_page(ui, hear),
                    Page::Word => l.word_page(ui, &mut told),
                    Page::Round => l.round_page(ui, &mut told, &mut softly),
                    Page::RoundEnd => l.round_end(ui),
                    Page::Topics => l.topics(ui, &mut self.flags),
                    Page::Topic => l.topic(ui, &mut asked),
                    Page::End => l.end(ui, &mut asked),
                    Page::Card => l.card(ui),
                    Page::Day => l.celebrate(ui),
                    Page::Row => l.row_page(ui),
                    Page::Lesson => {
                        let s = l.steps[l.at].clone();
                        if !l.step.heard && matches!(s.ask, Ask::Meet | Ask::Listen) {
                            quiet.push(s.word.of(&lang).to_string());
                        }
                        l.step.heard = true;
                        l.keys(ui, &mut quiet);
                        if l.page == Page::Lesson && !l.steps.is_empty() {
                            let before = l.step.right;
                            let mut said = Vec::new();
                            l.play(ui, &mut said);
                            // the answer is read by itself; only a tap on 🔊 may offer the voice
                            if before != l.step.right || s.ask == Ask::Match {
                                quiet.append(&mut said);
                            } else {
                                asked.append(&mut said);
                            }
                        }
                    }
                }
            });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            match self.learn.page {
                Page::Topics | Page::Words => open = false,
                Page::Topic | Page::Group => self.learn.home(),
                Page::Word => self.learn.page = Page::Group,
                Page::Round => self.learn.round_stop(),
                Page::Card => {
                    self.learn.parts.clear();
                    self.learn.end_cards();
                }
                Page::Row => self.learn.home(),
                Page::Day | Page::End | Page::RoundEnd => {
                    self.learn.celebrated();
                    self.learn.stop();
                }
                Page::Lesson => self.learn.stop(),
            }
        }
        if std::mem::take(&mut self.learn.turn) {
            if let Some(w) = self.learn.deck.first().cloned() {
                self.learn.back = Some(self.card_text(&w));
            }
        }
        self.study_wants(hear);
        if self.learn.page == Page::Topics && !self.learn.mine_known {
            self.learn.mine = self.due_favorites();
            self.learn.looked = self.looked_due();
            self.learn.mine_known = true;
        }
        if !open {
            self.learn.parts.clear();
            self.learn.celebrated();
            self.learn.progress.event = None;
            let _ = self.learn.progress.save();
            self.learn.open = false;
        }
        if let Some((l, w)) = told.pop() {
            self.say_text(&l, &w, None);
        } else if let Some((l, w)) = softly.pop().filter(|x| self.can_hear(&x.0)) {
            self.say_text(&l, &w, None);
        } else if let Some(w) = asked.pop() {
            self.say_text(&lang, &w, None);
        } else if let (true, Some(w)) = (hear, quiet.pop()) {
            self.say_text(&lang, &w, None);
        }
    }
}
