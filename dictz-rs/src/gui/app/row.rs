//! "Serim" (0.4.6), what `dictz/ui/streak_view.py` paints in the Python
//! edition: a flame that grows, the road to the next mark, a month with
//! golden days and its medal, this week beside the last one, the savers, the
//! awards in steps, the medals of a year, and a broken row that can come back.

use super::*;
use crate::streak::{self, civil, iso, number, Streak};

/// The block behind the flame: dark enough for its letters.
const FACES: [Color32; 6] = [
    Color32::from_rgb(0x5f, 0x67, 0x72),
    Color32::from_rgb(0xb9, 0x55, 0x08),
    Color32::from_rgb(0xcf, 0x3f, 0x14),
    Color32::from_rgb(0x2a, 0x62, 0xe0),
    Color32::from_rgb(0x7a, 0x3b, 0xe0),
    Color32::from_rgb(0xff, 0xc2, 0x33),
];
pub(super) const FLAMES: [&str; 6] = ["flame0", "flame1", "flame2", "flame3", "flame4", "flame5"];
pub(super) const FLAME_NAMES: [&str; 6] = [
    "Alev",
    "Kıvılcım",
    "Alev",
    "Mavi alev",
    "Mor alev",
    "Altın alev",
];
const MONTHS: &str = "Ocak|Şubat|Mart|Nisan|Mayıs|Haziran|Temmuz|Ağustos|Eylül|Ekim|Kasım|Aralık";
const EMBLEMS: [&str; 12] = [
    "2744", "2764", "1f338", "1f327", "1f333", "2600", "1f349", "1f30a", "1f4d6", "1f347", "2602",
    "1f381",
];
const MEDALS: [Color32; 3] = [
    Color32::from_rgb(0xc9, 0x82, 0x47),
    Color32::from_rgb(0xa9, 0xb4, 0xc2),
    GOLD,
];
const BROWN: Color32 = Color32::from_rgb(0x4f, 0x2f, 0x00);
const SUN: Color32 = Color32::from_rgb(0xff, 0xd8, 0x73);
const BLUE: Color32 = Color32::from_rgb(0x1f, 0x6f, 0xbf);
const PAPER: f32 = 14.0;

/// An award's picture and name.
pub(super) fn award(name: &str) -> (&'static str, &'static str) {
    match name {
        "row" => ("flame2", "En uzun seri"),
        "days" => ("1f305", "Çalışılan gün"),
        "words" => ("1f4d6", "Öğrenilen kelime"),
        "looked" => ("lens", "Aradığından öğrenilen"),
        "answers" => ("270d", "Cevaplanan kelime"),
        _ => ("2b50", "Tam gün"),
    }
}

fn month_name(m: i64) -> String {
    // the names are cut apart before a right-to-left one is turned around
    let all = crate::i18n::tr_in(&current(), MONTHS);
    let name = all.split('|').nth(m as usize - 1).unwrap_or("");
    crate::i18n::visual(name)
}

pub(super) fn darker(c: Color32) -> Color32 {
    mix(c, Color32::BLACK, 0.27)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Start,
    Mid,
    End,
}

/// The theme's colours and the painter of one box.
pub(super) struct Pen {
    p: egui::Painter,
    bg: Color32,
    ink: Color32,
    card: Color32,
}

impl Pen {
    pub(super) fn of(ui: &egui::Ui) -> Self {
        let v = ui.visuals();
        Pen {
            p: ui.painter().clone(),
            bg: v.window_fill,
            ink: v.text_color(),
            card: v.extreme_bg_color,
        }
    }

    fn shade(&self, part: f32) -> Color32 {
        mix(self.bg, self.ink, part)
    }

    /// One line, made smaller until it fits.
    pub(super) fn text(&self, r: Rect, s: &str, size: f32, color: Color32, side: Side) -> f32 {
        let mut f = FontId::proportional(size);
        let g = loop {
            let g = self.p.layout_no_wrap(s.to_string(), f.clone(), color);
            if g.size().x <= r.width() || f.size < 8.0 {
                break g;
            }
            f.size -= 0.5;
        };
        let w = g.size().x;
        let x = match side {
            Side::Start => r.left(),
            Side::Mid => r.center().x - w / 2.0,
            Side::End => r.right() - w,
        };
        self.p
            .galley(pos2(x, r.center().y - g.size().y / 2.0), g, color);
        w
    }

    /// The same twice, half a point apart: a heavier letter.
    fn bold(&self, r: Rect, s: &str, size: f32, color: Color32, side: Side) -> f32 {
        self.text(r.translate(vec2(0.5, 0.0)), s, size, color, side);
        self.text(r, s, size, color, side)
    }

    fn block(&self, r: Rect, color: Color32, radius: f32, depth: f32) {
        self.p.rect_filled(r, radius, darker(color));
        self.p.rect_filled(
            Rect::from_min_max(r.min, r.max - vec2(0.0, depth)),
            radius,
            color,
        );
    }

    fn paper(&self, r: Rect) {
        self.p.rect_filled(r, PAPER + 1.5, self.shade(0.17));
        let inside = Rect::from_min_max(r.min + vec2(1.5, 1.5), r.max - vec2(1.5, 4.0));
        self.p.rect_filled(inside, PAPER, self.card);
    }

    pub(super) fn bar(&self, r: Rect, part: f32, color: Color32, back: Color32) {
        let h = r.height() / 2.0;
        self.p.rect_filled(r, h, back);
        if part > 0.0 {
            let w = (r.width() * part.min(1.0)).max(r.height());
            self.p
                .rect_filled(Rect::from_min_size(r.min, vec2(w, r.height())), h, color);
        }
    }

    fn line(&self, a: Pos2, b: Pos2, width: f32, color: Color32) {
        self.p.line_segment([a, b], Stroke::new(width, color));
        self.p.circle_filled(a, width / 2.0, color);
        self.p.circle_filled(b, width / 2.0, color);
    }
}

fn at(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x, y), vec2(w, h))
}

fn round(c: Pos2, r: f32) -> Rect {
    Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r))
}

impl Learn {
    fn image(&mut self, ui: &egui::Ui, pic: &str, r: Rect, alpha: f32) {
        if let Some(t) = self.pics.get(ui.ctx(), pic) {
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::from_white_alpha((alpha * 255.0) as u8),
            );
        }
    }

    /// How long the row is, its flame, and the road to the next mark.
    fn hero(&mut self, ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 178.0), Sense::hover());
        let (row, today) = (&self.progress.row, self.today);
        let n = row.now(today);
        let level = streak::flame(n);
        let (last, next) = row.goal(today);
        let color = FACES[level];
        let ink = if level == 5 { BROWN } else { Color32::WHITE };
        let pen = Pen::of(ui);
        pen.block(r, color, 18.0, 5.0);
        let spot = at(r, 18.0, 14.0, 118.0, 118.0);
        pen.p
            .circle_filled(spot.center(), 59.0, mix(color, Color32::WHITE, 0.16));
        self.image(
            ui,
            FLAMES[level],
            Rect::from_min_max(spot.min + vec2(14.0, 10.0), spot.max - vec2(14.0, 14.0)),
            1.0,
        );
        if n > 0 {
            let name = tr(FLAME_NAMES[level]);
            pen.bold(at(r, 8.0, 137.0, 138.0, 26.0), &name, 14.0, ink, Side::Mid);
        }
        let w = r.width();
        let wide = pen.bold(
            at(r, 160.0, 10.0, 200.0, 66.0),
            &n.to_string(),
            52.0,
            ink,
            Side::Start,
        );
        pen.text(
            at(r, 172.0 + wide, 32.0, w - 192.0 - wide, 34.0),
            &tr("gün üst üste"),
            20.0,
            ink,
            Side::Start,
        );
        // the road: five marks, the row between two of them
        let marks = streak::BADGES;
        let i = marks.iter().position(|b| *b == next).unwrap_or(marks.len());
        let first = i.saturating_sub(2).min(marks.len() - 5);
        let (x0, x1, y) = (r.left() + 178.0, r.right() - 34.0, r.top() + 100.0);
        let x = |k: f32| pos2(x0 + (x1 - x0) / 4.0 * k, y);
        let dim = mix(color, Color32::BLACK, 0.3);
        let here = if next > 0 {
            i as f32 - first as f32 - 1.0 + (n - last) as f32 / (next - last) as f32
        } else {
            4.0
        };
        let begin = if first > 0 { -0.2 } else { 0.0 };
        pen.line(x(begin), x(4.0), 9.0, dim);
        if n > 0 {
            let c = if level == 5 { ink } else { SUN };
            pen.line(x(begin), x(here.max(begin)), 9.0, c);
        }
        for (k, mark) in marks[first..first + 5].iter().enumerate() {
            let on = n >= *mark;
            let c = x(k as f32);
            pen.p
                .circle_filled(c, 17.0, if on { Color32::WHITE } else { dim });
            let ink = if on {
                BROWN
            } else {
                mix(dim, Color32::WHITE, 0.86)
            };
            pen.bold(round(c, 14.0), &mark.to_string(), 14.0, ink, Side::Mid);
        }
        let text = if next > 0 {
            tr_args("Sıradaki hedef: {n} gün", &[("n", &next)])
        } else {
            tr("Altın alev")
        };
        pen.text(
            at(r, 160.0, 132.0, w - 250.0, 26.0),
            &text,
            15.0,
            ink,
            Side::Start,
        );
        if next > 0 {
            pen.bold(
                at(r, w - 94.0, 132.0, 76.0, 26.0),
                &format!("{n} / {next}"),
                15.0,
                ink,
                Side::End,
            );
        }
    }

    /// A row that broke a few days ago can come back today.
    pub(super) fn rescue(&mut self, ui: &mut egui::Ui) {
        let days = self.progress.row.rescue(self.today);
        if days == 0 {
            return;
        }
        let answers = self.progress.today;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        let (pen, w) = (Pen::of(ui), r.width());
        pen.block(r, BLUE, 14.0, 4.0);
        let spot = at(r, 14.0, 12.0, 46.0, 46.0);
        today::shield(&pen.p, spot.center(), 21.0, Color32::WHITE);
        self.image(
            ui,
            "flame2",
            Rect::from_min_max(spot.min + vec2(11.0, 9.0), spot.max - vec2(11.0, 13.0)),
            1.0,
        );
        let white = Color32::WHITE;
        let head = tr_args("{n} günlük serini geri al", &[("n", &days)]);
        pen.bold(
            at(r, 74.0, 8.0, w - 90.0, 26.0),
            &head,
            17.0,
            white,
            Side::Start,
        );
        let text = tr_args("Bugün {n} kelime cevapla", &[("n", &streak::BACK)]);
        pen.text(
            at(r, 74.0, 34.0, w * 0.42, 24.0),
            &text,
            14.0,
            white,
            Side::Start,
        );
        let x = 84.0 + w * 0.42;
        let part = answers as f32 / streak::BACK as f32;
        pen.bar(
            at(r, x, 40.0, w - x - 86.0, 11.0),
            part,
            SUN,
            mix(BLUE, Color32::BLACK, 0.3),
        );
        let text = format!("{} / {}", answers.min(streak::BACK), streak::BACK);
        pen.bold(
            at(r, w - 78.0, 34.0, 62.0, 24.0),
            &text,
            14.0,
            white,
            Side::End,
        );
    }

    /// A month: the days done in a run, whole days golden, and its medal.
    fn month(&mut self, ui: &mut egui::Ui, w: f32) {
        const CELL: f32 = 40.0;
        const TOP: f32 = 74.0;
        let (r, _) =
            ui.allocate_exact_size(vec2(w, TOP + 6.0 * CELL + 74.0), Sense::click_and_drag());
        let today = self.today;
        let (ty, tm, _) = civil(today);
        let now = ty * 12 + tm - 1;
        let shown = now - self.months_back;
        let (y, m) = (shown.div_euclid(12), shown.rem_euclid(12) + 1);
        let pen = Pen::of(ui);
        pen.paper(r);
        pen.bold(
            at(r, 54.0, 10.0, w - 108.0, 32.0),
            &format!("{} {y}", month_name(m)),
            18.0,
            pen.ink,
            Side::Mid,
        );
        for (x, by, dir) in [(30.0, 1, -1.0), (w - 30.0, -1, 1.0)] {
            let can = (0..=12).contains(&(self.months_back + by));
            let c = r.min + vec2(x, 26.0);
            let hit = ui.interact(
                round(c, 16.0),
                ui.id().with(("month", by)),
                Sense::click_and_drag(),
            );
            let color = if can { pen.ink } else { pen.shade(0.25) };
            pen.p.add(egui::Shape::line(
                vec![
                    c + vec2(-3.5 * dir, -7.0),
                    c + vec2(3.5 * dir, 0.0),
                    c + vec2(-3.5 * dir, 7.0),
                ],
                Stroke::new(2.6_f32, color),
            ));
            if can
                && hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                self.months_back += by;
            }
        }
        let rtl = crate::i18n::is_rtl(&current());
        let left = (w - 7.0 * CELL) / 2.0;
        let column = |i: i64| if rtl { 6 - i } else { i } as f32;
        let names = tr("Pt|Sa|Ça|Pe|Cu|Ct|Pa");
        let mut names: Vec<&str> = names.split('|').collect();
        if rtl {
            names.reverse(); // the whole line was turned around for the screen
        }
        for (i, s) in names.iter().take(7).enumerate() {
            let x = left + column(i as i64) * CELL;
            pen.text(
                at(r, x + 1.0, 48.0, CELL - 2.0, 20.0),
                s,
                12.0,
                pen.shade(0.66),
                Side::Mid,
            );
        }
        let one = number(&format!("{y:04}-{m:02}-01"));
        let after = shown + 1;
        let end = number(&format!(
            "{:04}-{:02}-01",
            after.div_euclid(12),
            after.rem_euclid(12) + 1
        ));
        let first = one - (one - 1) % 7;
        let place = |n: i64| {
            let k = n - first;
            r.min
                + vec2(
                    left + (column(k % 7) + 0.5) * CELL,
                    TOP + ((k / 7) as f32 + 0.5) * CELL,
                )
        };
        let row = &self.progress.row;
        // the days of a row hold hands
        for n in one..end - 1 {
            if row.day(n, today) != 0 && row.day(n + 1, today) != 0 && (n - first) % 7 != 6 {
                let c = mix(pen.card, today::FIRE, 0.26);
                let across =
                    Rect::from_two_pos(place(n) - vec2(0.0, 15.0), place(n + 1) + vec2(0.0, 15.0));
                pen.p.rect_filled(across, 0.0, c);
                pen.p.circle_filled(place(n), 15.0, c);
                pen.p.circle_filled(place(n + 1), 15.0, c);
            }
        }
        for n in one..end {
            let (c, k) = (place(n), row.day(n, today));
            let gold = row.whole.contains(&iso(n));
            if k != 0 {
                let face = match k {
                    _ if gold => GOLD,
                    k if k < 0 => mix(pen.card, today::COVER, 0.3),
                    _ => today::BUTTON,
                };
                pen.p.circle_filled(c, 15.0, face);
            }
            if k < 0 {
                today::shield(&pen.p, c, 9.5, today::COVER);
            } else {
                let color = match k {
                    _ if gold => BROWN,
                    0 => pen.shade(if n > today { 0.34 } else { 0.76 }),
                    _ => Color32::WHITE,
                };
                let text = (n - one + 1).to_string();
                pen.text(round(c, 15.0), &text, 13.5, color, Side::Mid);
            }
            if n == today {
                pen.p
                    .circle_stroke(c, 17.5, Stroke::new(2.2_f32, today::FIRE));
            }
        }
        let (done, _, medal) = row.month(y, m);
        let y = TOP + 6.0 * CELL + 6.0;
        pen.bold(
            at(r, 18.0, y, w - 110.0, 22.0),
            &tr("Ayın madalyası"),
            14.0,
            pen.ink,
            Side::Start,
        );
        let goal = streak::MONTH[medal.min(2)];
        pen.text(
            at(r, w - 90.0, y, 72.0, 22.0),
            &format!("{done} / {goal}"),
            14.0,
            pen.shade(0.74),
            Side::End,
        );
        let wide = w - 48.0;
        let most = streak::MONTH[2] as f32;
        let line = at(r, 18.0, y + 33.0, wide, 10.0);
        let color = MEDALS[medal.saturating_sub(1)];
        pen.bar(line, done as f32 / most, color, pen.shade(0.13));
        for (i, k) in streak::MONTH.iter().enumerate() {
            let c = pos2(line.left() + wide * *k as f32 / most, line.center().y);
            let on = medal > i;
            pen.p.circle_filled(c, 14.5, pen.card);
            pen.p
                .circle_filled(c, 12.5, if on { MEDALS[i] } else { pen.shade(0.22) });
            let ink = if on { BROWN } else { pen.shade(0.74) };
            pen.text(round(c, 11.0), &k.to_string(), 12.0, ink, Side::Mid);
        }
    }

    /// This week's answers day by day, last week's behind them.
    fn week(&self, ui: &mut egui::Ui, w: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(w, 196.0), Sense::hover());
        let row = &self.progress.row;
        let (now, before) = (row.week(self.today, 0), row.week(self.today, 1));
        let pen = Pen::of(ui);
        pen.paper(r);
        let words = |l: &[u32; 7]| tr_args("{n} kelime", &[("n", &l.iter().sum::<u32>())]);
        pen.bold(
            at(r, 18.0, 10.0, w / 2.0 - 20.0, 28.0),
            &tr("Bu hafta"),
            17.0,
            pen.ink,
            Side::Start,
        );
        pen.bold(
            at(r, w / 2.0, 10.0, w / 2.0 - 18.0, 28.0),
            &words(&now),
            17.0,
            today::BUTTON,
            Side::End,
        );
        let text = if crate::i18n::is_rtl(&current()) {
            format!("{} :{}", words(&before), tr("Geçen hafta"))
        } else {
            format!("{}: {}", tr("Geçen hafta"), words(&before))
        };
        pen.text(
            at(r, 18.0, 34.0, w - 36.0, 20.0),
            &text,
            13.0,
            pen.shade(0.7),
            Side::Start,
        );
        let top = now
            .iter()
            .chain(&before)
            .copied()
            .max()
            .unwrap_or(0)
            .max(10) as f32;
        let col = (w - 36.0) / 7.0;
        let names = tr("Pt|Sa|Ça|Pe|Cu|Ct|Pa");
        let mut names: Vec<&str> = names.split('|').collect();
        let rtl = crate::i18n::is_rtl(&current());
        if rtl {
            names.reverse();
        }
        for i in 0..7 {
            let c = if rtl { 6 - i } else { i };
            let x = 18.0 + col * (c as f32 + 0.5);
            let pale = pen.shade(0.14);
            for (n, color, half) in [(before[i], pale, 13.0), (now[i], today::FIRE, 8.5)] {
                let tall = if n > 0 {
                    (94.0 * n as f32 / top).max(5.0)
                } else {
                    3.0
                };
                let b = at(r, x - half, 166.0 - tall, 2.0 * half, tall);
                pen.p
                    .rect_filled(b, (tall / 2.0).min(5.0), if n > 0 { color } else { pale });
            }
            let is_now = i as i64 == (self.today - 1) % 7;
            let ink = if is_now { pen.ink } else { pen.shade(0.62) };
            pen.text(
                at(r, x - col / 2.0 + 1.0, 168.0, col - 2.0, 20.0),
                names.get(i).copied().unwrap_or(""),
                12.0,
                ink,
                Side::Mid,
            );
        }
    }

    /// The savers kept and when the next one comes.
    fn saver_card(&self, ui: &mut egui::Ui, w: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
        let row = &self.progress.row;
        let (left, wait) = (row.left(self.today), row.to_saver(self.today));
        let pen = Pen::of(ui);
        pen.paper(r);
        for i in 0..streak::MOST {
            let c = r.min + vec2(35.0 + i as f32 * 40.0, 39.0);
            let on = i < left;
            let color = if on { today::COVER } else { pen.shade(0.16) };
            today::shield(&pen.p, c, 18.0, color);
            if on {
                today::tick(&pen.p, c, 14.0);
            }
        }
        pen.bold(
            at(r, 106.0, 14.0, w - 122.0, 24.0),
            &tr("Seri koruması"),
            16.0,
            pen.ink,
            Side::Start,
        );
        if wait > 0 {
            let text = tr_args("Yeni korumaya {n} gün", &[("n", &wait)]);
            pen.text(
                at(r, 106.0, 38.0, w - 122.0, 18.0),
                &text,
                13.0,
                pen.shade(0.7),
                Side::Start,
            );
            pen.bar(
                at(r, 106.0, 60.0, w - 124.0, 8.0),
                1.0 - wait as f32 / 7.0,
                today::COVER,
                pen.shade(0.13),
            );
        } else {
            let text = format!("{left} / {}", streak::MOST);
            pen.text(
                at(r, 106.0, 40.0, w - 122.0, 20.0),
                &text,
                14.0,
                pen.shade(0.7),
                Side::Start,
            );
        }
    }

    /// One award: its picture, how far it is, the step already reached.
    fn award_card(&mut self, ui: &mut egui::Ui, name: &str, value: u32, w: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
        let (pic, title) = award(name);
        let (step, last, next) = streak::steps(name, value);
        let pen = Pen::of(ui);
        pen.paper(r);
        let spot = at(r, 12.0, 14.0, 52.0, 52.0);
        let back = if step > 0 {
            mix(pen.card, GOLD, 0.34)
        } else {
            pen.shade(0.1)
        };
        pen.p.circle_filled(spot.center(), 26.0, back);
        self.image(ui, pic, spot.shrink(9.0), if step > 0 { 1.0 } else { 0.4 });
        if step > 0 {
            let c = r.min + vec2(59.0, 59.0);
            pen.p.circle_filled(c, 12.0, pen.card);
            pen.p.circle_filled(c, 10.5, GOLD);
            pen.bold(round(c, 10.0), &step.to_string(), 11.5, BROWN, Side::Mid);
        }
        pen.bold(
            at(r, 76.0, 10.0, w - 88.0, 24.0),
            &tr(title),
            14.0,
            pen.ink,
            Side::Start,
        );
        let many = if next > 0 {
            format!("{value} / {next}")
        } else {
            value.to_string()
        };
        pen.text(
            at(r, 76.0, 32.0, w - 88.0, 20.0),
            &many,
            13.0,
            pen.shade(0.72),
            Side::Start,
        );
        let part = if next > 0 {
            (value - last) as f32 / (next - last) as f32
        } else {
            1.0
        };
        let color = if next > 0 { GOLD } else { GOOD };
        pen.bar(
            at(r, 76.0, 58.0, w - 92.0, 8.0),
            part,
            color,
            pen.shade(0.13),
        );
    }

    /// The medals of the last twelve months.
    fn shelf(&mut self, ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 196.0), Sense::hover());
        let (ty, tm, _) = civil(self.today);
        let pen = Pen::of(ui);
        pen.paper(r);
        let col = (r.width() - 24.0) / 6.0;
        for i in 0..12 {
            let n = ty * 12 + tm - 1 - (11 - i);
            let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
            let (done, _, medal) = self.progress.row.month(y, m);
            let (x, top) = (12.0 + col * (i % 6) as f32, 8.0 + 90.0 * (i / 6) as f32);
            let c = r.min + vec2(x + col / 2.0, top + 29.0);
            let ring = match medal {
                0 => pen.shade(0.14),
                k => MEDALS[k - 1],
            };
            pen.p.circle_filled(c, 25.0, ring);
            let inside = if medal > 0 {
                mix(pen.card, ring, 0.3)
            } else {
                mix(pen.card, pen.ink, 0.06)
            };
            pen.p.circle_filled(c, 20.0, inside);
            let alpha = if medal > 0 { 1.0 } else { 0.28 };
            self.image(ui, EMBLEMS[m as usize - 1], round(c, 13.0), alpha);
            let ink = if done > 0 { pen.ink } else { pen.shade(0.62) };
            pen.text(
                at(r, x + 2.0, top + 55.0, col - 4.0, 17.0),
                &month_name(m),
                12.0,
                ink,
                Side::Mid,
            );
            if done > 0 {
                let text = tr_args("{n} gün", &[("n", &done)]);
                pen.text(
                    at(r, x + 2.0, top + 70.0, col - 4.0, 15.0),
                    &text,
                    11.0,
                    pen.shade(0.7),
                    Side::Mid,
                );
            }
        }
    }

    /// The day's tasks as a bar of parts with a present at its end: all of
    /// them done make a whole day. True when it was clicked.
    pub(super) fn task_bar(&mut self, ui: &mut egui::Ui, tasks: &[(&str, u32, u32)]) -> bool {
        let (r, hit) =
            ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click_and_drag());
        let whole = whole_today(&self.progress.row, self.today);
        let pen = Pen::of(ui);
        let w = r.width();
        let col = (w - 46.0) / tasks.len().max(1) as f32;
        for (i, (name, k, of)) in tasks.iter().enumerate() {
            let x = i as f32 * col;
            let full = k >= of;
            let text = match *name {
                "review" => tr("Eski kelimeleri tekrar et"),
                "looked" => tr("Aradığın kelimeleri öğren"),
                _ => tr("Bir ders bitir"),
            };
            let ink = if full { pen.shade(0.7) } else { pen.ink };
            pen.text(
                at(r, x + 2.0, 1.0, col - 12.0, 22.0),
                &format!("{text}  {k}/{of}"),
                13.5,
                ink,
                Side::Start,
            );
            pen.bar(
                at(r, x + 2.0, 27.0, col - 10.0, 9.0),
                *k as f32 / *of as f32,
                if full { GOOD } else { today::FIRE },
                mix(pen.bg, today::FIRE, 0.22),
            );
        }
        let pic = if whole { "2b50" } else { "1f381" };
        self.image(
            ui,
            pic,
            at(r, w - 38.0, 3.0, 36.0, 36.0),
            if whole { 1.0 } else { 0.5 },
        );
        hit.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Tam gün: günün bütün görevleri"))
            .clicked()
    }

    /// Serim: the flame and its road, months and medals, weeks, savers, awards.
    pub(super) fn row_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if Self::back(ui) {
                self.page = Page::Topics;
                self.scroll = true;
                self.months_back = 0;
            }
            ui.label(RichText::new(tr("Serim")).size(24.0).strong());
        });
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("learn-row")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                ui.set_width(ui.available_width() - 12.0);
                self.hero(ui);
                self.rescue(ui);
                let half = (ui.available_width() - 14.0) / 2.0;
                ui.horizontal_top(|ui| {
                    self.month(ui, half);
                    ui.vertical(|ui| {
                        ui.set_width(half);
                        self.week(ui, half);
                        self.saver_card(ui, half);
                        today::paragraph(ui, "Kaçırdığın bir günde serini korur. Her 7 günde bir kazanılır, en çok 2 tane birikir.");
                    });
                });
                let title = |s: &str| RichText::new(tr(s)).size(18.0).strong();
                ui.label(title("Başarılar"));
                let third = (ui.available_width() - 28.0) / 3.0;
                for three in self.progress.values().chunks(3) {
                    ui.horizontal(|ui| {
                        for (name, value) in three {
                            self.award_card(ui, name, *value, third);
                        }
                    });
                }
                ui.label(title("Madalyalarım"));
                self.shelf(ui);
                ui.spacing_mut().item_spacing.y = 4.0;
                today::paragraph(ui, "Bir ders bitirince ya da 10 kelime cevaplayınca gün sayılır.");
                today::paragraph(ui, "Tam gün: günün bütün görevleri");
                ui.add_space(8.0);
            });
    }
}

/// Is every task of today done?
pub(super) fn whole_today(row: &Streak, today: i64) -> bool {
    row.done(today) && row.whole.contains(&row.done_day)
}
