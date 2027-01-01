//! Windows of the 0.4.3 tools (like the Python edition's
//! `dictz/ui/tools_windows.py`): search inside the articles, dictionary
//! groups, convert / merge, make your own dictionary, find and fix problems.
//! The work itself is in `crate::{fulltext, groups, convert, repair}`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use eframe::egui::{self, RichText};

use super::{fonts, Action, DictzApp};
use crate::convert::{self, Book};
use crate::fulltext::{self, Hit};
use crate::groups::Groups;
use crate::i18n::{tr, tr_args};
use crate::media::MediaResolver;
use crate::repair::{self, Problem};

/// Which tool a menu entry opens.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tool {
    /// Search inside the articles (with this text, "" = the search box's).
    Articles(String),
    /// Search this group ("" = every dictionary).
    UseGroup(String),
    Groups,
    Convert,
    Own,
    Repair,
    /// The picture course.
    Learn,
    /// "Serim" (the flame in the toolbar).
    Streak,
    /// The on-screen keyboard.
    Keyboard,
}

enum SearchMsg {
    Building(String, usize, usize),
    Done(Option<Vec<Hit>>),
}

#[derive(Default)]
struct ArticleSearch {
    open: bool,
    text: String,
    mode: usize,
    hits: Vec<Hit>,
    status: String,
    building: Option<(String, f32)>,
    rx: Option<Receiver<SearchMsg>>,
    stop: Arc<AtomicBool>,
    again: bool,
    focus: bool,
}

#[derive(Default)]
struct GroupsWin {
    open: bool,
    current: String,
    /// The name being typed: (old name or "" for a new group, text).
    naming: Option<(String, String)>,
}

#[derive(Default)]
struct ConvertWin {
    open: bool,
    /// (dictionary, on)
    dicts: Vec<(String, bool)>,
    /// Word lists: (file, on)
    lists: Vec<(PathBuf, bool)>,
    format: usize,
    name: String,
    reverse: bool,
    no_media: bool,
    add: bool,
    status: String,
    rx: Option<Receiver<Result<(PathBuf, Book), String>>>,
}

#[derive(Default)]
struct OwnWin {
    open: bool,
    name: String,
    from: String,
    to: String,
    rows: Vec<(String, String)>,
    status: String,
}

#[derive(Default)]
struct RepairWin {
    open: bool,
    problems: Vec<Problem>,
    status: String,
    rx: Option<Receiver<Vec<Problem>>>,
}

/// State of the tool windows.
#[derive(Default)]
pub(super) struct Tools {
    pub(super) groups: Groups,
    search: ArticleSearch,
    groups_win: GroupsWin,
    convert: ConvertWin,
    own: OwnWin,
    repair: RepairWin,
    /// The tab shown in the last frame.
    tab: usize,
}

const FORMAT_NAMES: [&str; 7] = [
    "StarDict (.ifo)",
    "Lingvo DSL (.dsl)",
    "TSV (.tsv)",
    "CSV (.csv)",
    "JSON (.json)",
    "HTML (.html)",
    "TXT (.txt)",
];

/// A menu text as a window title.
pub(super) fn plain(text: String) -> String {
    text.trim_end_matches('…').to_string()
}

pub(super) fn window(title: String, size: [f32; 2]) -> egui::Window<'static> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(true)
        .default_size(size)
        .pivot(egui::Align2::CENTER_CENTER)
}

pub(super) fn primary(ui: &mut egui::Ui, on: bool, text: String) -> bool {
    let fill = ui.visuals().hyperlink_color;
    let ink = if fill.r() as u32 * 3 + fill.g() as u32 * 6 + fill.b() as u32 > 1500 {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    };
    ui.add_enabled(
        on,
        egui::Button::new(RichText::new(text).color(ink))
            .fill(fill)
            .min_size(egui::vec2(72.0, 24.0)),
    )
    .clicked()
}

/// A dictionary's name as a file name on every system.
fn file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.trim_matches(['.', ' ']).chars().take(80).collect();
    if s.is_empty() {
        "dictz".into()
    } else {
        s
    }
}

fn problem_text(kind: &str) -> String {
    match kind {
        "moved" => tr("Dosyanın yeri değişmiş"),
        "missing" => tr("Dosya bulunamadı"),
        "damaged" => tr("Dizin bozulmuş"),
        "duplicate" => tr("Aynı sözlük iki kez"),
        "leftover" => tr("Kaldırılan sözlükten kalan dosya"),
        _ => tr("Veritabanı bozulmuş"),
    }
}

impl DictzApp {
    /// Read the groups and search the active one.
    pub(super) fn init_tools(&mut self) {
        self.tools.groups = Groups::open(Some(&self.data_dir));
        self.sync_group();
    }

    fn sync_group(&mut self) {
        let g = &self.tools.groups;
        let ids = (!g.active.is_empty()).then(|| g.ids(&g.active));
        self.qm.set_group(ids.as_deref());
    }

    /// Alt+0 = every dictionary, Alt+1 … 9 = the groups in order (0.4.4).
    /// A tab remembers the group it was searched in: going back to it makes
    /// that group the active one again (0.4.4).
    pub(super) fn tab_group(&mut self) {
        let names = self.tools.groups.names();
        if let Some(c) = self.center.as_mut() {
            c.groups.clone_from(&names);
        }
        let active = self.tools.groups.active.clone();
        let at = self.current;
        let moved = std::mem::replace(&mut self.tools.tab, at) != at;
        let Some(tab) = self.tabs.get_mut(at) else {
            return;
        };
        match &tab.group {
            Some(g)
                if moved
                    && *g != active
                    && !tab.word.is_empty()
                    && (g.is_empty() || names.contains(g)) =>
            {
                let g = g.clone();
                self.tools.groups.set_active(&g);
                self.sync_group();
            }
            _ => tab.group = Some(active),
        }
    }

    /// Put dictionaries into a group (the Dictionaries window's menu).
    pub(super) fn add_to_group(&mut self, group: &str, names: &[String]) {
        let ids: Vec<String> = names
            .iter()
            .map(|n| self.qm.dict_id(n))
            .filter(|i| !i.is_empty())
            .collect();
        self.tools.groups.add(group, &ids);
        self.sync_group();
        self.rerun_current();
    }

    pub(super) fn group_keys(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        use egui::Key;
        const KEYS: [Key; 10] = [
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        if self.tools.groups.items.is_empty() {
            return;
        }
        let mut names = vec![String::new()];
        names.extend(self.tools.groups.names());
        for (key, name) in KEYS.into_iter().zip(names) {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key)) {
                let shown = if name.is_empty() {
                    tr("Tüm sözlükler")
                } else {
                    name.clone()
                };
                self.set_status(shown, 3);
                actions.push(Action::Tool(Tool::UseGroup(name)));
            }
        }
    }

    /// The group chooser left of the dictionary icons (only with groups).
    pub(super) fn group_menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>, edit: bool) {
        if self.tools.groups.items.is_empty() {
            return;
        }
        let active = self.tools.groups.active.clone();
        let label = if active.is_empty() {
            RichText::new(tr("Tüm sözlükler"))
        } else {
            RichText::new(super::truncate(&active, 24)).strong()
        };
        ui.menu_button(label, |ui| {
            let mut names = vec![String::new()];
            names.extend(self.tools.groups.names());
            for n in names {
                let text = if n.is_empty() {
                    tr("Tüm sözlükler")
                } else {
                    format!("{n}  ({})", self.tools.groups.ids(&n).len())
                };
                if ui.radio(n == active, text).clicked() {
                    actions.push(Action::Tool(Tool::UseGroup(n)));
                    ui.close_menu();
                }
            }
            if edit {
                ui.separator();
                if ui.button(tr("Grupları düzenle…")).clicked() {
                    actions.push(Action::Tool(Tool::Groups));
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text(tr("Sözlük grubu: yalnızca bu gruptaki sözlükler aranır"));
    }

    /// The words of a searched phrase, each a link (score 0 = not a guess).
    pub(super) fn phrase_words(&self, q: &str) -> Vec<(String, f64)> {
        self.qm
            .phrase_parts(q, Some(&|w: &str| self.alt_forms(w)))
            .into_iter()
            .map(|w| (w, 0.0))
            .collect()
    }

    pub(super) fn open_tool(&mut self, ctx: &egui::Context, tool: Tool) {
        match tool {
            Tool::Articles(text) => {
                let s = &mut self.tools.search;
                s.open = true;
                s.focus = true;
                let text = if text.is_empty() {
                    self.search.trim().to_string()
                } else {
                    text
                };
                if !text.is_empty() {
                    s.text = text;
                    self.start_article_search(ctx);
                }
            }
            Tool::UseGroup(n) => {
                self.tools.groups.set_active(&n);
                self.sync_group();
                self.rerun_current();
            }
            Tool::Groups => {
                self.tools.groups.reload();
                let g = &self.tools.groups;
                self.tools.groups_win = GroupsWin {
                    open: true,
                    current: if g.active.is_empty() {
                        g.names().into_iter().next().unwrap_or_default()
                    } else {
                        g.active.clone()
                    },
                    naming: None,
                };
            }
            Tool::Convert => {
                self.tools.convert = ConvertWin {
                    open: true,
                    dicts: self
                        .qm
                        .loaded_names()
                        .into_iter()
                        .map(|n| (n, false))
                        .collect(),
                    ..Default::default()
                };
            }
            Tool::Own => {
                self.tools.own = OwnWin {
                    open: true,
                    rows: vec![Default::default()],
                    ..Default::default()
                };
            }
            Tool::Learn => self.open_learn(),
            Tool::Streak => self.open_row(),
            Tool::Keyboard => self.keyboard.open = !self.keyboard.open,
            Tool::Repair => {
                self.tools.repair.open = true;
                self.start_check(ctx);
            }
        }
    }

    // ------------------------------------------------------------ inside the articles

    fn start_article_search(&mut self, ctx: &egui::Context) {
        let s = &mut self.tools.search;
        let mode = fulltext::MODES[s.mode];
        if fulltext::match_query(&s.text, mode).is_empty() {
            return;
        }
        if s.rx.is_some() {
            s.again = true; // a newer question: stop the old one first
            s.stop.store(true, Ordering::Relaxed);
            return;
        }
        let rows: Vec<(String, String)> = self
            .qm
            .active_names()
            .into_iter()
            .map(|n| (self.qm.dict_id(&n), n))
            .collect();
        s.status = tr("Çalışıyor…");
        s.stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        s.rx = Some(rx);
        let (dir, text, stop, ctx) = (
            self.data_dir.clone(),
            s.text.clone(),
            s.stop.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            let hits = fulltext::search(&dir, &rows, &text, mode, 50, &mut |n, d, t| {
                let _ = tx.send(SearchMsg::Building(n.to_string(), d, t));
                ctx.request_repaint();
                !stop.load(Ordering::Relaxed)
            });
            let _ = tx.send(SearchMsg::Done(hits));
            ctx.request_repaint();
        });
    }

    fn poll_article_search(&mut self, ctx: &egui::Context) {
        let s = &mut self.tools.search;
        let mut done = false;
        while let Some(m) = s.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match m {
                SearchMsg::Building(n, d, t) => {
                    s.building = Some((n, d as f32 / t.max(1) as f32));
                }
                SearchMsg::Done(hits) => {
                    s.status = match &hits {
                        None => String::new(),
                        Some(h) if h.is_empty() => tr("Hiçbir makalede bulunamadı."),
                        Some(h) => tr_args("{n} madde", &[("n", &h.len())]),
                    };
                    s.hits = hits.unwrap_or_default();
                    done = true;
                }
            }
        }
        if done {
            s.rx = None;
            s.building = None;
            if std::mem::take(&mut s.again) {
                self.start_article_search(ctx);
            }
        }
    }

    fn article_search_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        self.poll_article_search(ctx);
        if !self.tools.search.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut chosen: Option<(String, String)> = None;
        window(plain(tr("Makalelerin içinde ara…")), [560.0, 520.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let s = &mut self.tools.search;
                ui.horizontal(|ui| {
                    let modes = [
                        tr("Bütün kelimeler"),
                        tr("Herhangi bir kelime"),
                        tr("Tam ifade"),
                        tr("Yakın kelimeler"),
                        tr("Düzenli ifade (regex)"),
                    ];
                    let w = (ui.available_width() - 250.0).max(140.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut s.text)
                            .desired_width(w)
                            .margin(egui::vec2(8.0, 6.0))
                            .hint_text(tr("Kelimeler, \"tam ifade\", baş*, -istenmeyen")),
                    );
                    if std::mem::take(&mut s.focus) {
                        r.request_focus();
                    }
                    go |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let before = s.mode;
                    egui::ComboBox::from_id_salt("article-mode")
                        .width(150.0)
                        .selected_text(modes[s.mode].as_str())
                        .show_ui(ui, |ui| {
                            for (i, m) in modes.iter().enumerate() {
                                ui.selectable_value(&mut s.mode, i, m);
                            }
                        });
                    go |= s.mode != before;
                    go |= primary(ui, true, tr("Ara"));
                });
                ui.add_space(6.0);
                if let Some((name, part)) = s.building.clone() {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::ProgressBar::new(part)
                                .desired_width(160.0)
                                .desired_height(6.0),
                        );
                        if ui.button(tr("Durdur")).clicked() {
                            s.stop.store(true, Ordering::Relaxed);
                        }
                        let title = self.qm.title(&name);
                        ui.weak(tr_args(
                            "Arama dizini hazırlanıyor: {name}",
                            &[("name", &title)],
                        ));
                    });
                } else {
                    ui.weak(&s.status);
                }
                ui.separator();
                let size = egui::TextStyle::Body.resolve(ui.style()).size;
                let accent = ui.visuals().hyperlink_color;
                let bold = egui::FontFamily::Name(fonts::BOLD.into());
                let (weak, text) = (ui.visuals().weak_text_color(), ui.visuals().text_color());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut last = "";
                        for h in &self.tools.search.hits {
                            if h.dictionary != last {
                                last = &h.dictionary;
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let look = self.dict_looks.get(ui.ctx(), &self.qm, last);
                                    super::super::dictbadge::badge(ui, &look, 20.0);
                                    ui.strong(&look.title);
                                });
                                ui.add_space(2.0);
                            }
                            let mut job = egui::text::LayoutJob::default();
                            job.wrap.max_width = ui.available_width() - 20.0;
                            let fmt = |fam: &egui::FontFamily, s: f32, c| {
                                egui::TextFormat::simple(egui::FontId::new(s, fam.clone()), c)
                            };
                            job.append(&h.headword, 0.0, fmt(&bold, size * 1.15, text));
                            job.append("\n", 0.0, fmt(&bold, size, text));
                            let mut found = false;
                            for part in h.snippet.split_inclusive([fulltext::OPEN, fulltext::CLOSE])
                            {
                                let t = part.trim_end_matches([fulltext::OPEN, fulltext::CLOSE]);
                                let f = if found {
                                    fmt(&bold, size, accent)
                                } else {
                                    fmt(&egui::FontFamily::Proportional, size, weak)
                                };
                                job.append(t, 0.0, f);
                                found = part.ends_with(fulltext::OPEN);
                            }
                            let galley = ui.fonts(|f| f.layout_job(job));
                            let (rect, r) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), galley.size().y + 10.0),
                                egui::Sense::click(),
                            );
                            if r.hovered() {
                                let fill = ui.visuals().widgets.hovered.weak_bg_fill;
                                ui.painter().rect_filled(rect, 5.0, fill);
                            }
                            ui.painter()
                                .galley(rect.min + egui::vec2(10.0, 5.0), galley, text);
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                chosen = Some((h.headword.clone(), h.dictionary.clone()));
                            }
                        }
                    });
            });
        if go {
            self.start_article_search(ctx);
        }
        if let Some((w, d)) = chosen {
            actions.push(Action::OpenWord(w));
            actions.push(Action::Jump(d));
        }
        if !open {
            self.tools.search.open = false;
            self.tools.search.stop.store(true, Ordering::Relaxed);
        }
    }

    // ------------------------------------------------------------ groups

    fn groups_window(&mut self, ctx: &egui::Context) {
        if !self.tools.groups_win.open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let names: Vec<(String, String, String)> = self
            .qm
            .loaded_names()
            .into_iter()
            .map(|n| (self.qm.dict_id(&n), self.qm.title(&n), n))
            .collect();
        window(tr("Sözlük grupları"), [560.0, 380.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let g = &mut self.tools.groups;
                let w = &mut self.tools.groups_win;
                ui.horizontal(|ui| {
                    if primary(ui, true, tr("Yeni grup")) {
                        w.naming = Some(Default::default());
                    }
                    let some = g.get(&w.current).is_some();
                    if ui
                        .add_enabled(some, egui::Button::new(tr("Yeniden adlandır…")))
                        .clicked()
                    {
                        w.naming = Some((w.current.clone(), w.current.clone()));
                    }
                    if ui.add_enabled(some, egui::Button::new(tr("Sil"))).clicked() {
                        g.delete(&w.current);
                        w.current = g.names().into_iter().next().unwrap_or_default();
                        changed = true;
                    }
                });
                if let Some((old, mut text)) = w.naming.take() {
                    let mut keep = true;
                    ui.horizontal(|ui| {
                        ui.label(tr("Grup adı"));
                        let r = ui.text_edit_singleline(&mut text);
                        r.request_focus();
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button(tr("Tamam")).clicked() || enter {
                            let t = text.trim().to_string();
                            if old.is_empty() {
                                if !t.is_empty() && g.get(&t).is_none() {
                                    g.set(&t, &[]);
                                }
                            } else {
                                g.rename(&old, &t);
                            }
                            if g.get(&t).is_some() {
                                w.current = t;
                            }
                            changed = true;
                            keep = false;
                        }
                        if ui.button(tr("İptal")).clicked() {
                            keep = false;
                        }
                    });
                    if keep {
                        w.naming = Some((old, text));
                    }
                }
                ui.separator();
                ui.columns(2, |cols| {
                    egui::ScrollArea::vertical()
                        .id_salt("groups")
                        .auto_shrink([false, false])
                        .show(&mut cols[0], |ui| {
                            for n in g.names() {
                                if ui.selectable_label(n == w.current, &n).clicked() {
                                    w.current = n;
                                }
                            }
                        });
                    if g.get(&w.current).is_none() {
                        return;
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("group-dicts")
                        .auto_shrink([false, false])
                        .show(&mut cols[1], |ui| {
                            let ids = g.ids(&w.current);
                            for (id, title, _) in &names {
                                let mut on = ids.contains(id);
                                if ui.checkbox(&mut on, title).changed() {
                                    if on {
                                        g.add(&w.current, std::slice::from_ref(id));
                                    } else {
                                        g.drop_from(&w.current, std::slice::from_ref(id));
                                    }
                                    changed = true;
                                }
                            }
                        });
                });
            });
        if changed {
            self.sync_group();
        }
        if !open {
            self.tools.groups_win.open = false;
            self.rerun_current();
        }
    }

    // ------------------------------------------------------------ convert, merge

    fn convert_window(&mut self, ctx: &egui::Context) {
        if let Some(res) = self
            .tools
            .convert
            .rx
            .as_ref()
            .and_then(|r| r.try_recv().ok())
        {
            self.tools.convert.rx = None;
            match res {
                Err(e) => self.tools.convert.status = format!("{} {e}", tr("Olmadı:")),
                Ok((path, book)) => {
                    self.tools.convert.status = tr_args(
                        "Yazıldı: {path} — {n} madde",
                        &[("path", &path.display()), ("n", &book.entries.len())],
                    );
                    if self.tools.convert.add && self.tools.convert.format < 2 {
                        self.add_made(&book, &path);
                    }
                }
            }
        }
        if !self.tools.convert.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut chosen: Vec<String> = Vec::new();
        window(plain(tr("Dönüştür veya birleştir…")), [500.0, 480.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let c = &mut self.tools.convert;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 210.0).max(100.0))
                    .show(ui, |ui| {
                        for (n, on) in &mut c.dicts {
                            ui.checkbox(on, self.qm.title(n));
                        }
                        for (f, on) in &mut c.lists {
                            let n = f.file_name().map(|n| n.to_string_lossy().into_owned());
                            ui.checkbox(on, n.unwrap_or_default());
                        }
                    });
                chosen = c
                    .dicts
                    .iter()
                    .filter(|d| d.1)
                    .map(|d| self.qm.title(&d.0))
                    .chain(c.lists.iter().filter(|l| l.1).map(|l| {
                        l.0.file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    }))
                    .collect();
                if ui
                    .button(tr("Kelime listesi aç…"))
                    .on_hover_text(".tsv  .csv  .json  .txt")
                    .clicked()
                {
                    let files = rfd::FileDialog::new()
                        .add_filter("TSV, CSV, JSON, TXT", &["tsv", "csv", "json", "txt"])
                        .pick_files();
                    c.lists
                        .extend(files.unwrap_or_default().into_iter().map(|f| (f, true)));
                }
                ui.separator();
                egui::Grid::new("convert-grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("Biçim"));
                        egui::ComboBox::from_id_salt("convert-format")
                            .selected_text(FORMAT_NAMES[c.format])
                            .show_ui(ui, |ui| {
                                for (i, n) in FORMAT_NAMES.iter().enumerate() {
                                    ui.selectable_value(&mut c.format, i, *n);
                                }
                            });
                        ui.end_row();
                        ui.label(tr("Ad"));
                        ui.add(
                            egui::TextEdit::singleline(&mut c.name)
                                .desired_width(f32::INFINITY)
                                .hint_text(chosen.join(" + ")),
                        );
                        ui.end_row();
                    });
                ui.checkbox(
                    &mut c.reverse,
                    tr("Ters çevir (anlamlar başlık kelimesi olur)"),
                );
                let mut media = !c.no_media;
                ui.add_enabled(
                    [0, 1, 5].contains(&c.format),
                    egui::Checkbox::new(&mut media, tr("Resim ve sesleri de kopyala")),
                );
                c.no_media = !media;
                ui.add_enabled(
                    c.format < 2,
                    egui::Checkbox::new(&mut c.add, tr("Bitince sözlüklerime ekle")),
                );
                ui.horizontal(|ui| {
                    go = primary(ui, !chosen.is_empty() && c.rx.is_none(), tr("Dönüştür"));
                    if c.rx.is_some() {
                        ui.spinner();
                    }
                    if chosen.is_empty() {
                        ui.weak(tr("En az bir sözlük seçin."));
                    } else {
                        ui.add(egui::Label::new(RichText::new(&c.status).weak()).wrap());
                    }
                });
            });
        self.tools.convert.open = open;
        if go {
            self.start_convert(ctx, &chosen);
        }
    }

    fn start_convert(&mut self, ctx: &egui::Context, chosen: &[String]) {
        let c = &mut self.tools.convert;
        let fmt = convert::FORMATS[c.format];
        let ext = if fmt == "stardict" { "ifo" } else { fmt };
        let name = if c.name.trim().is_empty() {
            chosen.join(" + ")
        } else {
            c.name.trim().to_string()
        };
        let Some(target) = rfd::FileDialog::new()
            .add_filter(FORMAT_NAMES[c.format], &[ext])
            .set_file_name(format!("{}.{ext}", file_name(&name)))
            .save_file()
        else {
            return;
        };
        let dicts: Vec<PathBuf> = c
            .dicts
            .iter()
            .filter(|d| d.1)
            .filter_map(|d| self.qm.path_of(&d.0))
            .collect();
        let lists: Vec<PathBuf> = c
            .lists
            .iter()
            .filter(|l| l.1)
            .map(|l| l.0.clone())
            .collect();
        let (reverse, media, dir) = (c.reverse, !c.no_media, self.data_dir.clone());
        let (tx, rx) = channel();
        c.rx = Some(rx);
        c.status = tr("Çalışıyor…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let work = || -> Result<(PathBuf, Book), String> {
                let mut books = Vec::new();
                for p in &dicts {
                    let (d, _) =
                        crate::articles::open_cached(p, &dir, false).map_err(|e| e.to_string())?;
                    let m = MediaResolver::for_dictionary(p);
                    books.push(convert::from_dictionary(d.as_ref(), Some(m)));
                }
                for p in &lists {
                    let raw = std::fs::read(p).map_err(|e| e.to_string())?;
                    let part = |s: Option<&std::ffi::OsStr>| {
                        s.map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    };
                    books.push(
                        convert::read_list(
                            &String::from_utf8_lossy(&raw),
                            &part(p.extension()).to_lowercase(),
                            &part(p.file_stem()),
                        )
                        .map_err(|e| e.to_string())?,
                    );
                }
                let mut book = convert::merge(books, &name);
                if reverse {
                    book = convert::reverse(&book, &name);
                }
                let (path, _) =
                    convert::write(&book, &target, fmt, media).map_err(|e| e.to_string())?;
                Ok((path, book))
            };
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    /// Put a dictionary made here into the list.
    fn add_made(&mut self, book: &Book, path: &Path) {
        if let Err(e) = convert::add_to(&mut self.qm, book, path) {
            self.error = Some((tr("Yüklenemedi"), e.to_string()));
        }
        self.dict_looks.clear();
        self.media_cache.clear();
        self.refresh_lists();
        self.rerun_current();
    }

    // ------------------------------------------------------------ your own dictionary

    fn own_window(&mut self, ctx: &egui::Context) {
        if !self.tools.own.open {
            return;
        }
        let folder = self.data_dir.join("my-dictionaries");
        let mut open = true;
        let mut save = false;
        let mut load: Option<String> = None;
        window(plain(tr("Kendi sözlüğünü yap…")), [600.0, 460.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let o = &mut self.tools.own;
                ui.weak(tr(
                    "Kelimeyi ve anlamını yazın; kaydedince sözlüklerinize eklenir.",
                ));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Ad"));
                    ui.add(
                        egui::TextEdit::singleline(&mut o.name)
                            .desired_width(200.0)
                            .hint_text(tr("Sözlük")),
                    );
                    let mine: Vec<String> = std::fs::read_dir(&folder)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "tsv"))
                        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                        .collect();
                    if !mine.is_empty() {
                        ui.menu_button("⏷", |ui| {
                            for n in mine {
                                if ui.button(&n).clicked() {
                                    load = Some(n);
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    for (label, v) in [(tr("Kimden"), &mut o.from), (tr("Kime"), &mut o.to)] {
                        ui.label(&label);
                        egui::ComboBox::from_id_salt(("own", &label))
                            .width(60.0)
                            .selected_text(if v.is_empty() { "—" } else { v.as_str() })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(v, String::new(), "—");
                                for c in crate::dictident::language_codes() {
                                    ui.selectable_value(v, c.to_string(), c);
                                }
                            });
                    }
                });
                ui.separator();
                let col = (ui.available_width() - 60.0) * 0.36;
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [col, 18.0],
                        egui::Label::new(RichText::new(tr("Kelime")).strong()),
                    );
                    ui.strong(tr("Anlam"));
                });
                let mut remove = None;
                let mut media = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 44.0).max(80.0))
                    .show_rows(ui, 26.0, o.rows.len(), |ui, range| {
                        for i in range {
                            let r = &mut o.rows[i];
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut r.0).desired_width(col));
                                let w = (ui.available_width() - 64.0).max(60.0);
                                ui.add(egui::TextEdit::singleline(&mut r.1).desired_width(w));
                                if super::uiicons::button(
                                    ui,
                                    "image",
                                    &tr("Resim ya da ses ekle…"),
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    media = Some(i);
                                }
                                if ui.small_button("✕").on_hover_text(tr("Sil")).clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                    });
                if let Some(i) = media {
                    let pick = rfd::FileDialog::new()
                        .add_filter(tr("Resim ya da ses"), convert::MEDIA_EXTS)
                        .pick_file();
                    if let Some(p) = pick {
                        match convert::take_media(&p, &folder) {
                            Ok(tag) => {
                                let text = o.rows[i].1.trim_end().to_string();
                                o.rows[i].1 = if text.is_empty() {
                                    tag
                                } else {
                                    format!("{text}<br>{tag}")
                                };
                            }
                            Err(e) => o.status = format!("{}: {e}", tr("Kaydedilemedi")),
                        }
                    }
                }
                if let Some(i) = remove {
                    o.rows.remove(i);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Panodan yapıştır")).clicked() {
                        let text = super::Services::clipboard_text().unwrap_or_default();
                        let ext = if text.contains('\t') { "tsv" } else { "csv" };
                        if let Ok(b) = convert::read_list(&text, ext, "") {
                            o.rows.retain(|r| !r.0.is_empty() || !r.1.is_empty());
                            o.rows.extend(convert::rows(&b));
                        }
                    }
                    save = primary(ui, true, tr("Kaydet"));
                    ui.weak(&o.status);
                });
                if o.rows
                    .last()
                    .is_none_or(|r| !r.0.is_empty() || !r.1.is_empty())
                {
                    o.rows.push(Default::default());
                }
            });
        self.tools.own.open = open;
        if let Some(n) = load {
            let text = std::fs::read_to_string(folder.join(format!("{n}.tsv"))).unwrap_or_default();
            if let Ok(b) = convert::read_list(&text, "tsv", &n) {
                let o = &mut self.tools.own;
                o.rows = convert::rows(&b);
                o.name = n;
                o.from = b.source.to_uppercase();
                o.to = b.target.to_uppercase();
            }
        }
        if save {
            self.save_own(&folder);
        }
    }

    fn save_own(&mut self, folder: &Path) {
        let o = &mut self.tools.own;
        if o.name.trim().is_empty() {
            return;
        }
        let name = file_name(&o.name);
        let mut book = convert::from_rows(&name, &o.rows);
        if book.entries.is_empty() {
            return;
        }
        book.source = o.from.clone();
        book.target = o.to.clone();
        let res = convert::write(&book, &folder.join(format!("{name}.tsv")), "tsv", false)
            .and_then(|_| {
                convert::write(
                    &book,
                    &folder.join(format!("{name}.ifo")),
                    "stardict",
                    false,
                )
            });
        match res {
            Err(e) => o.status = format!("{}: {e}", tr("Kaydedilemedi")),
            Ok((path, _)) => {
                o.status = tr_args(
                    "Yazıldı: {path} — {n} madde",
                    &[("path", &name), ("n", &book.entries.len())],
                );
                self.add_made(&book, &path);
            }
        }
    }

    // ------------------------------------------------------------ problems

    fn start_check(&mut self, ctx: &egui::Context) {
        let rows = self.dictionary_rows();
        let folders: Vec<PathBuf> = self
            .prefs
            .list("dictionaries.folders")
            .into_iter()
            .filter(|f| !f.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        let (tx, rx) = channel();
        let r = &mut self.tools.repair;
        r.rx = Some(rx);
        r.problems.clear();
        let (dir, ctx) = (self.data_dir.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(repair::check_data(&dir, &rows, &folders, true));
            ctx.request_repaint();
        });
    }

    fn repair_window(&mut self, ctx: &egui::Context) {
        let r = &mut self.tools.repair;
        if let Some(p) = r.rx.as_ref().and_then(|x| x.try_recv().ok()) {
            r.problems = p;
            r.rx = None;
        }
        if !r.open {
            return;
        }
        let mut open = true;
        let (mut again, mut fix) = (false, false);
        window(plain(tr("Sorunları bul ve onar…")), [560.0, 340.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let can = r
                    .problems
                    .iter()
                    .any(|p| !p.fix.is_empty() && p.kind != "database");
                ui.horizontal(|ui| {
                    fix = primary(ui, can && r.rx.is_none(), tr("Hepsini onar"));
                    again = ui.button(tr("Yenile")).clicked();
                    if r.rx.is_some() {
                        ui.spinner();
                    }
                    ui.weak(&r.status);
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if r.problems.is_empty() && r.rx.is_none() {
                            ui.label(tr("Sorun bulunamadı."));
                        }
                        for p in &r.problems {
                            ui.strong(format!("{}: {}", problem_text(p.kind), p.name));
                            ui.weak(&p.detail);
                            if p.kind == "database" {
                                // only while dictz is closed
                                ui.weak(format!(
                                    "{} dictz doctor --fix",
                                    tr("Terminalde çalıştırın:")
                                ));
                            }
                            ui.add_space(8.0);
                        }
                    });
            });
        r.open = open;
        if fix {
            self.fix_problems(ctx);
        }
        if again || fix {
            self.start_check(ctx);
        }
    }

    fn fix_problems(&mut self, ctx: &egui::Context) {
        let problems = std::mem::take(&mut self.tools.repair.problems);
        let mut n = 0usize;
        let mut work = Vec::new();
        for p in problems.iter().filter(|p| !p.fix.is_empty()) {
            if p.kind == "damaged" {
                self.qm.suspend(&p.name); // Windows: an open store cannot be deleted
            }
            let Some(index) = self.qm.index.as_ref() else {
                return;
            };
            if p.kind == "duplicate" {
                self.qm.set_enabled(&p.name, false);
                n += 1;
                continue;
            }
            if repair::fix_data(&self.data_dir, index, p) {
                n += 1;
                if p.kind != "leftover" {
                    if let Ok(Some(row)) = index.get_dictionary(&p.name) {
                        work.push((p.name.clone(), row.path, row.enabled));
                    }
                }
            }
        }
        if !work.is_empty() {
            self.queue_work(ctx, Vec::new(), Vec::new(), work);
        }
        self.tools.groups.reload();
        self.sync_group();
        self.tools.repair.status = tr_args("Onarıldı: {n}", &[("n", &n)]);
    }

    pub(super) fn tool_windows(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        self.article_search_window(ctx, actions);
        self.groups_window(ctx);
        self.convert_window(ctx);
        self.own_window(ctx);
        self.repair_window(ctx);
        self.learn_window(ctx);
        self.keyboard_window(ctx, actions);
        self.more_windows(ctx, actions);
    }
}
