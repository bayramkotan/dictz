//! Öğren → Kelimeler (0.4.7), like the Python edition's
//! `dictz/ui/study_view.py`: words taught with the reader's own dictionaries.
//! The words' page (the next words, how many are known, my words, topics,
//! lists), a group's page (its words and six exercises), a word with all
//! about it, and the round itself. What is asked and when is in
//! [`crate::study`]. The articles are read by the app after a frame
//! ([`Want`]): the learn window itself does not know the dictionaries.

use std::collections::HashMap;

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, FontId, Rect, RichText, Sense, TextFormat,
};

use super::{mix, seed, DictzApp, Learn, Look, Page, BAD, GOOD, HUES};
use crate::course::{self, Dice};
use crate::i18n::{tr, tr_args, visual_ltr};
use crate::study::{self, Drill, Entry, Group, Kind, Step, Studied, StudyWord};

const BLUE: Color32 = HUES[0];
const AMBER: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
const MINE: [(&str, Color32); 3] = [
    ("star-filled", AMBER),
    ("search", HUES[2]),
    ("learn", HUES[5]),
];

fn drill_name(d: Drill) -> String {
    tr(match d {
        Drill::Word => "Kelime",
        Drill::Listen => "Dinle",
        Drill::Letters => "Harfler",
        Drill::Gap => "Cümle",
        Drill::Write => "Yaz",
        _ => "Anlam",
    })
}

fn asks(d: Drill) -> String {
    tr(match d {
        Drill::Card => "Yeni kelime",
        Drill::Meaning => "Doğru anlamı seç",
        Drill::Word => "Doğru kelimeyi seç",
        Drill::Listen => "Duyduğunu seç",
        Drill::Letters => "Harfleri sırayla diz",
        Drill::Gap => "Boşluğa hangi kelime gelir?",
        Drill::Write => "Kelimeyi yaz",
    })
}

/// What the app has to look up in the dictionaries.
pub(super) enum Want {
    /// A round of a group: old words too?
    Learn(Group, Color32, bool),
    /// One exercise of a group.
    Practise(Group, Drill, Color32),
    /// All about a word.
    Word(StudyWord),
    /// A word in the dictionary.
    Open(String),
}

/// A group on the first page: how far it is.
struct Tile {
    group: Group,
    stand: (usize, usize, usize),
    hue: Color32,
}

/// State of the words' pages.
#[derive(Default)]
pub(super) struct Words {
    /// "Dersler" instead of "Kelimeler".
    pub(super) lessons: bool,
    ready: bool,
    own: Vec<Tile>,
    topics: Vec<Tile>,
    lists: Vec<Tile>,
    /// The next group: in the lists (true) or the topics, and its number.
    next: Option<(bool, usize)>,
    fresh: Vec<String>,
    due: usize,
    total: [usize; 3],
    group: Option<(Group, Color32)>,
    word: Option<Studied>,
    /// Meanings asked of the dictionaries for the rows in sight.
    said: HashMap<String, String>,
    rows: Vec<StudyWord>,
    want: Option<Want>,
    nothing: bool,
    steps: Vec<Step>,
    pool: Vec<Studied>,
    slips: HashMap<String, u32>,
    settled: Vec<Studied>,
    typed: String,
    nearly: bool,
    focus: bool,
    hear: bool,
}

/// Known, on the way, not seen: one bar.
fn stand_bar(p: &egui::Painter, r: Rect, s: (usize, usize, usize), off: Color32) {
    let round = r.height() / 2.0;
    p.rect_filled(r, round, off);
    let all = (s.0 + s.1 + s.2).max(1) as f32;
    let mut x = r.left();
    for (n, c) in [(s.0, GOOD), (s.1, BLUE)] {
        if n > 0 {
            let w = r.width() * n as f32 / all;
            p.rect_filled(
                Rect::from_min_size(pos2(x, r.top()), vec2(w.max(r.height()), r.height())),
                round,
                c,
            );
            x += w;
        }
    }
}

/// The box of a word as five small bars (-1: not seen yet).
fn strength(p: &egui::Painter, at: egui::Pos2, b: i64, off: Color32) {
    let on = match b {
        4.. => GOOD,
        2 | 3 => BLUE,
        _ => AMBER,
    };
    let n = if b < 0 { 0 } else { b.max(1) };
    for i in 0..5 {
        let h = 7.0 + 3.0 * i as f32;
        let x = at.x + 6.0 * i as f32;
        p.rect_filled(
            Rect::from_min_max(pos2(x, at.y - h), pos2(x + 4.0, at.y)),
            1.0,
            if i < n { on } else { off },
        );
    }
}

fn hued(text: &str, hue: Option<Color32>, size: f32) -> Look<'_> {
    Look {
        text,
        size,
        hue,
        ..Default::default()
    }
}

fn group_name(g: &Group) -> String {
    if g.kind == Kind::List {
        format!("{}: {}", tr(&g.family), g.title)
    } else {
        tr(&g.title)
    }
}

impl Learn {
    /// The first page of the half last shown.
    pub(super) fn home(&mut self) {
        self.words.ready = false;
        self.page = if self.words.lessons {
            Page::Topics
        } else {
            Page::Words
        };
    }

    fn card_box(&self, w: &StudyWord) -> i64 {
        self.progress
            .cards
            .get(&w.id())
            .filter(|c| c.s > 0)
            .map_or(-1, |c| c.b)
    }

    fn is_new(&self, w: &StudyWord) -> bool {
        self.card_box(w) < 0
    }

    /// Kelimeler | Dersler (in the language's row).
    pub(super) fn halves(&mut self, ui: &mut egui::Ui) {
        for (lessons, name) in [(false, "Kelimeler"), (true, "Dersler")] {
            let on = self.words.lessons == lessons;
            let text = tr(name);
            let w = 34.0 + 8.6 * text.chars().count() as f32;
            if self.chunky(ui, vec2(w, 36.0), hued(&text, on.then_some(HUES[0]), 14.5)) && !on {
                self.words.lessons = lessons;
                self.scroll = true;
                self.home();
            }
        }
    }

    // ------------------------------------------------------------ the first page
    pub(super) fn words_page(
        &mut self,
        ui: &mut egui::Ui,
        flags: &mut super::super::super::langflags::Flags,
    ) {
        self.top_row(ui, flags);
        if self.page != Page::Words || !self.words.ready {
            return;
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("learn-words")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                self.next_card(ui);
                if self.words.total.iter().sum::<usize>() > 0 {
                    ui.add_space(6.0);
                    ui.columns(3, |c| {
                        for (i, (name, hue)) in [
                            ("iyi biliyorsun", GOOD),
                            ("pekişiyor", BLUE),
                            ("henüz yeni", AMBER),
                        ]
                        .iter()
                        .enumerate()
                        {
                            c[i].horizontal(|ui| {
                                let n = self.words.total[i].to_string();
                                ui.label(RichText::new(n).size(22.0).strong().color(*hue));
                                ui.label(RichText::new(tr(name)).size(14.0));
                            });
                        }
                    });
                }
                let own = std::mem::take(&mut self.words.own);
                let topics = std::mem::take(&mut self.words.topics);
                let lists = std::mem::take(&mut self.words.lists);
                let mut chosen = None;
                self.section(ui, "Kelimelerim", own.iter(), &mut chosen);
                self.section(ui, "Konular", topics.iter(), &mut chosen);
                let mut families: Vec<&str> = Vec::new();
                for x in &lists {
                    if !families.contains(&x.group.family.as_str()) {
                        families.push(&x.group.family);
                    }
                }
                for f in families {
                    let some = || lists.iter().filter(|x| x.group.family == f);
                    self.section(ui, f, some(), &mut chosen);
                    if let Some(x) = some().next() {
                        ui.label(RichText::new(&x.group.source).size(11.0).weak());
                    }
                }
                ui.add_space(10.0);
                (self.words.own, self.words.topics, self.words.lists) = (own, topics, lists);
                if let Some(g) = chosen {
                    self.words.group = Some(g);
                    self.page = Page::Group;
                }
            });
    }

    fn next_card(&mut self, ui: &mut egui::Ui) {
        let some = self.words.next.map(|(list, i)| {
            let t = if list {
                &self.words.lists[i]
            } else {
                &self.words.topics[i]
            };
            (t.group.clone(), t.hue)
        });
        let hue = some.as_ref().map_or(HUES[2], |x| x.1);
        let title = some
            .as_ref()
            .map_or_else(|| tr("Eski kelimeleri tekrar et"), |x| group_name(&x.0));
        let words = self.words.fresh.join(",  ");
        let mut note = Vec::new();
        if !self.words.fresh.is_empty() {
            note.push(tr_args(
                "{n} yeni kelime",
                &[("n", &self.words.fresh.len())],
            ));
        }
        if self.words.due > 0 {
            note.push(tr_args(
                "{n} tekrar",
                &[("n", &self.words.due.min(study::OLD))],
            ));
        }
        let mut go = false;
        let r = egui::Frame::new()
            .fill(mix(hue, Color32::BLACK, 0.18))
            .corner_radius(18.0)
            .inner_margin(egui::Margin::symmetric(22, 16))
            .show(ui, |ui| {
                let t = |s: String, size: f32| {
                    RichText::new(s).size(size).strong().color(Color32::WHITE)
                };
                let w = ui.available_width();
                ui.set_width(w);
                ui.label(t(title, 21.0));
                if !words.is_empty() {
                    ui.label(t(visual_ltr(&words), 21.0));
                }
                ui.label(t(note.join(",  "), 14.0));
                ui.add_space(6.0);
                let start = tr("Öğrenmeye başla");
                go = self.chunky(ui, vec2(w, 46.0), hued(&start, None, 17.0));
            })
            .response
            .rect;
        if let Some((g, _)) = some.as_ref().filter(|x| !x.0.pic.is_empty()) {
            let at = Rect::from_min_size(pos2(r.right() - 76.0, r.top() + 12.0), vec2(52.0, 52.0));
            self.paint(ui, &g.pic, at, false);
        }
        if go {
            let (g, h) = some.unwrap_or_default();
            self.words.want = Some(Want::Learn(g, h, true));
        }
    }

    fn section<'a>(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        tiles: impl Iterator<Item = &'a Tile>,
        chosen: &mut Option<(Group, Color32)>,
    ) {
        ui.add_space(10.0);
        ui.label(RichText::new(tr(title)).size(18.0).strong());
        ui.add_space(2.0);
        let w = (ui.available_width() - 16.0) / 3.0;
        let tiles: Vec<&Tile> = tiles.collect();
        for three in tiles.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for x in three {
                    if self.tile(ui, x, w) {
                        *chosen = Some((x.group.clone(), x.hue));
                    }
                }
            });
            ui.add_space(3.0);
        }
    }

    fn tile(&mut self, ui: &mut egui::Ui, x: &Tile, w: f32) -> bool {
        let g = &x.group;
        let live = !g.words.is_empty();
        let sense = if live {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (r, res) = ui.allocate_exact_size(vec2(w, 88.0), sense);
        let v = ui.visuals();
        let (bg, ink) = (v.window_fill, v.strong_text_color());
        let fade = if live { 0.0 } else { 0.45 };
        let face = mix(
            bg,
            x.hue,
            if res.hovered() && live { 0.25 } else { 0.15 } * (1.0 - fade),
        );
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 13.0, face);
        let pic = Rect::from_min_size(r.min + vec2(13.0, 12.0), vec2(38.0, 38.0));
        let mut left = r.left() + 14.0;
        if !g.pic.is_empty() {
            self.paint(ui, &g.pic, pic, false);
            left = pic.right() + 11.0;
        } else if let Some(i) = ["mine:fav", "mine:looked", "mine:hard"]
            .iter()
            .position(|m| *m == g.id)
        {
            p.rect_filled(pic, 11.0, mix(x.hue, bg, fade));
            crate::gui::uiicons::paint(ui, MINE[i].0, pic.shrink(9.0), Color32::WHITE);
            left = pic.right() + 11.0;
        }
        let p = ui.painter().with_clip_rect(r.shrink2(vec2(8.0, 0.0)));
        let note = if live {
            tr_args("{n} kelime", &[("n", &g.words.len())])
        } else {
            tr(match g.id.as_str() {
                "mine:fav" => "Henüz favori yok.",
                "mine:looked" => "Henüz bir kelime aranmadı.",
                _ => "Yanlış bildiğin kelimeler burada toplanır.",
            })
        };
        p.text(
            pos2(left, r.top() + 23.0),
            Align2::LEFT_CENTER,
            tr(&g.title),
            FontId::proportional(15.0),
            mix(ink, bg, fade),
        );
        p.text(
            pos2(left, r.top() + 43.0),
            Align2::LEFT_CENTER,
            &note,
            FontId::proportional(12.5),
            mix(bg, ink, 0.68 * (1.0 - fade)),
        );
        if live {
            let bar = Rect::from_min_max(
                pos2(r.left() + 13.0, r.bottom() - 18.0),
                pos2(r.right() - 13.0, r.bottom() - 11.0),
            );
            stand_bar(&p, bar, x.stand, mix(face, ink, 0.16));
            return res
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        }
        res.on_hover_text(note);
        false
    }

    // ------------------------------------------------------------ a group
    pub(super) fn group_page(&mut self, ui: &mut egui::Ui, hear: bool) {
        let Some((g, hue)) = self.words.group.clone() else {
            self.home();
            return;
        };
        let s = study::standing(&self.progress, &g.words);
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = Self::back(ui);
            ui.label(RichText::new(group_name(&g)).size(23.0).strong());
        });
        if leave {
            self.home();
            return;
        }
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
        let v = ui.visuals();
        let off = mix(v.window_fill, v.strong_text_color(), 0.14);
        stand_bar(ui.painter(), r, s, off);
        ui.label(
            RichText::new(format!(
                "{},  {} {},  {} {}",
                tr_args("{n} kelime", &[("n", &g.words.len())]),
                s.0,
                tr("iyi biliyorsun"),
                s.1,
                tr("pekişiyor")
            ))
            .size(13.5)
            .weak(),
        );
        ui.add_space(2.0);
        let text = if s.2 > 0 {
            tr_args("{n} yeni kelime öğren", &[("n", &s.2.min(study::NEW))])
        } else {
            tr("Hepsini tekrar et")
        };
        if self.chunky(ui, vec2(w, 48.0), hued(&text, Some(hue), 17.0)) {
            if g.kind != Kind::Mine {
                self.progress.group = g.id.clone();
            }
            self.words.want = Some(if s.2 > 0 {
                Want::Learn(g.clone(), hue, false)
            } else {
                Want::Practise(g.clone(), Drill::Word, hue)
            });
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr("Bu kelimelerle alıştırma"))
                .size(15.5)
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let each = (w - 40.0) / 6.0;
            for d in study::DRILLS {
                let name = drill_name(d);
                let look = Look {
                    faded: d == Drill::Listen && !hear,
                    ..hued(&name, None, 14.5)
                };
                if self.chunky(ui, vec2(each, 42.0), look) {
                    self.words.want = Some(Want::Practise(g.clone(), d, hue));
                }
            }
        });
        if self.words.nothing {
            ui.label(tr("Bu listenin kelimeleri sözlüklerinizde bulunamadı."));
        }
        ui.add_space(6.0);
        const ROW: f32 = 38.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(("learn-group", &g.id))
            .auto_shrink(false)
            .show_rows(ui, ROW, g.words.len(), |ui, rows| {
                for i in rows {
                    self.word_line(ui, &g.words[i], ROW);
                }
            });
    }

    fn word_line(&mut self, ui: &mut egui::Ui, w: &StudyWord, h: f32) {
        let (r, res) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        let v = ui.visuals();
        let (bg, ink) = (v.window_fill, v.strong_text_color());
        let p = ui.painter().with_clip_rect(r);
        if res.hovered() {
            p.rect_filled(r, 8.0, mix(bg, ink, 0.07));
        }
        p.hline(
            r.x_range(),
            r.bottom(),
            egui::Stroke::new(1.0_f32, mix(bg, ink, 0.1)),
        );
        let y = r.center().y;
        let mut x = r.left() + 6.0;
        if !w.pic.is_empty() {
            let at = Rect::from_center_size(pos2(x + 14.0, y), vec2(28.0, 28.0));
            self.paint(ui, &w.pic, at, false);
            x += 38.0;
        }
        let word = p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            visual_ltr(&w.word),
            FontId::proportional(17.0),
            ink,
        );
        let meaning = if w.meaning.is_empty() {
            let said = self.words.said.get(&w.id()).cloned();
            if said.is_none() && self.words.rows.len() < 8 {
                self.words.rows.push(w.clone());
            }
            said.unwrap_or_default()
        } else {
            w.meaning.clone()
        };
        let text = [w.reading.as_str(), meaning.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("   ");
        let from = word.right().max(r.left() + 210.0) + 14.0;
        let clip = Rect::from_min_max(pos2(from, r.top()), pos2(r.right() - 50.0, r.bottom()));
        ui.painter().with_clip_rect(clip).text(
            pos2(from, y),
            Align2::LEFT_CENTER,
            visual_ltr(&text),
            FontId::proportional(14.5),
            mix(bg, ink, 0.72),
        );
        strength(
            &p,
            pos2(r.right() - 38.0, y + 9.0),
            self.card_box(w),
            mix(bg, ink, 0.2),
        );
        if res
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.words.want = Some(Want::Word(w.clone()));
        }
    }

    // ------------------------------------------------------------ a word
    pub(super) fn word_page(&mut self, ui: &mut egui::Ui, say: &mut Vec<(String, String)>) {
        let Some(w) = self.words.word.clone() else {
            self.page = Page::Group;
            return;
        };
        if Self::back(ui) {
            self.page = Page::Group;
            return;
        }
        let hue = self.words.group.as_ref().map_or(HUES[0], |g| g.1);
        let h = ui.available_height() - 62.0;
        egui::ScrollArea::vertical()
            .id_salt("learn-word")
            .max_height(h)
            .auto_shrink(false)
            .show(ui, |ui| self.face(ui, &w, hue, true, say));
        let size = vec2(ui.available_width(), 48.0);
        let text = tr("Sözlükte aç");
        if self.chunky(ui, size, hued(&text, Some(hue), 17.0)) {
            self.words.want = Some(Want::Open(w.word.word.clone()));
        }
    }

    fn sound(&mut self, ui: &mut egui::Ui, side: f32, hue: Color32) -> bool {
        let look = Look {
            icon: Some("sound"),
            hue: Some(hue),
            ..Default::default()
        };
        self.chunky(ui, vec2(side, side + 3.0), look)
    }

    /// The word, how it is read and 🔊.
    fn head(
        &mut self,
        ui: &mut egui::Ui,
        w: &Studied,
        size: f32,
        hue: Color32,
        say: &mut Vec<(String, String)>,
    ) {
        ui.horizontal(|ui| {
            if self.words.hear && !w.lang().is_empty() {
                if self.sound(ui, 46.0, hue) {
                    say.push((w.lang().to_string(), w.word.word.clone()));
                }
                ui.add_space(8.0);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(visual_ltr(&w.word.word)).size(size).strong());
                if !w.reading().is_empty() {
                    ui.label(RichText::new(w.reading()).size(15.0).weak());
                }
            });
        });
    }

    /// All that is known about a word.
    fn face(
        &mut self,
        ui: &mut egui::Ui,
        w: &Studied,
        hue: Color32,
        links: bool,
        say: &mut Vec<(String, String)>,
    ) {
        let f = &w.facts;
        let v = ui.visuals();
        let (ink, weak) = (v.strong_text_color(), v.weak_text_color());
        let lit = if v.dark_mode {
            mix(hue, Color32::WHITE, 0.3)
        } else {
            hue
        };
        ui.set_width(ui.available_width() - 12.0);
        ui.horizontal(|ui| {
            if !w.word.pic.is_empty() {
                self.picture(ui, &w.word.pic, 88.0);
                ui.add_space(10.0);
            }
            self.head(ui, w, 36.0, hue, say);
        });
        ui.add_space(4.0);
        ui.label(RichText::new(visual_ltr(&w.meaning)).size(24.0).strong());
        let title = |ui: &mut egui::Ui, s: &str| {
            ui.add_space(14.0);
            ui.label(RichText::new(tr(s)).size(13.5).weak());
            ui.add_space(2.0);
        };
        if !f.examples.is_empty() {
            title(ui, "Örnek cümleler");
            for (text, translation) in &f.examples {
                let at = std::iter::once(&w.word.word)
                    .chain(&f.forms)
                    .find_map(|x| study::spot(text, x, w.lang()))
                    .unwrap_or((0, 0));
                let top = ui.cursor().top();
                let left = ui.cursor().left();
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    let mut go = false;
                    ui.vertical(|ui| {
                        let room = if self.words.hear { 40.0 } else { 0.0 };
                        ui.set_width(ui.available_width() - room);
                        let mut job = LayoutJob::default();
                        let plain = TextFormat::simple(FontId::proportional(17.0), ink);
                        let marked = TextFormat {
                            underline: egui::Stroke::new(1.5_f32, lit),
                            ..TextFormat::simple(FontId::proportional(17.0), lit)
                        };
                        if at.1 == 0 || w.lang() == "ar" || w.lang() == "fa" || w.lang() == "ur" {
                            job.append(&visual_ltr(text), 0.0, plain);
                        } else {
                            job.append(&study::cut(text, 0, at.0), 0.0, plain.clone());
                            job.append(&study::cut(text, at.0, at.1), 0.0, marked);
                            job.append(&study::cut(text, at.1, usize::MAX), 0.0, plain);
                        }
                        ui.label(job);
                        if !translation.is_empty() {
                            ui.label(
                                RichText::new(visual_ltr(translation))
                                    .size(14.5)
                                    .color(weak),
                            );
                        }
                    });
                    if self.words.hear && !w.lang().is_empty() {
                        go = crate::gui::uiicons::button(ui, "sound", &tr("Dinle"), false, true)
                            .clicked();
                    }
                    if go {
                        say.push((w.lang().to_string(), text.clone()));
                    }
                });
                let bottom = ui.min_rect().bottom();
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(left, top + 1.0), pos2(left + 4.0, bottom)),
                    2.0,
                    hue,
                );
                ui.add_space(8.0);
            }
        }
        if f.senses.len() > 1
            || f.senses
                .first()
                .is_some_and(|s| study::brief(&s.0) != w.meaning)
        {
            title(ui, "Bütün anlamları");
            let mut last = "";
            for (i, (text, pos)) in f.senses.iter().enumerate() {
                if !pos.is_empty() && pos != last {
                    ui.label(RichText::new(pos).size(14.5).italics().color(lit));
                }
                last = pos;
                ui.horizontal_top(|ui| {
                    ui.label(
                        RichText::new((i + 1).to_string())
                            .size(15.5)
                            .strong()
                            .color(lit),
                    );
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(visual_ltr(text)).size(15.5)).wrap());
                });
            }
        }
        if !f.forms.is_empty() {
            title(ui, "Biçimleri");
            ui.label(RichText::new(visual_ltr(&f.forms.join(",  "))).size(16.0));
        }
        if !f.near.is_empty() {
            title(ui, "İlgili kelimeler");
            ui.horizontal_wrapped(|ui| {
                for n in &f.near {
                    let text = RichText::new(visual_ltr(n)).size(15.5);
                    if links {
                        if ui.link(text).clicked() {
                            self.words.want = Some(Want::Open(n.clone()));
                        }
                    } else {
                        ui.label(text);
                    }
                    ui.add_space(6.0);
                }
            });
        }
        if !f.source.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new(&f.source).size(12.5).weak());
        }
    }

    // ------------------------------------------------------------ the round
    fn begin(&mut self, steps: Vec<Step>, pool: Vec<Studied>, hue: Color32, seed: u64) {
        self.words.nothing = steps.is_empty();
        if steps.is_empty() {
            return;
        }
        let w = &mut self.words;
        (w.steps, w.pool) = (steps, pool);
        w.slips.clear();
        w.settled.clear();
        w.group.get_or_insert_with(Default::default).1 = hue;
        self.dice = Some(Dice::new(seed + 1));
        (self.at, self.asked, self.right) = (0, 0, 0);
        self.page = Page::Round;
        self.open_round();
    }

    fn open_round(&mut self) {
        self.step = Default::default();
        self.words.typed.clear();
        self.words.nearly = false;
        self.words.focus = true;
    }

    fn round_next(&mut self) {
        self.at += 1;
        if self.at < self.words.steps.len() {
            self.open_round();
            return;
        }
        if self.asked > 0 {
            self.over(false);
        }
        self.words.steps.clear();
        let _ = self.progress.save();
        self.page = Page::RoundEnd;
    }

    fn round_answer(&mut self, ok: bool, say: &mut Vec<(String, String)>) {
        let s = self.words.steps[self.at].clone();
        let id = s.item.word.id();
        if !s.again {
            self.asked += 1;
            self.right += ok as usize;
        }
        if !ok {
            *self.words.slips.entry(id.clone()).or_default() += 1;
            if let Some(d) = &mut self.dice {
                let again = study::step(s.drill, &s.item, &self.words.pool, d, true);
                self.words.steps.push(again);
            }
        }
        let now = course::now();
        self.progress.tried(now);
        if s.drill != Drill::Listen {
            say.push((s.item.lang().to_string(), s.item.word.word.clone()));
        }
        self.step.right = Some(ok);
        let w = &mut self.words;
        if w.settled.iter().all(|x| x.word != s.item.word)
            && w.steps[self.at + 1..]
                .iter()
                .all(|x| x.item.word != s.item.word)
        {
            let slips = w.slips.get(&id).copied().unwrap_or(0);
            study::settle(&mut self.progress, &s.item.word, slips, now);
            w.settled.push(s.item);
            let _ = self.progress.save();
        }
    }

    /// "I know this one": its steps go, it is asked again much later.
    fn round_known(&mut self) {
        let w = self.words.steps[self.at].item.word.clone();
        self.progress.know(&w.key, &w.word, course::now());
        let _ = self.progress.save();
        self.words.steps.retain(|s| s.item.word != w);
        if self.at < self.words.steps.len() {
            self.open_round();
        } else {
            self.at = self.words.steps.len();
            self.round_next();
        }
    }

    fn round_pick(&mut self, i: usize, say: &mut Vec<(String, String)>) {
        let s = &self.words.steps[self.at];
        if self.step.right.is_some() || i >= s.options.len() {
            return;
        }
        let ok = s.options[i].word == s.item.word;
        self.step.picked = Some(i);
        self.round_answer(ok, say);
    }

    fn round_letter(&mut self, i: usize, say: &mut Vec<(String, String)>) {
        if self.step.right.is_some() {
            return;
        }
        match self.step.built.iter().position(|k| *k == i) {
            Some(k) => {
                self.step.built.remove(k);
            }
            None => self.step.built.push(i),
        }
        let s = &self.words.steps[self.at];
        if self.step.built.len() == s.letters.len() {
            let made: String = self
                .step
                .built
                .iter()
                .map(|k| s.letters[*k].as_str())
                .collect();
            let ok = made == s.item.word.word;
            self.round_answer(ok, say);
        }
    }

    fn round_check(&mut self, say: &mut Vec<(String, String)>) {
        if self.words.typed.trim().is_empty() {
            return;
        }
        let r = study::written(&self.words.typed, &self.words.steps[self.at].item.word.word);
        self.words.nearly = r == 1;
        self.round_answer(r > 0, say);
    }

    fn round_keys(&mut self, ui: &egui::Ui, say: &mut Vec<(String, String)>) {
        let s = self.words.steps[self.at].clone();
        let writing = s.drill == Drill::Write && self.step.right.is_none();
        let (enter, space, back, typed) = ui.input(|i| {
            let typed: Vec<String> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Backspace),
                typed,
            )
        });
        if writing {
            if enter {
                self.round_check(say);
            }
        } else if (enter || space) && (s.drill == Drill::Card || self.step.right.is_some()) {
            self.round_next();
        } else if !s.options.is_empty() {
            if let Some(n) = typed.first().and_then(|t| t.parse::<usize>().ok()) {
                if (1..=4).contains(&n) {
                    self.round_pick(n - 1, say);
                }
            }
        } else if s.drill == Drill::Letters && self.step.right.is_none() {
            if let (true, Some(last)) = (back, self.step.built.last().copied()) {
                self.round_letter(last, say);
            }
            for t in typed {
                let free = s
                    .letters
                    .iter()
                    .enumerate()
                    .position(|(k, c)| !self.step.built.contains(&k) && course::same(c, &t));
                if let Some(k) = free {
                    self.round_letter(k, say);
                }
            }
        }
    }

    pub(super) fn round_page(
        &mut self,
        ui: &mut egui::Ui,
        asked: &mut Vec<(String, String)>,
        quiet: &mut Vec<(String, String)>,
    ) {
        let s = self.words.steps[self.at].clone();
        if !self.step.heard && matches!(s.drill, Drill::Card | Drill::Listen) {
            quiet.push((s.item.lang().to_string(), s.item.word.word.clone()));
        }
        self.step.heard = true;
        self.round_keys(ui, quiet);
        if self.page != Page::Round {
            return;
        }
        let s = self.words.steps[self.at].clone();
        let hue = self.words.group.as_ref().map_or(HUES[0], |g| g.1);
        let done = self.at + self.step.right.is_some() as usize;
        let part = done as f32 / self.words.steps.len().max(1) as f32;
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = Self::back(ui);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
            let v = ui.visuals();
            let p = ui.painter();
            p.rect_filled(r, 8.0, mix(v.window_fill, v.text_color(), 0.13));
            if part > 0.0 {
                let w = (r.width() * part).max(16.0);
                p.rect_filled(Rect::from_min_size(r.min, vec2(w, 16.0)), 8.0, hue);
            }
        });
        if leave {
            self.round_stop();
            return;
        }
        ui.add_space(6.0);
        let color = if s.drill == Drill::Card {
            hue
        } else {
            ui.visuals().strong_text_color()
        };
        ui.label(
            RichText::new(asks(s.drill))
                .size(18.0)
                .strong()
                .color(color),
        );
        ui.add_space(8.0);
        let foot = match (s.drill, self.step.right) {
            (Drill::Card, _) => 86.0,
            (_, Some(_)) => 136.0,
            (Drill::Write, None) => 56.0,
            _ => 0.0,
        };
        let h = ui.available_height() - foot;
        egui::ScrollArea::vertical()
            .id_salt(("learn-round", self.at))
            .max_height(h)
            .min_scrolled_height(h)
            .auto_shrink(false)
            .show(ui, |ui| match s.drill {
                Drill::Card => self.face(ui, &s.item, hue, false, asked),
                _ => self.question(ui, &s, hue, asked, quiet),
            });
        self.round_foot(ui, &s, hue, quiet);
    }

    pub(super) fn round_stop(&mut self) {
        self.words.steps.clear();
        self.unit = None;
        self.stop();
    }

    fn question(
        &mut self,
        ui: &mut egui::Ui,
        s: &Step,
        hue: Color32,
        asked: &mut Vec<(String, String)>,
        quiet: &mut Vec<(String, String)>,
    ) {
        let w = &s.item;
        let width = ui.available_width() - 4.0;
        ui.add_space((ui.available_height() * 0.08).min(40.0));
        match s.drill {
            Drill::Meaning => self.head(ui, w, 32.0, hue, asked),
            Drill::Listen => {
                ui.vertical_centered(|ui| {
                    if self.sound(ui, 84.0, hue) {
                        asked.push((w.lang().to_string(), w.word.word.clone()));
                    }
                });
            }
            Drill::Gap => {
                if let Some((a, word, b, translation)) = w.gap() {
                    let ink = ui.visuals().strong_text_color();
                    let font = FontId::proportional(22.0);
                    let plain = TextFormat::simple(font.clone(), ink);
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = width;
                    job.append(&a, 0.0, plain.clone());
                    match self.step.right {
                        None => {
                            job.append("_______", 2.0, TextFormat::simple(font, hue));
                        }
                        Some(ok) => {
                            let c = if ok { GOOD } else { BAD };
                            job.append(&word, 0.0, TextFormat::simple(font, c));
                        }
                    }
                    job.append(&b, 0.0, plain);
                    ui.label(job);
                    let note = if translation.is_empty() {
                        &w.meaning
                    } else {
                        &translation
                    };
                    ui.label(RichText::new(visual_ltr(note)).size(15.0).weak());
                }
            }
            _ => {
                ui.horizontal(|ui| {
                    if !w.word.pic.is_empty() {
                        self.picture(ui, &w.word.pic, 70.0);
                        ui.add_space(8.0);
                    }
                    ui.add(
                        egui::Label::new(RichText::new(visual_ltr(&w.meaning)).size(25.0).strong())
                            .wrap(),
                    );
                });
            }
        }
        ui.add_space(16.0);
        if !s.options.is_empty() {
            for (i, o) in s.options.iter().enumerate() {
                let right = o.word == w.word;
                let (tint, faded) = match self.step.right {
                    None => (None, false),
                    Some(_) if right => (Some(GOOD), false),
                    Some(_) if self.step.picked == Some(i) => (Some(BAD), false),
                    Some(_) => (None, true),
                };
                let text = format!(
                    "{}   {}",
                    i + 1,
                    if s.drill == Drill::Meaning {
                        &o.meaning
                    } else {
                        &o.word.word
                    }
                );
                let look = Look {
                    tint,
                    faded,
                    ..hued(&text, None, 17.0)
                };
                if self.chunky(ui, vec2(width, 48.0), look) {
                    self.round_pick(i, quiet);
                }
                ui.add_space(3.0);
            }
        } else if s.drill == Drill::Letters {
            let made: String = self
                .step
                .built
                .iter()
                .map(|k| s.letters[*k].as_str())
                .collect();
            ui.vertical_centered(|ui| {
                ui.set_min_height(50.0);
                ui.label(RichText::new(visual_ltr(&made)).size(32.0).strong());
            });
            let n = s.letters.len() as f32;
            let rtl = course::RTL.contains(&w.lang());
            ui.horizontal(|ui| {
                ui.add_space(((width - n * 62.0) / 2.0).max(0.0));
                let order: Vec<usize> = if rtl {
                    (0..s.letters.len()).rev().collect()
                } else {
                    (0..s.letters.len()).collect()
                };
                for i in order {
                    let used = self.step.built.contains(&i);
                    let look = Look {
                        faded: used,
                        ..hued(&s.letters[i], None, 23.0)
                    };
                    if self.chunky(ui, vec2(54.0, 54.0), look) {
                        self.round_letter(i, quiet);
                    }
                }
            });
        } else {
            let live = self.step.right.is_none();
            let color = match self.step.right {
                None => ui.visuals().strong_text_color(),
                Some(true) => GOOD,
                Some(false) => BAD,
            };
            let r = ui.add_enabled(
                live,
                egui::TextEdit::singleline(&mut self.words.typed)
                    .id_salt("learn-write")
                    .font(FontId::proportional(26.0))
                    .text_color(color)
                    .desired_width(width - 30.0)
                    .margin(egui::Margin::symmetric(14, 10)),
            );
            if live && (self.words.focus || !r.has_focus()) {
                r.request_focus();
                self.words.focus = false;
            }
        }
    }

    fn round_foot(
        &mut self,
        ui: &mut egui::Ui,
        s: &Step,
        hue: Color32,
        quiet: &mut Vec<(String, String)>,
    ) {
        let right = self.step.right;
        let writing = s.drill == Drill::Write && right.is_none();
        if s.drill != Drill::Card && right.is_none() && !writing {
            return;
        }
        let at = self.at;
        let size = vec2(ui.available_width(), 48.0);
        let color = match right {
            None => hue,
            Some(true) => GOOD,
            Some(false) => BAD,
        };
        if let Some(ok) = right {
            let first = if ok && !self.words.nearly {
                [tr("Harika!"), tr("Çok iyi!"), tr("Mükemmel!")][at % 3].clone()
            } else {
                tr("Doğrusu")
            };
            let (r, _) = ui.allocate_exact_size(vec2(size.x, 80.0), Sense::hover());
            let ink = ui.visuals().strong_text_color();
            let p = ui.painter().with_clip_rect(r.shrink2(vec2(10.0, 0.0)));
            ui.painter()
                .rect_filled(r, 12.0, mix(ui.visuals().window_fill, color, 0.22));
            let line = |y: f32, t: String, size: f32, c: Color32| {
                p.text(
                    pos2(r.left() + 16.0, r.top() + y),
                    Align2::LEFT_CENTER,
                    t,
                    FontId::proportional(size),
                    c,
                );
            };
            line(17.0, first, 16.5, ink);
            let said = format!(
                "{}  =  {}",
                visual_ltr(&s.item.word.word),
                visual_ltr(&s.item.meaning)
            );
            line(40.0, said, 16.0, ink);
            if let (true, Some(e)) = (s.drill != Drill::Gap, s.item.facts.examples.first()) {
                line(62.0, visual_ltr(&e.0), 14.0, ui.visuals().text_color());
            }
            ui.add_space(2.0);
        }
        let text = tr(if writing { "Kontrol et" } else { "Devam" });
        if self.chunky(ui, size, hued(&text, Some(color), 17.0)) {
            if writing {
                self.round_check(quiet);
            } else {
                self.round_next();
                return;
            }
        }
        if s.drill == Drill::Card {
            ui.vertical_centered(|ui| {
                let text = RichText::new(tr("Bunu zaten biliyorum")).size(14.5);
                if ui.add(egui::Button::new(text).frame(false)).clicked() {
                    self.round_known();
                }
            });
        }
    }

    pub(super) fn round_end(&mut self, ui: &mut egui::Ui) {
        let hue = self.words.group.as_ref().map_or(HUES[0], |g| g.1);
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(tr("Bu turda çalıştıkların"))
                    .size(26.0)
                    .strong(),
            );
            if self.asked > 0 {
                let n = tr_args("{r} / {n} doğru", &[("r", &self.right), ("n", &self.asked)]);
                ui.label(RichText::new(n).size(16.0).weak());
            }
        });
        ui.add_space(10.0);
        let h = ui.available_height() - 60.0;
        let now = course::now();
        egui::ScrollArea::vertical()
            .id_salt("learn-round-end")
            .max_height(h)
            .min_scrolled_height(h)
            .auto_shrink(false)
            .show(ui, |ui| {
                for w in &self.words.settled {
                    let c = self.progress.cards.get(&w.word.id());
                    let days = c
                        .map_or(0.0, |c| (c.d as f64 / 1000.0 - now) / 86400.0)
                        .round();
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
                    let v = ui.visuals();
                    let (bg, ink) = (v.window_fill, v.strong_text_color());
                    let p = ui.painter().with_clip_rect(r);
                    let y = r.center().y;
                    let level = c.map_or(-1, |c| c.b);
                    strength(&p, pos2(r.left() + 6.0, y + 9.0), level, mix(bg, ink, 0.2));
                    let name = p.text(
                        pos2(r.left() + 52.0, y),
                        Align2::LEFT_CENTER,
                        visual_ltr(&w.word.word),
                        FontId::proportional(18.0),
                        ink,
                    );
                    let when = if days > 0.0 {
                        tr_args("{n} gün sonra", &[("n", &(days as i64))])
                    } else {
                        tr("Bugün yine")
                    };
                    let when = p.text(
                        pos2(r.right() - 10.0, y),
                        Align2::RIGHT_CENTER,
                        when,
                        FontId::proportional(13.5),
                        mix(bg, ink, 0.66),
                    );
                    let from = name.right().max(r.left() + 200.0) + 14.0;
                    let clip = Rect::from_min_max(
                        pos2(from, r.top()),
                        pos2(when.left() - 10.0, r.bottom()),
                    );
                    p.with_clip_rect(clip).text(
                        pos2(from, y),
                        Align2::LEFT_CENTER,
                        visual_ltr(&w.meaning),
                        FontId::proportional(15.5),
                        ink,
                    );
                }
            });
        let size = vec2(ui.available_width(), 48.0);
        let text = tr("Devam");
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if self.chunky(ui, size, hued(&text, Some(hue), 17.0)) || enter {
            self.unit = None;
            self.go_on();
        }
    }
}

impl DictzApp {
    /// Words with every article they have; nothing goes to the history.
    fn studied(&self, words: &[StudyWord], native: &str) -> Vec<Studied> {
        words
            .iter()
            .map(|w| {
                let entries: Vec<Entry> = self
                    .qm
                    .search_in(&w.word, true, None, Some(12))
                    .into_iter()
                    .map(|e| Entry {
                        title: self.qm.title(&e.dictionary_id),
                        headword: e.headword.clone(),
                        html: crate::convert::as_html(&e.definition),
                        pair: self.qm.langs(&e.dictionary_id),
                    })
                    .collect();
                let f = study::facts(&w.word, &w.lang, native, &entries);
                Studied::new(w.clone(), f)
            })
            .collect()
    }

    /// The first `want` of `words` that something explains.
    fn told(
        &self,
        words: &[StudyWord],
        want: usize,
        native: &str,
        ok: impl Fn(&Studied) -> bool,
    ) -> Vec<Studied> {
        let mut out = Vec::new();
        for some in words[..words.len().min(90)].chunks(15) {
            out.extend(
                self.studied(some, native)
                    .into_iter()
                    .filter(|w| !w.meaning.is_empty() && ok(w)),
            );
            if out.len() >= want {
                break;
            }
        }
        out.truncate(want);
        out
    }

    /// Wrong answers need a few more words than are asked.
    fn study_pool(
        &self,
        mut pool: Vec<Studied>,
        g: &Group,
        seed: u64,
        native: &str,
    ) -> Vec<Studied> {
        if pool.len() < 8 {
            let mut some = Dice::new(seed).mixed(&g.words);
            some.truncate(15);
            pool.extend(self.told(&some, 10, native, |_| true));
        }
        pool
    }

    /// The first page's groups and how far each is.
    fn fill_words(&mut self) {
        let l = &self.learn;
        let (lang, native) = (l.lang().to_string(), l.native());
        let h = self.history.as_ref();
        let favorites = h
            .and_then(|h| h.favorites(100_000).ok())
            .unwrap_or_default();
        let mut looked: Vec<String> = Vec::new();
        for (w, _, _) in h
            .and_then(|h| h.history_items(300).ok())
            .unwrap_or_default()
        {
            let n = w.chars().count();
            let fits = (n > 1 || !w.is_ascii()) && n <= 40 && w.matches(' ').count() < 3;
            if fits && !looked.contains(&w) {
                looked.push(w);
            }
        }
        let p = &l.progress;
        let mine = |id: &str, title: &str, words: Vec<StudyWord>| Group {
            id: id.into(),
            title: title.into(),
            words,
            ..Default::default()
        };
        let of = |w: &String| study::word_of("*", w, &native);
        let own = vec![
            mine("mine:fav", "Favoriler", favorites.iter().map(of).collect()),
            mine(
                "mine:looked",
                "Aradıklarım",
                looked.iter().map(of).collect(),
            ),
            mine(
                "mine:hard",
                "Zorlandıklarım",
                study::hard_words(p, &lang)
                    .iter()
                    .map(|(k, w)| study::word_of(k, w, &native))
                    .collect(),
            ),
        ];
        let tiles = |groups: Vec<Group>, hue: &dyn Fn(usize) -> Color32| -> Vec<Tile> {
            groups
                .into_iter()
                .enumerate()
                .map(|(i, group)| Tile {
                    stand: study::standing(p, &group.words),
                    hue: hue(i),
                    group,
                })
                .collect()
        };
        let own = tiles(own, &|i| MINE[i].1);
        let topics = tiles(study::topics(&lang, &native), &|i| HUES[i % HUES.len()]);
        let lists = tiles(study::lists(&lang, &native), &|i| HUES[i % HUES.len()]);
        let find = |t: &[Tile], id: Option<&str>| {
            t.iter()
                .position(|x| x.stand.2 > 0 && id.is_none_or(|id| x.group.id == id))
        };
        let chosen = Some(p.group.as_str()).filter(|g| !g.is_empty());
        let next = chosen
            .and_then(|_| {
                find(&topics, chosen)
                    .map(|i| (false, i))
                    .or_else(|| find(&lists, chosen).map(|i| (true, i)))
            })
            .or_else(|| find(&topics, None).map(|i| (false, i)))
            .or_else(|| find(&lists, None).map(|i| (true, i)));
        let fresh = next.map_or(Vec::new(), |(list, i)| {
            let t = if list { &lists[i] } else { &topics[i] };
            t.group
                .words
                .iter()
                .filter(|w| l.is_new(w))
                .take(study::NEW)
                .map(|w| w.word.clone())
                .collect()
        });
        let mut total = [0; 3];
        for (k, c) in &p.cards {
            if c.s > 0 && matches!(k.split_once('|'), Some((a, _)) if a == lang || a == "*") {
                total[match c.b {
                    4.. => 0,
                    2 | 3 => 1,
                    _ => 2,
                }] += 1;
            }
        }
        let due = study::due_words(p, &lang, course::now()).len();
        let w = &mut self.learn.words;
        (w.own, w.topics, w.lists) = (own, topics, lists);
        (w.next, w.fresh, w.total, w.due) = (next, fresh, total, due);
        w.nothing = false;
        w.ready = true;
    }

    /// What the words' pages asked for, after the frame.
    pub(super) fn study_wants(&mut self, hear: bool) {
        self.learn.words.hear = hear;
        if self.learn.page == Page::Words && !self.learn.words.ready {
            self.fill_words();
        }
        let native = self.learn.native();
        let rows = std::mem::take(&mut self.learn.words.rows);
        if !rows.is_empty() {
            for w in self.studied(&rows, &native) {
                self.learn.words.said.insert(w.word.id(), w.meaning);
            }
        }
        let lang = self.learn.lang().to_string();
        let now = course::now();
        match self.learn.words.want.take() {
            None => {}
            Some(Want::Open(w)) => {
                self.learn.open = false;
                let _ = self.learn.progress.save();
                self.open_word(&w, None, false);
            }
            Some(Want::Word(w)) => {
                self.learn.words.word = self.studied(&[w], &native).pop();
                self.learn.page = Page::Word;
            }
            Some(Want::Learn(g, hue, review)) => {
                let s = seed();
                let new: Vec<StudyWord> = g
                    .words
                    .iter()
                    .filter(|w| self.learn.is_new(w))
                    .cloned()
                    .collect();
                let fresh = self.told(&new, study::NEW + 6, &native, |w| {
                    g.kind != Kind::List || !w.is_form()
                });
                let mut old = Vec::new();
                if review {
                    let due: Vec<StudyWord> = study::due_words(&self.learn.progress, &lang, now)
                        .iter()
                        .take(2 * study::OLD)
                        .map(|(k, w)| study::word_of(k, w, &native))
                        .collect();
                    for w in self.told(&due, study::OLD, &native, |_| true) {
                        let b = self.learn.card_box(&w.word).max(0) as u32;
                        old.push((w, b));
                    }
                }
                let mut pool = fresh.clone();
                pool.extend(old.iter().map(|x| x.0.clone()));
                let pool = self.study_pool(pool, &g, s, &native);
                let first = &fresh[..fresh.len().min(study::NEW)];
                let steps = study::plan(first, &old, &pool, &native, &mut Dice::new(s), hear);
                if review {
                    self.learn.words.group = Some((g, hue));
                }
                self.learn.begin(steps, pool, hue, s);
            }
            Some(Want::Practise(g, drill, hue)) => {
                let s = seed();
                let mut words = g.words.clone();
                let due = |w: &StudyWord| match self.learn.progress.cards.get(&w.id()) {
                    Some(c) if c.s > 0 => c.d,
                    _ => i64::MAX,
                };
                words.sort_by_key(due);
                let some = self.told(&words, study::PRACTICE, &native, |w| {
                    study::fits(drill, w, &native, hear)
                });
                let pool = self.study_pool(some.clone(), &g, s, &native);
                let mut dice = Dice::new(s);
                let mut steps = Vec::new();
                for w in &some {
                    if self.learn.is_new(&w.word) {
                        steps.push(study::step(Drill::Card, w, &pool, &mut dice, false));
                    }
                    steps.push(study::step(drill, w, &pool, &mut dice, false));
                }
                self.learn.begin(steps, pool, hue, s);
            }
        }
    }
}
