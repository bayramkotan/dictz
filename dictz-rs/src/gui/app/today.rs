//! Today's lesson and the days in a row in the Öğren window (0.4.5), like the
//! Python edition: the card above the topics, the celebration of a day that
//! was just done; "Serim" is in `row.rs` (0.4.6). The rules are in
//! [`crate::streak`].

use super::row::{award, whole_today, FLAMES, FLAME_NAMES};
use super::*;
use crate::streak::{self, civil, Streak, MOST};

pub(super) const FIRE: Color32 = Color32::from_rgb(0xff, 0x7a, 0x3d);
pub(super) const COVER: Color32 = Color32::from_rgb(0x3f, 0x9b, 0xe8);
pub(super) const BUTTON: Color32 = Color32::from_rgb(0xd8, 0x67, 0x33);

/// A part of today's lesson.
pub(super) enum Part {
    Review(Vec<Word>),
    Looked(Vec<String>),
    Lesson,
}

pub(super) fn tick(p: &egui::Painter, at: Pos2, r: f32) {
    p.add(egui::Shape::line(
        vec![
            at + vec2(-r * 0.45, r * 0.02),
            at + vec2(-r * 0.12, r * 0.36),
            at + vec2(r * 0.48, -r * 0.34),
        ],
        Stroke::new(r * 0.3, Color32::WHITE),
    ));
}

pub(super) fn shield(p: &egui::Painter, at: Pos2, r: f32, color: Color32) {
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
pub(super) fn paragraph(ui: &mut egui::Ui, text: &str) {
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
        let (n, done) = self.standing();
        let level = if done { streak::flame(n).max(1) } else { 0 };
        self.pics.get(ctx, FLAMES[level])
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
                        FLAMES[streak::flame(n)],
                        Rect::from_center_size(r.center(), vec2(44.0, 44.0)),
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
                        ui.add_space(1.0);
                        let head = if n > 0 {
                            tr_args("{n} günlük seri", &[("n", &n)])
                        } else {
                            tr("Serine bugün başla")
                        };
                        ui.label(RichText::new(head).size(18.0).strong());
                        let whole = whole_today(&row, today);
                        ui.label(tr(match done {
                            _ if whole => "Tam gün",
                            true => "Bugün tamam!",
                            false => "Birkaç dakika yeter",
                        }));
                        let next = row.goal(today).1;
                        if n > 0 && next > 0 {
                            let text = tr_args("Sıradaki hedef: {n} gün", &[("n", &next)]);
                            ui.label(RichText::new(text).size(12.0).weak());
                        }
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
                open |= self.task_bar(ui, &tasks);
                self.rescue(ui);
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
            None if self.day_news() => self.page = Page::Day,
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

    /// Is there something to celebrate: the day, a whole day, an award?
    fn day_news(&mut self) -> bool {
        self.today = course::today();
        let p = &mut self.progress;
        let due = p.due(&p.lang).len();
        let looked = p.due_words("*", &self.looked, course::now()).len();
        self.whole |= p.row.fill(self.today, due, looked);
        let values = p.values();
        self.awards.extend(p.row.news(&values));
        let _ = p.save();
        self.event.is_some() || self.whole || !self.awards.is_empty()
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

    /// What the day brought: the flame, this week, then line by line.
    pub(super) fn celebrate(&mut self, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time);
        let since = *self.began.get_or_insert(time);
        // the flame grows in, the number counts up
        let v = ((time - since) / 0.85).clamp(0.0, 1.0) as f32;
        if v < 1.0 {
            ui.ctx().request_repaint();
        }
        let e = self.event;
        let row = self.progress.row.clone();
        let n = e.map_or(row.now(self.today), |e| e.streak);
        let before = e.map_or(n, |e| (n - 1).max(e.back));
        let grown = streak::flame(n);
        let level = streak::flame(if v > 0.45 { n } else { before }).max(1);
        let u = v - 1.0;
        let size = 1.0 + 2.2 * u * u * u + 1.2 * u * u;
        let mut lines: Vec<(&str, String)> = Vec::new();
        if e.is_some_and(|e| e.back > 0) {
            lines.push(("flame2", tr("Seri geri geldi!")));
        }
        if grown > streak::flame(before) && n > 1 {
            let name = crate::i18n::tr_in(&current(), FLAME_NAMES[grown]);
            let text = tr_args("Alevin büyüdü: {name}", &[("name", &name)]);
            lines.push((FLAMES[grown], text));
        }
        if self.whole {
            lines.push(("2b50", tr("Tam gün")));
        }
        for (name, goal) in self.awards.iter().filter(|a| a.0 != "row").take(3) {
            if *name == "whole" && self.whole && *goal == 1 {
                continue;
            }
            let (pic, title) = award(name);
            let text = if crate::i18n::is_rtl(&current()) {
                format!("{goal} :{}", tr(title))
            } else {
                format!("{}: {goal}", tr(title))
            };
            lines.push((pic, text));
        }
        ui.add_space(ui.available_height() * 0.06);
        let line = |ui: &mut egui::Ui, text: &str, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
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
            let (r, _) = ui.allocate_exact_size(vec2(150.0, 150.0), Sense::hover());
            let glow = mix(ui.visuals().window_fill, FIRE, 0.16);
            ui.painter().circle_filled(r.center(), 75.0 * size, glow);
            let side = 118.0 * size.max(0.01);
            let c = r.center() - vec2(0.0, 3.0 * size);
            self.paint(
                ui,
                FLAMES[level],
                Rect::from_center_size(c, vec2(side, side)),
                false,
            );
            let shown = before as f32 + (n - before) as f32 * v;
            let head = tr_args("{n} günlük seri", &[("n", &(shown.round() as u32))]);
            ui.label(RichText::new(head).size(34.0).strong());
            let text = if self.whole {
                "Bugünün bütün görevleri tamam!"
            } else if row.done(self.today) {
                "Bugün tamam!"
            } else {
                "Başarılar"
            };
            ui.label(RichText::new(tr(text)).size(17.0));
            ui.add_space(10.0);
            days(ui, &row, self.today, 1, 52.0, false);
        });
        ui.add_space(8.0);
        for (pic, text) in &lines {
            line(ui, text, 32.0, &mut |ui| self.picture(ui, pic, 32.0));
        }
        if let Some(e) = e {
            if e.badge > 0 {
                let text = tr_args("Yeni rozet: {n} gün", &[("n", &e.badge)]);
                line(ui, &text, 42.0, &mut |ui| {
                    badge(ui, e.badge, 42.0, true);
                });
            }
            if e.saved > 0 {
                let text = tr("Seri koruması kaçırdığın günü kurtardı");
                line(ui, &text, 52.0, &mut |ui| savers(ui, row.freezes, 26.0));
            }
            if e.freeze {
                let text = tr("Seri koruması kazandın");
                line(ui, &text, 52.0, &mut |ui| savers(ui, row.freezes, 26.0));
            }
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let w = ui.available_width();
            if self.chunky(ui, vec2(w, 48.0), button(&tr("Devam"))) || enter {
                self.celebrated();
                self.go_on();
            }
        });
    }

    /// The day has been celebrated (or its page was left).
    pub(super) fn celebrated(&mut self) {
        self.event = None;
        self.whole = false;
        self.awards.clear();
        self.began = None;
    }
}
