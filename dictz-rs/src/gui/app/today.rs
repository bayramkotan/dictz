//! Today's lesson and the days in a row in the Öğren window (0.4.5), like the
//! Python edition: the card above the topics, the celebration of a day that
//! was just done and "Serim" with the calendar, the savers and the badges.
//! The rules are in [`crate::streak`].

use super::*;
use crate::streak::{civil, Streak, BADGES};

const FIRE: Color32 = Color32::from_rgb(0xff, 0x7a, 0x3d);
const COVER: Color32 = Color32::from_rgb(0x3f, 0x9b, 0xe8);
const BUTTON: Color32 = Color32::from_rgb(0xd8, 0x67, 0x33);
/// The flame's picture; with `~` without its colours.
pub(super) const FLAME: &str = "1f525";
const MOST: u32 = 2;

/// A part of today's lesson.
pub(super) enum Part {
    Review(Vec<Word>),
    Looked(Vec<String>),
    Lesson,
}

fn tick(p: &egui::Painter, at: Pos2, r: f32) {
    p.add(egui::Shape::line(
        vec![
            at + vec2(-r * 0.45, r * 0.02),
            at + vec2(-r * 0.12, r * 0.36),
            at + vec2(r * 0.48, -r * 0.34),
        ],
        Stroke::new(r * 0.3, Color32::WHITE),
    ));
}

fn shield(p: &egui::Painter, at: Pos2, r: f32, color: Color32) {
    let half = [
        (0.0, -1.0),
        (0.3, -0.72),
        (0.86, -0.62),
        (0.85, 0.0),
        (0.68, 0.45),
        (0.38, 0.8),
        (0.0, 1.0),
    ];
    let right = half.iter().map(|(x, y)| at + vec2(x * r, y * r));
    let left = half[1..6]
        .iter()
        .rev()
        .map(|(x, y)| at + vec2(-x * r, y * r));
    p.add(egui::Shape::convex_polygon(
        right.chain(left).collect(),
        color,
        Stroke::NONE,
    ));
}

fn badge(ui: &mut egui::Ui, n: u32, size: f32, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let v = ui.visuals();
    let (bg, ink) = (v.window_fill, v.text_color());
    let face = if on { GOLD } else { mix(bg, ink, 0.16) };
    let p = ui.painter();
    p.circle_filled(r.center(), size * 0.43, face);
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.0;
        p.circle_filled(
            r.center() + vec2(a.cos(), a.sin()) * size * 0.41,
            size * 0.07,
            face,
        );
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        n.to_string(),
        FontId::proportional(size * if n > 99 { 0.32 } else { 0.38 }),
        if on {
            Color32::from_rgb(0x5b, 0x3a, 0x00)
        } else {
            mix(bg, ink, 0.66)
        },
    );
    response
}

fn savers(ui: &mut egui::Ui, n: u32, size: f32) {
    let off = mix(ui.visuals().window_fill, ui.visuals().text_color(), 0.16);
    let (r, _) = ui.allocate_exact_size(vec2(size * MOST as f32, size), Sense::hover());
    for i in 0..MOST {
        let at = pos2(r.left() + (i as f32 + 0.5) * size, r.center().y);
        shield(
            ui.painter(),
            at,
            size * 0.4,
            if i < n { COVER } else { off },
        );
    }
}

/// Weeks of days, Monday first: done, covered by a saver, today, to come.
fn days(
    ui: &mut egui::Ui,
    row: &Streak,
    today: i64,
    weeks: i64,
    cell: f32,
    numbers: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(cell * 7.0, 18.0 + cell * weeks as f32),
        Sense::click_and_drag(),
    );
    let v = ui.visuals();
    let (bg, ink) = (v.window_fill, v.text_color());
    let p = ui.painter();
    let names = tr("Pt|Sa|Ça|Pe|Cu|Ct|Pa");
    let mut names: Vec<&str> = names.split('|').collect();
    let rtl = crate::i18n::is_rtl(&current());
    if rtl {
        names.reverse(); // the whole line was turned around for the screen
    }
    let first = today - (today - 1) % 7 - 7 * (weeks - 1);
    let r = cell * 0.36;
    for i in 0..7 * weeks {
        let c = if rtl { 6 - i % 7 } else { i % 7 };
        let at = rect.min
            + vec2(
                (c as f32 + 0.5) * cell,
                18.0 + ((i / 7) as f32 + 0.5) * cell,
            );
        if i < 7 {
            let name = names.get(i as usize).copied().unwrap_or("");
            let mut f = FontId::proportional(11.5);
            let g = loop {
                let g = p.layout_no_wrap(name.to_string(), f.clone(), mix(bg, ink, 0.7));
                if g.size().x <= cell || f.size < 7.0 {
                    break g;
                }
                f.size -= 1.0;
            };
            p.galley(pos2(at.x - g.size().x / 2.0, rect.top()), g, Color32::WHITE);
        }
        let day = first + i;
        let n = row.day(day, today);
        let face = match n {
            0 if day > today => mix(bg, ink, 0.06),
            0 => mix(bg, ink, 0.14),
            n if n < 0 => mix(bg, COVER, 0.24),
            _ => FIRE,
        };
        p.circle_filled(at, r, face);
        if n > 0 {
            tick(p, at, r);
        } else if n < 0 {
            shield(p, at, r * 0.62, COVER);
        } else if numbers && day <= today {
            p.text(
                at,
                Align2::CENTER_CENTER,
                civil(day).2.to_string(),
                FontId::proportional(12.0),
                mix(bg, ink, 0.7),
            );
        }
        if day == today {
            p.circle_stroke(at, r + 2.5, Stroke::new(2.0_f32, FIRE));
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A paragraph; a right-to-left one is broken into lines before its letters
/// are turned around, else its lines would come from the last to the first.
fn paragraph(ui: &mut egui::Ui, text: &str) {
    let lang = current();
    if !crate::i18n::is_rtl(&lang) {
        ui.label(tr(text));
        return;
    }
    let width = ui.available_width();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let fits = |s: &str| {
        let shown = crate::i18n::visual(s);
        let g = ui
            .painter()
            .layout_no_wrap(shown, font.clone(), Color32::WHITE);
        g.size().x <= width
    };
    let mut lines = vec![String::new()];
    for word in crate::i18n::tr_in(&lang, text).split(' ') {
        let last = lines.last().cloned().unwrap_or_default();
        let longer = format!("{last} {word}").trim().to_string();
        if last.is_empty() || fits(&longer) {
            lines.pop();
            lines.push(longer);
        } else {
            lines.push(word.to_string());
        }
    }
    for l in lines {
        ui.label(crate::i18n::visual(&l));
    }
}

fn button(text: &str) -> Look<'_> {
    Look {
        text,
        size: 16.0,
        hue: Some(BUTTON),
        ..Default::default()
    }
}

impl Learn {
    /// The learner's progress for the toolbar: read once, the day looked at
    /// twice a minute.
    pub(in super::super) fn row(&mut self, ctx: &egui::Context, folder: &std::path::Path) {
        let t = ctx.input(|i| i.time);
        if self.loaded && t - self.checked < 30.0 {
            return;
        }
        if !self.loaded {
            self.progress = Progress::load(Some(folder));
            self.loaded = true;
        }
        self.checked = t;
        self.today = course::today();
        self.progress.new_day();
    }

    /// (days in a row, does today count already).
    pub(in super::super) fn standing(&self) -> (u32, bool) {
        let row = &self.progress.row;
        (row.now(self.today), row.done(self.today))
    }

    pub(in super::super) fn flame(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let done = self.standing().1;
        self.pics.get(ctx, if done { FLAME } else { "1f525~" })
    }

    /// The flame, this week, what is left for today and one button.
    pub(super) fn today_card(&mut self, ui: &mut egui::Ui, due: &[Word]) {
        let today = self.today;
        let row = self.progress.row.clone();
        let (n, done) = self.standing();
        let tasks = row.tasks(due.len(), self.looked.len());
        let left = tasks.iter().any(|(_, k, of)| k < of);
        let bg = ui.visuals().window_fill;
        let mut open = false;
        let mut start = false;
        egui::Frame::new()
            .fill(mix(bg, FIRE, 0.09))
            .stroke(Stroke::new(1.0_f32, mix(bg, FIRE, 0.34)))
            .corner_radius(14.0)
            .inner_margin(egui::Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, flame) =
                        ui.allocate_exact_size(vec2(42.0, 46.0), Sense::click_and_drag());
                    self.paint(
                        ui,
                        FLAME,
                        Rect::from_center_size(r.center(), vec2(40.0, 40.0)),
                        false,
                    );
                    open |= flame
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr("Serim"))
                        .clicked();
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 34.0 * 7.0 - 190.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(3.0);
                        let head = if n > 0 {
                            tr_args("{n} günlük seri", &[("n", &n)])
                        } else {
                            tr("Serine bugün başla")
                        };
                        ui.label(RichText::new(head).size(18.0).strong());
                        ui.label(tr(if done {
                            "Bugün tamam!"
                        } else {
                            "Birkaç dakika yeter"
                        }));
                    });
                    open |= days(ui, &row, today, 1, 34.0, false).clicked();
                    ui.add_space(6.0);
                    if left || !done {
                        let text = tr(if done || self.progress.today > 0 {
                            "Devam"
                        } else {
                            "Bugünün dersi"
                        });
                        let w = ui.available_width();
                        start = self.chunky(ui, vec2(w, 46.0), button(&text));
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    for (name, k, of) in tasks {
                        let (r, _) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::hover());
                        let p = ui.painter();
                        if k >= of {
                            p.circle_filled(r.center(), 7.5, GOOD);
                            tick(p, r.center(), 7.5);
                        } else {
                            let c = mix(bg, ui.visuals().text_color(), 0.3);
                            p.circle_stroke(r.center(), 7.0, Stroke::new(1.6_f32, c));
                        }
                        let text = match name {
                            "review" => tr("Eski kelimeleri tekrar et"),
                            "looked" => tr("Aradığın kelimeleri öğren"),
                            _ => tr("Bir ders bitir"),
                        };
                        let mut x = RichText::new(format!("{text}  {k}/{of}")).size(13.0);
                        if k >= of {
                            x = x.weak();
                        }
                        ui.label(x);
                        ui.add_space(8.0);
                    }
                });
            });
        if open {
            self.page = Page::Row;
        }
        if start {
            self.start_today(due);
        }
    }

    /// What is left for today in one go; short days get a lesson too.
    pub(super) fn start_today(&mut self, due: &[Word]) {
        let open: Vec<&str> = self
            .progress
            .row
            .tasks(due.len(), self.looked.len())
            .into_iter()
            .filter(|(_, k, of)| k < of)
            .map(|x| x.0)
            .collect();
        let mut answers = 0;
        self.parts.clear();
        if open.contains(&"review") && !due.is_empty() {
            let words: Vec<Word> = due.iter().take(8).cloned().collect();
            answers += words.len();
            self.parts.push_back(Part::Review(words));
        }
        if open.contains(&"looked") && !self.looked.is_empty() {
            answers += self.looked.len();
            self.parts.push_back(Part::Looked(self.looked.clone()));
        }
        if answers < 8 {
            self.parts.push_back(Part::Lesson);
        }
        self.in_today = true;
        self.go_on();
    }

    /// After a part: the next one, then the day is celebrated, or back.
    pub(super) fn go_on(&mut self) {
        self.steps.clear();
        match self.parts.pop_front() {
            Some(Part::Review(words)) => self.review(&words),
            Some(Part::Looked(words)) => {
                self.deck_all = words.len();
                self.deck = words;
                self.deck_looked = true;
                self.back = None;
                self.page = Page::Card;
            }
            Some(Part::Lesson) => {
                let lang = self.lang().to_string();
                let (unit, lesson) = self.progress.next_lesson(&lang);
                self.unit = Some(unit);
                self.hue = unit;
                self.lesson = lesson;
                self.page = Page::Lesson; // the window plans its steps
            }
            None if self.event.is_some() => self.page = Page::Day,
            None if self.unit.is_some() && !self.in_today => self.page = Page::Topic,
            None => {
                self.unit = None;
                self.in_today = false;
                self.scroll = true;
                self.mine_known = false; // the window asks again
                self.page = Page::Topics;
            }
        }
    }

    /// A lesson or a round has ended.
    pub(super) fn over(&mut self, lesson: bool) {
        self.event = self.progress.round_over(lesson).or(self.event);
        self.today = course::today();
        let _ = self.progress.save();
    }

    /// Out of an unfinished lesson: ten answers were a day all the same.
    pub(super) fn stop(&mut self) {
        self.parts.clear();
        self.event = self.progress.event.take().or(self.event);
        let _ = self.progress.save();
        self.go_on();
    }

    /// The day just done.
    pub(super) fn celebrate(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.event else {
            self.go_on();
            return;
        };
        ui.add_space(ui.available_height() * 0.1);
        let row = self.progress.row.clone();
        let line = |ui: &mut egui::Ui, text: &str, w: f32, add: &dyn Fn(&mut egui::Ui)| {
            let g = ui.painter().layout_no_wrap(
                text.to_string(),
                FontId::proportional(16.0),
                Color32::WHITE,
            );
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - g.size().x - w - 8.0) / 2.0);
                add(ui);
                ui.label(RichText::new(text).size(16.0).strong());
            });
        };
        ui.vertical_centered(|ui| {
            self.picture(ui, FLAME, 130.0);
            ui.add_space(4.0);
            let head = tr_args("{n} günlük seri", &[("n", &e.streak)]);
            ui.label(RichText::new(head).size(34.0).strong());
            ui.label(RichText::new(tr("Bugün tamam!")).size(17.0));
            ui.add_space(14.0);
            days(ui, &row, self.today, 1, 52.0, false);
        });
        ui.add_space(12.0);
        if e.badge > 0 {
            let text = tr_args("Yeni rozet: {n} gün", &[("n", &e.badge)]);
            line(ui, &text, 44.0, &|ui| {
                badge(ui, e.badge, 44.0, true);
            });
        }
        if e.saved > 0 {
            let text = tr("Seri koruması kaçırdığın günü kurtardı");
            line(ui, &text, 52.0, &|ui| savers(ui, row.freezes, 26.0));
        }
        if e.freeze {
            let text = tr("Seri koruması kazandın");
            line(ui, &text, 52.0, &|ui| savers(ui, row.freezes, 26.0));
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let w = ui.available_width();
            if self.chunky(ui, vec2(w, 48.0), button(&tr("Devam"))) || enter {
                self.event = None;
                self.go_on();
            }
        });
    }

    /// Serim: how long, the last five weeks, savers, badges.
    pub(super) fn row_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if Self::back(ui) {
                self.page = Page::Topics;
                self.scroll = true;
            }
            ui.label(RichText::new(tr("Serim")).size(24.0).strong());
        });
        ui.add_space(10.0);
        let (row, today) = (self.progress.row.clone(), self.today);
        let half = (ui.available_width() - 34.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(half);
                let n = row.now(today).to_string();
                ui.horizontal(|ui| {
                    let w = 64.0 + 8.0 + n.len() as f32 * 30.0;
                    ui.add_space((half - w).max(0.0) / 2.0);
                    self.picture(ui, FLAME, 64.0);
                    ui.label(RichText::new(n).size(52.0).strong());
                });
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(tr("gün üst üste")).size(16.0));
                    ui.add_space(12.0);
                    days(ui, &row, today, 5, 46.0, true);
                });
            });
            ui.add_space(26.0);
            ui.vertical(|ui| {
                ui.set_width(half);
                let title = |s: String| RichText::new(s).size(18.0).strong();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(title(tr("En uzun seri")));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(title(tr_args("{n} gün", &[("n", &row.best)])));
                    });
                });
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.label(title(tr("Seri koruması")));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        savers(ui, row.left(today), 30.0);
                    });
                });
                paragraph(ui, "Kaçırdığın bir günde serini korur. Her 7 günde bir kazanılır, en çok 2 tane birikir.");
                ui.add_space(22.0);
                ui.label(title(tr("Rozetler")));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for b in BADGES {
                        badge(ui, b, 50.0, row.best >= b)
                            .on_hover_text(tr_args("{n} gün", &[("n", &b)]));
                    }
                });
                ui.add_space(22.0);
                paragraph(ui, "Bir ders bitirince ya da 10 kelime cevaplayınca gün sayılır.");
            });
        });
    }
}
