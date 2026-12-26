//! Preferences window — built from the shared settings schema, the same
//! pages and settings as the Python edition's dialog.

use crate::i18n::{tr, tr_args};
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;

use crate::settings::{Kind, Preferences, Setting, SCHEMA, SECTIONS};
use crate::shortcuts;

/// Buttons on the "Gelişmiş" page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advanced {
    /// Open the data folder.
    OpenData,
    /// Rebuild every index.
    Reindex,
    /// Look for a new version.
    CheckUpdates,
    /// Delete the lookup history.
    ClearHistory,
    /// Delete all favorites.
    ClearFavorites,
    /// Save settings to a file.
    Export,
    /// Load settings from a file.
    Import,
    /// Scan the dictionary folders now (with the draft's folders).
    Rescan,
}

/// Pages shown in the Dictionaries window (Sözlükler → Ayarlar) instead.
pub const PAGES_IN_DICTIONARIES_WINDOW: &[&str] = &["dictionaries", "center"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Section(usize),
    Shortcuts,
    Advanced,
}

/// What the window asks the app to do.
pub enum Event {
    /// Apply the draft (window stays open).
    Apply,
    /// Apply the draft and close.
    Ok,
    /// Close without applying.
    Cancel,
    /// A button on the advanced page.
    Action(Advanced),
    /// A button of Read aloud's voice table (0.3.8).
    Voice(VoiceAct),
}

/// What Read aloud's voice table asks for.
pub enum VoiceAct {
    Download(String),
    Remove(String),
    /// Read the language's sample with the voice: (lang, voice).
    Try(String, String),
    OpenFolder,
}

/// Open preferences window.
/// The width help texts are wrapped at.
const HELP_WIDTH: f32 = 380.0;

pub struct PrefsWindow {
    /// Edited copy.
    pub draft: Preferences,
    page: usize,
    filter: String,
    pending: Vec<Event>,
    /// The shortcut whose keys are being recorded (0.3.6).
    capture: Option<String>,
    /// The word the online sources are tried with, and their answers (0.4.5).
    try_word: String,
    tried: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

/// Settings without their own row: `dictionaries.flat_folders` is the
/// "subfolders" box of the dictionary folder list.
pub const HIDDEN_KEYS: &[&str] = &[
    "dictionaries.flat_folders",
    "hotkeys.app_shortcuts",
    "voice.voices",
];

/// List settings that are folders (the others are text, one item a line).
const FOLDER_LISTS: &[&str] = &["morphology.folders", "sources.sound_dirs"];

const PAGE_SHORTCUTS: &str = "Kısayollar";
const PAGE_ADVANCED: &str = "Gelişmiş";

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// `#rrggbb` → color.
pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn differs(a: Option<&Value>, b: &Value) -> bool {
    match (a, b) {
        (Some(Value::Number(x)), Value::Number(y)) => x.as_f64() != y.as_f64(),
        (Some(x), y) => x != y,
        (None, _) => true,
    }
}

impl PrefsWindow {
    /// Open on `prefs` (a copy is edited).
    pub fn new(prefs: &Preferences) -> Self {
        Self {
            draft: prefs.clone(),
            page: 0,
            filter: String::new(),
            pending: Vec::new(),
            capture: None,
            try_word: "water".into(),
            tried: Default::default(),
        }
    }

    fn pages() -> Vec<(&'static str, Page)> {
        let mut v = Vec::new();
        for (i, (sec, title)) in SECTIONS.iter().enumerate() {
            if PAGES_IN_DICTIONARIES_WINDOW.contains(sec) || *sec == "hotkeys" {
                continue; // edited in Sözlükler → Ayarlar / on the Kısayollar page
            }
            v.push((*title, Page::Section(i)));
        }
        v.push((PAGE_SHORTCUTS, Page::Shortcuts));
        v.push((PAGE_ADVANCED, Page::Advanced));
        v
    }

    /// Draw; returns the requested events.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool) -> Vec<Event> {
        let mut events = Vec::new();
        // never wider than the window it opens in (0.2.5: on a 1200 px window
        // the buttons on the right were cut off); Esc = Cancel
        let room = (ctx.screen_rect().width() - 24.0).max(320.0);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !ctx.wants_keyboard_input()
            && self.capture.is_none()
        {
            events.push(Event::Cancel);
        }
        egui::Window::new(tr("Tercihler"))
            .open(open)
            .collapsible(false)
            .default_size([860.0_f32.min(room), 560.0])
            .min_width(640.0_f32.min(room))
            .max_width(room)
            .constrain(true)
            .resizable([true, false])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("🔍");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text(tr("Ayarlarda ara…"))
                            .desired_width(260.0),
                    );
                    if !self.filter.is_empty() && ui.small_button("✕").clicked() {
                        self.filter.clear();
                    }
                });
                ui.separator();
                let body_h = (ui.ctx().screen_rect().height() - 250.0).clamp(200.0, 480.0);
                let w = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(w, body_h),
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.set_max_height(body_h);
                        // page list
                        ui.vertical(|ui| {
                            ui.set_width(170.0);
                            ui.set_min_height(body_h);
                            for (i, (title, _)) in Self::pages().iter().enumerate() {
                                let sel = self.page == i && self.filter.is_empty();
                                if ui.selectable_label(sel, tr(title)).clicked() {
                                    self.page = i;
                                    self.filter.clear();
                                }
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("prefs-page")
                                .max_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if self.filter.trim().is_empty() {
                                        self.page_body(ui, &mut events);
                                    } else {
                                        self.search_body(ui);
                                    }
                                });
                        });
                    },
                );
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Tümünü varsayılana döndür")).clicked() {
                        let _ = self.draft.reset(None);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("İptal")).clicked() {
                            events.push(Event::Cancel);
                        }
                        if ui.button(tr("Tamam")).clicked() {
                            events.push(Event::Ok);
                        }
                        if ui.button(tr("Uygula")).clicked() {
                            events.push(Event::Apply);
                        }
                    });
                });
            });
        events.append(&mut self.pending);
        events
    }

    fn page_body(&mut self, ui: &mut egui::Ui, events: &mut Vec<Event>) {
        let pages = Self::pages();
        let (_, page) = pages[self.page.min(pages.len() - 1)];
        if page == Page::Shortcuts {
            self.shortcuts_page(ui);
            return;
        }
        if page == Page::Advanced {
            ui.heading(tr(PAGE_ADVANCED));
            ui.add_space(6.0);
            let buttons: [(&str, &str, Advanced); 7] = [
                (
                    &tr("Veri klasörünü aç"),
                    &tr("Ayarlar, indeks ve geçmiş veritabanının bulunduğu klasör."),
                    Advanced::OpenData,
                ),
                (
                    &tr("Tüm indeksleri yeniden oluştur"),
                    &tr("Öneriler eksik veya hatalıysa."),
                    Advanced::Reindex,
                ),
                (
                    &tr("Güncellemeleri denetle"),
                    &tr("crates.io'daki en yeni sürümü sorar."),
                    Advanced::CheckUpdates,
                ),
                (&tr("Arama geçmişini temizle"), "", Advanced::ClearHistory),
                (&tr("Favorileri temizle"), "", Advanced::ClearFavorites),
                (
                    &tr("Ayarları dışa aktar…"),
                    &tr("settings.json biçiminde; Python sürümü de okur."),
                    Advanced::Export,
                ),
                (&tr("Ayarları içe aktar…"), "", Advanced::Import),
            ];
            egui::Grid::new("advanced")
                .spacing([16.0, 10.0])
                .show(ui, |ui| {
                    for (label, help, a) in buttons {
                        if ui.button(label).clicked() {
                            events.push(Event::Action(a));
                        }
                        ui.weak(help);
                        ui.end_row();
                    }
                });
            ui.add_space(12.0);
            ui.weak(format!(
                "{} {}",
                tr("Ayar dosyası:"),
                self.draft
                    .path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
            return;
        }
        let Page::Section(i) = page else { return };
        let (sec, sec_title) = SECTIONS[i];
        ui.horizontal(|ui| {
            ui.heading(tr(sec_title));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr("Bu sayfayı sıfırla")).clicked() {
                    for s in SCHEMA
                        .iter()
                        .filter(|s| s.key.split('.').next() == Some(sec))
                    {
                        let _ = self.draft.reset(Some(s.key));
                    }
                }
            });
        });
        ui.add_space(6.0);
        let items: Vec<&Setting> = SCHEMA
            .iter()
            .filter(|s| s.key.split('.').next() == Some(sec))
            .filter(|s| !HIDDEN_KEYS.contains(&s.key))
            .collect();
        if sec == "sources" {
            self.sources_tools(ui);
        }
        self.grid(ui, sec, &items);
        if sec == "voice" {
            self.voice_table(ui, events);
        }
    }

    /// Every language with its voice: choose, download or remove, ▶ to hear it (0.3.8).
    fn voice_table(&mut self, ui: &mut egui::Ui, events: &mut Vec<Event>) {
        use crate::voices;
        ui.add_space(10.0);
        ui.heading(tr("Diller ve sesler"));
        if !voices::available() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("Bu dictz derlemesinde yapay zekâ sesi yok."),
            );
        }
        let folder = voices::folder(
            &self.draft.str("voice.folder"),
            &crate::paths::user_data_dir(),
        );
        let have = voices::installed_voices(&folder);
        ui.weak(if have.is_empty() {
            tr("Henüz ses indirilmedi. Bir dilin ▶ düğmesi sesini indirip okur.")
        } else {
            tr_args(
                "{n} ses indirildi · {size} · {folder}",
                &[
                    ("n", &have.len().to_string()),
                    ("size", &voices::megabytes(voices::size_on_disk(&folder))),
                    ("folder", &folder.display().to_string()),
                ],
            )
        });
        ui.add_space(6.0);
        let mut langs = voices::languages();
        langs.sort_by_key(|l| voices::language_name(l).to_lowercase());
        let lines = self.draft.list("voice.voices");
        let green = Color32::from_rgb(0x2e, 0x9d, 0x5b);
        egui::Grid::new("voice-table")
            .num_columns(4)
            .spacing([12.0, 6.0])
            .striped(true)
            .show(ui, |ui| {
                ui.strong(tr("Dil"));
                ui.strong(tr("Ses"));
                ui.strong(tr("Durum"));
                ui.label("");
                ui.end_row();
                for lang in &langs {
                    let key = voices::chosen(&lines, lang);
                    ui.label(format!("{}  ·  {}", voices::language_name(lang), lang));
                    let mut pick = key.clone();
                    let label = |k: &str| {
                        if k == "off" {
                            tr("Okuma (kapalı)")
                        } else if voices::is_system(k) {
                            tr("Bilgisayarın kendi sesi")
                        } else {
                            voices::describe(k)
                        }
                    };
                    egui::ComboBox::from_id_salt(("voice", lang.as_str()))
                        .width(300.0)
                        .selected_text(label(&key))
                        .show_ui(ui, |ui| {
                            for k in voices::voices_for(lang) {
                                ui.selectable_value(&mut pick, k.clone(), label(&k));
                            }
                            ui.selectable_value(&mut pick, "off".to_string(), label("off"));
                        });
                    if pick != key {
                        let new = voices::set_choice(&lines, lang, &pick);
                        let _ = self.draft.set("voice.voices", serde_json::json!(new));
                    }
                    let off = key == "off";
                    let busy = !off && super::voice::downloading(&key);
                    let installed = !off && voices::installed(&key, &folder);
                    let own = voices::is_system(&key);
                    if off || (own && installed) {
                        ui.label("—");
                    } else if busy {
                        ui.label(tr("İndiriliyor…"));
                    } else if installed {
                        ui.colored_label(green, format!("✓ {}", tr("İndirildi")));
                    } else if own {
                        ui.weak(tr("Bu bilgisayarda yok"));
                    } else {
                        ui.weak(voices::megabytes(voices::voice_bytes(&key)));
                    }
                    ui.horizontal(|ui| {
                        let can = !off && !busy && voices::available();
                        let text = if installed { tr("Sil") } else { tr("İndir") };
                        if ui
                            .add_enabled(can && !own, egui::Button::new(text))
                            .clicked()
                        {
                            events.push(Event::Voice(if installed {
                                VoiceAct::Remove(key.clone())
                            } else {
                                VoiceAct::Download(key.clone())
                            }));
                        }
                        if ui
                            .add_enabled(can, egui::Button::new("▶"))
                            .on_hover_text(tr("Dinle"))
                            .clicked()
                        {
                            events.push(Event::Voice(VoiceAct::Try(lang.clone(), key.clone())));
                        }
                    });
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.weak(tr(
            "Sesler: Piper (OHF-Voice/piper1-gpl), sherpa-onnx ile; her sesin lisansı klasöründeki MODEL_CARD dosyasında.",
        ));
        if ui.button(tr("Ses klasörünü aç")).clicked() {
            events.push(Event::Voice(VoiceAct::OpenFolder));
        }
    }

    fn search_body(&mut self, ui: &mut egui::Ui) {
        let q = self.filter.trim().to_lowercase();
        let mut any = false;
        for (sec, title) in SECTIONS {
            if PAGES_IN_DICTIONARIES_WINDOW.contains(sec) {
                continue; // in the Dictionaries window
            }
            let items: Vec<&Setting> = SCHEMA
                .iter()
                .filter(|s| s.key.split('.').next() == Some(*sec))
                .filter(|s| !HIDDEN_KEYS.contains(&s.key))
                .filter(|s| {
                    s.label.to_lowercase().contains(&q)
                        || s.key.to_lowercase().contains(&q)
                        || s.help.to_lowercase().contains(&q)
                        || tr(s.label).to_lowercase().contains(&q)
                        || tr(s.help).to_lowercase().contains(&q)
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            any = true;
            ui.label(RichText::new(tr(title)).strong());
            self.grid(ui, &format!("search-{}", sec), &items);
            ui.add_space(8.0);
        }
        if !any {
            ui.weak(tr("Eşleşen ayar yok."));
        }
    }

    /// Some pages as one form (the Dictionaries window's "Ayarlar" tab):
    /// a heading and the rows of each section, without the `skip` keys.
    pub fn form(&mut self, ui: &mut egui::Ui, sections: &[&str], skip: &[&str]) {
        for (sec, title) in SECTIONS {
            if !sections.contains(sec) {
                continue;
            }
            ui.label(RichText::new(tr(title)).strong().size(15.0));
            let items: Vec<&Setting> = SCHEMA
                .iter()
                .filter(|s| s.key.split('.').next() == Some(*sec))
                .filter(|s| !HIDDEN_KEYS.contains(&s.key) && !skip.contains(&s.key))
                .collect();
            self.grid(ui, &format!("form-{}", sec), &items);
            ui.add_space(10.0);
        }
    }

    /// Reset the rows of `sections` (but `skip`).
    pub fn reset_sections(&mut self, sections: &[&str], skip: &[&str]) {
        for s in SCHEMA.iter().filter(|s| {
            sections.contains(&s.key.split('.').next().unwrap_or("")) && !skip.contains(&s.key)
        }) {
            let _ = self.draft.reset(Some(s.key));
        }
    }

    /// True while a shortcut's new keys are being recorded.
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Events asked by an embedded editor (e.g. "Şimdi tara").
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.pending)
    }

    /// Above the online sources (0.4.5): Wikipedia and Wiktionary with one
    /// click, and "do they all answer?".
    fn sources_tools(&mut self, ui: &mut egui::Ui) {
        use crate::sources;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr("Wikipedia ve Vikisözlük'ü ekle"))
                .on_hover_text(tr("Arayüzün dili ve İngilizce için"))
                .clicked()
            {
                let langs = [crate::i18n::current().to_string(), "en".to_string()];
                let new = sources::with_wikis(&self.draft.list("sources.wikipedia"), &langs);
                self.set("sources.wikipedia", Value::from(new));
            }
            ui.add(egui::TextEdit::singleline(&mut self.try_word).desired_width(120.0));
            if ui.button(tr("Kaynakları dene")).clicked() {
                let all = sources::configured(&sources::Settings::from_prefs(&self.draft));
                let timeout = self.draft.int("sources.timeout").max(1) as u64;
                let word = match self.try_word.trim() {
                    "" => "water".to_string(),
                    w => w.to_string(),
                };
                let lines = if all.is_empty() {
                    vec![tr("Henüz çevrimiçi kaynak yok.")]
                } else {
                    all.iter().map(|s| format!("… {}", s.name)).collect()
                };
                // an answer to an older question changes nothing
                self.tried = std::sync::Arc::new(std::sync::Mutex::new(lines));
                for (i, s) in all.into_iter().enumerate() {
                    let (to, word, ctx) = (self.tried.clone(), word.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let ok = !sources::fetch(&s, &word, timeout).is_empty();
                        let line = if ok {
                            format!("✓ {}", s.name)
                        } else {
                            format!("✗ {} — {}", s.name, tr("yanıt yok"))
                        };
                        if let Ok(mut v) = to.lock() {
                            v[i] = line;
                        }
                        ctx.request_repaint();
                    });
                }
            }
        });
        if let Ok(v) = self.tried.lock() {
            for line in v.iter() {
                ui.label(line);
            }
        }
        ui.add_space(8.0);
    }

    fn grid(&mut self, ui: &mut egui::Ui, id: &str, items: &[&Setting]) {
        egui::Grid::new(("prefs-grid", id))
            .num_columns(3)
            .spacing([14.0, 8.0])
            .striped(true)
            .show(ui, |ui| {
                for s in items {
                    let r = ui.label(tr(s.label));
                    if !s.help.is_empty() {
                        r.on_hover_text(tr(s.help));
                    }
                    ui.horizontal(|ui| self.editor(ui, s));
                    let changed = differs(self.draft.get(s.key), &s.default.value());
                    if ui
                        .add_enabled(changed, egui::Button::new("↺").small())
                        .on_hover_text(tr("Varsayılana döndür"))
                        .clicked()
                    {
                        let _ = self.draft.reset(Some(s.key));
                        if s.key == "dictionaries.folders" {
                            let _ = self.draft.reset(Some("dictionaries.flat_folders"));
                        }
                    }
                    ui.end_row();
                    if s.key == "audio.player" {
                        ui.label("");
                        ui.vertical(|ui| player_install(ui, &self.draft.str("audio.command")));
                        ui.label("");
                        ui.end_row();
                    }
                }
            });
    }

    fn set(&mut self, key: &str, v: Value) {
        let _ = self.draft.set(key, v);
    }

    fn editor(&mut self, ui: &mut egui::Ui, s: &Setting) {
        let help_suffix = |ui: &mut egui::Ui| {
            if !s.help.is_empty() && s.help.chars().count() <= 24 {
                ui.weak(tr(s.help));
            }
        };
        if s.key == "dictionaries.folders" {
            self.folder_sources(ui);
            return;
        }
        match s.kind {
            Kind::Bool => {
                let mut v = self.draft.bool(s.key);
                if ui.checkbox(&mut v, "").changed() {
                    self.set(s.key, Value::Bool(v));
                }
                if s.help.chars().count() > 24 {
                    // wrapped at a reading width: one long line made the
                    // window wider than a small screen (OK / Apply cut off)
                    ui.allocate_ui(egui::vec2(HELP_WIDTH, 0.0), |ui| {
                        ui.add(egui::Label::new(RichText::new(tr(s.help)).weak()).wrap());
                    });
                }
            }
            Kind::Int => {
                let mut v = self.draft.int(s.key);
                let lo = s.min.unwrap_or(i64::MIN as f64) as i64;
                let hi = s.max.unwrap_or(i64::MAX as f64) as i64;
                if ui
                    .add(egui::DragValue::new(&mut v).range(lo..=hi))
                    .changed()
                {
                    self.set(s.key, Value::from(v));
                }
                help_suffix(ui);
            }
            Kind::Float => {
                let mut v = self.draft.float(s.key);
                let lo = s.min.unwrap_or(f64::MIN);
                let hi = s.max.unwrap_or(f64::MAX);
                let speed = if hi - lo > 20.0 { 0.5 } else { 0.01 };
                if ui
                    .add(
                        egui::DragValue::new(&mut v)
                            .range(lo..=hi)
                            .speed(speed)
                            .max_decimals(2),
                    )
                    .changed()
                {
                    self.set(s.key, Value::from((v * 100.0).round() / 100.0));
                }
                help_suffix(ui);
            }
            Kind::Str => {
                let mut v = self.draft.str(s.key);
                let font = s.key.ends_with("font_family");
                let hint = if font {
                    tr("varsayılan")
                } else {
                    String::new()
                };
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut v)
                            .hint_text(hint)
                            .desired_width(240.0),
                    )
                    .changed()
                {
                    self.set(s.key, Value::from(v));
                }
                if font && ui.button(tr("Dosya…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter(tr("Yazı tipi"), &["ttf", "otf", "ttc"])
                        .pick_file()
                    {
                        self.set(s.key, Value::from(p.display().to_string()));
                    }
                }
            }
            Kind::Choice => {
                let cur = self.draft.str(s.key);
                let label = s
                    .choices
                    .iter()
                    .find(|c| c.0 == cur)
                    .map(|c| tr(c.1))
                    .unwrap_or_default();
                let mut picked = None;
                // the sound players that are not installed are marked
                let missing = |v: &str| {
                    s.key == "audio.player"
                        && crate::audioplay::EXTERNAL.contains(&v)
                        && crate::audioplay::find_program(v).is_none()
                };
                egui::ComboBox::from_id_salt(("choice", s.key))
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (v, l) in s.choices {
                            let text = if missing(v) {
                                format!("{}  ({})", tr(l), tr("kurulu değil"))
                            } else {
                                tr(l)
                            };
                            if ui.selectable_label(*v == cur, text).clicked() {
                                picked = Some(*v);
                            }
                        }
                    });
                if let Some(v) = picked {
                    self.set(s.key, Value::from(v));
                }
            }
            Kind::Color => {
                let cur = self.draft.str(s.key);
                let mut c = parse_hex(&cur).unwrap_or(Color32::GRAY);
                if egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut c,
                    egui::color_picker::Alpha::Opaque,
                )
                .changed()
                {
                    self.set(s.key, Value::from(hex(c)));
                }
                let mut t = cur.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut t).desired_width(80.0))
                    .changed()
                    && (parse_hex(&t).is_some() || (t.is_empty() && s.default.is_empty_text()))
                {
                    self.set(s.key, Value::from(t));
                }
                if cur.is_empty() {
                    ui.weak(tr("Temanın rengi"));
                }
            }
            Kind::List => {
                let mut items = self.draft.list(s.key);
                let mut changed = false;
                ui.vertical(|ui| {
                    let mut remove = None;
                    for (i, it) in items.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::TextEdit::singleline(it).desired_width(300.0))
                                .changed()
                            {
                                changed = true;
                            }
                            if ui.small_button("✕").on_hover_text(tr("Kaldır")).clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        items.remove(i);
                        changed = true;
                    }
                    let folders = FOLDER_LISTS.contains(&s.key) || s.key.ends_with("folders");
                    if items.is_empty() {
                        ui.weak(if folders {
                            tr("(klasör yok)")
                        } else {
                            tr("boş")
                        });
                    }
                    if !s.help.is_empty() {
                        ui.allocate_ui(egui::vec2(HELP_WIDTH, 0.0), |ui| {
                            ui.add(egui::Label::new(RichText::new(tr(s.help)).weak()).wrap());
                        });
                    }
                    ui.horizontal(|ui| {
                        if folders
                            && ui
                                .button(tr("Klasör ekle…"))
                                .on_hover_text(tr(s.help))
                                .clicked()
                        {
                            if let Some(p) = rfd::FileDialog::new()
                                .set_title(tr("Sözlük klasörü"))
                                .pick_folder()
                            {
                                items.push(p.display().to_string());
                                changed = true;
                            }
                        }
                        if ui.button(tr("Satır ekle")).clicked() {
                            items.push(String::new());
                            changed = true;
                        }
                    });
                });
                if changed {
                    self.set(
                        s.key,
                        Value::Array(items.into_iter().map(Value::from).collect()),
                    );
                }
            }
        }
    }
}

impl PrefsWindow {
    /// Global hotkeys and Ctrl+C+C, then every window shortcut, each
    /// changeable (0.3.6): click the keys, press the new ones.
    fn shortcuts_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr(PAGE_SHORTCUTS));
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Genel kısayollar")).strong());
        let items: Vec<&Setting> = SCHEMA
            .iter()
            .filter(|s| s.key.starts_with("hotkeys.") && !HIDDEN_KEYS.contains(&s.key))
            .collect();
        self.grid(ui, "hotkeys", &items);
        ui.add_space(12.0);
        ui.label(RichText::new(tr("Pencere kısayolları")).strong());
        ui.weak(tr("Kısayola tıklayıp yeni tuşlara basın (Esc vazgeçer); ↺ varsayılana döndürür, ✕ kapatır."));
        ui.add_space(4.0);
        let mut keys = shortcuts::effective(&self.draft.list("hotkeys.app_shortcuts"));
        // the keys pressed while recording
        if let Some(id) = self.capture.clone() {
            let got = ui.ctx().input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, mods)) = got {
                if key == egui::Key::Escape && !mods.any() {
                    self.capture = None;
                } else if let Some(slot) = keys.iter_mut().find(|(i, _)| *i == id) {
                    slot.1 = super::keys::text_of(mods, key);
                    self.capture = None;
                    let lines = shortcuts::to_lines(&keys);
                    self.set(
                        "hotkeys.app_shortcuts",
                        Value::Array(lines.into_iter().map(Value::from).collect()),
                    );
                }
            }
        }
        let mut change: Option<(String, String)> = None;
        egui::Grid::new("shortcut-editor")
            .num_columns(4)
            .striped(true)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                for ((id, k), (_, default, desc)) in keys.iter().zip(shortcuts::ACTIONS) {
                    ui.label(tr(desc));
                    let recording = self.capture.as_deref() == Some(id.as_str());
                    let text = if recording {
                        tr("tuşlara basın…")
                    } else if k.is_empty() {
                        "—".to_string()
                    } else {
                        k.clone()
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(text).monospace())
                                .min_size(egui::vec2(150.0, 0.0)),
                        )
                        .on_hover_text(format!("{} {default}", tr("Varsayılan:")))
                        .clicked()
                    {
                        self.capture = Some(id.clone());
                    }
                    if ui
                        .add_enabled(k != default, egui::Button::new("↺").small())
                        .on_hover_text(tr("Varsayılana döndür"))
                        .clicked()
                    {
                        change = Some((id.clone(), default.to_string()));
                    }
                    if ui
                        .add_enabled(!k.is_empty(), egui::Button::new("✕").small())
                        .on_hover_text(tr("Kapat"))
                        .clicked()
                    {
                        change = Some((id.clone(), String::new()));
                    }
                    ui.end_row();
                }
            });
        if let Some((id, v)) = change {
            if let Some(slot) = keys.iter_mut().find(|(i, _)| *i == id) {
                slot.1 = v;
            }
            let lines = shortcuts::to_lines(&keys);
            self.set(
                "hotkeys.app_shortcuts",
                Value::Array(lines.into_iter().map(Value::from).collect()),
            );
        }
        let clash = shortcuts::conflicts(&keys);
        if !clash.is_empty() {
            let names = |ids: &[String]| {
                ids.iter()
                    .filter_map(|i| shortcuts::ACTIONS.iter().find(|a| a.0 == i))
                    .map(|a| tr(a.2))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let text = clash
                .iter()
                .map(|(k, ids)| format!("{k}: {}", names(ids)))
                .collect::<Vec<_>>()
                .join("; ");
            ui.colored_label(
                Color32::from_rgb(0xd9, 0x77, 0x06),
                format!("{} {text}", tr("Aynı kısayol birden çok işlemde:")),
            );
        }
        ui.add_space(6.0);
        for (k, d) in shortcuts::FIXED {
            ui.horizontal(|ui| {
                ui.monospace(*k);
                ui.weak(tr(d));
            });
        }
    }

    /// The dictionary folders, each with its own "subfolders" box (like
    /// GoldenDict's Sources → Files).
    pub fn folder_sources(&mut self, ui: &mut egui::Ui) {
        let mut items = crate::query::folder_sources(&self.draft);
        let mut changed = false;
        ui.vertical(|ui| {
            let mut remove = None;
            egui::Grid::new("folder-sources")
                .num_columns(3)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    if !items.is_empty() {
                        ui.strong(tr("Klasör"));
                        ui.strong(tr("Alt klasörler"));
                        ui.label("");
                        ui.end_row();
                    }
                    for (i, (f, rec)) in items.iter_mut().enumerate() {
                        ui.label(f.as_str()).on_hover_text(f.as_str());
                        if ui.checkbox(rec, "").changed() {
                            changed = true;
                        }
                        if ui.small_button("✕").on_hover_text(tr("Kaldır")).clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = remove {
                items.remove(i);
                changed = true;
            }
            if items.is_empty() {
                ui.weak(tr("(klasör yok)"));
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Klasör ekle…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title(tr("Sözlük klasörü"))
                        .pick_folder()
                    {
                        let p = crate::registry::norm_path(&p);
                        if !items.iter().any(|(f, _)| *f == p) {
                            items.push((p, self.draft.bool("dictionaries.recursive")));
                            changed = true;
                        }
                    }
                }
                if ui.button(tr("Şimdi tara")).clicked() {
                    self.pending.push(Event::Action(Advanced::Rescan));
                }
            });
        });
        if changed {
            crate::query::set_folder_sources(&mut self.draft, &items);
        }
    }
}

/// An install that runs or ran: player → (running, last message).
static INSTALLS: std::sync::Mutex<Vec<(String, bool, String)>> = std::sync::Mutex::new(Vec::new());

fn install_state(player: &str) -> Option<(bool, String)> {
    INSTALLS
        .lock()
        .ok()?
        .iter()
        .find(|i| i.0 == player)
        .map(|i| (i.1, i.2.clone()))
}

fn set_install_state(player: &str, running: bool, msg: String) {
    if let Ok(mut v) = INSTALLS.lock() {
        v.retain(|i| i.0 != player);
        v.push((player.to_string(), running, msg));
    }
}

/// Run `cmd` (the system's installer) without blocking the window.
fn start_install(player: &str, cmd: Vec<String>, ctx: egui::Context) {
    let player = player.to_string();
    set_install_state(&player, true, String::new());
    std::thread::spawn(move || {
        let mut c = std::process::Command::new(&cmd[0]);
        c.args(&cmd[1..]).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let label = tr(crate::audioplay::label(&player));
        let msg = match c.output() {
            Ok(o) if o.status.success() && crate::audioplay::find_program(&player).is_some() => {
                tr_args("{player} kuruldu", &[("player", &label)])
            }
            Ok(o) => {
                let text = String::from_utf8_lossy(if o.stderr.is_empty() {
                    &o.stdout
                } else {
                    &o.stderr
                })
                .lines()
                .last()
                .unwrap_or("")
                .to_string();
                format!(
                    "{} ({text}) — {}",
                    tr_args("{player} kurulamadı", &[("player", &label)]),
                    cmd.join(" ")
                )
            }
            Err(e) => format!(
                "{} ({e}) — {}",
                tr_args("{player} kurulamadı", &[("player", &label)]),
                cmd.join(" ")
            ),
        };
        set_install_state(&player, false, msg);
        ctx.request_repaint();
    });
}

/// Tercihler → Ses: which player Otomatik uses now, and an install button
/// for every player that is not installed (pkexec + the distribution's
/// package manager, winget, brew). Same row as the Python edition.
fn player_install(ui: &mut egui::Ui, command: &str) {
    use crate::audioplay;
    let now = audioplay::resolve(
        "auto",
        cfg!(feature = "audio"),
        command,
        audioplay::prefers_external(),
    );
    ui.weak(tr_args(
        "Otomatik şu an: {player}",
        &[("player", &tr(audioplay::label(&now)))],
    ));
    let mut notes = Vec::new();
    ui.horizontal_wrapped(|ui| {
        for p in audioplay::EXTERNAL {
            let state = install_state(p);
            if let Some((false, msg)) = &state {
                if !msg.is_empty() {
                    notes.push(msg.clone());
                }
            }
            if audioplay::find_program(p).is_some() {
                continue;
            }
            let cmd = audioplay::install_for(p);
            if cmd.is_empty() {
                continue;
            }
            let label = tr(audioplay::label(p));
            if matches!(state, Some((true, _))) {
                ui.add_enabled(
                    false,
                    egui::Button::new(tr_args("{player} kuruluyor…", &[("player", &label)])),
                );
                ui.spinner();
                continue;
            }
            let text = cmd.join(" ");
            let b = ui.button(tr_args("{player} kur", &[("player", &label)]));
            if cmd[0] == "sudo" {
                // the password needs a terminal: copy the command
                if b.on_hover_text(format!("{} {text}", tr("Terminalde çalıştırın:")))
                    .clicked()
                {
                    ui.ctx().copy_text(text.clone());
                    set_install_state(
                        p,
                        false,
                        format!("{} {text}", tr("Komut kopyalandı; terminalde çalıştırın:")),
                    );
                }
            } else if b.on_hover_text(&text).clicked() {
                start_install(p, cmd, ui.ctx().clone());
            }
        }
    });
    for n in notes {
        ui.add(egui::Label::new(egui::RichText::new(n).weak()).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(
            parse_hex("#2563eb"),
            Some(Color32::from_rgb(0x25, 0x63, 0xeb))
        );
        assert_eq!(hex(Color32::from_rgb(1, 2, 255)), "#0102ff");
        assert!(parse_hex("red").is_none());
    }
}
