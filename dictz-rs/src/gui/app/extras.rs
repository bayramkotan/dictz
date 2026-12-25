//! The 0.3.6 additions of the main window (like the Python edition's
//! `dictz/ui/extras.py`): morphology and transliteration in the look-ups,
//! the extra sources, changeable shortcuts, Anki, export / import.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, KeyboardShortcut};

use super::{Action, Content, DictzApp};
use crate::exchange::{self, Record};
use crate::i18n::{tr, tr_args};
use crate::sources::{self, SoundFolders};
use crate::DictionaryEntry;

impl DictzApp {
    /// Settings changed: morphology, transliteration, sound folders.
    pub(super) fn apply_extras(&mut self) {
        let p = &self.prefs;
        let mut conf = vec![
            p.bool("morphology.enabled").to_string(),
            p.bool("morphology.builtin").to_string(),
        ];
        conf.extend(p.list("morphology.folders"));
        conf.push("|".into());
        conf.extend(p.list("morphology.disabled"));
        if conf != self.morph_conf {
            self.morph = p.bool("morphology.enabled").then(|| {
                crate::morph::Morphology::new(
                    &p.list("morphology.folders"),
                    p.bool("morphology.builtin"),
                    &p.list("morphology.disabled"),
                )
            });
            self.morph_conf = conf;
        }
        self.translit = p
            .list("morphology.transliteration")
            .into_iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        let sc = p.list("sources.sound_dirs");
        if sc != self.sound_conf {
            self.sound_folders = (!sc.is_empty()).then(|| Arc::new(SoundFolders::new(&sc)));
            self.sound_conf = sc;
        }
    }

    pub(super) fn alt_forms(&self, word: &str) -> Vec<String> {
        let mut out = crate::chinese::alternatives(word); // 漢語 ↔ 汉语
        out.extend(crate::translit::alternatives(word, &self.translit));
        if let Some(m) = &self.morph {
            out.extend(m.forms(word));
        }
        let mut seen = std::collections::HashSet::new();
        out.into_iter()
            .filter(|w| w != word && seen.insert(w.clone()))
            .collect()
    }

    /// Articles of the base forms of `word` (kalemler → kalem).
    pub(super) fn morph_entries(
        &self,
        word: &str,
        dicts: Option<&[String]>,
        limit: usize,
        have: &[DictionaryEntry],
    ) -> Vec<DictionaryEntry> {
        let mut out: Vec<DictionaryEntry> = Vec::new();
        let mut seen: std::collections::HashSet<(String, String)> = have
            .iter()
            .map(|e| (e.dictionary_id.clone(), e.headword.clone()))
            .collect();
        for form in self.alt_forms(word) {
            if out.len() >= limit {
                break;
            }
            for e in self
                .qm
                .search_in(&form, true, dicts, Some(limit - out.len()))
            {
                if seen.insert((e.dictionary_id.clone(), e.headword.clone())) {
                    out.push(e);
                }
            }
        }
        out
    }

    /// The sound folders' article for `word`.
    pub(super) fn sound_entries(&self, word: &str, forms: bool) -> Vec<DictionaryEntry> {
        let Some(f) = &self.sound_folders else {
            return Vec::new();
        };
        // the word's own file, else one of its base forms' (apples → apple.ogg)
        let mut words = vec![word.to_string()];
        if forms {
            words.extend(self.alt_forms(word));
        }
        for w in words {
            let body = f.lookup(&w);
            if !body.is_empty() {
                return vec![DictionaryEntry {
                    headword: w,
                    definition: body,
                    dictionary_id: SoundFolders::NAME.to_string(),
                    score: 1.0,
                }];
            }
        }
        Vec::new()
    }

    fn source_settings(&self) -> sources::Settings {
        let p = &self.prefs;
        sources::Settings {
            wikipedia: p.list("sources.wikipedia"),
            dict_servers: p.list("sources.dict_servers"),
            lingualibre: p.list("sources.lingualibre"),
            forvo_key: p.str("sources.forvo_key"),
            forvo_langs: p.list("sources.forvo_langs"),
            programs: p.list("sources.programs"),
            websites: p.list("sources.websites"),
        }
    }

    /// Ask the online sources when it is time; add their answers to the pages.
    pub(super) fn poll_extras(&mut self, ctx: &egui::Context) {
        if let Some((word, at)) = self.online_due.clone() {
            if Instant::now() >= at {
                self.online_due = None;
                if self.current_word() == word && self.prefs.bool("sources.online") {
                    self.fetch_online(ctx, &word);
                }
            } else {
                ctx.request_repaint_after(at - Instant::now());
            }
        }
        while let Ok((source, word, got)) = self.online_rx.try_recv() {
            self.online_cache
                .insert((source, word.clone()), got.clone());
            if self.online_cache.len() > 400 {
                let old: Vec<_> = self.online_cache.keys().take(100).cloned().collect();
                for k in old {
                    self.online_cache.remove(&k);
                }
            }
            self.add_online(&word, got);
        }
        while let Ok((word, err)) = self.anki_rx.try_recv() {
            match err {
                None => self.set_status(tr_args("Anki'ye eklendi: {w}", &[("w", &word)]), 4),
                Some(e) => self.set_status(tr_args("Anki'ye eklenemedi: {e}", &[("e", &e)]), 10),
            }
        }
    }

    fn fetch_online(&mut self, ctx: &egui::Context, word: &str) {
        let timeout = self.prefs.int("sources.timeout").max(1) as u64;
        let mut ask = Vec::new();
        for s in sources::configured(&self.source_settings()) {
            match self.online_cache.get(&(s.name.clone(), word.to_string())) {
                Some(hit) => {
                    let hit = hit.clone();
                    self.add_online(word, hit);
                }
                None => ask.push(s),
            }
        }
        if ask.is_empty() {
            return;
        }
        self.set_status(tr("Çevrimiçi kaynaklar soruluyor…"), 3);
        for s in ask {
            let tx = self.online_tx.clone();
            let w = word.to_string();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let got = sources::fetch(&s, &w, timeout);
                let _ = tx.send((s.name.clone(), w, got));
                ctx.request_repaint();
            });
        }
    }

    fn add_online(&mut self, word: &str, got: Vec<(String, String, String)>) {
        if got.is_empty() {
            return;
        }
        let entries: Vec<DictionaryEntry> = got
            .into_iter()
            .map(|(d, h, b)| DictionaryEntry {
                headword: h,
                definition: b,
                dictionary_id: d,
                score: 1.0,
            })
            .collect();
        for tab in self.tabs.iter_mut().filter(|t| t.word == word) {
            let mut have: Vec<DictionaryEntry> = Vec::new();
            if let Content::Articles(groups) = &tab.content {
                for g in groups {
                    for a in &g.articles {
                        have.push(DictionaryEntry {
                            headword: a.headword.clone(),
                            definition: a.definition.clone(),
                            dictionary_id: g.dict.clone(),
                            score: 1.0,
                        });
                    }
                }
            }
            let new: Vec<DictionaryEntry> = entries
                .iter()
                .filter(|e| {
                    !have
                        .iter()
                        .any(|h| h.dictionary_id == e.dictionary_id && h.headword == e.headword)
                })
                .cloned()
                .collect();
            if new.is_empty() {
                continue;
            }
            have.extend(new);
            tab.content = Content::Articles(Self::groups(have));
        }
    }

    // ------------------------------------------------------------ shortcuts

    /// The window's shortcuts with the user's keys (more modifiers first).
    pub(super) fn app_shortcuts(&self) -> Vec<(KeyboardShortcut, Action)> {
        let keys = crate::shortcuts::effective(&self.prefs.list("hotkeys.app_shortcuts"));
        let mut out: Vec<(KeyboardShortcut, Action)> = Vec::new();
        for (id, k) in keys {
            let Some(sc) = super::super::keys::parse(&k) else {
                continue;
            };
            let a = match id.as_str() {
                "focus_search" => Action::FocusSearch,
                // Ctrl+Enter in the search box does it already; another key works anywhere
                "search_new_tab" if k != "Ctrl+Return" => Action::Explicit { new_tab: true },
                "new_tab" => Action::NewTab,
                "close_tab" => Action::CloseTab(self.current),
                "next_tab" => Action::CycleTab(1),
                "prev_tab" => Action::CycleTab(-1),
                "back" => Action::NavBack,
                "forward" => Action::NavForward,
                "play_sound" => Action::PlayNextSound,
                "random" => Action::Random,
                "favorite" => Action::ToggleFavorite,
                "anki" => Action::SendToAnki(None),
                "copy_word" => Action::CopyWord,
                "copy_article" => Action::CopyArticle(None),
                "save_article" => Action::SaveArticle,
                "print" => Action::PrintArticle,
                "find" => Action::OpenFind,
                "search_articles" => Action::Tool(super::tools::Tool::Articles(String::new())),
                "keyboard" => Action::Tool(super::tools::Tool::Keyboard),
                "learn" => Action::Tool(super::tools::Tool::Learn),
                "find_next" => Action::FindStep(1),
                "find_prev" => Action::FindStep(-1),
                "zoom_in" => Action::Zoom(0.1),
                "zoom_out" => Action::Zoom(-0.1),
                "zoom_reset" => Action::ZoomReset,
                "sidebar" => Action::TogglePref("appearance.show_sidebar"),
                "fullscreen" => Action::Fullscreen,
                "add_dictionary" => Action::AddDictionaryDialog,
                "add_folder" => Action::AddFolderDialog,
                "add_link" => Action::AddFromLink,
                "dictionaries" => Action::OpenManager,
                "catalog" => Action::OpenCenter(super::super::center::TAB_CATALOG),
                "preferences" => Action::OpenPreferences,
                "help" => Action::Shortcuts,
                "quit" => Action::Quit,
                _ => continue,
            };
            if id == "zoom_in" && k == "Ctrl+=" {
                // Ctrl++ too (the same key with Shift on most keyboards)
                if let Some(plus) = super::super::keys::parse("Ctrl++") {
                    out.push((plus, Action::Zoom(0.1)));
                }
            }
            out.push((sc, a));
        }
        out.sort_by_key(|(sc, _)| std::cmp::Reverse(super::super::keys::weight(sc)));
        out
    }

    // ------------------------------------------------------------ Anki

    pub(super) fn send_to_anki(&mut self, card: Option<(String, String)>) {
        let (front, back) = match card {
            Some(c) => c,
            None => (self.current_word(), self.article_text(None)),
        };
        let front = front.trim().to_string();
        if front.is_empty() {
            self.set_status(tr("Anki'ye gönderilecek kelime yok."), 3);
            return;
        }
        if !self.prefs.bool("anki.enabled") {
            self.set_pref("anki.enabled", serde_json::Value::Bool(true));
            self.set_status(tr("Anki'ye gönderme açıldı (Tercihler → Anki)."), 4);
        }
        let p = &self.prefs;
        let s = crate::anki::Settings {
            url: p.str("anki.url"),
            deck: p.str("anki.deck"),
            model: p.str("anki.model"),
            front_field: p.str("anki.front_field"),
            back_field: p.str("anki.back_field"),
            tags: p.str("anki.tags"),
            allow_duplicates: p.bool("anki.allow_duplicates"),
        };
        let sound = p
            .bool("anki.sound")
            .then(|| self.anki_sound(&front))
            .flatten();
        let tx = self.anki_tx.clone();
        let back = crate::anki::note_back(&back);
        std::thread::spawn(move || {
            let err = crate::anki::add_note(
                &s,
                &front,
                &back,
                sound.as_ref().map(|(n, d)| (n.as_str(), d.as_slice())),
            );
            let _ = tx.send((front, err));
        });
    }

    /// The first sound the dictionaries on this computer have for `word`.
    fn anki_sound(&self, word: &str) -> Option<(String, Vec<u8>)> {
        for e in self.qm.search_in(word, true, None, Some(20)) {
            let Some(m) = self.qm.media(&e.dictionary_id) else {
                continue;
            };
            for (name, _) in crate::html::article_sounds(&e.definition) {
                if name.contains("://") {
                    continue;
                }
                if let Some(d) = m.read(&name).filter(|d| !d.is_empty()) {
                    return Some((name, d));
                }
            }
        }
        None
    }

    // ------------------------------------------------------------ export / import

    fn definition_of(&self, word: &str) -> String {
        let text: Vec<String> = self
            .qm
            .search_in(word, true, None, Some(3))
            .iter()
            .map(|e| crate::html::to_text(&e.definition))
            .collect();
        text.join("\n\n").chars().take(4000).collect()
    }

    fn records(&self, kind: &str) -> Vec<Record> {
        let Some(h) = &self.history else {
            return Vec::new();
        };
        if kind == "favorites" {
            h.favorite_items(1_000_000)
                .unwrap_or_default()
                .into_iter()
                .map(|(w, t, n, f)| Record {
                    word: w,
                    time: t,
                    note: Some(n),
                    folder: Some(f),
                    ..Default::default()
                })
                .collect()
        } else {
            h.history_items(1_000_000)
                .unwrap_or_default()
                .into_iter()
                .map(|(w, t, c)| Record {
                    word: w,
                    time: t,
                    count: Some(c),
                    ..Default::default()
                })
                .collect()
        }
    }

    pub(super) fn export_items(&mut self, kind: &'static str) {
        let fav = kind == "favorites";
        let mut dlg = rfd::FileDialog::new()
            .set_title(if fav {
                tr("Favorileri dışa aktar")
            } else {
                tr("Geçmişi dışa aktar")
            })
            .set_file_name(if fav {
                "dictz-favoriler.html"
            } else {
                "dictz-gecmis.html"
            });
        for (ext, name) in exchange::FORMATS {
            dlg = dlg.add_filter(tr(name), &[*ext]);
        }
        let Some(path) = dlg.save_file() else {
            return;
        };
        let fmt = exchange::format_of(&path.to_string_lossy());
        let mut recs = self.records(kind);
        if (fmt == "tsv" || fmt == "html") && (fav || recs.len() <= 2000) {
            for r in &mut recs {
                r.definition = Some(self.definition_of(&r.word));
            }
        }
        match std::fs::write(&path, exchange::export(kind, &recs, fmt)) {
            Ok(()) => self.set_status(
                tr_args(
                    "{n} kelime kaydedildi: {path}",
                    &[
                        ("n", &recs.len().to_string()),
                        ("path", &path.display().to_string()),
                    ],
                ),
                5,
            ),
            Err(e) => self.error = Some((tr("Kaydedilemedi"), e.to_string())),
        }
    }

    pub(super) fn import_items(&mut self, kind: &'static str) {
        let fav = kind == "favorites";
        let mut dlg = rfd::FileDialog::new().set_title(if fav {
            tr("Favorileri içe aktar")
        } else {
            tr("Geçmişi içe aktar")
        });
        let exts: Vec<&str> = exchange::FORMATS.iter().map(|(e, _)| *e).collect();
        dlg = dlg.add_filter("dictz", &exts);
        let Some(path) = dlg.pick_file() else {
            return;
        };
        let text = match std::fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.error = Some((tr("Açılamadı"), e.to_string()));
                return;
            }
        };
        let recs = exchange::parse(&text, exchange::format_of(&path.to_string_lossy()));
        let n = match &self.history {
            Some(h) if fav => h
                .import_favorites(
                    &recs
                        .iter()
                        .map(|r| {
                            (
                                r.word.clone(),
                                r.time,
                                r.note.clone().unwrap_or_default(),
                                r.folder.clone().unwrap_or_default(),
                            )
                        })
                        .collect::<Vec<_>>(),
                )
                .unwrap_or(0),
            Some(h) => h
                .import_history(
                    &recs
                        .iter()
                        .map(|r| (r.word.clone(), r.time, r.count.unwrap_or(1)))
                        .collect::<Vec<_>>(),
                )
                .unwrap_or(0),
            None => 0,
        };
        self.refresh_lists();
        self.update_favorite_flag();
        self.set_status(
            tr_args(
                "{n} kelime eklendi ({m} okundu)",
                &[("n", &n.to_string()), ("m", &recs.len().to_string())],
            ),
            5,
        );
    }
}
