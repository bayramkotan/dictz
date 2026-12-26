//! Windows of 0.4.4 (like the Python edition's `dictz/ui/more_windows.py`):
//! the words of a dictionary, a problem report, the first run ("which
//! languages?"), folders of the favourites, words found where they are not
//! searched, and the word of the day.

use std::collections::BTreeSet;

use eframe::egui::{self, RichText};

use super::tools::{plain, primary, window};
use super::{Action, DictzApp};
use crate::center::model::{human_size, pair_text, starter, Entry};
use crate::i18n::{current, tr, tr_args, visual_ltr};

/// What these windows do.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum More {
    /// The words of this dictionary ("" = all that are on).
    Words(String),
    Report,
    Stats,
    Tour,
    /// Search in this dictionary too: switch it on, leave the group or filter.
    Use(String),
    /// Put a favourite in a folder.
    Move(String, String),
    /// Ask for a new folder's name for this word.
    NewFolder(String),
    /// Ask for another name of a folder.
    RenameFolder(String),
    /// Show only this folder ("" = all).
    Folder(String),
}

#[derive(Default)]
struct WordsWin {
    open: bool,
    dict: String,
    filter: String,
    words: Vec<String>,
    shown: Vec<u32>,
    status: String,
}

/// "İstatistikler": the numbers, the column sorted by.
#[derive(Default)]
struct StatsWin {
    open: bool,
    stats: crate::stats::Stats,
    status: String,
}

#[derive(Default)]
struct ReportWin {
    open: bool,
    what: String,
    info: String,
}

#[derive(Default)]
struct TourWin {
    open: bool,
    languages: BTreeSet<String>,
    own: String,
    /// None = the languages are asked, else the dictionaries and their ticks.
    found: Option<Vec<(Entry, bool)>>,
    waiting: bool,
}

/// Word, its first lines, dictionary.
type Day = (String, String, String);
/// Name, title, switched on.
type Hidden = (String, String, bool);
/// An answer kept while its question and the active dictionaries are the same.
type Kept<K, V> = Option<((K, Vec<String>), V)>;

/// State of these windows.
#[derive(Default)]
pub(super) struct MoreState {
    words: WordsWin,
    report: ReportWin,
    stats: StatsWin,
    tour: TourWin,
    /// The question about a folder's name: word, old name, text.
    naming: Option<(String, String, String)>,
    pub(super) folder: String,
    pub(super) folders: Vec<(String, i64)>,
    day: Kept<i64, Option<Day>>,
    hidden: Kept<String, Vec<Hidden>>,
    /// The dictionaries in use, and the meanings of the words of sentences.
    meanings: (Vec<String>, std::collections::HashMap<String, String>),
}

/// `word` = contains, `*` `?` = wildcard, `/x/` = regular expression.
fn filter_words(words: &[String], pattern: &str) -> Vec<u32> {
    use crate::matching;
    let pat = pattern.trim();
    let all = |f: &dyn Fn(&str) -> bool| -> Vec<u32> {
        (0u32..)
            .zip(words)
            .filter(|(_, w)| f(w))
            .map(|(i, _)| i)
            .collect()
    };
    if let Some(rx) = matching::regex_of(pat) {
        return match regex::RegexBuilder::new(rx).case_insensitive(true).build() {
            Ok(rx) => all(&|w| rx.is_match(w)),
            Err(_) => Vec::new(),
        };
    }
    let low = pat.to_lowercase();
    if matching::has_wildcard(pat) {
        all(&|w| matching::wildcard_match(&low, &w.to_lowercase()))
    } else {
        all(&|w| low.is_empty() || w.to_lowercase().contains(&low))
    }
}

impl DictzApp {
    pub(super) fn more(&mut self, ctx: &egui::Context, what: More) {
        match what {
            More::Words(name) => {
                self.more.words.dict = name;
                self.more.words.open = true;
                self.load_words();
            }
            More::Report => {
                let problems: Vec<&str> = Vec::new();
                let rows: Vec<(String, bool)> = self
                    .qm
                    .list_rows()
                    .into_iter()
                    .map(|r| (r.format, r.enabled))
                    .collect();
                self.more.report = ReportWin {
                    open: true,
                    what: String::new(),
                    info: crate::report::build(
                        &crate::report::system(),
                        &current(),
                        &rows,
                        &problems,
                        &crate::crash::summary(&self.data_dir.join(crate::crash::FOLDER)),
                    ),
                };
            }
            More::Stats => {
                self.more.stats.open = true;
                self.more.stats.status.clear();
                self.load_stats();
            }
            More::Tour => {
                self.set_pref("state.toured", serde_json::Value::Bool(true));
                self.ensure_center(ctx);
                self.more.tour = TourWin {
                    open: self.center.is_some(),
                    own: current(),
                    ..Default::default()
                };
            }
            More::Use(name) => {
                if !self.qm.is_enabled(&name) {
                    self.apply(ctx, Action::SetEnabled(name.clone(), true));
                }
                if !self.qm.passes_filter(&name) {
                    self.apply(
                        ctx,
                        Action::SetPairFilter(String::new(), String::new(), false),
                    );
                }
                if !self.qm.in_group(&name) {
                    self.open_tool(ctx, super::Tool::UseGroup(String::new()));
                }
                self.rerun_current();
            }
            More::Move(word, folder) => {
                if let Some(h) = &self.history {
                    let _ = h.set_folder(&word, &folder);
                }
                self.refresh_lists();
            }
            More::NewFolder(word) => {
                self.more.naming = Some((word, String::new(), String::new()));
            }
            More::RenameFolder(old) => {
                self.more.naming = Some((String::new(), old.clone(), old));
            }
            More::Folder(name) => {
                self.more.folder = name;
                self.refresh_lists();
            }
        }
    }

    /// The first start without a dictionary: ask for the languages.
    pub(super) fn first_run(&mut self, ctx: &egui::Context) {
        if !self.prefs.bool("state.toured") && self.qm.loaded_names().is_empty() {
            self.more(ctx, More::Tour);
        }
    }

    // ------------------------------------------------------------ what the pages show

    /// The word of the day, kept until midnight or a change of the dictionaries.
    pub(super) fn word_of_day(&mut self) -> Option<Day> {
        if self.loader.is_some() {
            return None;
        }
        let key = (self.today, self.qm.active_names());
        if self.more.day.as_ref().is_none_or(|d| d.0 != key) {
            let day = self.qm.word_of_day(key.0).map(|e| {
                let text = crate::html::gist(&e.definition, &e.headword, 160);
                (e.headword, text, self.qm.title(&e.dictionary_id))
            });
            self.more.day = Some((key, day));
        }
        self.more.day.as_ref().and_then(|d| d.1.clone())
    }

    /// What each word of a searched sentence means, in one line (kept).
    pub(super) fn meanings_of(&mut self, words: &[(String, f64)]) -> Vec<String> {
        if words.first().is_none_or(|w| w.1 > 0.0) {
            return Vec::new();
        }
        let names = self.qm.active_names();
        if self.more.meanings.0 != names {
            self.more.meanings = (names, Default::default());
        }
        words
            .iter()
            .map(|(w, _)| {
                if let Some(m) = self.more.meanings.1.get(w) {
                    return m.clone();
                }
                let m = self.qm.meaning(w, 90).0;
                self.more.meanings.1.insert(w.clone(), m.clone());
                m
            })
            .collect()
    }

    /// The dictionaries that have `word` but are not searched.
    pub(super) fn hidden_for(&mut self, word: &str) -> Vec<Hidden> {
        let key = (word.to_string(), self.qm.active_names());
        if self.more.hidden.as_ref().is_none_or(|h| h.0 != key) {
            let rows = self
                .qm
                .hidden_in(word)
                .into_iter()
                .take(12)
                .map(|n| {
                    let (title, on) = (self.qm.title(&n), self.qm.is_enabled(&n));
                    (n, title, on)
                })
                .collect();
            self.more.hidden = Some((key, rows));
        }
        self.more
            .hidden
            .as_ref()
            .map(|h| h.1.clone())
            .unwrap_or_default()
    }

    /// "Aranmayan sözlüklerinde var": the dictionary clicked.
    pub(super) fn hidden_list(ui: &mut egui::Ui, rows: &[Hidden], size: f32) -> Option<String> {
        if rows.is_empty() {
            return None;
        }
        let mut out = None;
        ui.add_space(size);
        ui.label(
            RichText::new(tr("Aranmayan sözlüklerinde var"))
                .size(size * 1.1)
                .strong(),
        );
        ui.add_space(4.0);
        for (name, title, on) in rows {
            ui.horizontal(|ui| {
                if ui
                    .link(RichText::new(visual_ltr(title)).size(size))
                    .clicked()
                {
                    out = Some(name.clone());
                }
                let why = if *on {
                    tr("grup ya da dil süzgeci dışında")
                } else {
                    tr("kapalı")
                };
                ui.label(RichText::new(why).size(size * 0.85).weak());
            });
        }
        out
    }

    // ------------------------------------------------------------ the favourites' folders

    /// The folder row above the favourites (only when there is a folder).
    pub(super) fn folder_row(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.more.folders.is_empty() {
            return;
        }
        let now = &self.more.folder;
        let all = tr("Tüm favoriler");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("fav-folder")
                .width(ui.available_width() - 34.0)
                .selected_text(if now.is_empty() { &all } else { now })
                .show_ui(ui, |ui| {
                    if ui.selectable_label(now.is_empty(), &all).clicked() {
                        actions.push(Action::More(More::Folder(String::new())));
                    }
                    for (f, n) in &self.more.folders {
                        if ui
                            .selectable_label(now == f, format!("{f}  ({n})"))
                            .clicked()
                        {
                            actions.push(Action::More(More::Folder(f.clone())));
                        }
                    }
                });
            if super::uiicons::button(
                ui,
                "settings",
                &tr("Klasörü yeniden adlandır"),
                false,
                !now.is_empty(),
            )
            .clicked()
            {
                actions.push(Action::More(More::RenameFolder(now.clone())));
            }
        });
    }

    /// "Klasöre taşı" in a favourite's menu.
    pub(super) fn folder_menu(&self, ui: &mut egui::Ui, word: &str, actions: &mut Vec<Action>) {
        ui.menu_button(tr("Klasöre taşı"), |ui| {
            let now = self
                .history
                .as_ref()
                .and_then(|h| h.folder_of(word).ok())
                .unwrap_or_default();
            let mut go = |ui: &mut egui::Ui, to: More| {
                actions.push(Action::More(to));
                ui.close_menu();
            };
            if ui.radio(now.is_empty(), tr("Klasörsüz")).clicked() {
                go(ui, More::Move(word.into(), String::new()));
            }
            for (f, _) in &self.more.folders {
                if ui.radio(now == *f, f).clicked() {
                    go(ui, More::Move(word.into(), f.clone()));
                }
            }
            ui.separator();
            if ui.button(tr("Yeni klasör…")).clicked() {
                go(ui, More::NewFolder(word.into()));
            }
        });
    }

    fn naming_window(&mut self, ctx: &egui::Context) {
        let Some((word, old, mut text)) = self.more.naming.take() else {
            return;
        };
        let renaming = word.is_empty();
        let (title, label) = if renaming {
            (
                tr("Klasörü yeniden adlandır"),
                tr("Klasörün adı (boş = klasör silinir, kelimeler kalır)"),
            )
        } else {
            (plain(tr("Yeni klasör…")), tr("Klasörün adı"))
        };
        let (mut open, mut done, mut cancel) = (true, false, false);
        window(title, [340.0, 110.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                ui.label(label);
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                done = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ok = renaming || !text.trim().is_empty();
                    done |= primary(ui, ok, tr("Tamam"));
                    cancel = ui.button(tr("İptal")).clicked();
                });
            });
        if done {
            if let Some(h) = &self.history {
                let _ = if renaming {
                    h.rename_folder(&old, &text)
                } else {
                    h.set_folder(&word, &text)
                };
            }
            if renaming {
                self.more.folder = text.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            self.refresh_lists();
        } else if open && !cancel {
            self.more.naming = Some((word, old, text));
        }
    }

    // ------------------------------------------------------------ the words of a dictionary

    fn load_words(&mut self) {
        let name = self.more.words.dict.clone();
        let words = if name.is_empty() {
            self.qm.all_headwords()
        } else {
            self.qm
                .dictionary(&name)
                .map(|d| d.words().sorted().to_vec())
                .unwrap_or_default()
        };
        let w = &mut self.more.words;
        w.words = words;
        w.shown = filter_words(&w.words, &w.filter);
        w.status.clear();
    }

    fn load_stats(&mut self) {
        if let Some(index) = self.qm.index.as_ref() {
            let rows = index.list_dictionaries(false).unwrap_or_default();
            self.more.stats.stats = crate::stats::build(&self.data_dir, index, &rows);
        }
    }

    fn stats_window(&mut self, ctx: &egui::Context) {
        use crate::stats::{human, totals};
        if !self.more.stats.open {
            return;
        }
        let mut open = true;
        let mut compact = false;
        window(plain(tr("İstatistikler…")), [760.0, 520.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let w = &self.more.stats;
                let all = &w.stats.dictionaries;
                let words: i64 = all.iter().map(|d| d.words).sum();
                let disk: u64 = all.iter().map(|d| d.files + d.data).sum::<u64>() + w.stats.databases;
                ui.horizontal(|ui| {
                    for (n, what) in [
                        (all.len().to_string(), tr("sözlük")),
                        (super::group(words.max(0) as usize), tr("kelime")),
                        (human(disk), tr("diskte")),
                    ] {
                        ui.label(RichText::new(n).size(22.0).strong());
                        ui.weak(what);
                        ui.add_space(18.0);
                    }
                });
                let line = |by_pair: bool| {
                    totals(&w.stats, by_pair)
                        .iter()
                        .take(8)
                        .map(|(k, n, _)| format!("{} {n}", if k.is_empty() { "—" } else { k }))
                        .collect::<Vec<_>>()
                        .join("   ·   ")
                };
                ui.weak(line(false));
                ui.weak(line(true));
                ui.separator();
                let mut rows: Vec<_> = all.iter().collect();
                rows.sort_by(|a, b| b.words.cmp(&a.words).then_with(|| a.name.cmp(&b.name)));
                let h = (ui.available_height() - 40.0).max(120.0);
                egui_extras::TableBuilder::new(ui)
                    .striped(true)
                    .max_scroll_height(h)
                    .min_scrolled_height(h)
                    .column(egui_extras::Column::remainder().clip(true))
                    .columns(egui_extras::Column::auto().at_least(80.0), 5)
                    .header(20.0, |mut head| {
                        for c in ["Ad", "Biçim", "Diller", "Kelime", "Dosyaları", "dictz verisi"] {
                            head.col(|ui| {
                                ui.strong(tr(c));
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(22.0, rows.len(), |mut row| {
                            let d = rows[row.index()];
                            for t in [
                                visual_ltr(&self.qm.title(&d.name)),
                                d.format.clone(),
                                d.pair.clone(),
                                super::group(d.words.max(0) as usize),
                                human(d.files),
                                human(d.data),
                            ] {
                                row.col(|ui| {
                                    let t = RichText::new(t);
                                    ui.label(if d.on { t } else { t.weak() });
                                });
                            }
                        });
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    compact = ui
                        .button(tr("Boş yerleri diske geri ver"))
                        .on_hover_text(tr(
                            "Silinen sözlüklerden kalan boş yeri dictz'in veritabanlarından çıkarır; hiçbir şey silinmez.",
                        ))
                        .clicked();
                    ui.weak(&w.status);
                });
            });
        self.more.stats.open = open;
        if compact {
            let (freed, _) = crate::stats::compact(&self.data_dir);
            self.more.stats.status = tr_args("{size} boşaltıldı", &[("size", &human(freed))]);
            self.load_stats();
        }
    }

    fn words_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.more.words.open {
            return;
        }
        let mut open = true;
        let mut load = None;
        let names = self.qm.active_names();
        window(plain(tr("Kelime listesi…")), [400.0, 520.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                let w = &mut self.more.words;
                let all = tr("Tüm sözlükler");
                let shown = if w.dict.is_empty() {
                    all.clone()
                } else {
                    self.qm.title(&w.dict)
                };
                egui::ComboBox::from_id_salt("words-dict")
                    .width(ui.available_width() - 8.0)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(w.dict.is_empty(), &all).clicked() {
                            load = Some(String::new());
                        }
                        for n in &names {
                            if ui
                                .selectable_label(w.dict == *n, self.qm.title(n))
                                .clicked()
                            {
                                load = Some(n.clone());
                            }
                        }
                    });
                let r = ui.add(
                    egui::TextEdit::singleline(&mut w.filter)
                        .hint_text(tr("Süz: kelime, app*, /^un.*ly$/"))
                        .desired_width(f32::INFINITY),
                );
                if r.changed() {
                    w.shown = filter_words(&w.words, &w.filter);
                }
                ui.add_space(4.0);
                let row = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height((ui.available_height() - 34.0).max(120.0))
                    .show_rows(ui, row, w.shown.len(), |ui, range| {
                        for i in range {
                            let word = &w.words[w.shown[i] as usize];
                            if ui.selectable_label(false, visual_ltr(word)).clicked() {
                                actions.push(Action::OpenWord(word.clone()));
                                if !w.dict.is_empty() {
                                    actions.push(Action::Jump(w.dict.clone()));
                                }
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.weak(if w.status.is_empty() {
                        tr_args("{n} kelime", &[("n", &w.shown.len())])
                    } else {
                        w.status.clone()
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Dışa aktar…")).clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .set_file_name("dictz-words.txt")
                                .add_filter("Text", &["txt"])
                                .save_file()
                            {
                                let text: String = w
                                    .shown
                                    .iter()
                                    .flat_map(|i| [w.words[*i as usize].as_str(), "\n"])
                                    .collect();
                                w.status = match std::fs::write(&p, text) {
                                    Ok(()) => p.display().to_string(),
                                    Err(e) => e.to_string(),
                                };
                            }
                        }
                    });
                });
            });
        if let Some(n) = load {
            self.more.words.dict = n;
            self.load_words();
        }
        self.more.words.open = open;
        if !open {
            self.more.words = WordsWin::default(); // a million words are not kept for nothing
        }
    }

    // ------------------------------------------------------------ problem report

    fn report_window(&mut self, ctx: &egui::Context) {
        let r = &mut self.more.report;
        if !r.open {
            return;
        }
        let mut open = true;
        let mut sent = false;
        window(plain(tr("Sorun bildir…")), [520.0, 420.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .show(ctx, |ui| {
                ui.label(tr("Ne oldu? Ne olmasını bekliyordun?"));
                ui.add(
                    egui::TextEdit::multiline(&mut r.what)
                        .desired_rows(9)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr("Bu bilgiler de eklenir. Aradığın kelimeler, dosya yolları ve sözlük adları içinde yok."))
                        .small()
                        .weak(),
                );
                ui.add(
                    egui::TextEdit::multiline(&mut r.info)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                let text = format!("{}\n\n---\n{}", r.what.trim(), r.info);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary(ui, true, tr("GitHub'da aç")) {
                        let first: String =
                            r.what.trim().lines().next().unwrap_or("").chars().take(80).collect();
                        let _ = crate::desktop::open_external(&crate::report::issue_url(&first, &text));
                        sent = true;
                    }
                    if ui.button(tr("Kopyala")).clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                });
            });
        r.open = open && !sent;
    }

    // ------------------------------------------------------------ first run

    fn tour_window(&mut self, ctx: &egui::Context) {
        if !self.more.tour.open {
            return;
        }
        let Some(center) = &mut self.center else {
            return;
        };
        if self.more.tour.waiting && !center.is_refreshing() {
            self.more.tour.waiting = false;
            let t = &mut self.more.tour;
            t.found = Some(first_dictionaries(center, &t.languages, &t.own));
        }
        let t = &mut self.more.tour;
        let c = crate::course::load();
        let mut open = true;
        let mut close = false;
        let mut install: Vec<Entry> = Vec::new();
        window(tr("dictz'e hoş geldin"), [600.0, 460.0])
            .open(&mut open)
            .default_pos(ctx.screen_rect().center())
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                let title = |ui: &mut egui::Ui, s: String| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(s).size(22.0).strong());
                    ui.add_space(8.0);
                };
                let Some(found) = &mut t.found else {
                    title(ui, tr("Hangi dillerde kelime arayacaksın?"));
                    let mut wanted = None;
                    egui::Grid::new("tour-langs")
                        .spacing(egui::vec2(8.0, 7.0))
                        .min_col_width(142.0)
                        .show(ui, |ui| {
                            let langs = c.langs.iter().filter(|l| l.0 != current());
                            for (i, (code, name)) in langs.enumerate() {
                                let on = t.languages.contains(code);
                                let text = visual_ltr(name);
                                let size = egui::vec2(142.0, 26.0);
                                let r = if let Some(f) = self
                                    .flags
                                    .get(ui.ctx(), code)
                                    .filter(|_| super::super::langflags::has(code))
                                {
                                    let img = egui::Image::new((f.id(), egui::vec2(20.0, 14.5)));
                                    ui.add_sized(
                                        size,
                                        egui::Button::image_and_text(img, text).selected(on),
                                    )
                                } else {
                                    ui.add_sized(size, egui::Button::new(text).selected(on))
                                };
                                if r.clicked() {
                                    wanted = Some(code.clone());
                                }
                                if i % 4 == 3 {
                                    ui.end_row();
                                }
                            }
                        });
                    if let Some(l) = wanted {
                        if !t.languages.remove(&l) {
                            t.languages.insert(l);
                        }
                    }
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.label(tr("Açıklamalar hangi dilde olsun?"));
                        egui::ComboBox::from_id_salt("tour-own")
                            .selected_text(visual_ltr(c.name(&t.own)))
                            .height(320.0)
                            .show_ui(ui, |ui| {
                                for (code, name) in &c.langs {
                                    ui.selectable_value(
                                        &mut t.own,
                                        code.clone(),
                                        visual_ltr(name),
                                    );
                                }
                            });
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        close = ui.button(tr("Daha sonra")).clicked();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if t.waiting {
                                ui.weak(tr("Sözlük listesi okunuyor…"));
                                ui.spinner();
                            } else if primary(ui, !t.languages.is_empty(), tr("Sözlükleri göster"))
                            {
                                if center.has_entries() {
                                    t.found =
                                        Some(first_dictionaries(center, &t.languages, &t.own));
                                } else {
                                    t.waiting = true;
                                    center.read_all();
                                }
                            }
                        });
                    });
                    return;
                };
                title(ui, tr("Bunlarla başla"));
                let chosen = found.iter().filter(|x| x.1);
                let (n, size) = chosen.fold((0usize, 0u64), |a, x| (a.0 + 1, a.1 + x.0.size));
                if found.is_empty() {
                    ui.label(tr("Bu diller için liste okunamadı ya da sözlük bulunamadı. Sözlükler → Katalog'da daha fazlası var."));
                } else {
                    ui.weak(tr_args(
                        "{n} sözlük, {size}. İnternetsiz çalışır; istediğin zaman kaldırabilirsin.",
                        &[("n", &n), ("size", &human_size(size))],
                    ));
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (e, on) in found.iter_mut() {
                            ui.horizontal(|ui| {
                                ui.checkbox(on, "");
                                ui.vertical(|ui| {
                                    ui.strong(visual_ltr(&e.name));
                                    let lic = if e.license.is_empty() { "?" } else { &e.license };
                                    ui.weak(format!(
                                        "{}  ·  {}  ·  {lic}",
                                        pair_text(e),
                                        human_size(e.size)
                                    ));
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });
                ui.add_space(14.0);
                let mut back = false;
                ui.horizontal(|ui| {
                    back = ui.button(tr("Geri")).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary(ui, n > 0, tr("Kur")) {
                            install = found.iter().filter(|x| x.1).map(|x| x.0.clone()).collect();
                        }
                    });
                });
                if back {
                    t.found = None;
                }
            });
        t.open = open && !close && install.is_empty();
        if !install.is_empty() {
            center.install_all(install);
            self.open_center(ctx, super::super::center::TAB_DOWNLOADS);
        }
    }

    pub(super) fn more_windows(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        self.words_window(ctx, actions);
        self.stats_window(ctx);
        self.report_window(ctx);
        self.tour_window(ctx);
        self.naming_window(ctx);
    }
}

fn first_dictionaries(
    center: &super::super::center::CenterWindow,
    languages: &BTreeSet<String>,
    own: &str,
) -> Vec<(Entry, bool)> {
    let languages: Vec<String> = languages.iter().cloned().collect();
    starter(center.entries(), &languages, own)
        .into_iter()
        .filter(|e| !center.is_installed(&e.id))
        .map(|e| (e, true))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::filter_words;

    #[test]
    fn the_word_filter() {
        let w = ["Apple", "apples", "pear", "unruly"].map(String::from);
        assert_eq!(filter_words(&w, ""), [0, 1, 2, 3]);
        assert_eq!(filter_words(&w, "PLE"), [0, 1]);
        assert_eq!(filter_words(&w, "app*"), [0, 1]);
        assert_eq!(filter_words(&w, "?ear"), [2]);
        assert_eq!(filter_words(&w, "/^un.*ly$/"), [3]);
        assert!(filter_words(&w, "/(/").is_empty());
    }
}
