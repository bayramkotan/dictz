//! Main window — the same layout, menus, shortcuts and features as the
//! Python edition's Qt window.

use crate::i18n::{self, tr, tr_args};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontFamily, Key, RichText};
use serde_json::Value;

use crate::history::HistoryStore;
use crate::html::{self, Line};
use crate::index::IndexStore;
use crate::media::{media_kind, MediaKind};
use crate::paths::{HISTORY_DB, INDEX_DB};
use crate::query::{
    add_folder_source, folder_sources, is_dictionary_file, scan_folder, scan_sources, QueryManager,
    Suggestion,
};
use crate::settings::{state_defaults, Preferences};
use crate::{DictionaryEntry, VERSION};

use super::prefs_window::{self, Advanced, PrefsWindow};
use super::render::{self, Click, MediaSource};
use super::services::{Event as SvcEvent, Services, TrayAction};
use super::themes;
use super::uiicons;
use super::window::MainWindow;
use super::{audio, fonts, system, voice};
use crate::scantext::{clean_scan_text, DoubleCopy};

mod extras;
mod keyboard;
mod learn;
mod more;
mod tools;
use more::More;
use tools::Tool;

const NEW_TAB: &str = "Yeni sekme";

struct Article {
    headword: String,
    definition: String,
    lines: Vec<Line>,
}

struct Group {
    dict: String,
    articles: Vec<Article>,
}

enum Content {
    Welcome,
    Articles(Vec<Group>),
    NotFound {
        query: String,
        suggestions: Vec<(String, f64)>,
    },
}

struct Tab {
    word: String,
    content: Content,
    generation: u64,
    /// The group it was searched in (0.4.4); None = not known yet.
    group: Option<String>,
}

impl Tab {
    fn welcome() -> Self {
        Self {
            word: String::new(),
            content: Content::Welcome,
            generation: 0,
            group: None,
        }
    }
    fn title(&self, max: usize) -> String {
        if self.word.is_empty() {
            tr(NEW_TAB)
        } else if matches!(self.content, Content::NotFound { .. }) {
            format!("{} ✗", truncate(&self.word, max))
        } else {
            truncate(&self.word, max)
        }
    }
    fn groups(&self) -> &[Group] {
        match &self.content {
            Content::Articles(g) => g,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SidebarTab {
    Search,
    Dictionaries,
    Favorites,
    History,
}

#[derive(Clone, PartialEq)]
enum Confirm {
    ClearHistory,
    ClearFavorites,
    RemoveDict(String),
    Quit,
}

/// A dictionary being dragged (dictionary bar, found-in panel, side list).
#[derive(Clone)]
struct DictDrag(String);

/// The fonts registered now (they are registered again when this changes).
#[derive(PartialEq)]
struct FontsKey {
    ui: String,
    article: String,
    scripts: Vec<String>,
    own: Vec<String>,
}

/// The "Sözlük ayarları" window of one dictionary.
#[derive(Clone)]
struct DictEdit {
    name: String,
    from: String,
    to: String,
    kind: String,
    view: crate::look::View,
}

/// A right click in an article (0.3.4): where, how far the copy got (0 =
/// ask the articles to copy, 1 = wait, 2 = read the clipboard, 3 = shown),
/// the clipboard before, and the selected text ("" = none).
struct ArticleMenu {
    pos: egui::Pos2,
    stage: u8,
    before: Option<String>,
    text: String,
    /// A double click (0.3.6): the selected word is looked up, no menu.
    lookup: bool,
}

/// Answers of the online sources: (source, word, [(dictionary, headword, article)]).
type OnlineAnswer = (String, String, Vec<OnlineArticle>);
/// (dictionary, headword, article) of an online source.
type OnlineArticle = (String, String, String);

enum Action {
    CreateShortcuts,
    SetScan(bool),
    PopupLookup(String),
    ToggleMain,
    OpenWord(String),
    OpenWordIn {
        word: String,
        dicts: Vec<String>,
    },
    Explicit {
        new_tab: bool,
    },
    NavBack,
    NavForward,
    /// Like GoldenDict's "Pronounce word", over every sound of the page
    /// (0.3.2): each press plays the next one, round again after the last.
    PlayNextSound,
    /// One sound of the page, by its place in [`App::page_sounds`].
    PlaySound(usize),
    /// The From / To filter (0.3.3): from, to, both directions.
    SetPairFilter(String, String, bool),
    /// Right click → Sözlük ayarları…
    EditLangs(String),
    /// The tools of 0.4.3 (app/tools.rs).
    Tool(Tool),
    /// The windows of 0.4.4 (app/more.rs).
    More(More),
    /// The article menu (0.3.4): look a word up, in a new tab or not.
    OpenWordTab(String, bool),
    /// The article menu: favourite on / off for this word.
    ToggleFavoriteWord(String),
    Random,
    ToggleFavorite,
    Zoom(f64),
    ZoomReset,
    SetTheme(&'static str),
    SetLanguage(String),
    AddDictionaryDialog,
    AddFolderDialog,
    AddPaths(Vec<PathBuf>),
    OpenManager,
    /// Go to this dictionary's article.
    Jump(String),
    /// Put a dictionary before another one (`None` = at the end).
    MoveBefore(String, Option<String>),
    /// The new order of the dictionaries.
    SetOrder(Vec<String>),
    /// Select it in "Sözlüklerim" (`true` = and ask to remove it).
    ShowInMine(String, bool),
    /// The Dictionary Center on this tab.
    OpenCenter(usize),
    AddFromLink,
    OpenPreferences,
    About,
    Shortcuts,
    CliHelp,
    CheckUpdates,
    OpenDataDir,
    Quit,
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    CycleTab(isize),
    TogglePref(&'static str),
    Fullscreen,
    CopyWord,
    CopyArticle(Option<usize>),
    SaveArticle,
    /// The article in the browser with its print dialog (egui cannot print).
    PrintArticle,
    /// Export / import the history or the favourites (0.3.6): "history" | "favorites".
    ExportItems(&'static str),
    ImportItems(&'static str),
    /// A card for Anki (0.3.6): (front, back); `None` = the page's word and text.
    SendToAnki(Option<(String, String)>),
    OpenFind,
    FindStep(isize),
    ExpandAll(bool),
    ScrollToDict(usize),
    Ask(Confirm),
    FocusSearch,
    Click(String, Click),
    SetEnabled(String, bool),
    Solo(String),
    EnableAll(bool),
    RemoveDict(String),
    Reindex(Vec<String>),
    Info(String),
    /// Ask for the name shown for a dictionary.
    Rename(String),
    RemoveHistory(String),
    RemoveFavorite(String),
}

/// What the 🔊 beside a headword needs (0.3.8), read once per frame.
struct SaySettings {
    on: bool,
    lines: Vec<String>,
}

impl SaySettings {
    fn from_prefs(p: &Preferences) -> Self {
        SaySettings {
            on: p.bool("voice.enabled") && p.bool("voice.speaker") && crate::voices::available(),
            lines: p.list("voice.voices"),
        }
    }
}

/// The AI voice's speaker beside a headword, in the dictionary's colour; a
/// click is a `dictz-say:<lang>/<word>` link.
fn say_button(
    ui: &mut egui::Ui,
    say: &SaySettings,
    (own, pair): (&str, Option<&(String, String)>),
    word: &str,
    size: f32,
    tint: Color32,
) -> Option<Click> {
    if !say.on {
        return None;
    }
    let lang = crate::voices::lang_for(own, pair.map(|(a, b)| (a.as_str(), b.as_str())), word);
    if lang.is_empty() || crate::voices::chosen(&say.lines, &lang) == "off" {
        return None;
    }
    let img = uiicons::image(
        ui.ctx(),
        "sound",
        (size * 0.8).max(14.0),
        tint.gamma_multiply(0.85),
    )?;
    let r = ui
        .add(egui::Button::image(img).frame(false))
        .on_hover_text(format!(
            "{} — {}",
            tr("Sesli oku"),
            crate::voices::language_name(&lang)
        ));
    r.clicked()
        .then(|| Click::Link(format!("dictz-say:{lang}/{word}")))
}

/// Media cache shared by the renderer: (dictionary, file) → bytes.
struct MediaCache<'a> {
    qm: &'a QueryManager,
    dict: &'a str,
    cache: &'a mut HashMap<(String, String), Option<Arc<[u8]>>>,
}

impl MediaSource for MediaCache<'_> {
    fn image(&mut self, name: &str) -> Option<Arc<[u8]>> {
        if media_kind(name) != MediaKind::Image {
            return None;
        }
        let key = (self.dict.to_string(), name.to_string());
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let v: Option<Arc<[u8]>> = self
            .qm
            .media(self.dict)
            .and_then(|m| m.read(name))
            .map(Arc::from);
        self.cache.insert(key, v.clone());
        v
    }
}

/// Scan popup state.
struct Popup {
    open: bool,
    word: String,
    edit: String,
    content: Content,
    generation: u64,
    pinned: bool,
    pos: Option<egui::Pos2>,
    entered: bool,
    left_at: Option<Instant>,
    focused: bool,
    size: Option<egui::Vec2>,
    /// Words shown in the popup (back / forward), newest last.
    history: Vec<String>,
    hist_pos: usize,
    /// The next lookup comes from back / forward: not added to `history`.
    going: bool,
    /// The dictionary to scroll to (dictionary bar click).
    scroll_to: Option<usize>,
}

impl Default for Popup {
    fn default() -> Self {
        Self {
            open: false,
            word: String::new(),
            edit: String::new(),
            content: Content::Welcome,
            generation: 0,
            pinned: false,
            pos: None,
            entered: false,
            left_at: None,
            focused: false,
            size: None,
            history: Vec::new(),
            hist_pos: 0,
            going: false,
            scroll_to: None,
        }
    }
}

/// The application.
pub struct DictzApp {
    qm: QueryManager,
    tools: tools::Tools,
    /// The picture course (app/learn.rs).
    learn: learn::Learn,
    /// The on-screen keyboard (app/keyboard.rs).
    keyboard: keyboard::Keyboard,
    history: Option<HistoryStore>,
    prefs: Preferences,
    data_dir: PathBuf,

    loader: Option<Receiver<crate::loading::Event>>,
    /// The running job: more work goes to it (see `queue_work`).
    job: Option<crate::loading::JobHandle>,
    load_progress: Option<crate::loading::LoadState>,
    load_errors: Vec<String>,
    loaded_count: usize,
    /// The running load only adds new files (not the start-up load).
    extra_load: bool,

    search: String,
    edited_at: Option<Instant>,
    suggestions: Vec<Suggestion>,
    show_suggestions: bool,
    sugg_index: Option<usize>,
    /// Suggestions and "did you mean" are worked out on this thread.
    suggester: Option<crate::suggest::SuggestWorker>,
    /// The candidate list last asked to be built, and since when the
    /// dictionaries have looked like this.
    warm: (crate::suggest::Snapshot, Option<Instant>),
    focus_search: bool,

    tabs: Vec<Tab>,
    current: usize,
    /// The sound button's place on a page: (tab, its word, sound index).
    sound_pos: Option<(usize, String, usize)>,
    /// The same in the scan popup: (word, sound index).
    popup_sound_pos: Option<(String, usize)>,
    generation: u64,
    nav: Vec<String>,
    nav_cursor: isize,
    applying_nav: bool,

    sidebar_tab: SidebarTab,
    side_filter: [String; 3],
    favorites: Vec<String>,
    recent: Vec<String>,
    is_favorite: bool,

    find_open: bool,
    find_text: String,
    find_current: usize,
    find_count: usize,
    find_scroll: bool,
    focus_find: bool,
    scroll_to_dict: Option<usize>,
    expand_all: Option<bool>,

    status: Option<(String, Instant, u64)>,
    /// Until when to look for a message of the sound player (it plays in a thread).
    audio_note_until: Option<Instant>,
    /// Read aloud (0.3.8): a voice not downloaded yet, asked about first: (lang, voice, text).
    voice_ask: Option<(String, String, String)>,
    timing: String,
    error: Option<(String, String)>,
    confirm: Option<Confirm>,
    allow_close: bool,
    fullscreen: bool,
    prefs_win: Option<PrefsWindow>,
    /// The Dictionary Center (kept while dictz runs: downloads go on).
    center: Option<super::center::CenterWindow>,
    center_open: bool,
    show_about: bool,
    show_shortcuts: bool,
    show_cli: bool,
    /// The filter box of the command-line help window.
    cli_filter: String,
    info: Option<String>,
    /// Yeniden adlandır: (dictionary, the name being typed).
    rename: Option<(String, String)>,
    /// The "Sözlük ayarları" window.
    langs_edit: Option<DictEdit>,
    /// Right click in an article (0.3.4), see [`ArticleMenu`].
    art_menu: Option<ArticleMenu>,
    more: more::MoreState,
    /// The number of today, for the word of the day.
    today: i64,
    /// Where the articles were drawn last frame.
    content_rect: egui::Rect,
    update_rx: Option<Receiver<Result<String, String>>>,
    update_silent: bool,
    update_msg: Option<String>,

    fonts_key: Option<FontsKey>,
    media_cache: HashMap<(String, String), Option<Arc<[u8]>>>,
    dict_looks: super::dictbadge::DictLooks,
    flags: super::langflags::Flags,

    win: MainWindow,
    services: Services,
    popup: Popup,
    double_copy: DoubleCopy,
    frame_no: u64,
    start_hidden: bool,
    quitting: bool,
    pending_popup: Option<String>,
    tray_hint_shown: bool,
    /// The last session ended in a crash: the part left out, anything off.
    hurt: Option<(String, bool)>,
    settled: bool,
    tabs_restored: bool,
    saved_at: Instant,
    saved_state: String,
    /// Panic in the next frames (the monkey test).
    #[cfg(test)]
    pub(super) boom: u32,
    started: Instant,
    // 0.3.6: morphology, transliteration, extra sources, Anki
    morph: Option<crate::morph::Morphology>,
    morph_conf: Vec<String>,
    translit: Vec<String>,
    sound_folders: Option<Arc<crate::sources::SoundFolders>>,
    sound_conf: Vec<String>,
    online_tx: std::sync::mpsc::Sender<OnlineAnswer>,
    online_rx: Receiver<OnlineAnswer>,
    online_cache: HashMap<(String, String), Vec<OnlineArticle>>,
    online_due: Option<(String, Instant)>,
    anki_tx: std::sync::mpsc::Sender<(String, Option<String>)>,
    anki_rx: Receiver<(String, Option<String>)>,
}

impl DictzApp {
    /// Build the window; dictionaries are loaded in the background.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        data_dir: PathBuf,
        prefs: Preferences,
        files: Vec<PathBuf>,
        popup: Option<String>,
    ) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let mut services = Services::new(&cc.egui_ctx, prefs.bool("scan.enabled"));
        services.start_server(&data_dir);
        let win = MainWindow::new(cc);
        let double_copy = DoubleCopy::new(prefs.int("scan.double_copy_ms") as f64);
        let online = channel();
        let anki = channel();
        let _ = std::fs::create_dir_all(&data_dir);
        let mut status = None;
        // after a crash the files are looked at closely
        let hurt = crate::crash::last_time();
        let index = match IndexStore::open_after_crash(&data_dir.join(INDEX_DB), hurt.is_some()) {
            Ok(i) => Some(i),
            Err(e) => {
                status = Some((
                    format!("{} {}", tr("İndeks açılamadı:"), e),
                    Instant::now(),
                    8,
                ));
                None
            }
        };
        let history =
            HistoryStore::open_after_crash(&data_dir.join(HISTORY_DB), hurt.is_some()).ok();
        if let Some(h) = &history {
            let _ = h.purge(prefs.int("history.max_entries"));
        }
        let suggester = index.as_ref().and_then(|i| i.db_path()).map(|db| {
            let ctx = cc.egui_ctx.clone();
            crate::suggest::SuggestWorker::start(db, Box::new(move || ctx.request_repaint()))
        });
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let search = if prefs.bool("general.restore_last_search") {
            prefs.str("state.last_search")
        } else {
            String::new()
        };
        let mut app = Self {
            qm: QueryManager::new(index),
            tools: Default::default(),
            learn: Default::default(),
            keyboard: Default::default(),
            history,
            data_dir,
            loader: None,
            job: None,
            load_progress: None,
            load_errors: Vec::new(),
            loaded_count: 0,
            extra_load: false,
            search,
            edited_at: None,
            suggestions: Vec::new(),
            show_suggestions: false,
            sugg_index: None,
            suggester,
            warm: (Vec::new(), None),
            focus_search: true,
            tabs: vec![Tab::welcome()],
            current: 0,
            sound_pos: None,
            popup_sound_pos: None,
            generation: 0,
            nav: Vec::new(),
            nav_cursor: -1,
            applying_nav: false,
            sidebar_tab: SidebarTab::Search,
            side_filter: Default::default(),
            favorites: Vec::new(),
            recent: Vec::new(),
            is_favorite: false,
            find_open: false,
            find_text: String::new(),
            find_current: 0,
            find_count: 0,
            find_scroll: false,
            focus_find: false,
            scroll_to_dict: None,
            expand_all: None,
            status,
            audio_note_until: None,
            voice_ask: None,
            timing: String::new(),
            error: None,
            confirm: None,
            allow_close: false,
            fullscreen: false,
            prefs_win: None,
            center: None,
            center_open: false,
            show_about: false,
            show_shortcuts: false,
            show_cli: false,
            cli_filter: String::new(),
            info: None,
            rename: None,
            langs_edit: None,
            art_menu: None,
            morph: None,
            morph_conf: vec!["-".into()],
            translit: Vec::new(),
            sound_folders: None,
            sound_conf: Vec::new(),
            online_tx: online.0,
            online_rx: online.1,
            online_cache: HashMap::new(),
            online_due: None,
            anki_tx: anki.0,
            anki_rx: anki.1,
            more: Default::default(),
            today: crate::course::today(),
            content_rect: egui::Rect::NOTHING,
            update_rx: None,
            update_silent: true,
            update_msg: None,
            fonts_key: None,
            media_cache: HashMap::new(),
            dict_looks: Default::default(),
            flags: Default::default(),
            win,
            services,
            popup: Popup::default(),
            double_copy,
            frame_no: 0,
            start_hidden: false,
            quitting: false,
            pending_popup: popup,
            tray_hint_shown: false,
            started: Instant::now(),
            hurt,
            settled: false,
            tabs_restored: false,
            saved_at: Instant::now(),
            saved_state: String::new(),
            #[cfg(test)]
            boom: 0,
            prefs,
        };
        app.start_hidden = app.prefs.bool("general.start_in_tray");
        let (pf, pt, pb) = (
            app.prefs.str("state.pair_from"),
            app.prefs.str("state.pair_to"),
            app.prefs.bool("state.pair_both"),
        );
        app.qm.set_pair_filter(&pf, &pt, pb);
        app.init_tools();
        app.sync_autostart();
        app.apply_prefs(&cc.egui_ctx);
        app.refresh_lists();
        app.start_loading(&cc.egui_ctx, files);
        if app.prefs.bool("general.check_updates_on_start") {
            app.check_updates(&cc.egui_ctx, true);
        }
        app
    }

    // ------------------------------------------------------------ scan popup, tray

    fn set_scan(&mut self, ctx: &egui::Context, on: bool) {
        if self.prefs.bool("scan.enabled") != on {
            self.set_pref("scan.enabled", Value::Bool(on));
        }
        self.apply_prefs(ctx);
        self.set_status(
            if on {
                tr("Tarama açık")
            } else {
                tr("Tarama kapalı")
            },
            3,
        );
    }

    fn show_main(&mut self, ctx: &egui::Context) {
        self.win.show(ctx);
    }

    fn toggle_main(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if self.win.is_hidden() || minimized {
            self.win.show(ctx);
        } else if self.services.has_tray() {
            self.win.hide(ctx);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }

    fn quit(&mut self, ctx: &egui::Context) {
        voice::stop();
        self.quitting = true;
        self.allow_close = true;
        if self.win.is_hidden() {
            // put the window back where it was so its position is saved
            self.win.show(ctx);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Show `word` (empty = the clipboard text) in the scan popup.
    fn popup_lookup(&mut self, ctx: &egui::Context, word: &str) {
        let mut word = word.trim().to_string();
        if word.is_empty() {
            let max = (self.prefs.int("scan.max_length").max(1) as usize).max(200);
            match Services::clipboard_text().and_then(|t| clean_scan_text(&t, max)) {
                Some(w) => word = w,
                None => {
                    self.set_status(tr("Panoda aranacak kelime yok."), 3);
                    return;
                }
            }
        }
        if self.loader.is_some() && !self.extra_load {
            self.pending_popup = Some(word); // the start-up load is still running
            return;
        }
        let (entries, fz) = self.search_with_fallback(&word, None);
        let found = !entries.is_empty();
        let auto_play = found && self.prefs.bool("audio.auto_play");
        self.generation += 1;
        self.popup.generation = self.generation;
        self.popup.content = if found {
            Content::Articles(Self::groups(entries))
        } else {
            Content::NotFound {
                query: word.clone(),
                suggestions: fz,
            }
        };
        self.popup.word = word.clone();
        self.popup.edit = word.clone();
        self.popup.scroll_to = None;
        if !std::mem::take(&mut self.popup.going)
            && self.popup.history.get(self.popup.hist_pos) != Some(&word)
        {
            let keep = if self.popup.history.is_empty() {
                0
            } else {
                self.popup.hist_pos + 1
            };
            self.popup.history.truncate(keep);
            self.popup.history.push(word.clone());
            if self.popup.history.len() > 50 {
                self.popup.history.remove(0);
            }
            self.popup.hist_pos = self.popup.history.len() - 1;
        }
        if !self.popup.open {
            self.popup.open = true;
            self.popup.entered = false;
            self.popup.left_at = None;
            self.popup.size = None;
            self.popup.pos = None;
            if self.prefs.bool("scan.near_cursor") {
                if let Some((x, y)) = Services::mouse_position() {
                    let ppp = ctx
                        .input(|i| i.viewport().native_pixels_per_point)
                        .unwrap_or(1.0)
                        .max(0.5);
                    self.popup.pos = Some(egui::pos2(x as f32 / ppp + 16.0, y as f32 / ppp + 20.0));
                }
            }
        }
        self.popup.left_at = None;
        if found && self.prefs.bool("history.enabled") && self.prefs.bool("scan.record_history") {
            if let Some(h) = &self.history {
                let _ = h.record(&word, "");
            }
            self.refresh_lists();
        }
        if auto_play {
            let first = match &self.popup.content {
                Content::Articles(groups) => groups.iter().find_map(|g| {
                    g.articles.iter().find_map(|a| {
                        render::first_audio(&a.lines).map(|s| (g.dict.clone(), s.to_string()))
                    })
                }),
                _ => None,
            };
            if let Some((d, s)) = first {
                self.play_audio(&d, &s);
            } else if self.voice_auto() {
                self.popup_say_first();
            }
        } else if found && self.voice_auto() {
            self.popup_say_first();
        }
        ctx.request_repaint();
    }

    fn popup_say_first(&mut self) {
        let first = match &self.popup.content {
            Content::Articles(groups) => groups.first().and_then(|g| {
                g.articles
                    .first()
                    .map(|a| (g.dict.clone(), a.headword.clone()))
            }),
            _ => None,
        };
        if let Some((d, w)) = first {
            self.say_entry(&d, &w);
        }
    }

    // ------------------------------------------------------------ read aloud (0.3.8)

    /// Can a page with no sound of its own be read with the AI voice?
    fn voice_ready(&self) -> bool {
        self.prefs.bool("voice.enabled")
            && self.prefs.bool("voice.no_sound")
            && crate::voices::available()
    }

    fn voice_auto(&self) -> bool {
        self.prefs.bool("voice.enabled")
            && self.prefs.bool("voice.auto")
            && crate::voices::available()
    }

    fn voice_folder(&self) -> PathBuf {
        crate::voices::folder(&self.prefs.str("voice.folder"), &self.data_dir)
    }

    fn say_entry(&mut self, dict: &str, headword: &str) -> bool {
        let pair = self.qm.langs(dict);
        let own = self.qm.view(dict).voice;
        if own == "off" {
            return false; // this dictionary is not read aloud (its settings)
        }
        let lang = crate::voices::lang_for(
            &own,
            pair.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
            headword,
        );
        if lang.is_empty() {
            self.set_status(
                tr("Bu sözlüğün dili bilinmiyor; Sözlükler → Diller'den seçilebilir."),
                5,
            );
            return false;
        }
        let w = headword.to_string();
        self.say_text(&lang, &w, None)
    }

    /// Read the text selected in any program aloud (0.4.5); where the
    /// selection cannot be seen (Windows, macOS): the copied text.
    fn read_selection(&mut self) {
        let Some(text) = Services::selected_text() else {
            self.set_status(tr("Okunacak metin yok: önce seçin ya da kopyalayın."), 4);
            return;
        };
        let qm = &self.qm;
        let langs_of = |w: &str| -> Vec<String> {
            let found = qm.found_in(w);
            found
                .iter()
                .filter_map(|d| qm.langs(d))
                .map(|p| p.0)
                .collect()
        };
        let mut lang = crate::voices::text_lang(&text, langs_of, &crate::i18n::current());
        if lang.is_empty() {
            lang = "en".into();
        }
        self.say_long(&lang, &text, None, 3000);
    }

    /// Read `text` in `lang` (with `key` instead of the chosen voice).
    fn say_text(&mut self, lang: &str, text: &str, key: Option<String>) -> bool {
        self.say_long(lang, text, key, 300)
    }

    fn say_long(&mut self, lang: &str, text: &str, key: Option<String>, limit: usize) -> bool {
        use crate::voices;
        let text = voices::spoken_text(text, limit);
        if text.is_empty() {
            return false;
        }
        if !voices::available() {
            self.set_status(tr("Bu dictz derlemesinde yapay zekâ sesi yok."), 6);
            return false;
        }
        let key = key.unwrap_or_else(|| voices::chosen(&self.prefs.list("voice.voices"), lang));
        if key.is_empty() || key == "off" {
            self.set_status(
                tr_args(
                    "{lang} için ses kapalı (Tercihler → Sesli okuma)",
                    &[("lang", &voices::language_name(lang))],
                ),
                6,
            );
            return false;
        }
        let folder = self.voice_folder();
        let reading = voice::Reading {
            key: key.clone(),
            folder: folder.clone(),
            text: text.clone(),
            speed: self.prefs.float("voice.speed"),
            cache: self.data_dir.join("media-cache"),
        };
        if voices::installed(&key, &folder) || voices::is_system(&key) {
            voice::say(reading);
            return true;
        }
        if voice::downloading(&key) {
            self.set_status(
                tr_args(
                    "Ses indiriliyor: {voice}",
                    &[("voice", &voices::describe(&key))],
                ),
                4,
            );
            return false;
        }
        if self.prefs.bool("voice.ask") {
            self.voice_ask = Some((lang.to_string(), key, text));
            return true;
        }
        voice::download(&key, &folder, Some(reading));
        true
    }

    /// The voice threads' news: play what is ready, say what happened.
    fn voice_events(&mut self, ctx: &egui::Context) {
        for ev in voice::take() {
            match ev {
                voice::Event::Ready(wav, text) => {
                    if let Ok(bytes) = std::fs::read(&wav) {
                        let name = wav
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "voice.wav".into());
                        self.set_status(
                            tr_args("Çalınıyor: {name}", &[("name", &format!("🔊 {text}"))]),
                            3,
                        );
                        self.audio_note_until =
                            Some(Instant::now() + std::time::Duration::from_millis(2500));
                        audio::play(audio::Request {
                            bytes,
                            name,
                            cache_dir: self.data_dir.join("media-cache"),
                            volume: self.prefs.int("audio.volume"),
                            speed: 1.0,
                            player: self.prefs.str("audio.player"),
                            command: self.prefs.str("audio.command"),
                        });
                    }
                }
                voice::Event::Failed(m) => self.set_status(m, 6),
                voice::Event::Progress(key, done, total) => {
                    let msg = if total > 0 && done >= total {
                        tr_args("Ses hazırlanıyor: {voice}", &[("voice", &key)])
                    } else {
                        format!(
                            "{} · {}%",
                            tr_args("Ses indiriliyor: {voice}", &[("voice", &key)]),
                            done * 100 / total.max(1)
                        )
                    };
                    self.set_status(msg, 30);
                }
                voice::Event::Downloaded(key) => {
                    self.set_status(tr_args("Ses indirildi: {voice}", &[("voice", &key)]), 4);
                }
            }
        }
        if voice::busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        if let Some((lang, key, text)) = self.voice_ask.clone() {
            let mut answer: Option<bool> = None;
            egui::Window::new(tr("Sesli okuma"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(tr_args(
                        "{lang} sesi bu bilgisayarda yok. İndirilsin mi?",
                        &[("lang", &crate::voices::language_name(&lang))],
                    ));
                    ui.add_space(4.0);
                    ui.strong(crate::voices::describe(&key));
                    ui.label(
                        RichText::new(tr("Bir kez indirilir; sonra internetsiz okur.")).weak(),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr("İndir")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(tr("İptal")).clicked() {
                            answer = Some(false);
                        }
                    });
                });
            if let Some(yes) = answer {
                self.voice_ask = None;
                if yes {
                    let folder = self.voice_folder();
                    voice::download(
                        &key,
                        &folder,
                        Some(voice::Reading {
                            key: key.clone(),
                            folder: folder.clone(),
                            text,
                            speed: self.prefs.float("voice.speed"),
                            cache: self.data_dir.join("media-cache"),
                        }),
                    );
                }
            }
        }
    }

    fn handle_services(&mut self, ctx: &egui::Context) {
        if self.services.tray_retry_due() {
            self.services.configure(&self.prefs);
        }
        let focused = ctx.input(|i| i.focused) || self.popup.focused;
        for ev in self.services.poll() {
            if std::env::var_os("DICTZ_DEBUG").is_some() {
                eprintln!("dictz: event {:?} (focused: {})", ev, focused);
            }
            match ev {
                SvcEvent::Clipboard(text, at) => {
                    let scan = self.prefs.bool("scan.enabled");
                    let ccc =
                        self.prefs.bool("hotkeys.enabled") && self.prefs.bool("hotkeys.ctrl_c_c");
                    if !(scan || ccc) || focused {
                        continue;
                    }
                    let Some(word) =
                        clean_scan_text(&text, self.prefs.int("scan.max_length").max(1) as usize)
                    else {
                        continue;
                    };
                    let now = at.duration_since(self.started).as_secs_f64() * 1000.0;
                    let double = self.double_copy.feed(&word, now);
                    if double && ccc {
                        // Ctrl+C+C (0.3.6): the popup or the main window
                        if self.prefs.str("hotkeys.ctrl_c_c_target") == "main" {
                            self.show_main(ctx);
                            self.open_word(&word, None, false);
                        } else {
                            self.popup_lookup(ctx, &word);
                        }
                    } else if scan && self.prefs.bool("scan.clipboard") {
                        self.popup_lookup(ctx, &word);
                    }
                }
                SvcEvent::Selection(text) => {
                    if !self.prefs.bool("scan.enabled")
                        || !self.prefs.bool("scan.selection")
                        || focused
                        || !Services::key_held(&self.prefs.str("scan.modifier"))
                    {
                        continue;
                    }
                    if let Some(word) =
                        clean_scan_text(&text, self.prefs.int("scan.max_length").max(1) as usize)
                    {
                        self.popup_lookup(ctx, &word);
                    }
                }
                SvcEvent::Hotkey(name) => match name {
                    "show_main" => self.toggle_main(ctx),
                    "toggle_scan" => {
                        let on = !self.prefs.bool("scan.enabled");
                        self.set_scan(ctx, on);
                    }
                    "read_selection" => self.read_selection(),
                    _ => self.popup_lookup(ctx, ""),
                },
                SvcEvent::Tray(a) => match a {
                    TrayAction::Toggle => self.toggle_main(ctx),
                    TrayAction::Scan(on) => self.set_scan(ctx, on),
                    TrayAction::ToggleScan => {
                        let on = !self.prefs.bool("scan.enabled");
                        self.set_scan(ctx, on);
                    }
                    TrayAction::LookupClipboard => self.popup_lookup(ctx, ""),
                    TrayAction::Preferences => {
                        self.show_main(ctx);
                        self.prefs_win = Some(PrefsWindow::new(&self.prefs));
                    }
                    TrayAction::Quit => self.quit(ctx),
                    TrayAction::Autostart(on) => {
                        self.set_pref("general.autostart", Value::from(on));
                        self.sync_autostart();
                        self.services.configure(&self.prefs);
                    }
                },
                SvcEvent::Remote(req) => {
                    let word = req["word"].as_str().unwrap_or("").trim().to_string();
                    match req["cmd"].as_str().unwrap_or("") {
                        "show" => self.show_main(ctx),
                        "hide" => self.win.hide(ctx),
                        "toggle" => self.toggle_main(ctx),
                        "lookup" => {
                            self.show_main(ctx);
                            self.open_word(&word, None, false);
                        }
                        "popup" => self.popup_lookup(ctx, &word),
                        "scan" => {
                            let on = req["on"].as_bool().unwrap_or(false);
                            self.set_scan(ctx, on);
                        }
                        "open" => {
                            let files: Vec<PathBuf> = req["files"]
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|f| f.as_str())
                                        .map(PathBuf::from)
                                        .collect()
                                })
                                .unwrap_or_default();
                            self.show_main(ctx);
                            if !files.is_empty() {
                                self.add_paths(ctx, files);
                            }
                        }
                        "quit" => self.quit(ctx),
                        _ => {}
                    }
                }
            }
        }
        for m in std::mem::take(&mut self.services.messages) {
            self.set_status(m, 10);
        }
    }

    /// The scan popup, made like GoldenDict's: no window frame; one thin
    /// strip (back / forward, the word, sound, dictionary bar, open in the
    /// main window, pin, close) that moves the window when dragged; the
    /// dictionary bar of the dictionaries that answered; the articles edge to
    /// edge; a resize corner. Same window as the Python edition.
    fn popup_viewport(&mut self, ctx: &egui::Context) {
        if !self.popup.open {
            self.popup.focused = false;
            return;
        }
        let w = self.prefs.int("scan.width") as f32;
        let h = self.prefs.int("scan.height") as f32;
        let mut builder = egui::ViewportBuilder::default()
            .with_title(tr("dictz — tarama"))
            .with_inner_size([w, h])
            .with_min_inner_size([240.0, 160.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_taskbar(false)
            .with_icon(Arc::new(egui::IconData {
                rgba: crate::icon::app_icon_rgba(128),
                width: 128,
                height: 128,
            }));
        if let Some(p) = self.popup.pos {
            builder = builder.with_position(p);
        }
        if self.prefs.bool("scan.always_on_top") {
            builder = builder.with_always_on_top();
        }
        let id = egui::ViewportId::from_hash_of("dictz-scan-popup");
        let mut close = false;
        let (hidden, meanings) = match &self.popup.content {
            Content::NotFound { query, suggestions } => {
                let (q, s) = (query.clone(), suggestions.clone());
                (self.hidden_for(&q), self.meanings_of(&s))
            }
            _ => Default::default(),
        };
        let mut use_hidden: Option<String> = None;
        let mut use_group: Option<String> = None;
        let mut lookup: Option<String> = None;
        let mut open_main: Option<String> = None;
        let mut play_first = false;
        let mut toggle_bar = false;
        let mut clicks: Vec<(String, Click)> = Vec::new();
        let show_bar = self.prefs.bool("scan.dictionary_bar");
        ctx.show_viewport_immediate(id, builder, |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape)) {
                close = true;
            }
            let (alt_left, alt_right) = ctx.input(|i| {
                (
                    i.modifiers.alt && i.key_pressed(Key::ArrowLeft),
                    i.modifiers.alt && i.key_pressed(Key::ArrowRight),
                )
            });
            self.popup.focused = ctx.input(|i| i.focused);
            if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                self.popup.size = Some(r.size());
            }
            let dark = ctx.style().visuals.dark_mode;
            let strip_fill = ctx.style().visuals.faint_bg_color;
            let line = ctx.style().visuals.widgets.noninteractive.bg_stroke;
            let (can_back, can_fwd) = (
                self.popup.hist_pos > 0,
                self.popup.hist_pos + 1 < self.popup.history.len(),
            );
            let mut go: Option<usize> = None;
            if alt_left && can_back {
                go = Some(self.popup.hist_pos - 1);
            }
            if alt_right && can_fwd {
                go = Some(self.popup.hist_pos + 1);
            }
            let has_sound = match &self.popup.content {
                Content::Articles(groups) => groups.iter().any(|g| {
                    g.articles
                        .iter()
                        .any(|a| render::first_audio(&a.lines).is_some())
                }),
                _ => false,
            };
            egui::TopBottomPanel::top("popup-bar")
                .frame(
                    egui::Frame::NONE
                        .fill(strip_fill)
                        .inner_margin(egui::Margin::symmetric(3, 2))
                        .stroke(egui::Stroke::NONE),
                )
                .show_separator_line(true)
                .show(ctx, |ui| {
                    // the strip's empty space moves the window
                    let bg = ui.interact(
                        ui.max_rect(),
                        egui::Id::new("popup-drag"),
                        egui::Sense::click_and_drag(),
                    );
                    if bg.drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    uiicons::flat(ui);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.horizontal(|ui| {
                        if uiicons::button(ui, "back", &tr("Geri"), false, can_back).clicked() {
                            go = Some(self.popup.hist_pos.saturating_sub(1));
                        }
                        if uiicons::button(ui, "forward", &tr("İleri"), false, can_fwd).clicked() {
                            go = Some(self.popup.hist_pos + 1);
                        }
                        ui.add_space(3.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if uiicons::button(ui, "close", &tr("Kapat (Esc)"), false, true)
                                .clicked()
                            {
                                close = true;
                            }
                            if uiicons::button(
                                ui,
                                "pin",
                                &tr("Sabitle (fare çıkınca kapanmaz)"),
                                self.popup.pinned,
                                true,
                            )
                            .clicked()
                            {
                                self.popup.pinned = !self.popup.pinned;
                            }
                            if uiicons::button(
                                ui,
                                "main-window",
                                &tr("Ana pencerede aç"),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                open_main = Some(self.popup.word.clone());
                            }
                            if uiicons::button(ui, "dict", &tr("Sözlük çubuğu"), show_bar, true)
                                .clicked()
                            {
                                toggle_bar = true;
                            }
                            if uiicons::button(ui, "sound", &tr("Sesi çal"), false, has_sound)
                                .clicked()
                            {
                                play_first = true;
                            }
                            ui.add_space(3.0);
                            let size = ui.text_style_height(&egui::TextStyle::Body) + 1.0;
                            let edit = egui::TextEdit::singleline(&mut self.popup.edit)
                                .hint_text(tr("Kelime…"))
                                .font(egui::FontId::new(
                                    size,
                                    FontFamily::Name(fonts::BOLD.into()),
                                ))
                                .frame(false)
                                .margin(egui::Margin::symmetric(4, 2))
                                .desired_width(ui.available_width());
                            let r = ui.add(edit);
                            if r.hovered() || r.has_focus() {
                                let c = if r.has_focus() {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    line.color
                                };
                                ui.painter().rect_stroke(
                                    r.rect,
                                    3.0,
                                    egui::Stroke::new(1.0_f32, c),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                lookup = Some(self.popup.edit.trim().to_string());
                            }
                        });
                    });
                });
            if show_bar {
                if let Content::Articles(groups) = &self.popup.content {
                    let looks: Vec<_> = groups
                        .iter()
                        .map(|g| self.dict_looks.get(ctx, &self.qm, &g.dict))
                        .collect();
                    let (n, m) = (
                        groups.iter().map(|g| g.articles.len()).sum::<usize>(),
                        groups.len(),
                    );
                    egui::TopBottomPanel::top("popup-dicts")
                        .frame(
                            egui::Frame::NONE
                                .fill(ctx.style().visuals.panel_fill)
                                .inner_margin(egui::Margin::symmetric(5, 3)),
                        )
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let mut acts = Vec::new();
                                self.group_menu(ui, &mut acts, false);
                                use_group = acts.into_iter().find_map(|a| match a {
                                    Action::Tool(Tool::UseGroup(n)) => Some(n),
                                    _ => None,
                                });
                                for (i, look) in looks.iter().enumerate() {
                                    let r = super::dictbadge::badge(ui, look, 18.0)
                                        .on_hover_text(look.tooltip())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if r.clicked() {
                                        self.popup.scroll_to = Some(i);
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.weak(tr_args(
                                            "{n} madde · {m} sözlük",
                                            &[("n", &n), ("m", &m)],
                                        ));
                                    },
                                );
                            });
                        });
                }
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(ctx.style().visuals.extreme_bg_color))
                .show(ctx, |ui| {
                    let ready = ui.fonts(|f| {
                        f.families()
                            .contains(&FontFamily::Name(fonts::ARTICLE_BOLD.into()))
                    });
                    if !ready {
                        ui.ctx().request_repaint();
                        return;
                    }
                    let opts = self.article_opts(ui, false);
                    let size = opts.size;
                    let head_scale = (self.prefs.float("article.headword_scale")
                        * crate::look::style(&self.prefs.str("article.style")).head)
                        as f32;
                    let head_color = self.article_colors(ui);
                    let say = SaySettings::from_prefs(&self.prefs);
                    let mut find = render::Find::default();
                    let scroll_to = self.popup.scroll_to.take();
                    egui::ScrollArea::vertical()
                        .id_salt(("popup", self.popup.generation))
                        .auto_shrink([false, false])
                        .show(ui, |ui| match &self.popup.content {
                            Content::Articles(groups) => {
                                for (gi, g) in groups.iter().enumerate() {
                                    // a thin strip per dictionary, as in the main window
                                    let look = self.dict_looks.get(ui.ctx(), &self.qm, &g.dict);
                                    let hdr = egui::Frame::NONE
                                        .fill(look.tint(dark))
                                        .inner_margin(egui::Margin {
                                            left: 7,
                                            right: 6,
                                            top: 2,
                                            bottom: 2,
                                        })
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                super::dictbadge::badge(ui, &look, size * 1.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&look.title)
                                                            .size(size * 0.82)
                                                            .strong()
                                                            .color(
                                                                ui.visuals().strong_text_color(),
                                                            ),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(look.tooltip());
                                                if let Some((a, b)) = &look.langs {
                                                    ui.label(
                                                        RichText::new(format!("{} → {}", a, b))
                                                            .size(size * 0.72)
                                                            .color(look.ink(dark)),
                                                    );
                                                }
                                            });
                                        });
                                    let r = hdr.response.rect;
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            r.min,
                                            egui::pos2(r.min.x + 3.0, r.max.y),
                                        ),
                                        0.0,
                                        look.ink(dark),
                                    );
                                    if scroll_to == Some(gi) {
                                        hdr.response.scroll_to_me(Some(egui::Align::TOP));
                                    }
                                    let opts = opts.for_dictionary(ui.ctx(), &look.view);
                                    let size = opts.size;
                                    egui::Frame::NONE
                                        .inner_margin(egui::Margin {
                                            left: 12,
                                            right: 10,
                                            top: 3,
                                            bottom: 6,
                                        })
                                        .show(ui, |ui| {
                                            for a in &g.articles {
                                                let mut local = Vec::new();
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(&a.headword)
                                                            .font(egui::FontId::new(
                                                                size * head_scale,
                                                                FontFamily::Name(
                                                                    fonts::ARTICLE_BOLD.into(),
                                                                ),
                                                            ))
                                                            .color(head_color.unwrap_or(
                                                                ui.visuals().hyperlink_color,
                                                            )),
                                                    );
                                                    if let Some(c) = say_button(
                                                        ui,
                                                        &say,
                                                        (&look.view.voice, look.langs.as_ref()),
                                                        &a.headword,
                                                        size * head_scale,
                                                        look.ink(dark),
                                                    ) {
                                                        local.push(c);
                                                    }
                                                });
                                                let mut media = MediaCache {
                                                    qm: &self.qm,
                                                    dict: &g.dict,
                                                    cache: &mut self.media_cache,
                                                };
                                                render::lines(
                                                    ui, &a.lines, &opts, &g.dict, &mut media,
                                                    &mut find, &mut local,
                                                );
                                                clicks.extend(
                                                    local.into_iter().map(|c| (g.dict.clone(), c)),
                                                );
                                                ui.add_space(size * 0.35);
                                            }
                                        });
                                }
                            }
                            Content::NotFound { query, suggestions } => {
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(tr("Sonuç yok"))
                                                .size(size * 1.2)
                                                .strong(),
                                        );
                                        ui.label(tr_args(
                                            "“{word}” için hiçbir sözlükte eşleşme bulunamadı.",
                                            &[("word", query)],
                                        ));
                                        if !suggestions.is_empty() {
                                            ui.add_space(8.0);
                                            ui.strong(guess_title(suggestions));
                                            for (i, (w, score)) in suggestions.iter().enumerate() {
                                                ui.horizontal(|ui| {
                                                    if ui.link(w).clicked() {
                                                        lookup = Some(w.clone());
                                                    }
                                                    if *score > 0.0 {
                                                        ui.weak(crate::i18n::percent(*score));
                                                    } else if let Some(m) = meanings.get(i) {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(m).weak(),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                });
                                            }
                                        }
                                        if let Some(n) = Self::hidden_list(ui, &hidden, size) {
                                            use_hidden = Some(n);
                                        }
                                    });
                                });
                            }
                            Content::Welcome => {}
                        });
                });
            // frame line and resize corner (the window has no frame of its own)
            let screen = ctx.screen_rect();
            let fg = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("popup-border"));
            let painter = ctx.layer_painter(fg);
            painter.rect_stroke(
                screen,
                0.0,
                egui::Stroke::new(
                    1.0_f32,
                    ctx.style().visuals.weak_text_color().gamma_multiply(0.45),
                ),
                egui::StrokeKind::Inside,
            );
            let corner = egui::Rect::from_min_max(screen.max - egui::vec2(14.0, 14.0), screen.max);
            for k in [4.0, 8.0, 12.0] {
                painter.line_segment(
                    [
                        egui::pos2(screen.max.x - k, screen.max.y - 2.0),
                        egui::pos2(screen.max.x - 2.0, screen.max.y - k),
                    ],
                    egui::Stroke::new(1.0_f32, line.color.gamma_multiply(2.0)),
                );
            }
            let grip = egui::Area::new(egui::Id::new("popup-grip"))
                .order(egui::Order::Foreground)
                .fixed_pos(corner.min)
                .show(ctx, |ui| {
                    ui.allocate_response(corner.size(), egui::Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeSouthEast)
                })
                .inner;
            if grip.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                    egui::ResizeDirection::SouthEast,
                ));
            }
            if let Some(i) = go {
                if let Some(w) = self.popup.history.get(i).cloned() {
                    self.popup.hist_pos = i;
                    self.popup.going = true;
                    lookup = Some(w);
                }
            }
            // auto-hide after the pointer has been inside and left
            let inside = ctx.input(|i| i.pointer.has_pointer());
            if inside {
                self.popup.entered = true;
                self.popup.left_at = None;
            } else if self.popup.entered && self.popup.left_at.is_none() {
                self.popup.left_at = Some(Instant::now());
            }
            if let Some(t) = self.popup.left_at {
                let delay =
                    Duration::from_millis(self.prefs.int("scan.hide_delay_ms").max(0) as u64);
                if self.prefs.bool("scan.auto_hide") && !self.popup.pinned && !self.popup.focused {
                    if t.elapsed() >= delay {
                        close = true;
                    } else {
                        ctx.request_repaint_after(delay - t.elapsed());
                    }
                }
            }
        });
        if let Some(n) = use_hidden {
            self.more(ctx, More::Use(n));
            lookup = Some(self.popup.word.clone());
        }
        if let Some(n) = use_group {
            self.open_tool(ctx, Tool::UseGroup(n));
            lookup = Some(self.popup.word.clone());
        }
        if toggle_bar {
            self.set_pref("scan.dictionary_bar", Value::from(!show_bar));
        }
        if play_first {
            // the popup's button goes through its page's sounds too (0.3.2)
            let sounds = match &self.popup.content {
                Content::Articles(groups) => Self::page_sounds(groups),
                _ => Vec::new(),
            };
            if sounds.is_empty() && self.voice_ready() {
                let first = match &self.popup.content {
                    Content::Articles(groups) => groups.first().and_then(|g| {
                        g.articles
                            .first()
                            .map(|a| (g.dict.clone(), a.headword.clone()))
                    }),
                    _ => None,
                };
                if let Some((d, w)) = first {
                    self.say_entry(&d, &w);
                }
            }
            if !sounds.is_empty() {
                let word = self.popup.word.clone();
                let i = match &self.popup_sound_pos {
                    Some((w, i)) if *w == word => (i + 1) % sounds.len(),
                    _ => 0,
                };
                self.popup_sound_pos = Some((word, i));
                let (d, s, _) = sounds[i].clone();
                self.play_audio(&d, &s);
                let text = self.sound_text(&sounds, i);
                self.set_status(format!("🔊 {text}"), 5);
            }
        }
        for (d, c) in clicks {
            match c {
                Click::Link(href) => {
                    if let Some(rest) = href
                        .strip_prefix("bword:")
                        .or_else(|| href.strip_prefix("dict:"))
                    {
                        lookup = Some(percent_decode(rest.trim_start_matches('/')));
                    } else {
                        self.handle_link(&d, &href);
                    }
                }
                Click::Audio(name) => self.play_audio(&d, &name),
            }
        }
        if let Some(w) = lookup.filter(|w| !w.is_empty()) {
            self.popup_lookup(ctx, &w);
        }
        if let Some(w) = open_main {
            close = true;
            self.show_main(ctx);
            if !w.is_empty() {
                self.open_word(&w, None, false);
            }
        }
        if close {
            self.close_popup();
        }
    }

    fn close_popup(&mut self) {
        if !self.popup.open {
            return;
        }
        self.popup.open = false;
        self.popup.focused = false;
        if let Some(s) = self.popup.size.take() {
            let (w, h) = (s.x.round() as i64, s.y.round() as i64);
            if w != self.prefs.int("scan.width") || h != self.prefs.int("scan.height") {
                let _ = self.prefs.set("scan.width", Value::from(w));
                let _ = self.prefs.set("scan.height", Value::from(h));
                self.save_prefs();
            }
        }
    }

    /// Register the fonts the settings and the dictionaries ask for.
    fn refresh_fonts(&mut self, ctx: &egui::Context) {
        let p = &self.prefs;
        let mut article = p.str("article.font_family");
        if article.trim().is_empty() && crate::look::style(&p.str("article.style")).serif {
            article = fonts::SERIF.into();
        }
        let mut own: Vec<String> = self
            .qm
            .loaded_names()
            .iter()
            .map(|n| self.qm.view(n).font)
            .filter(|f| !f.is_empty())
            .collect();
        own.sort();
        own.dedup();
        let key = FontsKey {
            ui: p.str("appearance.ui_font_family"),
            article,
            scripts: crate::look::SCRIPTS.iter().map(|k| p.str(k)).collect(),
            own,
        };
        if self.fonts_key.as_ref() != Some(&key) {
            fonts::install(ctx, &key.ui, &key.article, &key.scripts, &key.own);
            self.fonts_key = Some(key);
        }
    }

    /// The reader's own article colours (background, text, links) on `ui`;
    /// returns the headword's.
    fn article_colors(&self, ui: &mut egui::Ui) -> Option<Color32> {
        let own = |k: &str| prefs_window::parse_hex(&self.prefs.str(k));
        if let Some(c) = own("article.background") {
            ui.painter().rect_filled(ui.max_rect().expand(20.0), 0.0, c);
        }
        if let Some(c) = own("article.text_color") {
            ui.visuals_mut().override_text_color = Some(c);
        }
        if let Some(c) = own("article.link_color") {
            ui.visuals_mut().hyperlink_color = c;
        }
        own("article.headword_color")
    }

    /// Article drawing options from the preferences.
    fn article_opts(&self, ui: &egui::Ui, with_find: bool) -> render::Opts {
        let p = &self.prefs;
        let size = p.int("article.font_size") as f32 * p.float("article.zoom") as f32;
        let style = crate::look::style(&p.str("article.style"));
        let line_spacing = (p.float("article.line_spacing") * style.spacing) as f32;
        let family = if self
            .fonts_key
            .as_ref()
            .map(|k| k.article.trim().is_empty() && k.scripts.iter().all(|s| s.is_empty()))
            .unwrap_or(true)
        {
            FontFamily::Proportional
        } else {
            FontFamily::Name(fonts::ARTICLE.into())
        };
        let _ = ui;
        render::Opts {
            size,
            row_gap: (size * (line_spacing - 1.0) * 0.6).max(0.0),
            family,
            show_images: p.bool("article.show_images"),
            rtl: false,
            example: prefs_window::parse_hex(&p.str("article.example_color")),
            max_image_height: p.int("article.image_height") as f32,
            find: if with_find && self.find_open {
                render::lower_chars(self.find_text.trim())
            } else {
                Vec::new()
            },
            highlight: prefs_window::parse_hex(&p.str("article.highlight_color"))
                .unwrap_or(Color32::YELLOW),
        }
    }

    // ------------------------------------------------------------ prefs

    /// The accent colour: the user's, or the theme's own while the setting
    /// is left at its default.
    fn accent(&self) -> Color32 {
        let a = self.prefs.str("appearance.accent_color");
        if a.eq_ignore_ascii_case(themes::DEFAULT_ACCENT) || a.is_empty() {
            return themes::resolve(&self.prefs.str("appearance.theme"), false).accent;
        }
        prefs_window::parse_hex(&a).unwrap_or(Color32::from_rgb(0x25, 0x63, 0xeb))
    }

    /// Started at log-in (`--autostart`): hidden in the tray.
    pub fn start_in_tray(&mut self) {
        self.start_hidden = true;
    }

    /// Make the system's log-in start match `general.autostart`.
    fn sync_autostart(&mut self) {
        let on = self.prefs.bool("general.autostart");
        if let Err(e) = crate::autostart::sync(on, Some(&self.data_dir)) {
            self.set_status(
                format!("{} {}", tr("Otomatik başlatma ayarlanamadı:"), e),
                8,
            );
        }
    }

    fn apply_prefs(&mut self, ctx: &egui::Context) {
        i18n::set_language(&self.prefs.str("general.language"));
        let p = &self.prefs;
        let theme_id = p.str("appearance.theme");
        let auto = theme_id == "auto";
        ctx.set_theme(if auto {
            egui::ThemePreference::System
        } else if themes::resolve(&theme_id, false).dark {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        });
        let user_accent = {
            let a = p.str("appearance.accent_color");
            if a.eq_ignore_ascii_case(themes::DEFAULT_ACCENT) || a.is_empty() {
                None
            } else {
                prefs_window::parse_hex(&a)
            }
        };
        let base = p.int("appearance.ui_font_size") as f32;
        ctx.all_styles_mut(|style| {
            use egui::{FontId, TextStyle};
            style.text_styles = [
                (
                    TextStyle::Small,
                    FontId::new(base * 0.8, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(base, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(base, FontFamily::Proportional),
                ),
                (
                    TextStyle::Heading,
                    FontId::new(base * 1.4, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(base * 0.92, FontFamily::Monospace),
                ),
            ]
            .into();
            // "auto": each of egui's two styles gets the light or dark theme
            let th = themes::resolve(&theme_id, style.visuals.dark_mode);
            let accent = user_accent.unwrap_or(th.accent);
            style.visuals.hyperlink_color = if style.visuals.dark_mode {
                lighten(accent)
            } else {
                accent
            };
            style.visuals.selection.bg_fill =
                accent.gamma_multiply(if style.visuals.dark_mode { 0.6 } else { 0.35 });
            compact_style(style, &th.ui);
        });
        // interface scale (Preferences → Appearance), on top of the system's own
        let zoom = (p.int("appearance.ui_scale").clamp(50, 250) as f32) / 100.0;
        if (ctx.zoom_factor() - zoom).abs() > 0.001 {
            ctx.set_zoom_factor(zoom);
        }
        self.refresh_fonts(ctx);
        let p = &self.prefs;
        let level = if p.bool("general.always_on_top") {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        self.services.configure(&self.prefs);
        self.double_copy.interval_ms = self.prefs.int("scan.double_copy_ms") as f64;
        self.apply_extras();
        for m in std::mem::take(&mut self.services.messages) {
            self.set_status(m, 10);
        }
    }

    fn save_prefs(&mut self) {
        if let Err(e) = self.prefs.save() {
            self.set_status(format!("Tercihler kaydedilemedi: {}", e), 6);
        }
    }

    fn set_pref(&mut self, key: &str, v: Value) {
        let _ = self.prefs.set(key, v);
        self.save_prefs();
    }

    fn set_status(&mut self, msg: impl Into<String>, secs: u64) {
        self.status = Some((msg.into(), Instant::now(), secs));
    }

    // ------------------------------------------------------------ loading

    fn start_loading(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        let rows = self
            .qm
            .index
            .as_ref()
            .and_then(|i| i.list_dictionaries(false).ok())
            .unwrap_or_default();
        let mut scans: Vec<crate::loading::Scan> = Vec::new();
        if self.prefs.bool("dictionaries.scan_on_startup") {
            // every folder with its own "subfolders" box; listed in the job's
            // thread (unchanged folders come from scan_cache.json)
            let prefs = self.prefs.clone();
            let dir = self.data_dir.clone();
            scans.push(Box::new(move || scan_sources(&prefs, Some(&dir))));
        }
        let files: Vec<PathBuf> = files
            .into_iter()
            .filter(|f| is_dictionary_file(f))
            .collect();
        if self.qm.index.is_none() || (rows.is_empty() && scans.is_empty() && files.is_empty()) {
            self.loading_finished(ctx);
            return;
        }
        let background = self.prefs.bool("general.load_in_background");
        self.start_job(ctx, rows, files, scans, Vec::new(), background);
    }

    /// A background job (worker threads read new or changed files, several
    /// at once); its events arrive in `poll_loader`.
    fn start_job(
        &mut self,
        ctx: &egui::Context,
        rows: Vec<crate::index::DictionaryRow>,
        files: Vec<PathBuf>,
        scans: Vec<crate::loading::Scan>,
        rebuild: Vec<(String, PathBuf, bool)>,
        background: bool,
    ) {
        let job = crate::loading::LoadJob::new(
            &self.data_dir.join(INDEX_DB),
            self.prefs.bool("dictionaries.reindex_on_change"),
            self.prefs.int("dictionaries.build_workers"),
        );
        let h = job.handle();
        job.add_rows(rows);
        h.add_files(files);
        for sc in scans {
            h.add_scan(sc);
        }
        h.add_rebuild(rebuild);
        self.loaded_count = 0;
        self.load_errors.clear();
        let (tx, rx) = channel();
        let c = ctx.clone();
        let work = move || {
            job.run(&mut |e| {
                let _ = tx.send(e);
                c.request_repaint();
            })
        };
        if background {
            std::thread::spawn(work);
        } else {
            work();
        }
        self.job = Some(h);
        self.loader = Some(rx);
        self.poll_loader(ctx);
    }

    /// More work: the running job takes it, else a new job starts.
    fn queue_work(
        &mut self,
        ctx: &egui::Context,
        files: Vec<PathBuf>,
        scans: Vec<crate::loading::Scan>,
        rebuild: Vec<(String, PathBuf, bool)>,
    ) {
        if self.qm.index.is_none() {
            return;
        }
        let (files, scans, rebuild) = match self.job.as_ref().filter(|_| self.loader.is_some()) {
            Some(h) => match h.add_all(files, scans, rebuild) {
                None => return, // the running job takes it
                Some(back) => {
                    // it has just finished: take its last events first
                    self.poll_loader_until_done(ctx);
                    back
                }
            },
            None => (files, scans, rebuild),
        };
        if self.loader.is_none() {
            self.extra_load = true;
        }
        self.start_job(ctx, Vec::new(), files, scans, rebuild, true);
    }

    fn poll_loader(&mut self, ctx: &egui::Context) {
        self.poll_loader_with(ctx, false);
    }

    /// The job has closed its inbox: wait for its last few events.
    fn poll_loader_until_done(&mut self, ctx: &egui::Context) {
        self.poll_loader_with(ctx, true);
    }

    fn poll_loader_with(&mut self, ctx: &egui::Context, block: bool) {
        let Some(rx) = self.loader.take() else { return };
        let mut done = false;
        let mut changed = false;
        loop {
            let ev = if block {
                rx.recv()
                    .map_err(|_| std::sync::mpsc::TryRecvError::Disconnected)
            } else {
                rx.try_recv()
            };
            match ev {
                Ok(ev) => changed |= self.on_load_event(ev),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    done = true; // the job's thread has ended
                    break;
                }
            }
        }
        if changed {
            self.media_cache.clear();
        }
        if done {
            self.job = None;
            self.loading_finished(ctx);
        } else {
            self.loader = Some(rx);
        }
    }

    /// `true` when a dictionary arrived.
    fn on_load_event(&mut self, ev: crate::loading::Event) -> bool {
        use crate::loading::Event;
        match ev {
            Event::Progress(st) => {
                self.load_progress = Some(st);
                false
            }
            Event::Loaded {
                dict,
                path,
                enabled,
                ..
            } => {
                self.qm.attach(dict, &path, enabled);
                self.loaded_count += 1;
                true
            }
            Event::Failed(path, e) => {
                // stays in the list, shown with ⚠ (never dropped)
                self.load_errors.push(format!("{}: {}", path.display(), e));
                let me = crate::registry::norm_path(&path);
                let name = self
                    .qm
                    .index
                    .as_ref()
                    .and_then(|i| i.list_dictionaries(false).ok())
                    .and_then(|rows| {
                        rows.into_iter()
                            .find(|r| crate::registry::norm_path(&r.path) == me)
                            .map(|r| r.name)
                    });
                if let Some(n) = name {
                    self.qm.note_failed(&n, &e);
                }
                false
            }
        }
    }

    fn loading_finished(&mut self, ctx: &egui::Context) {
        self.finish_loading(ctx);
        self.tabs_restored = true;
    }

    fn finish_loading(&mut self, ctx: &egui::Context) {
        // the order is already in dictionaries.json; dictionaries that did
        // not load keep their place there
        self.load_progress = None;
        self.loader = None;
        if std::mem::take(&mut self.extra_load) {
            // new files from the dictionary folders: no tabs to restore
            if self.load_errors.is_empty() {
                let msg = tr_args("{n} sözlük eklendi", &[("n", &self.loaded_count)]);
                self.set_status(msg, 4);
            } else {
                let msg = format!(
                    "{} {}",
                    tr_args("{n} sözlük açılamadı:", &[("n", &self.load_errors.len())]),
                    self.load_errors.join("; ")
                );
                self.set_status(msg, 12);
            }
            self.refresh_lists();
            return;
        }
        self.first_run(ctx);
        if let Some(w) = self.pending_popup.take() {
            self.popup_lookup(ctx, &w);
        }
        if !self.load_errors.is_empty() {
            let msg = format!(
                "{} {}",
                tr_args("{n} sözlük açılamadı:", &[("n", &self.load_errors.len())]),
                self.load_errors.join("; ")
            );
            self.set_status(msg, 12);
        } else if self.loaded_count > 0 {
            let msg = tr_args("{n} sözlük yüklendi", &[("n", &self.loaded_count)]);
            self.set_status(msg, 4);
        }
        if self.prefs.bool("general.restore_tabs") {
            let words: Vec<String> = self
                .prefs
                .get("state.open_tabs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str())
                        .filter(|w| !w.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if !words.is_empty() {
                for (i, w) in words.iter().enumerate() {
                    if i > 0 {
                        self.tabs.push(Tab::welcome());
                    }
                    let (entries, fz) = self.search_with_fallback(w, None);
                    let idx = self.tabs.len() - 1;
                    self.show_in_tab(idx, w, entries, Some(fz), false);
                }
                self.current =
                    (self.prefs.int("state.current_tab").max(0) as usize).min(self.tabs.len() - 1);
                self.update_favorite_flag();
                return;
            }
        }
        if !self.search.trim().is_empty() {
            self.edited_at = Some(Instant::now() - Duration::from_secs(5));
        }
    }

    fn check_updates(&mut self, ctx: &egui::Context, silent: bool) {
        self.update_silent = silent;
        #[cfg(feature = "update")]
        {
            let (tx, rx) = channel();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::updater::latest_version());
                c.request_repaint();
            });
            self.update_rx = Some(rx);
            if !silent {
                self.set_status(tr("Güncellemeler denetleniyor…"), 6);
            }
        }
        #[cfg(not(feature = "update"))]
        {
            let _ = ctx;
            if !silent {
                self.update_msg = Some(tr("Bu derleme `update` özelliği olmadan yapılmış.\nGüncellemek için: cargo install dictz --locked --force"));
            }
        }
    }

    fn poll_updates(&mut self) {
        let Some(rx) = &self.update_rx else { return };
        let Ok(res) = rx.try_recv() else { return };
        self.update_rx = None;
        match res {
            Ok(latest) => {
                #[cfg(feature = "update")]
                let newer = crate::updater::is_newer(&latest, VERSION);
                #[cfg(not(feature = "update"))]
                let newer = false;
                if newer {
                    let msg = format!(
                        "{}\n{} dictz update",
                        tr_args(
                            "Yeni sürüm var: {latest} (kurulu: {v}).",
                            &[("latest", &latest), ("v", &VERSION)]
                        ),
                        tr("Güncellemek için terminalde:")
                    );
                    self.set_status(
                        tr_args(
                            "Yeni sürüm: dictz {latest} — terminalde `dictz update`",
                            &[("latest", &latest)],
                        ),
                        15,
                    );
                    if !self.update_silent {
                        self.update_msg = Some(msg);
                    }
                } else if !self.update_silent {
                    self.update_msg = Some(tr_args("dictz {v} güncel.", &[("v", &VERSION)]));
                }
            }
            Err(e) => {
                if !self.update_silent {
                    self.update_msg = Some(format!("Denetlenemedi: {}", e));
                }
            }
        }
    }

    // ------------------------------------------------------------ lists

    fn refresh_lists(&mut self) {
        if let Some(h) = &self.history {
            self.more.folders = h.folders().unwrap_or_default();
            if !self.more.folders.iter().any(|f| f.0 == self.more.folder) {
                self.more.folder.clear();
            }
            let limit = self.prefs.int("history.favorites_limit").max(1) as usize;
            self.favorites = if self.more.folder.is_empty() {
                h.favorites(limit)
            } else {
                h.favorites_in(&self.more.folder, limit)
            }
            .unwrap_or_default();
            self.recent = h
                .recent(self.prefs.int("history.limit").max(1) as usize)
                .unwrap_or_default();
        }
        self.update_favorite_flag();
    }

    /// Every sound of a page, as (dictionary, file, label) — the label says
    /// what it is ("BrE", "AmE", an example …), see [`crate::html::sounds`].
    fn page_sounds(groups: &[Group]) -> Vec<(String, String, String)> {
        groups
            .iter()
            .flat_map(|g| {
                g.articles.iter().flat_map(move |a| {
                    crate::html::sounds(&a.lines)
                        .into_iter()
                        .map(move |(n, l)| (g.dict.clone(), n, l))
                })
            })
            .collect()
    }

    fn tab_sounds(&self) -> Vec<(String, String, String)> {
        self.tabs
            .get(self.current)
            .map(|t| Self::page_sounds(t.groups()))
            .unwrap_or_default()
    }

    /// Where the sound button is on the current page (`None` = not started).
    fn sound_index(&self) -> Option<usize> {
        let (tab, word, i) = self.sound_pos.as_ref()?;
        (*tab == self.current && *word == self.current_word()).then_some(*i)
    }

    /// "2/14 · Longman DOCE · AmE".
    fn sound_text(&self, sounds: &[(String, String, String)], i: usize) -> String {
        let (d, _, label) = &sounds[i];
        format!(
            "{}/{} · {} · {}",
            i + 1,
            sounds.len(),
            self.qm.title(d),
            label
        )
    }

    fn play_sound_at(&mut self, i: usize) {
        let sounds = self.tab_sounds();
        if sounds.is_empty() {
            // no sound of the dictionaries: the AI voice reads the first word (0.3.8)
            if self.voice_ready() {
                let first = self.tabs.get(self.current).and_then(|t| {
                    t.groups().first().and_then(|g| {
                        g.articles
                            .first()
                            .map(|a| (g.dict.clone(), a.headword.clone()))
                    })
                });
                if let Some((d, w)) = first {
                    self.say_entry(&d, &w);
                }
            }
            return;
        }
        let i = i % sounds.len();
        self.sound_pos = Some((self.current, self.current_word(), i));
        let (d, n, _) = sounds[i].clone();
        self.play_audio(&d, &n);
        let text = self.sound_text(&sounds, i);
        self.set_status(format!("🔊 {text}"), 5);
    }

    fn current_word(&self) -> String {
        self.tabs
            .get(self.current)
            .map(|t| t.word.clone())
            .unwrap_or_default()
    }

    fn update_favorite_flag(&mut self) {
        let w = self.current_word();
        self.is_favorite = !w.is_empty()
            && self
                .history
                .as_ref()
                .map(|h| h.is_favorite(&w).unwrap_or(false))
                .unwrap_or(false);
    }

    // ------------------------------------------------------------ search

    fn case_filter(&self, q: &str, mut entries: Vec<DictionaryEntry>) -> Vec<DictionaryEntry> {
        if !self.prefs.bool("search.ignore_case") {
            entries.retain(|e| e.headword == q);
        }
        entries
    }

    /// "Did you mean" for `q` only when the candidate list is ready (empty
    /// otherwise; nothing is asked from the suggestion thread).
    fn ready_fuzzy(&mut self, q: &str) -> Vec<(String, f64)> {
        let p = self.suggest_params();
        let Some(w) = self.suggester.as_ref() else {
            return self.qm.fuzzy(q, p.fuzzy_limit, p.fuzzy_cutoff);
        };
        match w.ready(&self.qm.enabled_snapshot()) {
            Some(c) => crate::fuzzy::extract_prepared(q.trim(), &c, p.fuzzy_limit, p.fuzzy_cutoff),
            None => Vec::new(),
        }
    }

    /// "Did you mean" for `q` when the candidate list is ready; otherwise
    /// the suggestion thread works it out and the page is filled in when it
    /// answers (`suggest_answers`).
    fn fuzzy(&mut self, q: &str) -> Vec<(String, f64)> {
        if !self.prefs.bool("search.fuzzy") || q.trim().is_empty() {
            return Vec::new();
        }
        let p = self.suggest_params();
        let Some(w) = self.suggester.as_ref() else {
            return self.qm.fuzzy(q, p.fuzzy_limit, p.fuzzy_cutoff);
        };
        let snap = self.qm.enabled_snapshot();
        match w.ready(&snap) {
            Some(c) => crate::fuzzy::extract_prepared(q.trim(), &c, p.fuzzy_limit, p.fuzzy_cutoff),
            None => {
                w.fuzzy(
                    q,
                    snap,
                    crate::suggest::Params {
                        limit: p.fuzzy_limit,
                        ..p
                    },
                );
                Vec::new()
            }
        }
    }

    fn suggest_params(&self) -> crate::suggest::Params {
        crate::suggest::Params {
            limit: self.prefs.int("search.suggestion_limit").max(1) as usize,
            fuzzy_fill_below: if self.prefs.bool("search.fuzzy") {
                self.prefs.int("search.fuzzy_fill_below").max(0) as usize
            } else {
                0
            },
            fuzzy_limit: self.prefs.int("search.fuzzy_limit").max(1) as usize,
            fuzzy_cutoff: self.prefs.float("search.fuzzy_cutoff"),
            ignore_punctuation: self.prefs.bool("search.ignore_punctuation"),
        }
    }

    /// Answers of the suggestion thread; builds the candidate list in the
    /// background once the dictionaries have stayed the same for a moment.
    fn suggest_answers(&mut self, ctx: &egui::Context) {
        let Some(w) = self.suggester.as_ref() else {
            return;
        };
        let mut answers = Vec::new();
        while let Some(a) = w.try_recv() {
            answers.push(a);
        }
        for a in answers {
            match a {
                crate::suggest::Answer::Suggest { query, list } => {
                    if self.search.trim() == query.trim() {
                        self.show_suggestions = !list.is_empty();
                        self.suggestions = list;
                        self.sugg_index = None;
                    }
                }
                crate::suggest::Answer::Fuzzy { query, list } => {
                    if list.is_empty() {
                        continue;
                    }
                    // every page still showing "no result" for this word
                    for t in self.tabs.iter_mut() {
                        if let Content::NotFound {
                            query: q,
                            suggestions,
                        } = &mut t.content
                        {
                            if *q == query && suggestions.is_empty() {
                                *suggestions = list.clone();
                            }
                        }
                    }
                }
            }
        }
        if self.load_progress.is_some() || !self.prefs.bool("search.fuzzy") {
            return;
        }
        let snap = self.qm.enabled_snapshot();
        if snap != self.warm.0 {
            self.warm = (snap, Some(Instant::now()));
        }
        if let Some(t) = self.warm.1 {
            let settle = Duration::from_millis(1500);
            if t.elapsed() >= settle {
                self.warm.1 = None;
                if let Some(w) = self.suggester.as_ref() {
                    w.warm(self.warm.0.clone());
                }
            } else {
                ctx.request_repaint_after(settle - t.elapsed());
            }
        }
    }

    fn search_with_fallback(
        &mut self,
        q: &str,
        dicts: Option<&[String]>,
    ) -> (Vec<DictionaryEntry>, Vec<(String, f64)>) {
        let max = self.prefs.int("search.max_articles").max(1) as usize;
        let limit = Some(max);
        let rx = crate::matching::regex_of(q);
        if rx.is_some() || crate::matching::has_wildcard(q) {
            // "/^un.*ly$/" (0.4.3), "app*", "c?t": the articles of every matching headword
            let mut entries = Vec::new();
            let words = match rx {
                Some(r) => self.qm.regex_matches(r, max),
                None => self.qm.wildcard_matches(q, max),
            };
            for w in words {
                let left = max - entries.len();
                entries.extend(self.qm.search_in(&w, true, dicts, Some(left)));
                if entries.len() >= max {
                    break;
                }
            }
            return (entries, Vec::new());
        }
        let exact = self.qm.search_in(q, true, dicts, limit);
        let mut entries = self.case_filter(q, exact);
        // kalemler → kalem, books → book, privet → привет (0.3.6)
        if entries.is_empty() || self.prefs.bool("morphology.always") {
            let more = self.morph_entries(q, dicts, max.saturating_sub(entries.len()), &entries);
            entries.extend(more);
        }
        if dicts.is_none() {
            entries.extend(self.sound_entries(q, true));
        }
        if entries.is_empty() && self.prefs.bool("search.ignore_punctuation") {
            // "ice-cream" → "ice cream", "icecream" (GoldenDict: ignore punctuation / whitespace)
            for w in self.qm.loose_matches(q, 20) {
                let left = max - entries.len();
                entries.extend(self.qm.search_in(&w, true, dicts, Some(left)));
                if entries.len() >= max {
                    break;
                }
            }
        }
        if entries.is_empty() && self.prefs.bool("search.prefix_fallback") {
            entries = self.qm.search_in(q, false, dicts, limit);
            crate::fuzzy::closest_first(q, &mut entries, |e| e.headword.as_str());
            // "fuly" starts no real word: "did you mean fully" beats "fulyie"
            // (0.4.1; only when the candidate list is ready, never waits)
            if !entries.is_empty() && self.prefs.bool("search.fuzzy") {
                if let Some(best) = self.ready_fuzzy(q).into_iter().next() {
                    let heads: Vec<&str> = entries.iter().map(|e| e.headword.as_str()).collect();
                    if crate::fuzzy::prefer_suggestion(q, &heads, &best.0) {
                        entries.clear();
                    }
                }
            }
        }
        let parts = if entries.is_empty() {
            self.phrase_words(q) // a phrase: its words, each a link (0.4.3)
        } else {
            Vec::new()
        };
        let fz = if !parts.is_empty() {
            parts
        } else if entries.is_empty() {
            self.fuzzy(q)
        } else {
            Vec::new()
        };
        (entries, fz)
    }

    fn groups(entries: Vec<DictionaryEntry>) -> Vec<Group> {
        let mut out: Vec<Group> = Vec::new();
        for e in entries {
            // plain text gets its parts marked (0.3.1), then drawn like HTML
            let lines = if html::looks_like_html(&e.definition) {
                html::parse(&e.definition)
            } else {
                html::parse(&crate::pretty::pretty_text(&e.definition))
            };
            let a = Article {
                headword: e.headword,
                definition: e.definition,
                lines,
            };
            match out.iter_mut().find(|g| g.dict == e.dictionary_id) {
                Some(g) => g.articles.push(a),
                None => out.push(Group {
                    dict: e.dictionary_id,
                    articles: vec![a],
                }),
            }
        }
        out
    }

    /// Show `entries` in tab `idx`. `fz` = did-you-mean list (computed when
    /// `None` and nothing was found).
    fn show_in_tab(
        &mut self,
        idx: usize,
        word: &str,
        entries: Vec<DictionaryEntry>,
        fz: Option<Vec<(String, f64)>>,
        record: bool,
    ) {
        self.generation += 1;
        let found = !entries.is_empty();
        let content = if found {
            Content::Articles(Self::groups(entries))
        } else {
            let suggestions = match fz {
                Some(f) => f,
                None => self.fuzzy(word),
            };
            Content::NotFound {
                query: word.to_string(),
                suggestions,
            }
        };
        let tab = &mut self.tabs[idx];
        tab.word = word.to_string();
        tab.content = content;
        tab.generation = self.generation;
        if !word.is_empty() {
            // the online sources are asked once typing has stopped (0.3.6)
            self.online_due = Some((
                word.to_string(),
                Instant::now() + Duration::from_millis(650),
            ));
        }
        self.find_current = 0;
        if found && record {
            if self.prefs.bool("history.enabled") {
                if let Some(h) = &self.history {
                    let _ = h.record(word, "");
                }
                self.refresh_lists();
            }
            let mut played = false;
            if self.prefs.bool("audio.auto_play") {
                let first = self.tabs[idx].groups().iter().find_map(|g| {
                    g.articles.iter().find_map(|a| {
                        render::first_audio(&a.lines).map(|s| (g.dict.clone(), s.to_string()))
                    })
                });
                if let Some((d, s)) = first {
                    self.play_audio(&d, &s);
                    played = true;
                }
            }
            if !played && self.voice_auto() {
                let first = self.tabs[idx].groups().first().and_then(|g| {
                    g.articles
                        .first()
                        .map(|a| (g.dict.clone(), a.headword.clone()))
                });
                if let Some((d, w)) = first {
                    self.say_entry(&d, &w);
                }
            }
        }
        self.update_favorite_flag();
    }

    fn timed<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let t = Instant::now();
        let r = f(self);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let groups = self
            .tabs
            .get(self.current)
            .map(|t| t.groups())
            .unwrap_or(&[]);
        let n: usize = groups.iter().map(|g| g.articles.len()).sum();
        self.timing = format!(
            "{} · {:.0} ms",
            tr_args("{n} madde · {m} sözlük", &[("n", &n), ("m", &groups.len())]),
            ms
        );
        r
    }

    fn push_nav(&mut self, word: &str) {
        if self.applying_nav || word.is_empty() {
            return;
        }
        if self.nav_cursor >= 0
            && self
                .nav
                .get(self.nav_cursor as usize)
                .map(|w| w == word)
                .unwrap_or(false)
        {
            return;
        }
        self.nav.truncate((self.nav_cursor + 1).max(0) as usize);
        self.nav.push(word.to_string());
        self.nav_cursor = self.nav.len() as isize - 1;
    }

    fn open_word(&mut self, word: &str, dicts: Option<Vec<String>>, new_tab: bool) {
        let word = word.trim().to_string();
        if word.is_empty() {
            return;
        }
        // the word list follows the word: Enter pressed before the list had
        // filled in (fast typing) left it empty (0.2.5)
        let stale =
            self.search.trim() != word || self.suggestions.is_empty() || self.edited_at.is_some();
        self.search = word.clone();
        self.edited_at = None;
        if stale && !self.qm.loaded_names().is_empty() {
            self.request_suggestions(&word);
        }
        self.show_suggestions = false;
        self.timed(|s| {
            let (entries, fz) = s.search_with_fallback(&word, dicts.as_deref());
            if new_tab {
                s.tabs.push(Tab::welcome());
                s.current = s.tabs.len() - 1;
            }
            s.show_in_tab(s.current, &word, entries, Some(fz), true);
        });
        self.push_nav(&word);
    }

    /// Fill the word list for `q` (from the suggestion thread when there is one).
    fn request_suggestions(&mut self, q: &str) {
        let p = self.suggest_params();
        if let Some(w) = self.suggester.as_ref() {
            // the word list fills in when the suggestion thread answers
            w.suggest(q, self.qm.enabled_snapshot(), p);
        } else {
            self.suggestions = self.qm.suggest_with(
                q,
                p.limit,
                p.fuzzy_fill_below,
                p.fuzzy_limit,
                p.fuzzy_cutoff,
            );
            self.show_suggestions = !self.suggestions.is_empty();
            self.sugg_index = None;
        }
    }

    fn run_live_search(&mut self) {
        let q = self.search.trim().to_string();
        if q.chars().count() < self.prefs.int("search.min_chars").max(1) as usize {
            self.suggestions.clear();
            self.show_suggestions = false;
            return;
        }
        self.request_suggestions(&q);
        if !self.prefs.bool("search.live")
            || crate::matching::has_wildcard(&q)
            || q.starts_with('/')
        {
            return;
        }
        let limit = Some(self.prefs.int("search.max_articles").max(1) as usize);
        let found = self.timed(|s| {
            let exact = s.qm.search_in(&q, true, None, limit);
            let mut entries = s.case_filter(&q, exact);
            // 0.3.7: no base forms while typing (dozens of look-ups in every
            // dictionary on each letter); Enter / double click do it
            entries.extend(s.sound_entries(&q, false));
            if entries.is_empty() {
                return false;
            }
            s.show_in_tab(s.current, &q, entries, None, true);
            true
        });
        if found {
            self.push_nav(&q);
        }
    }

    fn run_explicit(&mut self, new_tab: bool) {
        let q = self.search.trim().to_string();
        let new_tab = new_tab || self.prefs.bool("search.enter_new_tab");
        self.open_word(&q, None, new_tab);
        self.edited_at = None;
    }

    fn apply_nav(&mut self) {
        let Some(word) = self.nav.get(self.nav_cursor.max(0) as usize).cloned() else {
            return;
        };
        self.applying_nav = true;
        self.open_word(&word, None, false);
        self.applying_nav = false;
    }

    // ------------------------------------------------------------ dictionaries

    /// Add dictionary files (and folders' dictionaries) — in the background.
    fn add_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let rec = self.prefs.bool("dictionaries.recursive");
        let mut files = Vec::new();
        let mut scans: Vec<crate::loading::Scan> = Vec::new();
        for p in paths {
            let p = std::path::absolute(&p).unwrap_or(p);
            if p.is_dir() {
                scans.push(Box::new(move || scan_folder(&p, rec)));
            } else {
                files.push(p);
            }
        }
        if self.qm.index.is_none() {
            // no data folder: read here (rare)
            for p in files {
                if let Err(e) = self.qm.add_dictionary(&p, false) {
                    self.error = Some((tr("Yüklenemedi"), format!("{}\n\n{}", p.display(), e)));
                }
            }
            self.media_cache.clear();
            return;
        }
        if !files.is_empty() {
            self.load_new_files(ctx, files);
        }
        if !scans.is_empty() {
            self.queue_work(ctx, Vec::new(), scans, Vec::new());
        }
    }

    /// Add dictionary files that are not in the list yet, in the background.
    fn load_new_files(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        let known: std::collections::HashSet<String> = self
            .qm
            .index
            .as_ref()
            .and_then(|i| i.list_dictionaries(false).ok())
            .unwrap_or_default()
            .iter()
            .map(|r| crate::registry::norm_path(&r.path))
            .collect();
        let new: Vec<PathBuf> = files
            .into_iter()
            .filter(|f| !known.contains(&crate::registry::norm_path(f)))
            .collect();
        if new.is_empty() {
            self.set_status(tr("Yeni sözlük yok"), 4);
            return;
        }
        self.queue_work(ctx, new, Vec::new(), Vec::new());
    }

    /// Read dictionaries' files again (new article store + headword index) in
    /// the background; each keeps its place.
    fn rebuild_dictionaries(&mut self, ctx: &egui::Context, names: Vec<String>) {
        let mut work = Vec::new();
        for n in names {
            let enabled = self.qm.is_enabled(&n);
            // Windows: the store file must be closed to be replaced
            if let Some(path) = self.qm.suspend(&n) {
                work.push((n, path, enabled));
            }
        }
        self.media_cache.clear();
        if !work.is_empty() {
            self.queue_work(ctx, Vec::new(), Vec::new(), work);
        }
    }

    /// Scan every dictionary folder now (in the background) and add the new files.
    fn rescan_folders(&mut self, ctx: &egui::Context) {
        let prefs = self.prefs.clone();
        let dir = self.data_dir.clone();
        self.queue_work(
            ctx,
            Vec::new(),
            vec![Box::new(move || scan_sources(&prefs, Some(&dir)))],
            Vec::new(),
        );
    }

    /// Keep `folder` in the dictionary folders (Preferences → Dictionaries;
    /// scanned at every start) and add its dictionaries now (listed in the
    /// background: a big folder tree must not stop the window).
    fn add_folder(&mut self, ctx: &egui::Context, folder: &Path) {
        if add_folder_source(&mut self.prefs, folder, None) {
            self.save_prefs();
        }
        let me = crate::registry::norm_path(folder);
        let rec = folder_sources(&self.prefs)
            .into_iter()
            .find(|(f, _)| *f == me)
            .map(|(_, r)| r)
            .unwrap_or(true);
        let folder = folder.to_path_buf();
        self.queue_work(
            ctx,
            Vec::new(),
            vec![Box::new(move || scan_folder(&folder, rec))],
            Vec::new(),
        );
    }

    // ------------------------------------------------------------ center

    /// The Dictionary Center (one window, kept while dictz runs).
    fn ensure_center(&mut self, ctx: &egui::Context) {
        if self.center.is_none() && self.qm.index.is_some() {
            self.center = Some(super::center::CenterWindow::new(
                ctx,
                &self.data_dir,
                &self.prefs,
            ));
        }
    }

    fn open_center(&mut self, ctx: &egui::Context, tab: usize) {
        self.ensure_center(ctx);
        if self.center.is_none() {
            return;
        }
        if let Some(c) = &mut self.center {
            c.tab = tab;
        }
        self.center_open = true;
    }

    /// Draw the center (when open) and do what it asks; its downloads are
    /// followed also while it is closed.
    fn center_events(&mut self, ctx: &egui::Context) {
        use super::center::{Event, MineRow};
        let Some(mut c) = self.center.take() else {
            return;
        };
        let mut open = self.center_open;
        // "Sözlüklerim": every dictionary of the list, also the failed ones
        let rows: Vec<MineRow> = if open {
            self.qm
                .list_rows()
                .into_iter()
                .map(|r| {
                    // the same pair as the article header: set by hand (0.3.3),
                    // else the file's own languages, else the one in the name
                    let langs = self
                        .qm
                        .dictionary(&r.name)
                        .and_then(|_| self.qm.langs(&r.name))
                        .map(|(a, b)| format!("{a} → {b}"))
                        .unwrap_or_default();
                    MineRow {
                        name: r.name.clone(),
                        enabled: r.enabled,
                        loaded: r.loaded,
                        error: r.error.clone(),
                        format: r.format.clone(),
                        words: r.word_count as u64,
                        langs,
                        path: r.path.clone(),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let events = {
            let looks = &mut self.dict_looks;
            let qm = &self.qm;
            let mut badge = |ui: &mut egui::Ui, name: &str| {
                let look = looks.get(ui.ctx(), qm, name);
                super::dictbadge::badge(ui, &look, 16.0);
            };
            c.update(ctx, &mut open, rows, &mut badge)
        };
        self.center = Some(c);
        self.center_open = open;
        for ev in events {
            match ev {
                Event::InstallFiles(files) => self.load_new_files(ctx, files),
                Event::RemoveFiles(files) => {
                    let want: std::collections::HashSet<String> = files
                        .iter()
                        .map(|f| crate::registry::norm_path(Path::new(f)))
                        .collect();
                    for row in self.dictionary_rows() {
                        if want.contains(&crate::registry::norm_path(&row.path)) {
                            let _ = self.qm.remove_dictionary(&row.name);
                            self.media_cache.retain(|k, _| k.0 != row.name);
                        }
                    }
                }
                Event::RemoveAll => {
                    for row in self.dictionary_rows() {
                        let _ = self.qm.remove_dictionary(&row.name);
                    }
                    self.media_cache.clear();
                }
                Event::Imported(settings) => self.after_import(ctx, settings),
                Event::SetEnabled(n, on) => self.apply(ctx, Action::SetEnabled(n, on)),
                Event::Solo(names) => {
                    for n in self.qm.loaded_names() {
                        let on = names.contains(&n);
                        self.qm.set_enabled(&n, on);
                    }
                    self.rerun_current();
                }
                Event::ToGroup(group, names) => self.add_to_group(&group, &names),
                Event::SetOrder(names) => self.apply(ctx, Action::SetOrder(names)),
                Event::Info(n) => self.info = Some(n),
                Event::Reindex(names) => self.rebuild_dictionaries(ctx, names),
                Event::AddFiles => self.apply(ctx, Action::AddDictionaryDialog),
                Event::AddFolder => self.apply(ctx, Action::AddFolderDialog),
                Event::Rescan => self.rescan_folders(ctx),
                Event::Remove(names, files) => {
                    // closed first: Windows cannot delete an open file
                    for n in &names {
                        let _ = self.qm.remove_dictionary(n);
                        self.media_cache.retain(|k, _| k.0 != *n);
                    }
                    let mut problems = Vec::new();
                    for f in files {
                        if let Err(e) = std::fs::remove_file(&f) {
                            problems.push(format!("{}: {}", f.display(), e));
                        }
                    }
                    if !problems.is_empty() {
                        self.error = Some((tr("Kaldır"), problems.join("\n")));
                    }
                    self.refresh_lists();
                    self.rerun_current();
                }
                Event::PrefsChanged(p) => {
                    let before = folder_sources(&self.prefs);
                    let mut p = p;
                    for (k, _) in state_defaults() {
                        if let Some(v) = self.prefs.get(k) {
                            let _ = p.set(k, v.clone());
                        }
                    }
                    self.prefs = p;
                    self.save_prefs();
                    self.apply_prefs(ctx);
                    let after = folder_sources(&self.prefs);
                    if after.iter().any(|f| !before.contains(f)) {
                        self.rescan_folders(ctx); // new folders: their dictionaries are added now
                    }
                }
            }
        }
    }

    fn dictionary_rows(&self) -> Vec<crate::index::DictionaryRow> {
        self.qm
            .index
            .as_ref()
            .and_then(|i| i.list_dictionaries(false).ok())
            .unwrap_or_default()
    }

    /// Open what an imported setup added (in the background); new settings
    /// apply at once.
    fn after_import(&mut self, ctx: &egui::Context, settings: bool) {
        if settings {
            let path = self.data_dir.join(crate::settings::SETTINGS_FILE);
            self.prefs = Preferences::load(&path);
            self.apply_prefs(ctx);
            if let Some(c) = &mut self.center {
                c.set_prefs(&self.prefs);
            }
        }
        let loaded: std::collections::HashSet<String> =
            self.qm.loaded_names().into_iter().collect();
        let rows: Vec<crate::index::DictionaryRow> = self
            .dictionary_rows()
            .into_iter()
            .filter(|r| !loaded.contains(&r.name))
            .collect();
        if rows.is_empty() {
            self.refresh_lists();
            return;
        }
        if self.loader.is_some() {
            let files = rows.into_iter().map(|r| r.path).collect();
            self.queue_work(ctx, files, Vec::new(), Vec::new());
        } else {
            self.start_job(ctx, rows, Vec::new(), Vec::new(), Vec::new(), true);
        }
        self.refresh_lists();
    }

    fn play_audio(&mut self, dict: &str, name: &str) {
        let bytes = self.qm.media(dict).and_then(|m| m.read(name)).or_else(|| {
            // the extra sources (0.3.6): sound folders, online pronunciations
            if dict == crate::sources::SoundFolders::NAME {
                self.sound_folders.as_ref().and_then(|f| f.read(name))
            } else {
                crate::media::remote_sound(name)
            }
        });
        let Some(bytes) = bytes else {
            self.set_status(
                tr_args("Ses dosyası bulunamadı: {name}", &[("name", &name)]),
                4,
            );
            return;
        };
        self.set_status(tr_args("Çalınıyor: {name}", &[("name", &name)]), 3);
        self.audio_note_until = Some(Instant::now() + std::time::Duration::from_millis(2500));
        audio::play(audio::Request {
            bytes,
            name: name.to_string(),
            cache_dir: self.data_dir.join("media-cache"),
            volume: self.prefs.int("audio.volume"),
            speed: self.prefs.float("audio.speed"),
            player: self.prefs.str("audio.player"),
            command: self.prefs.str("audio.command"),
        });
    }

    fn handle_link(&mut self, dict: &str, href: &str) {
        if let Some(rest) = href.strip_prefix("dictz-say:") {
            if let Some((lang, word)) = rest.split_once('/') {
                let (lang, word) = (lang.to_string(), word.to_string());
                self.say_text(&lang, &word, None);
            }
            return;
        }
        if let Some(rest) = href
            .strip_prefix("bword:")
            .or_else(|| href.strip_prefix("dict:"))
            .or_else(|| href.strip_prefix("entry:"))
        // MDict's cross-reference (0.3.5)
        {
            let word = percent_decode(rest.trim_start_matches('/'));
            self.open_word(&word, None, false);
        } else if let Some(rest) = href.strip_prefix("sound://") {
            self.play_audio(dict, rest);
            // the toolbar button goes on from the sound clicked in the article
            if let Some(i) = self
                .tab_sounds()
                .iter()
                .position(|(d, n, _)| d == dict && n == rest)
            {
                self.sound_pos = Some((self.current, self.current_word(), i));
            }
        } else if href.starts_with("http://")
            || href.starts_with("https://")
            || href.starts_with("mailto:")
        {
            if let Err(e) = system::open_external(href) {
                self.set_status(format!("{} {}", tr("Bağlantı açılamadı:"), e), 5);
            }
        } else if media_kind(href) == MediaKind::Audio {
            self.play_audio(dict, href);
        }
    }

    fn group_text(g: &Group) -> String {
        let mut s = String::new();
        for a in &g.articles {
            s.push_str(&a.headword);
            s.push('\n');
            s.push_str(&html::to_text(&a.definition));
            s.push_str("\n\n");
        }
        s
    }

    fn article_text(&self, only: Option<usize>) -> String {
        let Some(tab) = self.tabs.get(self.current) else {
            return String::new();
        };
        let mut out = String::new();
        for (i, g) in tab.groups().iter().enumerate() {
            if only.map(|o| o != i).unwrap_or(false) {
                continue;
            }
            if only.is_none() {
                out.push_str(&format!("== {} ==\n", g.dict));
            }
            out.push_str(&Self::group_text(g));
        }
        out.trim_end().to_string() + "\n"
    }

    fn article_html(&self) -> String {
        let Some(tab) = self.tabs.get(self.current) else {
            return String::new();
        };
        let esc = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let mut body = String::new();
        for g in tab.groups() {
            body.push_str(&format!(
                "<h2 class=\"dict\">{}</h2>\n",
                esc(&self.qm.title(&g.dict))
            ));
            for a in &g.articles {
                body.push_str(&format!(
                    "<h3>{}</h3>\n<div class=\"def\">{}</div>\n",
                    esc(&a.headword),
                    a.definition
                ));
            }
        }
        format!(
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{}</title>\n<style>body{{font-family:sans-serif;max-width:52em;margin:2em auto;line-height:{}}} h2.dict{{color:{};font-size:1em;border-bottom:1px solid #ccc}}</style></head>\n<body>\n{}</body></html>\n",
            esc(&tab.word),
            self.prefs.float("article.line_spacing"),
            {
                let c = self.accent();
                format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
            },
            body
        )
    }

    fn info_text(&self, name: &str) -> String {
        let Some(d) = self.qm.dictionary(name) else {
            return String::new();
        };
        let m = d.metadata();
        let p = &m.file_path;
        let size = std::fs::metadata(p).map(|x| x.len()).unwrap_or(0);
        let media = self
            .qm
            .media(name)
            .map(|m| m.search_locations())
            .unwrap_or_default();
        let rows: Vec<(String, String)> = vec![
            (tr("Ad"), m.name.clone()),
            (tr("Biçim"), m.format.clone()),
            (tr("Kelime"), group(m.word_count)),
            (tr("Kaynak dil"), or_dash(&m.source_language)),
            (tr("Hedef dil"), or_dash(&m.target_language)),
            (tr("Yazar"), or_dash(&m.author)),
            (tr("Dosya"), p.display().to_string()),
            (
                tr("Boyut"),
                format!("{} KB", group((size as f64 / 1024.0).round() as usize)),
            ),
            (
                tr("Etkin"),
                if self.qm.is_enabled(name) {
                    tr("evet")
                } else {
                    tr("hayır")
                },
            ),
            (
                tr("Medya klasörleri"),
                media
                    .iter()
                    .map(|x| x.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        ];
        let mut s = String::new();
        for (k, v) in rows {
            s.push_str(&format!("{}\t{}\n", k, v));
        }
        if !m.description.is_empty() {
            s.push('\n');
            s.push_str(&m.description);
        }
        s
    }

    // ------------------------------------------------------------ actions

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::OpenWord(w) => self.open_word(&w, None, false),
            Action::OpenWordIn { word, dicts } => self.open_word(&word, Some(dicts), true),
            Action::Explicit { new_tab } => self.run_explicit(new_tab),
            Action::NavBack => {
                if self.nav_cursor > 0 {
                    self.nav_cursor -= 1;
                    self.apply_nav();
                }
            }
            Action::NavForward => {
                if self.nav_cursor + 1 < self.nav.len() as isize {
                    self.nav_cursor += 1;
                    self.apply_nav();
                }
            }
            Action::Random => match self.qm.random_entry(None) {
                Some(e) => self.open_word(&e.headword, None, false),
                None => self.set_status(tr("Önce bir sözlük ekleyin."), 3),
            },
            Action::ToggleFavorite => {
                let w = Some(self.current_word())
                    .filter(|w| !w.is_empty())
                    .unwrap_or_else(|| self.search.trim().to_string());
                if !w.is_empty() {
                    if let Some(h) = &self.history {
                        let _ = h.toggle_favorite(&w);
                    }
                    self.refresh_lists();
                }
            }
            Action::Zoom(d) => {
                let z = ((self.prefs.float("article.zoom") + d) * 10.0).round() / 10.0;
                self.set_pref("article.zoom", Value::from(z));
            }
            Action::ZoomReset => self.set_pref("article.zoom", Value::from(1.0)),
            Action::SetTheme(t) => {
                self.set_pref("appearance.theme", Value::from(t));
                self.apply_prefs(ctx);
                self.set_status(format!("{}: {}", tr("Tema"), theme_label(t)), 3);
            }
            Action::SetLanguage(code) => {
                let _ = self
                    .prefs
                    .set("general.language", serde_json::Value::String(code));
                let _ = self.prefs.save();
                self.apply_prefs(ctx);
                self.dict_looks = Default::default();
            }
            Action::AddDictionaryDialog => {
                let picked = rfd::FileDialog::new()
                    .set_title(tr("Sözlük dosyası seçin"))
                    .add_filter(
                        tr("Tüm sözlükler"),
                        &[
                            "ifo", "dsl", "dz", "bgl", "index", "xdxf", "mdx", "slob", "zim",
                        ],
                    )
                    .add_filter("StarDict", &["ifo"])
                    .add_filter(tr("DSL / Lingvo"), &["dsl", "dz"])
                    .add_filter(tr("Babylon"), &["bgl"])
                    .add_filter("DictD", &["index"])
                    .add_filter("Slob / Aard 2", &["slob"])
                    .add_filter("ZIM / Kiwix", &["zim"])
                    .add_filter("XDXF", &["xdxf", "dz"])
                    .add_filter("MDict", &["mdx"])
                    .add_filter(tr("Tüm dosyalar"), &["*"])
                    .pick_files();
                if let Some(p) = picked {
                    self.add_paths(ctx, p);
                }
            }
            Action::AddFolderDialog => {
                if let Some(d) = rfd::FileDialog::new()
                    .set_title(tr("Sözlük klasörü seçin"))
                    .pick_folder()
                {
                    self.add_folder(ctx, &d);
                }
            }
            Action::AddPaths(p) => {
                // a folder is kept like "Add folder…" (scanned at every start)
                let (dirs, files): (Vec<PathBuf>, Vec<PathBuf>) =
                    p.into_iter().partition(|x| x.is_dir());
                for d in dirs {
                    self.add_folder(ctx, &d);
                }
                if !files.is_empty() {
                    self.add_paths(ctx, files);
                }
            }
            Action::OpenManager => self.open_center(ctx, super::center::TAB_MINE),
            Action::Jump(name) => self.jump_to_dictionary(&name),
            Action::MoveBefore(name, target) => {
                self.qm.move_before(&name, target.as_deref());
                self.rerun_current();
            }
            Action::SetOrder(names) => {
                self.qm.set_order(&names);
                self.rerun_current();
            }
            Action::ShowInMine(name, remove) => {
                self.open_center(ctx, super::center::TAB_MINE);
                if let Some(c) = &mut self.center {
                    c.select_dictionary(&name, remove);
                }
            }
            Action::OpenCenter(tab) => self.open_center(ctx, tab),
            Action::AddFromLink => {
                self.open_center(ctx, 2);
                if let Some(c) = &mut self.center {
                    c.add_from_link();
                }
            }
            Action::OpenPreferences => self.prefs_win = Some(PrefsWindow::new(&self.prefs)),
            Action::About => self.show_about = true,
            Action::Shortcuts => self.show_shortcuts = true,
            Action::CliHelp => self.show_cli = true,
            Action::CheckUpdates => self.check_updates(ctx, false),
            Action::OpenDataDir => {
                let _ = system::open_external(&self.data_dir.to_string_lossy());
            }
            Action::Quit => self.quit(ctx),
            Action::CreateShortcuts => {
                match crate::desktop::create_shortcuts(&self.data_dir, true, true) {
                    Ok(paths) if !paths.is_empty() => {
                        let list: Vec<String> =
                            paths.iter().map(|p| p.display().to_string()).collect();
                        self.error = Some((
                            tr("Kısayol"),
                            format!("{}\n{}", tr("Oluşturuldu:"), list.join("\n")),
                        ));
                    }
                    Ok(_) => {
                        self.error =
                            Some((tr("Kısayol"), tr("Masaüstü veya menü klasörü bulunamadı.")))
                    }
                    Err(e) => {
                        self.error = Some((
                            tr("Kısayol"),
                            format!("{}\n{}", tr("Kısayol oluşturulamadı:"), e),
                        ))
                    }
                }
            }
            Action::SetScan(on) => self.set_scan(ctx, on),
            Action::PopupLookup(w) => self.popup_lookup(ctx, &w),
            Action::ToggleMain => self.toggle_main(ctx),
            Action::NewTab => {
                self.tabs.push(Tab::welcome());
                self.current = self.tabs.len() - 1;
                self.update_favorite_flag();
                self.focus_search = true;
            }
            Action::CloseTab(i) => {
                if self.tabs.len() <= 1 {
                    self.tabs[0] = Tab::welcome();
                    self.current = 0;
                } else if i < self.tabs.len() {
                    self.tabs.remove(i);
                    if self.current >= self.tabs.len() || self.current > i {
                        self.current = self.current.saturating_sub(1);
                    }
                }
                self.update_favorite_flag();
            }
            Action::SelectTab(i) => {
                self.current = i.min(self.tabs.len() - 1);
                self.find_current = 0;
                self.update_favorite_flag();
            }
            Action::CycleTab(d) => {
                let n = self.tabs.len() as isize;
                self.current = (self.current as isize + d).rem_euclid(n) as usize;
                self.update_favorite_flag();
            }
            Action::TogglePref(key) => {
                let v = !self.prefs.bool(key);
                self.set_pref(key, Value::Bool(v));
                self.apply_prefs(ctx);
            }
            Action::Fullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Action::PlayNextSound => {
                let next = self.sound_index().map(|i| i + 1).unwrap_or(0);
                self.play_sound_at(next);
            }
            Action::PlaySound(i) => self.play_sound_at(i),
            Action::CopyWord => {
                let w = self.current_word();
                if !w.is_empty() {
                    ctx.copy_text(w.clone());
                    self.set_status(tr_args("Kopyalandı: {word}", &[("word", &w)]), 3);
                }
            }
            Action::CopyArticle(only) => {
                let t = self.article_text(only);
                if !t.trim().is_empty() {
                    ctx.copy_text(t);
                    self.set_status(tr("Makale panoya kopyalandı"), 3);
                }
            }
            Action::PrintArticle => {
                if self
                    .tabs
                    .get(self.current)
                    .map(|t| t.groups().is_empty())
                    .unwrap_or(true)
                {
                    return;
                }
                let html = self.article_html().replace(
                    "</body></html>",
                    "<script>window.addEventListener('load',()=>window.print())</script></body></html>",
                );
                let path = std::env::temp_dir().join("dictz-print.html");
                let res = std::fs::write(&path, html)
                    .and_then(|_| super::system::open_external(&path.to_string_lossy()));
                if let Err(e) = res {
                    self.set_status(format!("{}: {}", tr("Yazdırılamadı"), e), 5);
                }
            }
            Action::SaveArticle => {
                let word = self.current_word();
                if self
                    .tabs
                    .get(self.current)
                    .map(|t| t.groups().is_empty())
                    .unwrap_or(true)
                {
                    return;
                }
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Makaleyi kaydet"))
                    .set_file_name(format!("{}.html", word))
                    .add_filter("HTML", &["html", "htm"])
                    .add_filter(tr("Metin"), &["txt"])
                    .save_file()
                {
                    let txt = path
                        .extension()
                        .map(|e| e.eq_ignore_ascii_case("txt"))
                        .unwrap_or(false);
                    let data = if txt {
                        self.article_text(None)
                    } else {
                        self.article_html()
                    };
                    match std::fs::write(&path, data) {
                        Ok(()) => self.set_status(format!("Kaydedildi: {}", path.display()), 4),
                        Err(e) => self.error = Some((tr("Kaydedilemedi"), e.to_string())),
                    }
                }
            }
            Action::ExportItems(kind) => self.export_items(kind),
            Action::ImportItems(kind) => self.import_items(kind),
            Action::SendToAnki(card) => self.send_to_anki(card),
            Action::OpenFind => {
                self.find_open = true;
                self.focus_find = true;
            }
            Action::FindStep(d) => {
                if !self.find_open {
                    self.find_open = true;
                    self.focus_find = true;
                } else if self.find_count > 0 {
                    let n = self.find_count as isize;
                    self.find_current = (self.find_current as isize + d).rem_euclid(n) as usize;
                    self.find_scroll = true;
                }
            }
            Action::ExpandAll(on) => self.expand_all = Some(on),
            Action::ScrollToDict(i) => self.scroll_to_dict = Some(i),
            Action::Ask(c) => self.confirm = Some(c),
            Action::FocusSearch => self.focus_search = true,
            Action::Click(dict, Click::Link(href)) => self.handle_link(&dict, &href),
            Action::Click(dict, Click::Audio(name)) => self.play_audio(&dict, &name),
            Action::SetEnabled(name, on) => {
                self.qm.set_enabled(&name, on);
                self.rerun_current(); // the change shows at once
            }
            Action::Solo(name) => {
                for n in self.qm.loaded_names() {
                    self.qm.set_enabled(&n, n == name);
                }
                self.rerun_current();
                self.set_status(
                    tr_args(
                        "Yalnızca “{name}” etkin — Sözlükler → Tümünü etkinleştir ile geri alın",
                        &[("name", &name)],
                    ),
                    5,
                );
            }
            Action::EnableAll(on) => {
                for n in self.qm.loaded_names() {
                    self.qm.set_enabled(&n, on);
                }
                self.rerun_current();
            }
            Action::RemoveDict(name) => {
                if let Err(e) = self.qm.remove_dictionary(&name) {
                    self.error = Some((tr("Kaldırılamadı"), e.to_string()));
                }
                self.media_cache.retain(|k, _| k.0 != name);
            }
            // read again in the background (progress in the status bar)
            Action::Reindex(names) => self.rebuild_dictionaries(ctx, names),
            Action::Info(name) => self.info = Some(name),
            Action::Rename(name) => {
                let shown = self.qm.title(&name);
                self.rename = Some((name, shown));
            }
            Action::SetPairFilter(f, t, both) => {
                self.qm.set_pair_filter(&f, &t, both);
                let _ = self
                    .prefs
                    .set("state.pair_from", Value::from(f.to_uppercase()));
                let _ = self
                    .prefs
                    .set("state.pair_to", Value::from(t.to_uppercase()));
                let _ = self.prefs.set("state.pair_both", Value::from(both));
                self.rerun_current();
            }
            Action::Tool(t) => self.open_tool(ctx, t),
            Action::OpenWordTab(w, new_tab) => self.open_word(&w, None, new_tab),
            Action::ToggleFavoriteWord(w) => {
                if let Some(h) = &self.history {
                    let _ = h.toggle_favorite(&w);
                }
                self.refresh_lists();
                self.update_favorite_flag();
            }
            Action::More(m) => self.more(ctx, m),
            Action::EditLangs(name) => {
                let (ff, ft, fk) = self.qm.langs_fixed(&name);
                let found = self.qm.langs(&name);
                let f = if ff.is_empty() {
                    found.as_ref().map(|p| p.0.clone()).unwrap_or_default()
                } else {
                    ff
                };
                let t = if ft.is_empty() {
                    found.as_ref().map(|p| p.1.clone()).unwrap_or_default()
                } else {
                    ft
                };
                let view = self.qm.view(&name);
                self.langs_edit = Some(DictEdit {
                    name,
                    from: f,
                    to: t,
                    kind: fk,
                    view,
                });
            }

            Action::RemoveHistory(w) => {
                if let Some(h) = &self.history {
                    let _ = h.remove_history(&w);
                }
                self.refresh_lists();
            }
            Action::RemoveFavorite(w) => {
                if let Some(h) = &self.history {
                    let _ = h.remove_favorite(&w);
                }
                self.refresh_lists();
            }
        }
    }

    fn advanced(&mut self, ctx: &egui::Context, a: Advanced) {
        match a {
            Advanced::OpenData => self.apply(ctx, Action::OpenDataDir),
            Advanced::Rescan => {
                let prefs = match self.prefs_win.as_ref() {
                    Some(w) => w.draft.clone(),
                    None => self.prefs.clone(),
                };
                let dir = self.data_dir.clone();
                self.queue_work(
                    ctx,
                    Vec::new(),
                    vec![Box::new(move || scan_sources(&prefs, Some(&dir)))],
                    Vec::new(),
                );
            }
            Advanced::Reindex => {
                let names = self.qm.loaded_names();
                self.apply(ctx, Action::Reindex(names));
            }
            Advanced::CheckUpdates => self.check_updates(ctx, false),
            Advanced::ClearHistory => self.confirm = Some(Confirm::ClearHistory),
            Advanced::ClearFavorites => self.confirm = Some(Confirm::ClearFavorites),
            Advanced::Export => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("dictz-settings.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                {
                    let data = self
                        .prefs_win
                        .as_ref()
                        .map(|w| w.draft.export())
                        .unwrap_or_else(|| self.prefs.export());
                    let text = serde_json::to_string_pretty(&data).unwrap_or_default() + "\n";
                    match std::fs::write(&path, text) {
                        Ok(()) => self
                            .set_status(format!("{} {}", tr("Dışa aktarıldı:"), path.display()), 4),
                        Err(e) => self.error = Some((tr("Dışa aktarılamadı"), e.to_string())),
                    }
                }
            }
            Advanced::Import => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    let parsed = std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
                    match parsed {
                        Ok(v) => {
                            if let Some(w) = self.prefs_win.as_mut() {
                                let errors = w.draft.import(&v);
                                if !errors.is_empty() {
                                    self.error =
                                        Some((tr("İçe aktarma uyarıları"), errors.join("\n")));
                                }
                            }
                        }
                        Err(e) => self.error = Some((tr("İçe aktarılamadı"), e)),
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ shortcuts

    fn shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // the keys of Tercihler → Kısayollar (0.3.6); none while new keys are recorded
        if !self.prefs_win.as_ref().is_some_and(|w| w.capturing()) {
            for (sc, a) in self.app_shortcuts() {
                if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                    actions.push(a);
                }
            }
        }
        self.tab_group();
        self.group_keys(ctx, actions);
        if self.fullscreen && ctx.input(|i| i.key_pressed(Key::Escape)) && !self.find_open {
            actions.push(Action::Fullscreen);
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            actions.push(Action::AddPaths(dropped));
        }
    }

    // ------------------------------------------------------------ panels

    fn menu_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // the menus show the keys of Tercihler → Kısayollar (0.3.6)
        let keys: HashMap<String, String> =
            crate::shortcuts::effective(&self.prefs.list("hotkeys.app_shortcuts"))
                .into_iter()
                .collect();
        let k = |id: &str| keys.get(id).cloned().unwrap_or_default();
        let item = |ui: &mut egui::Ui, text: &str, shortcut: &str| -> bool {
            let clicked = ui
                .add(egui::Button::new(text).shortcut_text(shortcut))
                .clicked();
            if clicked {
                ui.close_menu();
            }
            clicked
        };
        let check = |ui: &mut egui::Ui, on: bool, text: &str, shortcut: &str| -> bool {
            let label = format!("{} {}", if on { "☑" } else { "☐" }, text);
            let clicked = ui
                .add(egui::Button::new(label).shortcut_text(shortcut))
                .clicked();
            if clicked {
                ui.close_menu();
            }
            clicked
        };
        egui::menu::bar(ui, |ui| {
            ui.menu_button(tr("Dosya"), |ui| {
                if item(ui, &tr("Makaleyi HTML olarak kaydet…"), &k("save_article")) {
                    actions.push(Action::SaveArticle);
                }
                if item(ui, &tr("Makaleyi yazdır…"), &k("print")) {
                    actions.push(Action::PrintArticle);
                }
                ui.menu_button(tr("Dışa / içe aktar"), |ui| {
                    for (label, a) in [
                        ("Favorileri dışa aktar…", Action::ExportItems("favorites")),
                        ("Favorileri içe aktar…", Action::ImportItems("favorites")),
                        ("Geçmişi dışa aktar…", Action::ExportItems("history")),
                        ("Geçmişi içe aktar…", Action::ImportItems("history")),
                    ] {
                        if item(ui, &tr(label), "") {
                            actions.push(a);
                        }
                    }
                });
                ui.separator();
                if item(ui, &tr("Masaüstü kısayolu oluştur"), "") {
                    actions.push(Action::CreateShortcuts);
                }
                if item(ui, &tr("Çıkış"), &k("quit")) {
                    actions.push(Action::Quit);
                }
            });
            ui.menu_button(tr("Düzen"), |ui| {
                if item(ui, &tr("Kelimeyi kopyala"), &k("copy_word")) {
                    actions.push(Action::CopyWord);
                }
                if item(ui, &tr("Makaleyi metin olarak kopyala"), &k("copy_article")) {
                    actions.push(Action::CopyArticle(None));
                }
                if item(ui, &tr("Anki'ye kart olarak gönder"), &k("anki")) {
                    actions.push(Action::SendToAnki(None));
                }
                ui.separator();
                if item(ui, &tr("Arama kutusuna odaklan"), &k("focus_search")) {
                    actions.push(Action::FocusSearch);
                }
                if item(ui, &tr("Makalelerin içinde ara…"), &k("search_articles")) {
                    actions.push(Action::Tool(Tool::Articles(String::new())));
                }
                if item(ui, &tr("Resimli dersler"), &k("learn")) {
                    actions.push(Action::Tool(Tool::Learn));
                }
                if item(ui, &tr("Ekran klavyesi"), &k("keyboard")) {
                    actions.push(Action::Tool(Tool::Keyboard));
                }
                if item(ui, &tr("Sayfada bul…"), &k("find")) {
                    actions.push(Action::OpenFind);
                }
                if item(ui, &tr("Sonraki eşleşme"), &k("find_next")) {
                    actions.push(Action::FindStep(1));
                }
                if item(ui, &tr("Önceki eşleşme"), &k("find_prev")) {
                    actions.push(Action::FindStep(-1));
                }
                ui.separator();
                if item(ui, &tr("Tercihler…"), &k("preferences")) {
                    actions.push(Action::OpenPreferences);
                }
            });
            ui.menu_button(tr("Görünüm"), |ui| {
                if item(ui, &tr("Yeni sekme"), &k("new_tab")) {
                    actions.push(Action::NewTab);
                }
                if item(ui, &tr("Sekmeyi kapat"), &k("close_tab")) {
                    actions.push(Action::CloseTab(self.current));
                }
                if item(ui, &tr("Tüm makaleleri aç"), "") {
                    actions.push(Action::ExpandAll(true));
                }
                if item(ui, &tr("Tüm makaleleri kapat"), "") {
                    actions.push(Action::ExpandAll(false));
                }
                ui.separator();
                for (key, label, sc) in [
                    ("appearance.show_toolbar", tr("Araç çubuğu"), ""),
                    ("appearance.show_dictionary_bar", tr("Sözlük çubuğu"), ""),
                    ("appearance.show_sidebar", tr("Yan panel"), &k("sidebar")),
                    ("appearance.show_found_in", tr("Bulunduğu sözlükler"), ""),
                    ("appearance.show_statusbar", tr("Durum çubuğu"), ""),
                ] {
                    if check(ui, self.prefs.bool(key), &label, sc) {
                        actions.push(Action::TogglePref(key));
                    }
                }
                ui.separator();
                if check(ui, self.fullscreen, &tr("Tam ekran"), &k("fullscreen")) {
                    actions.push(Action::Fullscreen);
                }
                if check(
                    ui,
                    self.prefs.bool("general.always_on_top"),
                    &tr("Her zaman üstte"),
                    "",
                ) {
                    actions.push(Action::TogglePref("general.always_on_top"));
                }
                let scan = self.prefs.bool("scan.enabled");
                if check(ui, scan, &tr("Tarama"), "") {
                    actions.push(Action::SetScan(!scan));
                }
                if item(ui, &tr("Panodaki kelimeyi tarama penceresinde ara"), "") {
                    actions.push(Action::PopupLookup(String::new()));
                }
                if self.services.has_tray() && item(ui, &tr("Tepsiye gizle"), "") {
                    actions.push(Action::ToggleMain);
                }
                ui.separator();
                if item(ui, &tr("Büyüt"), &k("zoom_in")) {
                    actions.push(Action::Zoom(0.1));
                }
                if item(ui, &tr("Küçült"), &k("zoom_out")) {
                    actions.push(Action::Zoom(-0.1));
                }
                if item(ui, &tr("Yakınlaştırmayı sıfırla"), &k("zoom_reset")) {
                    actions.push(Action::ZoomReset);
                }
                ui.menu_button(tr("Tema"), |ui| {
                    let cur = self.prefs.str("appearance.theme");
                    theme_list(ui, &cur, actions);
                });
            });
            ui.menu_button(tr("Git"), |ui| {
                if item(ui, &tr("Geri"), &k("back")) {
                    actions.push(Action::NavBack);
                }
                if item(ui, &tr("İleri"), &k("forward")) {
                    actions.push(Action::NavForward);
                }
                if item(ui, &tr("Rastgele kelime"), &k("random")) {
                    actions.push(Action::Random);
                }
                ui.separator();
                if item(ui, &tr("Sonraki sekme"), &k("next_tab")) {
                    actions.push(Action::CycleTab(1));
                }
                if item(ui, &tr("Önceki sekme"), &k("prev_tab")) {
                    actions.push(Action::CycleTab(-1));
                }
            });
            // everything about dictionaries; the Dictionaries window (Ctrl+M) has the rest
            ui.menu_button(tr("Sözlükler"), |ui| {
                use super::center::{
                    TAB_CATALOG, TAB_FOLDERS, TAB_MINE, TAB_SETTINGS, TAB_SOURCES, TAB_TRANSFER,
                };
                if item(ui, &tr("Sözlükler…"), &k("dictionaries")) {
                    actions.push(Action::OpenCenter(TAB_MINE));
                }
                ui.separator();
                if item(ui, &tr("Sözlük Ekle…"), &k("add_dictionary")) {
                    actions.push(Action::AddDictionaryDialog);
                }
                if item(ui, &tr("Klasör Ekle…"), &k("add_folder")) {
                    actions.push(Action::AddFolderDialog);
                }
                if item(ui, &tr("Bağlantıdan sözlük ekle…"), &k("add_link")) {
                    actions.push(Action::AddFromLink);
                }
                if item(ui, &tr("Sözlük klasörleri…"), "") {
                    actions.push(Action::OpenCenter(TAB_FOLDERS));
                }
                ui.separator();
                if item(ui, &tr("Dillerimi seç, sözlükleri kur…"), "") {
                    actions.push(Action::More(More::Tour));
                }
                if item(ui, &tr("Sözlük indir (katalog)…"), &k("catalog")) {
                    actions.push(Action::OpenCenter(TAB_CATALOG));
                }
                if item(ui, &tr("Kaynaklar (sunucular)…"), "") {
                    actions.push(Action::OpenCenter(TAB_SOURCES));
                }
                if item(ui, &tr("Kurulumu dışa / içe aktar…"), "") {
                    actions.push(Action::OpenCenter(TAB_TRANSFER));
                }
                ui.separator();
                if item(ui, &tr("Kelime listesi…"), "") {
                    actions.push(Action::More(More::Words(String::new())));
                }
                if item(ui, &tr("İstatistikler…"), "") {
                    actions.push(Action::More(More::Stats));
                }
                if item(ui, &tr("Grupları düzenle…"), "") {
                    actions.push(Action::Tool(Tool::Groups));
                }
                if item(ui, &tr("Kendi sözlüğünü yap…"), "") {
                    actions.push(Action::Tool(Tool::Own));
                }
                if item(ui, &tr("Dönüştür veya birleştir…"), "") {
                    actions.push(Action::Tool(Tool::Convert));
                }
                ui.separator();
                if item(ui, &tr("Tümünü etkinleştir"), "") {
                    actions.push(Action::EnableAll(true));
                }
                if item(ui, &tr("Tümünü devre dışı bırak"), "") {
                    actions.push(Action::EnableAll(false));
                }
                ui.separator();
                if item(ui, &tr("Sözlük ayarları…"), "") {
                    actions.push(Action::OpenCenter(TAB_SETTINGS));
                }
            });
            ui.menu_button(tr("Yardım"), |ui| {
                if item(ui, &tr("Kısayollar"), &k("help")) {
                    actions.push(Action::Shortcuts);
                }
                if item(ui, &tr("Komut satırı (CLI)"), "") {
                    actions.push(Action::CliHelp);
                }
                if item(ui, &tr("Sorunları bul ve onar…"), "") {
                    actions.push(Action::Tool(Tool::Repair));
                }
                if item(ui, &tr("Sorun bildir…"), "") {
                    actions.push(Action::More(More::Report));
                }
                if item(ui, &tr("Güncellemeleri denetle…"), "") {
                    actions.push(Action::CheckUpdates);
                }
                if item(ui, &tr("Veri klasörünü aç"), "") {
                    actions.push(Action::OpenDataDir);
                }
                ui.separator();
                if item(ui, &tr("Hakkında"), "") {
                    actions.push(Action::About);
                }
            });
        });
    }

    /// One compact row like GoldenDict: navigation · the dictionary bar
    /// (icons only) · tools on the right. The search box is in the side pane.
    fn toolbar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let show_buttons = self.prefs.bool("appearance.show_toolbar");
        let show_dicts = self.prefs.bool("appearance.show_dictionary_bar");
        uiicons::flat(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            if show_buttons {
                let can_back = self.nav_cursor > 0;
                let can_fwd = self.nav_cursor + 1 < self.nav.len() as isize;
                if uiicons::button(ui, "back", &tr("Geri (Alt+←)"), false, can_back).clicked() {
                    actions.push(Action::NavBack);
                }
                if uiicons::button(ui, "forward", &tr("İleri (Alt+→)"), false, can_fwd).clicked()
                {
                    actions.push(Action::NavForward);
                }
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(2.0);
            }
            // room for the tools on the right
            let right_w = if show_buttons { 300.0 } else { 70.0 };
            if show_dicts {
                let width = (ui.available_width() - right_w).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, ui.available_height()),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("dictbar")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| self.dictionary_bar(ui, actions))
                            });
                    },
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                self.language_button(ui, actions);
                if !show_buttons {
                    return;
                }
                if uiicons::button(ui, "settings", &tr("Tercihler (Ctrl+,)"), false, true).clicked()
                {
                    actions.push(Action::OpenPreferences);
                }
                if uiicons::button(
                    ui,
                    "center",
                    &tr("Sözlükler: listem, klasörler, sözlük indir, kaynaklar, içe / dışa aktar, ayarlar (Ctrl+M)"),
                    self.center_open,
                    true,
                )
                .clicked()
                {
                    actions.push(Action::OpenCenter(0));
                }
                let scan = self.prefs.bool("scan.enabled");
                if uiicons::button(
                    ui,
                    "scan",
                    &tr("Tarama penceresi: başka uygulamada kopyalanan / seçilen kelimeyi çevirir"),
                    scan,
                    true,
                )
                .clicked()
                {
                    actions.push(Action::SetScan(!scan));
                }
                ui.separator();
                let theme = self.prefs.str("appearance.theme");
                let tip = format!("{} · {}", tr("Tema"), theme_label(&theme));
                let r = uiicons::button(ui, "theme", &tip, false, true);
                let pid = ui.make_persistent_id("theme-menu");
                if r.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(pid));
                }
                egui::popup::popup_below_widget(
                    ui,
                    pid,
                    &r,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(190.0);
                        egui::ScrollArea::vertical()
                            .max_height(480.0)
                            .show(ui, |ui| {
                                let before = actions.len();
                                theme_list(ui, &theme, actions);
                                if actions.len() > before {
                                    ui.memory_mut(|m| m.close_popup());
                                }
                            });
                    },
                );
                if uiicons::button(ui, "zoom-in", &tr("Büyüt (Ctrl+=)"), false, true).clicked() {
                    actions.push(Action::Zoom(0.1));
                }
                if uiicons::button(ui, "zoom-reset", &tr("Normal boyut (Ctrl+0)"), false, true)
                    .clicked()
                {
                    actions.push(Action::ZoomReset);
                }
                if uiicons::button(ui, "zoom-out", &tr("Küçült (Ctrl+-)"), false, true).clicked()
                {
                    actions.push(Action::Zoom(-0.1));
                }
                ui.separator();
                let star = if self.is_favorite {
                    "star-filled"
                } else {
                    "star"
                };
                if uiicons::button(ui, star, &tr("Favori (Ctrl+D)"), self.is_favorite, true)
                    .clicked()
                {
                    actions.push(Action::ToggleFavorite);
                }
                // like GoldenDict's "Pronounce word", over every sound of the
                // page (0.3.2): each press the next one; the arrow lists them
                let sounds = self.tab_sounds();
                let cur = self.sound_index();
                let mut tip = format!("{} (Alt+S)", tr("Sesi çal"));
                if !sounds.is_empty() {
                    let next = cur.map(|i| (i + 1) % sounds.len()).unwrap_or(0);
                    tip = format!(
                        "{tip}\n{}\n{}",
                        tr_args("Sıradaki: {s}", &[("s", &self.sound_text(&sounds, next))]),
                        tr("Ok: sayfadaki bütün sesler")
                    );
                }
                // right-to-left here: the arrow first puts it to the right of the button
                ui.add_enabled_ui(!sounds.is_empty(), |ui| {
                    ui.spacing_mut().button_padding.x = 1.0;
                    ui.menu_button("⏷", |ui| {
                        ui.set_max_width(420.0);
                        if let Some(c) = cur {
                            let again = format!(
                                "{}  ({}/{} · {})",
                                tr("Aynısını tekrar çal"),
                                c + 1,
                                sounds.len(),
                                sounds[c].2
                            );
                            if ui.button(again).clicked() {
                                actions.push(Action::PlaySound(c));
                                ui.close_menu();
                            }
                            if ui.button(tr("Öncekini çal")).clicked() {
                                actions.push(Action::PlaySound(c + sounds.len() - 1));
                                ui.close_menu();
                            }
                        }
                        let next = cur.map(|i| i + 1).unwrap_or(0);
                        if ui.button(format!("{} (Alt+S)", tr("Sonrakini çal"))).clicked() {
                            actions.push(Action::PlaySound(next));
                            ui.close_menu();
                        }
                        if ui.button(tr("İlk sesi çal")).clicked() {
                            actions.push(Action::PlaySound(0));
                            ui.close_menu();
                        }
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                let mut last: Option<&str> = None;
                                for (i, (d, _, label)) in sounds.iter().enumerate() {
                                    if last != Some(d.as_str()) {
                                        ui.separator();
                                        ui.strong(self.qm.title(d));
                                        last = Some(d.as_str());
                                    }
                                    let text = format!("{}. {}", i + 1, label);
                                    if ui.selectable_label(cur == Some(i), text).clicked() {
                                        actions.push(Action::PlaySound(i));
                                        ui.close_menu();
                                    }
                                }
                            });
                    })
                    .response
                    .on_hover_text(tr("Ok: sayfadaki bütün sesler"));
                });
                let can_say = sounds.is_empty()
                    && self.voice_ready()
                    && self
                        .tabs
                        .get(self.current)
                        .is_some_and(|t| !t.groups().is_empty());
                if can_say {
                    tip = format!("{tip}\n{}", tr("Sözlükte ses yok: yapay zekâ sesiyle okunur"));
                }
                if uiicons::button(ui, "sound", &tip, false, !sounds.is_empty() || can_say).clicked() {
                    actions.push(Action::PlayNextSound);
                }
                let tip = format!("{} (Ctrl+Shift+E)", tr("Resimli dersler"));
                if uiicons::button(ui, "learn", &tip, self.learn.open, true).clicked() {
                    actions.push(Action::Tool(Tool::Learn));
                }
                // the days in a row (0.4.5), left of it: a click opens today's lesson
                self.learn.row(ui.ctx(), &self.data_dir);
                let (n, done) = self.learn.standing();
                let head = if n > 0 {
                    tr_args("{n} günlük seri", &[("n", &n)])
                } else {
                    tr("Serine bugün başla")
                };
                let rest = tr(if done { "Bugün tamam!" } else { "Bugünün dersi" });
                if let Some(t) = self.learn.flame(ui.ctx()) {
                    let img = egui::Image::new((t.id(), egui::vec2(16.0, 16.0)));
                    if ui
                        .add(egui::Button::image_and_text(img, n.to_string()))
                        .on_hover_text(format!("{head}\n{rest}"))
                        .clicked()
                    {
                        actions.push(Action::Tool(Tool::Learn));
                    }
                }
                if uiicons::button(ui, "random", &tr("Rastgele kelime (Ctrl+R)"), false, true)
                    .clicked()
                {
                    actions.push(Action::Random);
                }
            });
        });
    }

    /// The search box and the word list (GoldenDict's search pane).
    /// The search box with the Enter button beside it: on top of the side
    /// pane, whichever tab is open.
    fn search_box(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let id = egui::Id::new("search-box");
        let button = 26.0;
        // right to left: the button first, the box takes the rest (an exact
        // width would let the resizable pane creep wider every frame)
        let (mut out, enter) = ui
            .allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 28.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    uiicons::flat(ui);
                    let tint = ui.visuals().text_color();
                    let enter = match uiicons::image(ui.ctx(), "enter", 16.0, tint) {
                        Some(img) => {
                            ui.add(egui::Button::image(img).min_size(egui::vec2(button, 24.0)))
                        }
                        None => ui.add(egui::Button::new("⏎").min_size(egui::vec2(button, 24.0))),
                    }
                    .on_hover_text(tr("Ara (Enter)"));
                    if uiicons::button(
                        ui,
                        "keyboard",
                        &tr("Ekran klavyesi"),
                        self.keyboard.open,
                        true,
                    )
                    .clicked()
                    {
                        self.keyboard.open = !self.keyboard.open;
                    }
                    let out = egui::TextEdit::singleline(&mut self.search)
                        .hint_text(tr("Bir kelime ara…   (Ctrl+F)"))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(6, 4))
                        .id(id)
                        .show(ui);
                    (out, enter)
                },
            )
            .inner;
        if enter.clicked() {
            let new_tab = ui.input(|i| i.modifiers.command);
            actions.push(Action::Explicit { new_tab });
            self.sidebar_tab = SidebarTab::Search;
        }
        let resp = out.response.clone();
        if self.focus_search {
            resp.request_focus();
            self.focus_search = false;
        }
        if resp.gained_focus() && self.prefs.bool("search.select_all_on_focus") {
            let n = self.search.chars().count();
            out.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(n),
                )));
            out.state.store(ui.ctx(), id);
        }
        if resp.changed() || std::mem::take(&mut self.keyboard.typed) {
            self.edited_at = Some(Instant::now());
            self.show_suggestions = true;
            self.sidebar_tab = SidebarTab::Search; // typing brings the word list back
        }
        let has_list = !self.search.trim().is_empty() && !self.suggestions.is_empty();
        if resp.has_focus() && has_list {
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.sugg_index = Some(
                    self.sugg_index
                        .map(|i| (i + 1).min(self.suggestions.len() - 1))
                        .unwrap_or(0),
                );
            }
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                self.sugg_index = self.sugg_index.and_then(|i| i.checked_sub(1));
            }
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.sugg_index = None;
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            match self.sugg_index.and_then(|i| self.suggestions.get(i)) {
                Some(s) if has_list => actions.push(Action::OpenWord(s.word.clone())),
                _ => {
                    let new_tab = ui.input(|i| i.modifiers.command);
                    actions.push(Action::Explicit { new_tab });
                }
            }
            self.focus_search = true;
        }
    }

    /// The word list under the search box.
    fn search_pane(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Frame::NONE
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(egui::Margin::symmetric(2, 2))
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                egui::ScrollArea::vertical()
                    .id_salt("word-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(ui.available_width());
                        if self.search.trim().is_empty() {
                            // an empty box: the last searched words
                            for w in self.recent.iter().take(30) {
                                let r = ui.add(
                                    egui::Button::new(RichText::new(w).weak())
                                        .frame(false)
                                        .min_size(egui::vec2(ui.available_width(), 0.0)),
                                );
                                if r.clicked() {
                                    actions.push(Action::OpenWord(w.clone()));
                                }
                            }
                            return;
                        }
                        for (i, s) in self.suggestions.iter().enumerate() {
                            let mut rt = RichText::new(&s.word);
                            if s.fuzzy {
                                rt = rt.italics().weak();
                            }
                            let sel = self.sugg_index == Some(i);
                            let r = ui.add(
                                egui::Button::new(rt)
                                    .selected(sel)
                                    .frame(sel)
                                    .min_size(egui::vec2(ui.available_width(), 0.0)),
                            );
                            if sel {
                                r.scroll_to_me(None);
                            }
                            let r = if s.fuzzy {
                                r.on_hover_text(tr("Benzer kelime (bulanık eşleşme)"))
                            } else {
                                r
                            };
                            if r.clicked() {
                                actions.push(Action::OpenWord(s.word.clone()));
                            }
                        }
                    });
            });
    }

    /// One icon per dictionary: click = go to its article, Ctrl+click =
    /// on / off, right click = menu, drag = change the order. A switched-off
    /// dictionary is drawn faded.
    /// Right click in an article (0.3.4): egui keeps the selected text to
    /// itself, so the menu asks the articles to copy it (frame 1), lets the
    /// copy reach the clipboard (frame 2), reads it (frame 3) and then shows
    /// the menu; the clipboard gets its old text back unless "Kopyala" was
    /// chosen. Without a selection the menu offers the page's word.
    fn article_menu_step(&mut self, ctx: &egui::Context) {
        let Some(m) = self.art_menu.as_mut() else {
            return;
        };
        match m.stage {
            0 => {
                ctx.input_mut(|i| i.events.push(egui::Event::Copy));
                m.stage = 1;
                ctx.request_repaint();
            }
            1 => {
                m.stage = 2;
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
            2 => {
                let now = Services::clipboard_text();
                m.text = match (&now, &m.before) {
                    (Some(n), Some(b)) if n == b => String::new(),
                    (Some(n), _) => n.split_whitespace().collect::<Vec<_>>().join(" "),
                    _ => String::new(),
                };
                m.stage = 3;
                ctx.request_repaint();
            }
            _ => {}
        }
    }

    fn article_menu_ui(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(m) = self.art_menu.as_ref() else {
            return;
        };
        if m.stage < 3 {
            return;
        }
        let (pos, sel, before) = (m.pos, m.text.clone(), m.before.clone());
        if m.lookup {
            // a double click (0.3.6): look the word up, the clipboard as it was
            if let Some(b) = before {
                ctx.copy_text(b);
            }
            self.art_menu = None;
            let max = self.prefs.int("scan.max_length").max(1) as usize;
            if let Some(w) = clean_scan_text(&sel, max) {
                match self.prefs.str("article.double_click").as_str() {
                    "popup" => actions.push(Action::PopupLookup(w)),
                    "new_tab" => actions.push(Action::OpenWordTab(w, true)),
                    "off" => {}
                    _ => actions.push(Action::OpenWordTab(w, false)),
                }
            }
            return;
        }
        let mut close = false;
        let mut keep_copy = false;
        let area = egui::Area::new(egui::Id::new("article-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.style_mut().visuals.button_frame = false; // flat, like egui's menus
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    let short: String = if sel.chars().count() > 30 {
                        format!("{}…", sel.chars().take(30).collect::<String>())
                    } else {
                        sel.clone()
                    };
                    let fav = |w: &str| {
                        self.history
                            .as_ref()
                            .and_then(|h| h.is_favorite(w).ok())
                            .unwrap_or(false)
                    };
                    if !sel.is_empty() {
                        if ui.button(tr_args("Ara: {w}", &[("w", &short)])).clicked() {
                            actions.push(Action::OpenWordTab(sel.clone(), false));
                            close = true;
                        }
                        if ui.button(tr("Yeni sekmede ara")).clicked() {
                            actions.push(Action::OpenWordTab(sel.clone(), true));
                            close = true;
                        }
                        let label = if fav(&sel) {
                            tr("Favorilerden çıkar")
                        } else {
                            tr("Favorilere ekle")
                        };
                        if ui.button(label).clicked() {
                            actions.push(Action::ToggleFavoriteWord(sel.clone()));
                            close = true;
                        }
                        if ui.button(tr("Kopyala")).clicked() {
                            keep_copy = true;
                            close = true;
                        }
                        if ui.button(tr("Anki'ye gönder")).clicked() {
                            let w = self.current_word();
                            let front = if w.is_empty() { sel.clone() } else { w };
                            actions.push(Action::SendToAnki(Some((front, sel.clone()))));
                            close = true;
                        }
                        ui.separator();
                        ui.menu_button(tr("Web'de ara"), |ui| {
                            let q: String = sel
                                .bytes()
                                .map(|b| match b {
                                    b'A'..=b'Z'
                                    | b'a'..=b'z'
                                    | b'0'..=b'9'
                                    | b'-'
                                    | b'_'
                                    | b'.'
                                    | b'~' => (b as char).to_string(),
                                    _ => format!("%{b:02X}"),
                                })
                                .collect();
                            for (label, url) in [
                                ("Google", "https://www.google.com/search?q={q}"),
                                (
                                    "Wikipedia",
                                    "https://en.wikipedia.org/wiki/Special:Search?search={q}",
                                ),
                                (
                                    "Wiktionary",
                                    "https://en.wiktionary.org/wiki/Special:Search?search={q}",
                                ),
                                (
                                    "Google Translate",
                                    "https://translate.google.com/?sl=auto&text={q}",
                                ),
                            ] {
                                if ui.button(label).clicked() {
                                    ui.ctx()
                                        .open_url(egui::OpenUrl::new_tab(url.replace("{q}", &q)));
                                    close = true;
                                }
                            }
                        });
                    } else {
                        let word = self.current_word();
                        if !word.is_empty() {
                            let label = if fav(&word) {
                                tr("Favorilerden çıkar")
                            } else {
                                tr("Favorilere ekle")
                            };
                            if ui.button(format!("{label}: {word}")).clicked() {
                                actions.push(Action::ToggleFavoriteWord(word.clone()));
                                close = true;
                            }
                        }
                        if !word.is_empty() && ui.button(tr("Anki'ye kart olarak gönder")).clicked()
                        {
                            actions.push(Action::SendToAnki(None));
                            close = true;
                        }
                        if !self.tab_sounds().is_empty()
                            && ui.button(format!("{} (Alt+S)", tr("Sesi çal"))).clicked()
                        {
                            actions.push(Action::PlayNextSound);
                            close = true;
                        }
                        ui.separator();
                        if ui.button(tr("Büyüt")).clicked() {
                            actions.push(Action::Zoom(0.1));
                            close = true;
                        }
                        if ui.button(tr("Küçült")).clicked() {
                            actions.push(Action::Zoom(-0.1));
                            close = true;
                        }
                    }
                });
            });
        let clicked_out = ctx.input(|i| i.pointer.any_pressed())
            && !area
                .response
                .rect
                .contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default())
            && !ctx.input(|i| i.pointer.secondary_pressed());
        if close || clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // the clipboard keeps its old text unless "Kopyala" was chosen
            if !keep_copy && !sel.is_empty() {
                if let Some(b) = before {
                    ctx.copy_text(b);
                }
            }
            self.art_menu = None;
        }
    }

    /// The From / To filter (0.3.3): lists with counts, swap, both
    /// directions, the pair matrix and "show all", like the Python edition.
    fn pair_menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let (f, t, both) = self.qm.pair_filter.clone();
        let on = !f.is_empty() || !t.is_empty();
        let label = if on {
            format!(
                "{}{}{}",
                if f.is_empty() { "*" } else { &f },
                if both { " ⇄ " } else { " → " },
                if t.is_empty() { "*" } else { &t }
            )
        } else {
            tr("Tüm diller")
        };
        let text = if on {
            egui::RichText::new(&label).strong()
        } else {
            egui::RichText::new(&label)
        };
        let r = ui.menu_button(text, |ui| {
            ui.set_min_width(300.0);
            let counts = self.qm.pair_counts(false);
            let mut srcs: Vec<(String, usize)> = Vec::new();
            let mut dsts: Vec<(String, usize)> = Vec::new();
            for ((a, b), n) in &counts {
                for (list, code) in [(&mut srcs, a), (&mut dsts, b)] {
                    match list.iter_mut().find(|(c, _)| c == code) {
                        Some((_, m)) => *m += n,
                        None => list.push((code.clone(), *n)),
                    }
                }
            }
            for list in [&mut srcs, &mut dsts] {
                list.retain(|(c, _)| c != "?");
                list.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
            }
            let (mut nf, mut nt, mut nb) = (f.clone(), t.clone(), both);
            let mut swap = false;
            ui.horizontal(|ui| {
                for (id, label, cur, list) in [
                    ("pair_from", tr("Kimden"), &mut nf, &srcs),
                    ("pair_to", tr("Kime"), &mut nt, &dsts),
                ] {
                    ui.label(label);
                    let shown = if cur.is_empty() {
                        tr("Tümü")
                    } else {
                        cur.clone()
                    };
                    egui::ComboBox::from_id_salt(id)
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(cur, String::new(), tr("Tümü"));
                            for (c, n) in list.iter() {
                                ui.selectable_value(cur, c.clone(), format!("{c} · {n}"));
                            }
                        });
                    if id == "pair_from" && ui.button("⇄").on_hover_text(tr("Yönü çevir")).clicked()
                    {
                        swap = true;
                    }
                }
            });
            if swap {
                std::mem::swap(&mut nf, &mut nt);
            }
            ui.checkbox(&mut nb, tr("İki yön (ters yöndekiler de)"));
            if (nf.as_str(), nt.as_str(), nb) != (f.as_str(), t.as_str(), both) {
                actions.push(Action::SetPairFilter(nf.clone(), nt.clone(), nb));
            }
            let top_s: Vec<&String> = srcs.iter().take(10).map(|x| &x.0).collect();
            let top_d: Vec<&String> = dsts.iter().take(10).map(|x| &x.0).collect();
            if !top_s.is_empty() && !top_d.is_empty() {
                ui.add_space(4.0);
                ui.weak(tr("Dil çiftleri (satır: kimden, sütun: kime)"));
                egui::Grid::new("pair_matrix")
                    .spacing([4.0, 2.0])
                    .show(ui, |ui| {
                        ui.label("");
                        for b in &top_d {
                            ui.label(b.as_str());
                        }
                        ui.end_row();
                        for a in &top_s {
                            ui.label(a.as_str());
                            for b in &top_d {
                                let n = counts
                                    .iter()
                                    .find(|((x, y), _)| x == *a && y == *b)
                                    .map(|(_, n)| *n)
                                    .unwrap_or(0);
                                if n == 0 {
                                    ui.weak("·");
                                } else {
                                    let cur = **a == f && **b == t;
                                    let tip = format!(
                                        "{a} → {b}: {}",
                                        tr_args("{n} sözlük", &[("n", &n.to_string())])
                                    );
                                    if ui
                                        .selectable_label(cur, n.to_string())
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        actions.push(Action::SetPairFilter(
                                            (*a).clone(),
                                            (*b).clone(),
                                            nb,
                                        ));
                                        ui.close_menu();
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
            }
            let unknown = counts
                .iter()
                .find(|((a, _), _)| a == "?")
                .map(|(_, n)| *n)
                .unwrap_or(0);
            if unknown > 0 {
                ui.weak(tr_args(
                    "{n} sözlüğün dili bilinmiyor — sağ tık → Sözlük ayarları…",
                    &[("n", &unknown.to_string())],
                ));
            }
            if ui
                .add_enabled(on, egui::Button::new(tr("Tüm dilleri göster")))
                .clicked()
            {
                actions.push(Action::SetPairFilter(String::new(), String::new(), false));
                ui.close_menu();
            }
        });
        let mut tip = tr("Dil çifti: yalnızca bu yöndeki sözlükler aranır ve gösterilir");
        if on {
            tip = format!("{tip}\n{}", tr_args("Şu an: {p}", &[("p", &label)]));
        }
        r.response.on_hover_text(tip);
    }

    fn dictionary_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        self.pair_menu(ui, actions);
        self.group_menu(ui, actions, true);
        let all_names = self.qm.loaded_names();
        let names: Vec<String> = all_names
            .iter()
            .filter(|n| self.qm.passes_filter(n) && self.qm.in_group(n))
            .cloned()
            .collect();
        if !all_names.is_empty() && names.is_empty() {
            let (f, t, _) = &self.qm.pair_filter;
            ui.weak(if f.is_empty() && t.is_empty() {
                tr("Bu grupta sözlük yok")
            } else {
                tr("Bu dil çiftinde sözlük yok")
            });
            return;
        }
        if names.is_empty() {
            ui.weak(if self.loader.is_some() {
                tr("Sözlükler yükleniyor…")
            } else {
                tr("Sözlük yok — Ctrl+O ile ekleyin")
            });
            return;
        }
        let tip = tr(
            "Tıkla: makalesine git · Ctrl+tık: aç/kapat · Orta tık: yalnızca bu · Sağ tık: menü · Sürükle: sırayı değiştir",
        );
        for (i, n) in names.iter().enumerate() {
            let on = self.qm.is_enabled(n);
            let look = self.dict_looks.get(ui.ctx(), &self.qm, n);
            let size = egui::vec2(26.0, 26.0);
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
            if r.hovered() {
                ui.painter().rect_filled(
                    rect.shrink(1.0),
                    3.0,
                    ui.visuals().widgets.hovered.weak_bg_fill,
                );
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(4.0))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let b = super::dictbadge::badge(&mut child, &look, 18.0);
            if !on {
                ui.painter()
                    .rect_filled(b.rect, 3.0, ui.visuals().panel_fill.gamma_multiply(0.7));
            }
            if r.drag_started() {
                r.dnd_set_drag_payload(DictDrag(n.clone()));
            }
            if let Some(p) = r.dnd_hover_payload::<DictDrag>() {
                if p.0 != *n {
                    let x = if ui
                        .input(|i| i.pointer.hover_pos())
                        .is_some_and(|p| p.x > rect.center().x)
                    {
                        rect.right()
                    } else {
                        rect.left()
                    };
                    ui.painter().vline(
                        x,
                        rect.y_range(),
                        egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color),
                    );
                }
            }
            if let Some(p) = r.dnd_release_payload::<DictDrag>() {
                let right = ui
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|p| p.x > rect.center().x);
                let target = if right {
                    names.get(i + 1).cloned()
                } else {
                    Some(n.clone())
                };
                if target.as_deref() != Some(p.0.as_str()) {
                    actions.push(Action::MoveBefore(p.0.clone(), target));
                }
            }
            let off = if on {
                String::new()
            } else {
                format!("\n{}", tr("(kapalı)"))
            };
            let r = r.on_hover_text(format!("{}{}\n\n{}", look.tooltip(), off, tip));
            if r.clicked() {
                if ui.input(|i| i.modifiers.command) {
                    actions.push(Action::SetEnabled(n.clone(), !on));
                } else {
                    actions.push(Action::Jump(n.clone()));
                }
            }
            if r.middle_clicked() {
                // only this dictionary (0.2.5, like the menu item)
                actions.push(Action::Solo(n.clone()));
            }
            r.context_menu(|ui| self.dictionary_menu(ui, n, actions));
        }
        if uiicons::button(ui, "all", &tr("Tüm sözlükleri etkinleştir"), false, true).clicked()
        {
            actions.push(Action::EnableAll(true));
        }
    }

    /// Right click on a dictionary (dictionary bar, found-in panel, side list).
    fn dictionary_menu(&self, ui: &mut egui::Ui, name: &str, actions: &mut Vec<Action>) {
        let on = self.qm.is_enabled(name);
        let mut b = |ui: &mut egui::Ui, text: String, a: Action| {
            if ui.button(text).clicked() {
                actions.push(a);
                ui.close_menu();
            }
        };
        b(
            ui,
            format!("{} {}", if on { "☑" } else { "☐" }, tr("Etkin")),
            Action::SetEnabled(name.to_string(), !on),
        );
        b(ui, tr("Makalesine git"), Action::Jump(name.to_string()));
        b(
            ui,
            tr("Yalnızca bunu etkinleştir"),
            Action::Solo(name.to_string()),
        );
        b(ui, tr("Tümünü etkinleştir"), Action::EnableAll(true));
        ui.separator();
        b(
            ui,
            tr("Yeniden adlandır…"),
            Action::Rename(name.to_string()),
        );
        b(
            ui,
            format!("{}…", tr("Sözlük ayarları")),
            Action::EditLangs(name.to_string()),
        );
        b(
            ui,
            tr("Kelime listesi…"),
            Action::More(More::Words(name.to_string())),
        );
        b(ui, tr("Bilgi"), Action::Info(name.to_string()));
        b(
            ui,
            tr("Yeniden indeksle"),
            Action::Reindex(vec![name.to_string()]),
        );
        ui.separator();
        b(
            ui,
            tr("Sözlüklerimde göster"),
            Action::ShowInMine(name.to_string(), false),
        );
        b(
            ui,
            tr("Kaldır…"),
            Action::ShowInMine(name.to_string(), true),
        );
    }

    /// Show the current word again (the dictionaries or their order changed).
    fn rerun_current(&mut self) {
        let w = self.current_word();
        if !w.is_empty() {
            self.open_word(&w, None, false);
        }
    }

    fn jump_to_dictionary(&mut self, name: &str) {
        if !self.qm.is_enabled(name) {
            self.set_status(
                tr_args("“{name}” kapalı — açmak için Ctrl+tık", &[("name", &name)]),
                5,
            );
            return;
        }
        let i = self
            .tabs
            .get(self.current)
            .and_then(|t| t.groups().iter().position(|g| g.dict == name));
        match i {
            Some(i) => self.scroll_to_dict = Some(i),
            None => self.set_status(
                tr_args("“{name}” bu kelimede sonuç vermedi", &[("name", &name)]),
                5,
            ),
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.focus_search {
            self.sidebar_tab = SidebarTab::Search;
        }
        // the search box first: fixed, never hidden by another tab
        self.search_box(ui, actions);
        ui.add_space(3.0);
        // icon tabs (names in the tooltips), like a compact GoldenDict pane
        ui.horizontal(|ui| {
            uiicons::flat(ui);
            ui.spacing_mut().item_spacing.x = 0.0;
            let w = (ui.available_width() / 4.0).floor();
            for (tab, icon, tip) in [
                (SidebarTab::Search, "search", tr("Ara")),
                (SidebarTab::Dictionaries, "dict", tr("Sözlükler")),
                (SidebarTab::Favorites, "star", tr("Favoriler")),
                (SidebarTab::History, "history", tr("Geçmiş")),
            ] {
                let on = self.sidebar_tab == tab;
                let tint = if on {
                    ui.visuals().strong_text_color()
                } else {
                    ui.visuals().weak_text_color()
                };
                let Some(img) = uiicons::image(ui.ctx(), icon, 16.0, tint) else {
                    continue;
                };
                let r = ui
                    .add(egui::Button::image(img).min_size(egui::vec2(w, 24.0)))
                    .on_hover_text(tip);
                if on {
                    let rr = r.rect;
                    ui.painter().line_segment(
                        [rr.left_bottom(), rr.right_bottom()],
                        egui::Stroke::new(2.0_f32, ui.visuals().hyperlink_color),
                    );
                }
                if r.clicked() {
                    self.sidebar_tab = tab;
                }
            }
        });
        ui.add_space(3.0);
        let slot = match self.sidebar_tab {
            SidebarTab::Search => {
                self.search_pane(ui, actions);
                return;
            }
            SidebarTab::Dictionaries => 0,
            SidebarTab::Favorites => 1,
            SidebarTab::History => 2,
        };
        ui.add(
            egui::TextEdit::singleline(&mut self.side_filter[slot])
                .hint_text(tr("Süz…"))
                .desired_width(f32::INFINITY),
        );
        let filter = self.side_filter[slot].to_lowercase();
        let keep = |s: &str| filter.is_empty() || s.to_lowercase().contains(&filter);
        match self.sidebar_tab {
            SidebarTab::Search => {}
            SidebarTab::Dictionaries => {
                let names = self.qm.loaded_names();
                let enabled = names.iter().filter(|n| self.qm.is_enabled(n)).count();
                ui.horizontal(|ui| {
                    ui.strong(format!("{} ({}/{})", tr("Sözlükler"), enabled, names.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr("Sözlükler…")).clicked() {
                            actions.push(Action::OpenManager);
                        }
                    });
                });
                egui::ScrollArea::vertical().id_salt("side-dicts").show(ui, |ui| {
                    if names.is_empty() {
                        ui.weak(tr("Henüz sözlük yok.\nDosya → Sözlük Ekle (Ctrl+O)\nveya dosyayı pencereye sürükleyin."));
                    }
                    for name in names.into_iter().filter(|n| keep(n)) {
                        let mut on = self.qm.is_enabled(&name);
                        let count = self.qm.dictionary(&name).map(|d| d.metadata().word_count).unwrap_or(0);
                        let _ = count;
                        let look = self.dict_looks.get(ui.ctx(), &self.qm, &name);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut on, "").changed() {
                                actions.push(Action::SetEnabled(name.clone(), on));
                            }
                            super::dictbadge::badge(ui, &look, 18.0);
                            let r = ui
                                .add(egui::Label::new(&look.title).sense(egui::Sense::click_and_drag()).truncate())
                                .on_hover_text(format!(
                                    "{}\n\n{}",
                                    look.tooltip(),
                                    tr("Çift tık: bilgiler · Sürükle: sırayı değiştir · Sağ tık: menü")
                                ));
                            if r.double_clicked() {
                                actions.push(Action::Info(name.clone()));
                            }
                            if r.drag_started() {
                                r.dnd_set_drag_payload(DictDrag(name.clone()));
                            }
                            if let Some(p) = r.dnd_hover_payload::<DictDrag>() {
                                if p.0 != name {
                                    ui.painter().hline(
                                        r.rect.x_range(),
                                        r.rect.top() - 1.0,
                                        egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color),
                                    );
                                }
                            }
                            if let Some(p) = r.dnd_release_payload::<DictDrag>() {
                                if p.0 != name {
                                    actions.push(Action::MoveBefore(p.0.clone(), Some(name.clone())));
                                }
                            }
                            r.context_menu(|ui| self.dictionary_menu(ui, &name, actions));
                        });
                    }
                    // dictionaries of the list that could not be opened: kept, marked ⚠
                    let failed: Vec<(String, String)> = self
                        .qm
                        .list_rows()
                        .into_iter()
                        .filter(|r| !r.loaded && keep(&r.name))
                        .map(|r| (r.name, r.error))
                        .collect();
                    for (name, error) in failed {
                        let red = ui.visuals().error_fg_color;
                        let r = ui
                            .add(
                                egui::Label::new(RichText::new(format!("⚠ {}", name)).color(red))
                                    .sense(egui::Sense::click())
                                    .truncate(),
                            )
                            .on_hover_text(format!("{}: {}", tr("açılamadı"), error));
                        r.context_menu(|ui| {
                            if ui.button(tr("Kaldır…")).clicked() {
                                actions.push(Action::Ask(Confirm::RemoveDict(name.clone())));
                                ui.close_menu();
                            }
                        });
                    }
                });
            }
            SidebarTab::Favorites => {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} ({})", tr("Favoriler"), self.favorites.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr("Dışa aktar…")).clicked() {
                            actions.push(Action::ExportItems("favorites"));
                        }
                    });
                });
                self.folder_row(ui, actions);
                egui::ScrollArea::vertical()
                    .id_salt("side-favs")
                    .show(ui, |ui| {
                        if self.favorites.is_empty() {
                            ui.weak(tr("Favori yok. Bir kelimeyi Ctrl+D ile ekleyin."));
                        }
                        for w in self.favorites.iter().filter(|w| keep(w)) {
                            let r = ui.selectable_label(false, w);
                            if r.clicked() {
                                actions.push(Action::OpenWord(w.clone()));
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Yeni sekmede aç")).clicked() {
                                    actions.push(Action::OpenWordIn {
                                        word: w.clone(),
                                        dicts: self.qm.loaded_names(),
                                    });
                                    ui.close_menu();
                                }
                                self.folder_menu(ui, w, actions);
                                if ui.button(tr("Favorilerden çıkar")).clicked() {
                                    actions.push(Action::RemoveFavorite(w.clone()));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            }
            SidebarTab::History => {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} ({})", tr("Geçmiş"), self.recent.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr("Temizle")).clicked() {
                            actions.push(Action::Ask(Confirm::ClearHistory));
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("side-hist")
                    .show(ui, |ui| {
                        if !self.prefs.bool("history.enabled") {
                            ui.weak(tr("Geçmiş kaydı kapalı (Tercihler → Geçmiş)."));
                        }
                        for w in self.recent.iter().filter(|w| keep(w)) {
                            let r = ui.selectable_label(false, w);
                            if r.clicked() {
                                actions.push(Action::OpenWord(w.clone()));
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Geçmişten sil")).clicked() {
                                    actions.push(Action::RemoveHistory(w.clone()));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            }
        }
    }

    fn language_button(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let cur = i18n::current();
        let setting = self.prefs.str("general.language");
        let flag_size = egui::vec2(24.0, 18.0);
        let button = match self.flags.get(ui.ctx(), &cur) {
            Some(tex) => egui::Button::image_and_text(
                egui::Image::new(&tex).fit_to_exact_size(flag_size),
                cur.to_uppercase(),
            ),
            None => egui::Button::new(cur.to_uppercase()),
        };
        let mut textures = Vec::new();
        for (code, ..) in i18n::LANGUAGES {
            textures.push(self.flags.get(ui.ctx(), code));
        }
        let r = egui::menu::menu_custom_button(ui, button, |ui| {
            ui.set_min_width(250.0);
            let auto = format!(
                "{} — {}",
                tr("Otomatik (sistem)"),
                i18n::native_name(&i18n::system_language())
            );
            if ui.selectable_label(setting == "auto", auto).clicked() {
                actions.push(Action::SetLanguage("auto".into()));
                ui.close_menu();
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(480.0)
                .show(ui, |ui| {
                    for (i, (code, native, english, _)) in i18n::LANGUAGES.iter().enumerate() {
                        let text = format!("{}   ({})", native, english);
                        let text = if i18n::is_rtl(code) {
                            format!("{}   ({})", i18n::visual(native), english)
                        } else {
                            text
                        };
                        let clicked = match &textures[i] {
                            Some(tex) => ui
                                .add(
                                    egui::Button::image_and_text(
                                        egui::Image::new(tex).fit_to_exact_size(flag_size),
                                        text,
                                    )
                                    .selected(setting == *code)
                                    .frame(false),
                                )
                                .clicked(),
                            None => ui.selectable_label(setting == *code, text).clicked(),
                        };
                        if clicked {
                            actions.push(Action::SetLanguage(code.to_string()));
                            ui.close_menu();
                        }
                    }
                });
        });
        r.response.on_hover_text(format!(
            "{}: {}",
            tr("Arayüz dili"),
            i18n::native_name(&cur)
        ));
    }

    fn found_in(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.strong(tr("Bulunduğu sözlükler"));
        ui.separator();
        let Some(tab) = self.tabs.get(self.current) else {
            return;
        };
        let groups = tab.groups();
        if groups.is_empty() {
            ui.weak("—");
        }
        let looks: Vec<_> = groups
            .iter()
            .map(|g| self.dict_looks.get(ui.ctx(), &self.qm, &g.dict))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("found-in")
            .show(ui, |ui| {
                for (i, g) in groups.iter().enumerate() {
                    let label = if g.articles.len() > 1 {
                        format!("{}  ({})", looks[i].title, g.articles.len())
                    } else {
                        looks[i].title.clone()
                    };
                    let row = ui.horizontal(|ui| {
                        super::dictbadge::badge(ui, &looks[i], 18.0);
                        ui.add(
                            egui::Button::new(label)
                                .frame(false)
                                .truncate()
                                .sense(egui::Sense::click_and_drag()),
                        )
                    });
                    let r = row.inner.on_hover_text(format!(
                        "{}\n\n{}",
                        looks[i].tooltip(),
                        tr("Tıkla: makaleye git · Sürükle: sırayı değiştir · Sağ tık: menü")
                    ));
                    if r.clicked() {
                        actions.push(Action::ScrollToDict(i));
                    }
                    if r.drag_started() {
                        r.dnd_set_drag_payload(DictDrag(g.dict.clone()));
                    }
                    let whole = row.response.union(r.clone());
                    if let Some(p) = whole.dnd_hover_payload::<DictDrag>() {
                        if p.0 != g.dict {
                            ui.painter().hline(
                                whole.rect.x_range(),
                                whole.rect.top(),
                                egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color),
                            );
                        }
                    }
                    if let Some(p) = whole.dnd_release_payload::<DictDrag>() {
                        if p.0 != g.dict {
                            actions.push(Action::MoveBefore(p.0.clone(), Some(g.dict.clone())));
                        }
                    }
                    r.context_menu(|ui| self.dictionary_menu(ui, &g.dict, actions));
                }
            });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.tabs.len() <= 1 {
            return; // one tab: no tab row (like GoldenDict); Ctrl+T opens another
        }
        let max = self.prefs.int("appearance.tab_title_length").max(4) as usize;
        egui::ScrollArea::horizontal()
            .id_salt("tabbar")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let selected = i == self.current;
                        egui::Frame::NONE
                            .fill(if selected {
                                ui.visuals().selection.bg_fill.gamma_multiply(0.35)
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(4, 1))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let r = ui
                                        .selectable_label(selected, tab.title(max))
                                        .on_hover_text(&tab.word);
                                    if r.clicked() {
                                        actions.push(Action::SelectTab(i));
                                    }
                                    if r.middle_clicked() {
                                        actions.push(Action::CloseTab(i));
                                    }
                                    if ui
                                        .small_button("×")
                                        .on_hover_text(tr("Sekmeyi kapat (Ctrl+W)"))
                                        .clicked()
                                    {
                                        actions.push(Action::CloseTab(i));
                                    }
                                });
                            });
                    }
                    if ui
                        .button("+")
                        .on_hover_text(tr("Yeni sekme (Ctrl+T)"))
                        .clicked()
                    {
                        actions.push(Action::NewTab);
                    }
                });
            });
        ui.separator();
    }

    fn find_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label(tr("Sayfada bul:"));
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.find_text)
                    .desired_width(220.0)
                    .id(egui::Id::new("find-box")),
            );
            if self.focus_find {
                r.request_focus();
                self.focus_find = false;
            }
            if r.changed() {
                self.find_current = 0;
                self.find_scroll = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let back = ui.input(|i| i.modifiers.shift);
                actions.push(Action::FindStep(if back { -1 } else { 1 }));
                self.focus_find = true;
            }
            if self.find_text.is_empty() {
                ui.weak("");
            } else if self.find_count == 0 {
                ui.colored_label(ui.visuals().error_fg_color, tr("bulunamadı"));
            } else {
                ui.label(format!("{}/{}", self.find_current + 1, self.find_count));
            }
            if ui
                .button("▲")
                .on_hover_text(tr("Önceki (Shift+F3)"))
                .clicked()
            {
                actions.push(Action::FindStep(-1));
            }
            if ui.button("▼").on_hover_text(tr("Sonraki (F3)")).clicked() {
                actions.push(Action::FindStep(1));
            }
            if ui.button("✕").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.find_open = false;
                self.find_text.clear();
            }
        });
        ui.separator();
    }

    fn content(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // fonts registered with set_fonts become usable on the next frame
        let ready = ui.fonts(|f| {
            let fam = f.families();
            fam.contains(&FontFamily::Name(fonts::BOLD.into()))
                && fam.contains(&FontFamily::Name(fonts::ARTICLE_BOLD.into()))
                && fam.contains(&FontFamily::Name(fonts::ARTICLE.into()))
        });
        if !ready {
            ui.ctx().request_repaint();
            return;
        }
        // what the welcome and the not-found page need (kept between the frames)
        let (mut day, mut hidden, mut meanings) = (None, Vec::new(), Vec::new());
        match self.tabs.get(self.current).map(|t| &t.content) {
            Some(Content::Welcome) => day = self.word_of_day(),
            Some(Content::NotFound { query, suggestions }) => {
                let (q, s) = (query.clone(), suggestions.clone());
                hidden = self.hidden_for(&q);
                meanings = self.meanings_of(&s);
            }
            _ => {}
        }
        let head_color = self.article_colors(ui);
        let opts = self.article_opts(ui, true);
        let size = opts.size;
        let p = &self.prefs;
        let style = crate::look::style(&p.str("article.style"));
        let head_scale = (p.float("article.headword_scale") * style.head) as f32;
        let pad_x = style.pad as f32;
        let say = SaySettings::from_prefs(p);
        let show_headers = p.bool("article.show_dict_headers");
        let collapsed = p.bool("article.collapsed");
        let max_width = match p.int("article.max_width") {
            0 => style.width,
            w => w,
        } as f32;
        let accent = ui.visuals().hyperlink_color;
        let mut find = render::Find {
            counter: 0,
            current: self.find_current,
            scroll: self.find_scroll,
        };
        let expand_all = self.expand_all.take();
        let scroll_to = self.scroll_to_dict.take();
        let dark = ui.visuals().dark_mode;
        let looks: Vec<_> = match self.tabs.get(self.current).map(|t| &t.content) {
            Some(Content::Articles(groups)) => groups
                .iter()
                .map(|g| self.dict_looks.get(ui.ctx(), &self.qm, &g.dict))
                .collect(),
            _ => Vec::new(),
        };
        let Some(tab) = self.tabs.get(self.current) else {
            return;
        };
        let tab_gen = tab.generation;
        let right_click = ui.input(|i| {
            i.pointer
                .secondary_clicked()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(pos) = right_click.filter(|p| self.content_rect.contains(*p)) {
            // the selection is read through a copy: see ArticleMenu
            self.art_menu = Some(ArticleMenu {
                pos,
                stage: 0,
                before: Services::clipboard_text(),
                text: String::new(),
                lookup: false,
            });
            ui.ctx().request_repaint();
        }
        // a double-clicked word is looked up (0.3.6), read the same way
        let double = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(pos) = double.filter(|p| self.content_rect.contains(*p)) {
            if self.prefs.str("article.double_click") != "off" && self.art_menu.is_none() {
                self.art_menu = Some(ArticleMenu {
                    pos,
                    stage: 0,
                    before: Services::clipboard_text(),
                    text: String::new(),
                    lookup: true,
                });
                ui.ctx().request_repaint();
            }
        }
        self.content_rect = ui.available_rect_before_wrap();
        egui::ScrollArea::vertical()
            .id_salt(("content", self.current, tab_gen))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width();
                let (pad, width) = if max_width > 0.0 && avail > max_width { ((avail - max_width) / 2.0, max_width) } else { (0.0, avail) };
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_max_width(width);
                        ui.set_min_width(width);
                        match &tab.content {
                            Content::Welcome => {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(80.0);
                                    ui.label(RichText::new("dictz").size(size * 2.3).strong());
                                    ui.label(RichText::new(tr("çok formatlı çevrimdışı sözlük")).size(size).weak());
                                    ui.add_space(24.0);
                                    let msg = if self.loader.is_some() {
                                        tr("Sözlükler yükleniyor…").to_string()
                                    } else if self.qm.loaded_names().is_empty() {
                                        tr("Başlamak için Dosya → Sözlük Ekle menüsünden bir StarDict (.ifo),\nDSL (.dsl) veya Babylon (.bgl) dosyası yükleyin ya da dosyayı pencereye sürükleyin.").to_string()
                                    } else {
                                        tr_args("{n} sözlük hazır. Aramak için yazmaya başlayın.", &[("n", &self.qm.loaded_names().len())])
                                    };
                                    ui.label(RichText::new(msg).size(size * 0.9).weak());
                                    if self.loader.is_none() && self.qm.loaded_names().is_empty() {
                                        ui.add_space(18.0);
                                        if ui.link(RichText::new(tr("Dillerimi seç, sözlükleri kur…")).size(size * 1.2).color(accent)).clicked() {
                                            actions.push(Action::More(More::Tour));
                                        }
                                    }
                                    if let Some((word, text, dict)) = &day {
                                        ui.add_space(26.0);
                                        egui::Frame::new()
                                            .fill(ui.visuals().faint_bg_color)
                                            .corner_radius(14.0)
                                            .inner_margin(egui::Margin::symmetric(20, 12))
                                            .show(ui, |ui| {
                                                ui.set_width((ui.available_width() - 40.0).clamp(200.0, 460.0));
                                                ui.label(RichText::new(tr("Günün kelimesi")).size(size * 0.9).weak());
                                                ui.add_space(4.0);
                                                if ui.link(RichText::new(crate::i18n::visual_ltr(word)).size(size * 1.35).color(accent)).clicked() {
                                                    actions.push(Action::OpenWord(word.clone()));
                                                }
                                                ui.add_space(4.0);
                                                ui.label(RichText::new(text).size(size));
                                                ui.add_space(4.0);
                                                ui.label(RichText::new(dict).size(size * 0.85).weak());
                                            });
                                    }
                                    ui.add_space(36.0);
                                    ui.label(RichText::new(tr("Ctrl+F ara · Ctrl+T yeni sekme · Ctrl+R rastgele · Ctrl+D favori · F1 kısayollar")).size(size * 0.8).weak());
                                });
                            }
                            Content::NotFound { query, suggestions } => {
                                egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 0)).show(ui, |ui| {
                                ui.add_space(24.0);
                                ui.label(RichText::new(tr("Sonuç yok")).size(size * 1.5).strong());
                                ui.label(RichText::new(tr_args("“{word}” için hiçbir sözlükte eşleşme bulunamadı.", &[("word", query)])).size(size));
                                if !suggestions.is_empty() {
                                    ui.add_space(16.0);
                                    ui.label(RichText::new(guess_title(suggestions)).size(size * 1.1).strong());
                                    ui.add_space(4.0);
                                    for (i, (w, score)) in suggestions.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let r = ui
                                                .add(egui::Label::new(RichText::new(w).size(size).color(accent).underline()).sense(egui::Sense::click()))
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            if *score > 0.0 {
                                                ui.label(RichText::new(format!("  {}", crate::i18n::percent(*score))).size(size * 0.8).weak());
                                            } else if let Some(m) = meanings.get(i) {
                                                ui.add(egui::Label::new(RichText::new(m).size(size * 0.92).weak()).truncate());
                                            }
                                            if r.clicked() {
                                                actions.push(Action::OpenWord(w.clone()));
                                            }
                                        });
                                    }
                                }
                                if let Some(n) = Self::hidden_list(ui, &hidden, size) {
                                    actions.push(Action::More(More::Use(n)));
                                }
                                ui.add_space(16.0);
                                if ui.link(RichText::new(tr("Makalelerin içinde ara…")).size(size)).clicked() {
                                    actions.push(Action::Tool(Tool::Articles(query.clone())));
                                }
                                ui.add_space(6.0);
                                if ui.link(RichText::new(tr("Daha çok sözlük bul…")).size(size)).clicked() {
                                    actions.push(Action::OpenCenter(super::center::TAB_CATALOG));
                                }
                            });
                            }
                            Content::Articles(groups) => {
                                let mut clicks: Vec<(String, Click)> = Vec::new();
                                for (gi, g) in groups.iter().enumerate() {
                                    let id = ui.make_persistent_id(("dict-group", tab_gen, gi));
                                    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, !collapsed && !(show_headers && looks.get(gi).is_some_and(|l| l.view.closed)));
                                    let opts = looks.get(gi).map(|l| opts.for_dictionary(ui.ctx(), &l.view)).unwrap_or_else(|| opts.clone());
                                    let note = looks.get(gi).map(|l| l.view.note.clone()).unwrap_or_default();
                                    if let Some(on) = expand_all {
                                        state.set_open(on);
                                    }
                                    if scroll_to == Some(gi) {
                                        state.set_open(true);
                                    }
                                    let say_pair = looks.get(gi).and_then(|l| l.langs.clone());
                                    let say_own = looks.get(gi).map(|l| l.view.voice.clone()).unwrap_or_default();
                                    let say_ink = looks.get(gi).map(|l| l.ink(dark)).unwrap_or(accent);
                                    let mut body = |ui: &mut egui::Ui, find: &mut render::Find| {
                                        if !note.is_empty() {
                                            ui.label(RichText::new(&note).size(size * 0.85).italics().weak());
                                        }
                                        let size = opts.size;
                                        for a in &g.articles {
                                            let hw_size = size * head_scale;
                                            let hw_family = FontFamily::Name(fonts::ARTICLE_BOLD.into());
                                            let mut local = Vec::new();
                                            ui.horizontal_wrapped(|ui| {
                                                render::highlighted(ui, &a.headword, &|rt| { let rt = rt.font(egui::FontId::new(hw_size, hw_family.clone())).strong(); match head_color { Some(c) => rt.color(c), None => rt } }, &opts, find, None, if a.headword.chars().any(render::is_rtl_char) { render::Dir::Rtl } else { render::Dir::Ltr });
                                                if let Some(c) = say_button(ui, &say, (&say_own, say_pair.as_ref()), &a.headword, hw_size, say_ink) {
                                                    local.push(c);
                                                }
                                            });
                                            ui.add_space(2.0);
                                            let mut media = MediaCache { qm: &self.qm, dict: &g.dict, cache: &mut self.media_cache };
                                            render::lines(ui, &a.lines, &opts, &g.dict, &mut media, find, &mut local);
                                            clicks.extend(local.into_iter().map(|c| (g.dict.clone(), c)));
                                            ui.add_space(size * 0.35);
                                        }
                                    };
                                    if show_headers {
                                        // GoldenDict-like: a thin strip per dictionary, then the text
                                        let look = looks[gi].clone();
                                        let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
                                        let open = state.is_open();
                                        let hdr = egui::Frame::NONE
                                            .fill(look.tint(dark))
                                            .inner_margin(egui::Margin { left: 9, right: 6, top: 2, bottom: 2 })
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    super::dictbadge::badge(ui, &look, size * 1.05);
                                                    let name = ui
                                                        .add(egui::Label::new(RichText::new(&look.title).size(size * 0.82).strong().color(ui.visuals().strong_text_color())).sense(egui::Sense::click()).truncate())
                                                        .on_hover_text(look.tooltip())
                                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                                    if name.clicked() {
                                                        state.toggle(ui);
                                                    }
                                                    if scroll_to == Some(gi) {
                                                        name.scroll_to_me(Some(egui::Align::TOP));
                                                    }
                                                    if let Some((a, b)) = &look.langs {
                                                        ui.label(RichText::new(format!("{} → {}", a, b)).size(size * 0.72).color(look.ink(dark)));
                                                    }
                                                    if g.articles.len() > 1 {
                                                        ui.label(RichText::new(tr_args("{n} madde", &[("n", &g.articles.len())])).size(size * 0.72).weak());
                                                    }
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        uiicons::flat(ui);
                                                        ui.spacing_mut().item_spacing.x = 0.0;
                                                        state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
                                                        let tint = ui.visuals().weak_text_color();
                                                        let small = size * 0.85;
                                                        if let Some(img) = uiicons::image(ui.ctx(), "search", small, tint) {
                                                            if ui.add(egui::Button::image(img)).on_hover_text(tr("Bu sözlükte yeni sekmede ara")).clicked() {
                                                                actions.push(Action::OpenWordIn { word: tab.word.clone(), dicts: vec![g.dict.clone()] });
                                                            }
                                                        }
                                                        if let Some(img) = uiicons::image(ui.ctx(), "copy", small, tint) {
                                                            if ui.add(egui::Button::image(img)).on_hover_text(tr("Bu makaleyi metin olarak kopyala")).clicked() {
                                                                actions.push(Action::CopyArticle(Some(gi)));
                                                            }
                                                        }
                                                    });
                                                });
                                            });
                                        let r = hdr.response.rect;
                                        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 0.0, look.color);
                                        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], egui::Stroke::new(1.0_f32, border));
                                        ui.painter().line_segment([r.left_top(), r.right_top()], egui::Stroke::new(1.0_f32, border));
                                        state.show_body_unindented(ui, |ui| {
                                            egui::Frame::NONE
                                                .inner_margin(egui::Margin { left: (14.0 * pad_x) as i8, right: (12.0 * pad_x) as i8, top: (4.0 * pad_x) as i8, bottom: (6.0 * pad_x) as i8 })
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    body(ui, &mut find);
                                                });
                                        });
                                        if !open && !opts.find.is_empty() {
                                            // still count hidden matches so n/m stays right
                                            find.counter += g.articles.iter().map(|a| render::count_matches(&a.lines, &opts.find) + render::find_ranges(&a.headword, &opts.find).len()).sum::<usize>();
                                        }
                                    } else {
                                        body(ui, &mut find);
                                    }
                                }
                                for (d, c) in clicks {
                                    actions.push(Action::Click(d, c));
                                }
                            }
                        }
                        ui.add_space(24.0);
                    });
                });
            });
        if looks
            .iter()
            .any(|l| !l.view.font.is_empty() && !fonts::ready(ui.ctx(), &l.view.font))
        {
            self.refresh_fonts(ui.ctx());
        }
        self.find_count = find.counter;
        self.find_scroll = false;
        if self.find_current >= self.find_count.max(1) {
            self.find_current = 0;
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(st) = self.load_progress.clone().filter(|_| self.loader.is_some()) {
                // the load: text, a bar with the share done (the running
                // dictionaries' parts counted) and a stop button
                use crate::loading::Phase;
                let scanning = st.phase == Phase::Scan && st.total == 0;
                let mut text = if scanning {
                    tr("Klasörler taranıyor…").to_string()
                } else {
                    let names = if st.running.is_empty() {
                        "…".to_string()
                    } else {
                        st.names()
                    };
                    tr_args(
                        "Sözlükler yükleniyor ({i}/{n}): {name}",
                        &[("i", &st.done), ("n", &st.total), ("name", &names)],
                    )
                };
                if st.cancelling {
                    text = format!("{} {}", tr("Durduruluyor…"), text);
                }
                let bar = if scanning {
                    egui::ProgressBar::new(0.0).animate(true)
                } else {
                    egui::ProgressBar::new(st.fraction()).show_percentage()
                };
                ui.add(bar.desired_width(220.0).desired_height(14.0));
                if super::uiicons::button(ui, "close", &tr("Durdur"), false, !st.cancelling)
                    .clicked()
                {
                    if let Some(h) = &self.job {
                        h.cancel();
                    }
                }
                let tip: Vec<String> = st
                    .running
                    .iter()
                    .map(|(n, f)| match f {
                        Some(f) => format!("{} — {}%", n, (f * 100.0) as u32),
                        None => format!("{} — {}", n, tr("okunuyor")),
                    })
                    .collect();
                let label = ui.add(egui::Label::new(&text).truncate());
                if !tip.is_empty() {
                    label.on_hover_text(format!("{}\n\n{}", text, tip.join("\n")));
                }
            } else if let Some((msg, at, secs)) = self
                .status
                .as_ref()
                .filter(|(_, at, secs)| at.elapsed() < Duration::from_secs(*secs))
            {
                let _ = (at, secs);
                ui.label(msg);
            } else if !self.timing.is_empty() {
                // left: the last search
                ui.weak(&self.timing);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.weak(format!(
                    "{}%",
                    (self.prefs.float("article.zoom") * 100.0).round() as i32
                ));
                if audio::has_last() {
                    // the last sound: volume, stop / play again
                    let mut vol = self.prefs.int("audio.volume");
                    ui.spacing_mut().slider_width = 90.0;
                    let r = ui
                        .add(
                            egui::Slider::new(&mut vol, 0..=crate::audioplay::MAX_VOLUME)
                                .show_value(false)
                                .step_by(5.0),
                        )
                        .on_hover_text(tr_args("Ses düzeyi: %{n}", &[("n", &vol)]));
                    if r.changed() {
                        let _ = self.prefs.set("audio.volume", Value::from(vol));
                        audio::set_volume(vol);
                    }
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        self.save_prefs();
                    }
                    if super::uiicons::button(ui, "stop", &tr("Durdur"), false, true).clicked() {
                        audio::stop();
                    }
                    if super::uiicons::button(ui, "sound", &tr("Son sesi yeniden çal"), false, true)
                        .clicked()
                    {
                        audio::replay();
                    }
                }
                let names: Vec<String> = self
                    .qm
                    .loaded_names()
                    .into_iter()
                    .filter(|n| self.qm.is_enabled(n))
                    .collect();
                if names.is_empty() {
                    ui.weak(tr("0 sözlük etkin"));
                } else {
                    ui.weak(tr_args(
                        "{n} sözlük · {w} kelime",
                        &[("n", &names.len()), ("w", &group(self.qm.word_count()))],
                    ));
                }
            });
        });
    }

    // ------------------------------------------------------------ windows

    fn windows(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if let Some(mut w) = self.prefs_win.take() {
            let mut open = true;
            let events = w.show(ctx, &mut open);
            let mut keep = open;
            for e in events {
                match e {
                    prefs_window::Event::Apply | prefs_window::Event::Ok => {
                        let before = folder_sources(&self.prefs);
                        let autostart_before = self.prefs.bool("general.autostart");
                        let mut p = w.draft.clone();
                        for (k, _) in state_defaults() {
                            if let Some(v) = self.prefs.get(k) {
                                let _ = p.set(k, v.clone());
                            }
                        }
                        self.prefs = p;
                        self.save_prefs();
                        if let Some(c) = &mut self.center {
                            c.set_prefs(&self.prefs);
                        }
                        self.apply_prefs(ctx);
                        self.refresh_lists();
                        if self.prefs.bool("general.autostart") != autostart_before {
                            self.sync_autostart();
                        }
                        if folder_sources(&self.prefs) != before {
                            // new folders: their dictionaries are added now
                            self.rescan_folders(ctx);
                        }
                        if matches!(e, prefs_window::Event::Ok) {
                            keep = false;
                        }
                    }
                    prefs_window::Event::Cancel => keep = false,
                    prefs_window::Event::Action(a) => {
                        self.prefs_win = Some(w);
                        self.advanced(ctx, a);
                        w = self.prefs_win.take().unwrap();
                    }
                    prefs_window::Event::Voice(v) => {
                        let folder =
                            crate::voices::folder(&w.draft.str("voice.folder"), &self.data_dir);
                        match v {
                            prefs_window::VoiceAct::Download(key) => {
                                voice::download(&key, &folder, None)
                            }
                            prefs_window::VoiceAct::Remove(key) => {
                                crate::voices::remove(&key, &folder)
                            }
                            prefs_window::VoiceAct::Try(lang, key) => {
                                let sample = crate::voices::sample(&lang);
                                self.say_text(&lang, &sample, Some(key));
                            }
                            prefs_window::VoiceAct::OpenFolder => {
                                let _ = system::open_external(&folder.to_string_lossy());
                            }
                        }
                    }
                }
            }
            if keep {
                self.prefs_win = Some(w);
            }
        }

        let simple = |ctx: &egui::Context,
                      title: &str,
                      open: &mut bool,
                      add: &mut dyn FnMut(&mut egui::Ui)| {
            egui::Window::new(title)
                .open(open)
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| add(ui));
        };

        if self.show_about {
            let mut open = true;
            let data_dir = self.data_dir.display().to_string();
            simple(ctx, &tr("dictz hakkında"), &mut open, &mut |ui| {
                ui.heading(format!("dictz {}", VERSION));
                ui.label(tr("Çok formatlı çevrimdışı sözlük — Rust sürümü."));
                ui.label(tr(
                    "Python sürümüyle aynı özellikler, aynı ayar ve indeks dosyaları.",
                ));
                ui.label("© 2026 Bayram Kotan · GPL-3.0+");
                if ui.link("github.com/bayramkotan/dictz").clicked() {
                    let _ = system::open_external("https://github.com/bayramkotan/dictz");
                }
                ui.weak(format!("{} {}", tr("Veri klasörü:"), data_dir));
            });
            self.show_about = open;
        }

        if self.show_shortcuts {
            let mut open = true;
            simple(ctx, &tr("Kısayollar"), &mut open, &mut |ui| {
                egui::Grid::new("sc-help")
                    .striped(true)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for (k, d) in
                            crate::shortcuts::rows(&self.prefs.list("hotkeys.app_shortcuts"))
                        {
                            ui.monospace(k);
                            ui.label(tr(&d));
                            ui.end_row();
                        }
                    });
            });
            self.show_shortcuts = open;
        }

        if self.show_cli {
            // a resizable window that scrolls: the list is taller than a screen
            let mut open = true;
            let max_h = (ctx.screen_rect().height() * 0.8).max(240.0);
            let filter = &mut self.cli_filter;
            let mut copied: Option<String> = None;
            egui::Window::new(tr("Komut satırı"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([640.0, (max_h * 0.75).min(560.0)])
                .max_height(max_h)
                .show(ctx, |ui| {
                    ui.label(tr("dictz komut satırından da tam olarak kullanılabilir (Python sürümünde aynı komutlar):"));
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(filter)
                            .hint_text(tr("Komut ara…"))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.0);
                    let q = filter.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(ui.available_height() - 24.0)
                        .show(ui, |ui| {
                            #[cfg(feature = "cli")]
                            egui::Grid::new("cli-help")
                                .striped(true)
                                .spacing([24.0, 4.0])
                                .show(ui, |ui| {
                                    for (c, d) in crate::cli::COMMANDS {
                                        if !q.is_empty()
                                            && !c.to_lowercase().contains(&q)
                                            && !d.to_lowercase().contains(&q)
                                        {
                                            continue;
                                        }
                                        let cmd = format!("dictz {}", c);
                                        if ui
                                            .add(
                                                egui::Label::new(RichText::new(&cmd).monospace())
                                                    .sense(egui::Sense::click()),
                                            )
                                            .on_hover_text(tr("Tıkla: kopyala"))
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            copied = Some(cmd);
                                        }
                                        ui.label(*d);
                                        ui.end_row();
                                    }
                                });
                        });
                    ui.add_space(4.0);
                    ui.weak(tr("Ayrıntı: dictz help, dictz <komut> --help"));
                });
            if let Some(c) = copied {
                ctx.copy_text(c.clone());
                self.set_status(tr_args("Kopyalandı: {word}", &[("word", &c)]), 3);
            }
            self.show_cli = open;
        }

        if let Some((name, mut text)) = self.rename.clone() {
            // GoldenDict's "Edit dictionary name": only the name shown changes
            let mut done: Option<bool> = None;
            egui::Window::new(tr("Yeniden adlandır…"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(tr("Gösterilecek ad (boş = sözlüğün kendi adı):"));
                    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(320.0));
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = Some(true);
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        done = Some(false);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("Tamam")).clicked() {
                            done = Some(true);
                        }
                        if ui.button(tr("İptal")).clicked() {
                            done = Some(false);
                        }
                    });
                });
            match done {
                Some(true) => {
                    self.rename = None;
                    self.qm.set_title(&name, &text);
                    self.dict_looks.clear();
                }
                Some(false) => self.rename = None,
                None => self.rename = Some((name, text)),
            }
        }

        if let Some(DictEdit {
            name,
            from: mut f,
            to: mut t,
            kind: mut k,
            mut view,
        }) = self.langs_edit.clone()
        {
            // a dictionary's languages and kind by hand (0.3.3)
            let mut done: Option<u8> = None; // 1 = save, 2 = automatic, 0 = cancel
            let kinds = [
                ("", tr("Otomatik")),
                ("bilingual", tr("İki dilli")),
                ("monolingual", tr("Tek dilli")),
                ("thesaurus", tr("Eş anlamlılar")),
                ("encyclopedia", tr("Ansiklopedi")),
                ("unknown", tr("Bilinmiyor")),
            ];
            egui::Window::new(tr("Sözlük ayarları"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.strong(self.qm.title(&name));
                    egui::Grid::new("langs_edit").num_columns(2).show(ui, |ui| {
                        ui.label(tr("Kimden"));
                        ui.add(egui::TextEdit::singleline(&mut f).desired_width(80.0));
                        ui.end_row();
                        ui.label(tr("Kime"));
                        ui.add(egui::TextEdit::singleline(&mut t).desired_width(80.0));
                        ui.end_row();
                        ui.label(tr("Tür"));
                        let shown = kinds
                            .iter()
                            .find(|(id, _)| *id == k)
                            .map(|(_, l)| l.clone())
                            .unwrap_or_default();
                        egui::ComboBox::from_id_salt("langs_kind")
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (id, l) in &kinds {
                                    ui.selectable_value(&mut k, id.to_string(), l.as_str());
                                }
                            });
                        ui.end_row();
                    });
                    ui.weak(tr(
                        "Dil kodu: en, tr, de, ar … Boş bırakılırsa dosyadan ve adından bulunur.",
                    ));
                    ui.separator();
                    ui.checkbox(&mut view.closed, tr("Makalesi kapalı açılsın"));
                    ui.checkbox(&mut view.no_images, tr("Resimlerini gizle"));
                    ui.checkbox(&mut view.rtl, tr("Sağdan sola yazılsın"));
                    ui.checkbox(
                        &mut view.no_fulltext,
                        tr("Makalelerin içinde aramaya katma"),
                    );
                    egui::Grid::new("dict_look").num_columns(2).show(ui, |ui| {
                        ui.label(tr("Yazı büyüklüğü"));
                        let mut n = if view.scale == 0 { 100 } else { view.scale };
                        let drag = egui::DragValue::new(&mut n).range(50..=300).suffix(" %");
                        if ui.add(drag).changed() {
                            view.scale = if n == 100 { 0 } else { n };
                        }
                        ui.end_row();
                        ui.label(tr("Yazı tipi"));
                        ui.add(
                            egui::TextEdit::singleline(&mut view.font)
                                .hint_text(tr("Makale yazı tipi"))
                                .desired_width(220.0),
                        );
                        ui.end_row();
                        ui.label(tr("Notun"));
                        ui.add(
                            egui::TextEdit::singleline(&mut view.note)
                                .hint_text(tr("Makalenin üstünde görünür"))
                                .desired_width(220.0),
                        );
                        ui.end_row();
                        ui.label(tr("Seslendirme dili"));
                        let shown = |c: &str| match c {
                            "" => tr("Otomatik"),
                            "off" => tr("Okunmasın"),
                            c => crate::voices::language_name(c),
                        };
                        egui::ComboBox::from_id_salt("dict_voice")
                            .selected_text(shown(&view.voice))
                            .show_ui(ui, |ui| {
                                for c in ["".to_string(), "off".to_string()]
                                    .into_iter()
                                    .chain(crate::voices::languages())
                                {
                                    let label = shown(&c);
                                    ui.selectable_value(&mut view.voice, c, label);
                                }
                            });
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Tamam")).clicked() {
                            done = Some(1);
                        }
                        if ui.button(tr("Otomatik")).clicked() {
                            done = Some(2);
                        }
                        if ui.button(tr("İptal")).clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            done = Some(0);
                        }
                    });
                });
            match done {
                Some(1) | Some(2) => {
                    self.langs_edit = None;
                    let (mut f2, mut t2) = (f.trim().to_string(), t.trim().to_string());
                    if done == Some(2) || f2.is_empty() != t2.is_empty() {
                        f2.clear();
                        t2.clear(); // one language alone says nothing: found again
                    }
                    let k2 = if done == Some(2) { String::new() } else { k };
                    let fixed = self.qm.langs_fixed(&name);
                    if fixed.0.is_empty()
                        && crate::dictident::dict_langs("", "", "", &f2, &t2)
                            == self.qm.langs(&name)
                    {
                        f2.clear();
                        t2.clear(); // the same as found: nothing to keep by hand
                    }
                    self.qm.set_langs(&name, &f2, &t2, &k2);
                    if done == Some(2) {
                        view = Default::default();
                    }
                    self.qm.set_view(&name, &view);
                    self.dict_looks.clear();
                    self.rerun_current();
                }
                Some(_) => self.langs_edit = None,
                None => {
                    self.langs_edit = Some(DictEdit {
                        name,
                        from: f,
                        to: t,
                        kind: k,
                        view,
                    })
                }
            }
        }

        if let Some(name) = self.info.clone() {
            let mut open = true;
            let text = self.info_text(&name);
            simple(
                ctx,
                &format!("{} — {}", tr("Sözlük bilgisi"), name),
                &mut open,
                &mut |ui| {
                    let mut parts = text.splitn(2, "\n\n");
                    let table = parts.next().unwrap_or("");
                    egui::Grid::new("info-grid")
                        .striped(true)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            for line in table.lines() {
                                if let Some((k, v)) = line.split_once('\t') {
                                    ui.strong(k);
                                    ui.label(v);
                                    ui.end_row();
                                } else {
                                    ui.label("");
                                    ui.label(line);
                                    ui.end_row();
                                }
                            }
                        });
                    if let Some(desc) = parts.next() {
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(160.0)
                            .show(ui, |ui| {
                                ui.label(desc);
                            });
                    }
                },
            );
            if !open {
                self.info = None;
            }
        }

        if let Some(msg) = self.update_msg.clone() {
            let mut close = false;
            egui::Window::new(tr("Güncelleme"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(msg);
                    if ui.button(tr("Tamam")).clicked() {
                        close = true;
                    }
                });
            if close {
                self.update_msg = None;
            }
        }

        if let Some(c) = self.confirm.clone() {
            let (title, text) = match &c {
                Confirm::ClearHistory => (
                    tr("Geçmişi temizle"),
                    tr("Tüm arama geçmişi silinsin mi?").to_string(),
                ),
                Confirm::ClearFavorites => (
                    tr("Favorileri temizle"),
                    tr("Tüm favoriler silinsin mi?").to_string(),
                ),
                Confirm::RemoveDict(n) => (
                    tr("Sözlüğü kaldır"),
                    tr_args(
                        "“{name}” dictz'den kaldırılsın mı?\n(Dosyası silinmez.)",
                        &[("name", n)],
                    ),
                ),
                Confirm::Quit => (tr("Çıkış"), tr("dictz kapatılsın mı?").to_string()),
            };
            let mut answer = None;
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(text);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr("Evet")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(tr("Hayır")).clicked() {
                            answer = Some(false);
                        }
                    });
                });
            if let Some(yes) = answer {
                self.confirm = None;
                if yes {
                    match c {
                        Confirm::ClearHistory => {
                            if let Some(h) = &self.history {
                                let _ = h.clear_history();
                            }
                            self.refresh_lists();
                        }
                        Confirm::ClearFavorites => {
                            if let Some(h) = &self.history {
                                let _ = h.clear_favorites();
                            }
                            self.refresh_lists();
                        }
                        Confirm::RemoveDict(n) => actions.push(Action::RemoveDict(n)),
                        Confirm::Quit => {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
        }

        if let Some((title, msg)) = self.error.clone() {
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(msg);
                    if ui.button(tr("Tamam")).clicked() {
                        self.error = None;
                    }
                });
        }
    }

    /// The strip after a crash, errors from any thread, and the tabs saved
    /// every 20 seconds (0.4.4).
    fn stay_up(&mut self, ctx: &egui::Context) {
        if let Some(last) = crate::crash::news().pop() {
            self.set_status(
                format!(
                    "{} {last}",
                    tr("Bir şey ters gitti, dictz çalışmaya devam ediyor:")
                ),
                8,
            );
        }
        if !self.settled && self.started.elapsed().as_secs_f32() > crate::crash::SETTLED {
            self.settled = true;
            crate::crash::settled();
        }
        if self.tabs_restored && self.saved_at.elapsed() > Duration::from_secs(20) {
            self.saved_at = Instant::now();
            let words: Vec<&str> = self.tabs.iter().map(|t| t.word.as_str()).collect();
            let now = format!("{}\n{}\n{}", self.search, self.current, words.join("\n"));
            if now != self.saved_state {
                self.saved_state = now;
                self.save_state();
            }
        }
        if self.hurt.is_none() {
            return;
        }
        let (part, any_off) = self.hurt.clone().unwrap_or_default();
        let mut close = false;
        let mut act = None;
        egui::TopBottomPanel::top("after-crash").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                let why = match part.as_str() {
                    "gpu" => tr("Ekran kartı hızlandırması bu yüzden kapatıldı."),
                    "voice" => tr("Bu yüzden yapay zekâ sesi kapatıldı."),
                    _ => String::new(),
                };
                ui.label(format!(
                    "{} {why}",
                    tr("dictz geçen sefer kendiliğinden kapandı. Sekmelerin geri açılıyor.")
                ));
                if ui.button(tr("Sorun bildir…")).clicked() {
                    act = Some(more::More::Report);
                }
                if any_off && ui.button(tr("Yeniden dene")).clicked() {
                    crate::crash::try_again();
                    self.set_status(tr("dictz yeniden başlatılınca geçerli olur"), 6);
                    close = true;
                }
                if ui.button(tr("Kapat")).clicked() {
                    close = true;
                }
            });
            ui.add_space(3.0);
        });
        if close {
            self.hurt = None;
        }
        if let Some(m) = act {
            self.more(ctx, m);
        }
    }

    /// The same error again and again: every extra window is closed, a page
    /// that cannot be drawn becomes the start page.
    pub(super) fn calm_down(&mut self) {
        self.prefs_win = None;
        self.center_open = false;
        self.show_about = false;
        self.show_shortcuts = false;
        self.show_cli = false;
        self.info = None;
        self.rename = None;
        self.langs_edit = None;
        self.art_menu = None;
        self.confirm = None;
        self.more = Default::default();
        self.learn = Default::default();
        self.keyboard = Default::default();
        self.hurt = None;
        self.popup = Popup::default();
        self.tabs = vec![Tab::welcome()];
        self.current = 0;
        self.search.clear();
        self.show_suggestions = false;
    }

    /// What is saved before the program gives up.
    pub(super) fn last_words(&mut self) {
        self.save_prefs();
    }

    fn save_state(&mut self) {
        if !self.tabs_restored {
            return; // the tabs of the last time are not open yet: keep them
        }
        let words: Vec<Value> = self
            .tabs
            .iter()
            .filter(|t| !t.word.is_empty())
            .map(|t| Value::from(t.word.clone()))
            .collect();
        let _ = self.prefs.set("state.open_tabs", Value::Array(words));
        let _ = self
            .prefs
            .set("state.current_tab", Value::from(self.current as i64));
        let _ = self
            .prefs
            .set("state.last_search", Value::from(self.search.trim()));
        self.save_prefs();
    }
}

impl eframe::App for DictzApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_no += 1;
        #[cfg(test)]
        if self.boom > 0 {
            self.boom -= 1;
            panic!("a test panic");
        }
        self.article_menu_step(ctx);
        self.voice_events(ctx);
        if let Some(until) = self.audio_note_until {
            if let Some(n) = audio::take_note() {
                self.set_status(n, 6);
            }
            if Instant::now() < until {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            } else {
                self.audio_note_until = None;
            }
        }
        self.poll_loader(ctx);
        self.poll_updates();
        self.poll_extras(ctx);
        self.handle_services(ctx);
        if self.frame_no == 3 && self.start_hidden && self.services.has_tray() {
            self.win.hide(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.prefs.bool("general.close_to_tray")
            && self.services.has_tray()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.win.hide(ctx);
            if !self.tray_hint_shown {
                self.tray_hint_shown = true;
                self.set_status(tr("dictz tepside çalışmaya devam ediyor"), 5);
            }
        } else if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.prefs.bool("general.confirm_quit")
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Confirm::Quit);
        }
        let mut actions: Vec<Action> = Vec::new();
        self.shortcuts(ctx, &mut actions);

        self.suggest_answers(ctx);
        // debounced live search
        if let Some(t) = self.edited_at {
            let wait = Duration::from_millis(self.prefs.int("search.debounce_ms").max(0) as u64);
            if t.elapsed() >= wait {
                self.edited_at = None;
                self.run_live_search();
            } else {
                ctx.request_repaint_after(wait - t.elapsed());
            }
        }

        // Arabic, Persian, Urdu: the window is mirrored like the Python
        // edition's (menus from the right, the word list on the right, the
        // found-in panel on the left) — before 0.2.5 only the texts were
        let rtl = crate::i18n::is_rtl(&crate::i18n::current());
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            if rtl {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.menu_bar(ui, &mut actions)
                });
            } else {
                self.menu_bar(ui, &mut actions);
            }
        });
        self.stay_up(ctx);
        egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(4, 1)),
            )
            .show(ctx, |ui| self.toolbar(ui, &mut actions));
        if self.prefs.bool("appearance.show_statusbar") || self.load_progress.is_some() {
            egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_bar(ui));
        }
        let right_sidebar = (self.prefs.str("appearance.sidebar_side") == "right") != rtl;
        if self.focus_search && !self.prefs.bool("appearance.show_sidebar") {
            // Ctrl+F brings the search pane back
            let _ = self.prefs.set("appearance.show_sidebar", Value::from(true));
        }
        if self.prefs.bool("appearance.show_sidebar") {
            let width = self.prefs.float("state.sidebar_width") as f32;
            let panel = if right_sidebar {
                egui::SidePanel::right("sidebar")
            } else {
                egui::SidePanel::left("sidebar")
            };
            let r = panel
                .resizable(true)
                .default_width(width)
                .width_range(150.0..=560.0)
                .show(ctx, |ui| self.sidebar(ui, &mut actions));
            let w = r.response.rect.width().round();
            if (w as f64 - self.prefs.float("state.sidebar_width")).abs() > 1.0 {
                let _ = self.prefs.set("state.sidebar_width", Value::from(w as i64));
            }
        }
        if self.prefs.bool("appearance.show_found_in") {
            let panel = if right_sidebar {
                egui::SidePanel::left("found-in")
            } else {
                egui::SidePanel::right("found-in")
            };
            panel
                .resizable(true)
                .default_width(190.0)
                .width_range(120.0..=400.0)
                .show(ctx, |ui| self.found_in(ui, &mut actions));
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .inner_margin(0)
                    .fill(ctx.style().visuals.extreme_bg_color),
            )
            .show(ctx, |ui| {
                self.tab_bar(ui, &mut actions);
                if self.find_open {
                    self.find_bar(ui, &mut actions);
                }
                self.content(ui, &mut actions);
            });
        self.windows(ctx, &mut actions);
        self.tool_windows(ctx, &mut actions);
        self.center_events(ctx);
        self.popup_viewport(ctx);

        self.article_menu_ui(ctx, &mut actions);
        // the toolbar was drawn before these ran: draw once more, or the sound
        // button (and the rest) shows the old page until the mouse moves (0.3.3)
        if !actions.is_empty() {
            ctx.request_repaint();
        }
        for a in actions {
            self.apply(ctx, a);
        }
        if self.loader.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some((_, at, secs)) = &self.status {
            if at.elapsed() < Duration::from_secs(*secs) {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(mut w) = self.suggester.take() {
            w.stop();
        }
        if let Some(h) = &self.job {
            h.stop(); // workers end with the program; their temp files go later
        }
        if let Some(c) = &self.center {
            c.stop_all(); // a partial download is continued next time (Range)
        }
        self.close_popup();
        self.services.stop();
        self.save_state();
        if self.prefs.bool("history.clear_on_exit") {
            if let Some(h) = &self.history {
                let _ = h.clear_history();
            }
        }
    }
}

/// The compact, GoldenDict-like look: small paddings, square-ish corners,
/// the theme's colours (the same table as the Python edition's
/// `dictz/ui/themes.py: palette`).
fn compact_style(style: &mut egui::Style, pal: &themes::Palette) {
    let dark = style.visuals.dark_mode;
    let hex = |c: Color32| c;
    let (bg, panel, border, text, muted, hover, header) = (
        pal.bg, pal.panel, pal.border, pal.text, pal.muted, pal.hover, pal.header,
    );
    let v = &mut style.visuals;
    v.panel_fill = hex(bg);
    v.window_fill = hex(panel);
    v.extreme_bg_color = hex(panel);
    v.faint_bg_color = hex(header);
    v.code_bg_color = hex(header);
    v.window_stroke = egui::Stroke::new(1.0_f32, hex(border));
    v.override_text_color = None;
    v.window_corner_radius = egui::CornerRadius::same(4);
    v.menu_corner_radius = egui::CornerRadius::same(3);
    v.window_shadow = egui::Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 30 }),
    };
    v.popup_shadow = v.window_shadow;
    let w = &mut v.widgets;
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.corner_radius = egui::CornerRadius::same(3);
        wv.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, hex(border));
    w.noninteractive.bg_fill = hex(bg);
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, hex(text));
    w.inactive.fg_stroke = egui::Stroke::new(1.0_f32, hex(text));
    w.inactive.weak_bg_fill = hex(header);
    w.inactive.bg_fill = hex(header);
    w.inactive.bg_stroke = egui::Stroke::new(1.0_f32, hex(border));
    w.hovered.weak_bg_fill = hex(hover);
    w.hovered.bg_fill = hex(hover);
    w.hovered.bg_stroke = egui::Stroke::new(1.0_f32, hex(border));
    w.hovered.fg_stroke = egui::Stroke::new(1.0_f32, hex(text));
    w.active.fg_stroke = egui::Stroke::new(1.0_f32, hex(text));
    w.open.fg_stroke = egui::Stroke::new(1.0_f32, hex(text));
    w.open.weak_bg_fill = hex(hover);
    w.open.bg_fill = hex(hover);
    let _ = muted;
    v.selection.stroke = egui::Stroke::new(1.0_f32, hex(text));
    let sp = &mut style.spacing;
    sp.item_spacing = egui::vec2(6.0, 3.0);
    sp.button_padding = egui::vec2(5.0, 2.0);
    sp.interact_size.y = 20.0;
    sp.menu_margin = egui::Margin::symmetric(4, 3);
    sp.window_margin = egui::Margin::same(8);
    sp.indent = 14.0;
    sp.scroll = egui::style::ScrollStyle::thin();
    sp.scroll.bar_width = 8.0;
}

fn lighten(c: Color32) -> Color32 {
    let m = |v: u8| (v as f32 + (255.0 - v as f32) * 0.35) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// Over the list of a page without a result: guesses, or (score 0) the words
/// of the searched phrase (0.4.3).
fn guess_title(s: &[(String, f64)]) -> String {
    if s.first().is_some_and(|x| x.1 > 0.0) {
        tr("Bunu mu demek istediniz?")
    } else {
        tr("İfadedeki kelimeler")
    }
}

fn theme_label(theme: &str) -> String {
    if theme == "auto" {
        return tr("Otomatik");
    }
    tr(&themes::resolve(theme, false).name)
}

/// Radio buttons for every theme: auto, the light ones, the dark ones.
fn theme_list(ui: &mut egui::Ui, cur: &str, actions: &mut Vec<Action>) {
    let mut last_dark = None;
    for (id, name) in themes::menu_order() {
        let dark = (id != "auto").then(|| themes::resolve(id, false).dark);
        if dark.is_some() && dark != last_dark {
            ui.separator();
            last_dark = dark;
        }
        if ui.radio(cur == id, tr(name)).clicked() {
            actions.push(Action::SetTheme(id));
        }
    }
}

fn or_dash(s: &str) -> String {
    if s.is_empty() {
        "—".into()
    } else {
        s.to_string()
    }
}

/// 12345 → "12,345" (same grouping as the Python edition's `{:,}`).
pub(crate) fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping() {
        assert_eq!(group(0), "0");
        assert_eq!(group(1234), "1,234");
        assert_eq!(group(1234567), "1,234,567");
    }

    #[test]
    fn percent() {
        assert_eq!(percent_decode("go%20on"), "go on");
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn titles() {
        let t = Tab {
            group: None,
            word: "abcdefghij".into(),
            content: Content::Welcome,
            generation: 0,
        };
        assert_eq!(t.title(4), "abcd…");
        assert_eq!(Tab::welcome().title(4), NEW_TAB);
    }
}
