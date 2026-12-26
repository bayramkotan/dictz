//! Lookups across all loaded dictionaries — mirrors
//! `dictz/core/query_manager.py`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::babylon::BabylonDictionary;
use crate::dsl::DslDictionary;
use crate::fuzzy;
use crate::index::IndexStore;
use crate::media::MediaResolver;
use crate::stardict::StarDictDictionary;
use crate::{Dictionary, DictionaryEntry, DictzError};

/// File extensions that can be opened.
pub fn supported_extensions() -> &'static [&'static str] {
    &[
        ".bgl", ".dsl", ".ifo", ".index", ".mdx", ".slob", ".xdxf", ".zim",
    ]
}

/// Gives a word's base forms ([`QueryManager::phrase_parts`]).
pub type Forms<'a> = &'a dyn Fn(&str) -> Vec<String>;

/// Create the right parser for `path` (`.ifo`, `.dsl`, `.dsl.dz`, `.bgl`).
pub fn open_dictionary(path: &Path) -> Result<Box<dyn Dictionary>, DictzError> {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ext = |e: &str| name.ends_with(e);
    if ext(".ifo") || ext(".idx") || ext(".dict") || ext(".dict.dz") || ext(".idx.gz") {
        Ok(Box::new(StarDictDictionary::new(path)?))
    } else if ext(".dsl") || ext(".dsl.dz") {
        Ok(Box::new(DslDictionary::new(path)))
    } else if ext(".bgl") {
        Ok(Box::new(BabylonDictionary::new(path)))
    } else if ext(".mdx") {
        Ok(Box::new(crate::mdict::MdictDictionary::new(path)))
    } else if ext(".index") {
        Ok(Box::new(crate::simple::SimpleDictionary::dictd(path)))
    } else if ext(".xdxf") || ext(".xdxf.dz") {
        Ok(Box::new(crate::simple::SimpleDictionary::xdxf(path)))
    } else if ext(".slob") {
        Ok(Box::new(crate::simple::SimpleDictionary::slob(path)))
    } else if ext(".zim") {
        Ok(Box::new(crate::zim::ZimDictionary::new(path)))
    } else {
        Err(DictzError::Unsupported(path.display().to_string()))
    }
}

/// `true` for `.ifo`, `.dsl(.dz)`, `.bgl`, `.xdxf(.dz)` files and a DictD
/// `.index` that has its `.dict` / `.dict.dz` beside it (0.3.4).
pub fn is_dictionary_file(path: &Path) -> bool {
    let n = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if n.ends_with(".index") {
        let full = path.to_string_lossy();
        let base = &full[..full.len() - ".index".len()];
        return Path::new(&format!("{base}.dict.dz")).exists()
            || Path::new(&format!("{base}.dict")).exists();
    }
    if crate::dsl::ABBREVIATIONS.iter().any(|e| n.ends_with(e)) {
        return false;
    }
    [
        ".ifo", ".dsl", ".dsl.dz", ".bgl", ".xdxf", ".xdxf.dz", ".mdx", ".slob", ".zim",
    ]
    .iter()
    .any(|e| n.ends_with(e))
}

/// Dictionary folders from the settings: `(folder, recursive)` in order.
/// `dictionaries.folders` lists them; a folder that is also in
/// `dictionaries.flat_folders` is scanned without its subfolders (same rule
/// as the Python edition's `folder_sources`).
pub fn folder_sources(prefs: &crate::settings::Preferences) -> Vec<(String, bool)> {
    let flat: std::collections::HashSet<String> = prefs
        .list("dictionaries.flat_folders")
        .into_iter()
        .collect();
    prefs
        .list("dictionaries.folders")
        .into_iter()
        .filter(|f| !f.trim().is_empty())
        .map(|f| {
            let rec = !flat.contains(&f);
            (f, rec)
        })
        .collect()
}

/// Write `(folder, recursive)` pairs back to the two settings (duplicates dropped).
pub fn set_folder_sources(prefs: &mut crate::settings::Preferences, sources: &[(String, bool)]) {
    let mut seen = std::collections::HashSet::new();
    let mut folders = Vec::new();
    let mut flat = Vec::new();
    for (f, rec) in sources {
        let f = f.trim().to_string();
        if f.is_empty() || !seen.insert(f.clone()) {
            continue;
        }
        if !rec {
            flat.push(serde_json::Value::from(f.clone()));
        }
        folders.push(serde_json::Value::from(f));
    }
    let _ = prefs.set("dictionaries.folders", serde_json::Value::Array(folders));
    let _ = prefs.set("dictionaries.flat_folders", serde_json::Value::Array(flat));
}

/// Add a folder to the dictionary folders (kept for every start); `false`
/// when it is already there. `recursive == None` uses `dictionaries.recursive`.
pub fn add_folder_source(
    prefs: &mut crate::settings::Preferences,
    folder: &Path,
    recursive: Option<bool>,
) -> bool {
    let folder = crate::registry::norm_path(folder);
    let mut sources = folder_sources(prefs);
    if sources.iter().any(|(f, _)| *f == folder) {
        return false;
    }
    let rec = recursive.unwrap_or_else(|| prefs.bool("dictionaries.recursive"));
    sources.push((folder, rec));
    set_folder_sources(prefs, &sources);
    true
}

/// Dictionary files in every dictionary folder (each with its own recursion).
/// With `data_dir` the listings come from `scan_cache.json`: a folder that
/// has not changed since the last scan is not listed again.
pub fn scan_sources(prefs: &crate::settings::Preferences, data_dir: Option<&Path>) -> Vec<PathBuf> {
    let Some(dir) = data_dir else {
        return folder_sources(prefs)
            .into_iter()
            .flat_map(|(f, rec)| scan_folder(Path::new(&f), rec))
            .collect();
    };
    let mut cache =
        crate::scancache::ScanCache::new(Some(dir.join(crate::scancache::SCAN_CACHE_FILE)));
    let out = folder_sources(prefs)
        .into_iter()
        .flat_map(|(f, rec)| cache.scan(Path::new(&f), rec))
        .collect();
    cache.save();
    out
}

/// One dictionary of the list for the dictionary manager and the side
/// panel — also one that could not be opened (`error` set).
#[derive(Debug, Clone)]
pub struct ListRow {
    /// Name in the list.
    pub name: String,
    /// File.
    pub path: PathBuf,
    /// Format.
    pub format: String,
    /// Headwords.
    pub word_count: usize,
    /// Searched.
    pub enabled: bool,
    /// Opened.
    pub loaded: bool,
    /// Why it could not be opened.
    pub error: String,
}

/// Dictionary files under `folder`, sorted (same rules as the Python
/// edition's `scan_folder`): hidden folders and `*.files` media folders are
/// skipped.
pub fn scan_folder(folder: &Path, recursive: bool) -> Vec<PathBuf> {
    if folder.is_file() {
        return if is_dictionary_file(folder) {
            vec![folder.to_path_buf()]
        } else {
            Vec::new()
        };
    }
    let mut out = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            let name = e
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if e.is_dir() {
                if recursive && !name.starts_with('.') && !name.to_lowercase().ends_with(".files") {
                    stack.push(e);
                }
            } else if is_dictionary_file(&e) {
                out.push(e);
            }
        }
    }
    out.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    out
}

/// Options for [`QueryManager::restore_from_index`].
#[derive(Debug, Clone, Default)]
pub struct RestoreOptions {
    /// Only these dictionaries.
    pub names: Option<Vec<String>>,
    /// Skip disabled dictionaries.
    pub enabled_only: bool,
    /// Rebuild the index of files modified since they were indexed.
    pub reindex_changed: bool,
}

/// A suggestion under the search box.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    /// Headword.
    pub word: String,
    /// `true` when it came from fuzzy matching (not a prefix hit).
    pub fuzzy: bool,
}

struct Loaded {
    dict: Box<dyn Dictionary>,
    enabled: bool,
    media: MediaResolver,
}

/// Coordinates lookups across dictionaries, in the user's order.
pub struct QueryManager {
    dicts: Vec<Loaded>,
    /// Optional FTS5 index (suggestions + persistence of the dictionary list).
    pub index: Option<IndexStore>,
    headword_cache: Option<std::sync::Arc<crate::fuzzy::Prepared>>,
    /// Dictionaries of the list that could not be opened: name → reason.
    /// They stay in the list (and in the dictionary manager), never dropped.
    pub failed: std::collections::HashMap<String, String>,
    /// The From / To filter (0.3.3): (from, to, both directions); "" = any.
    pub pair_filter: (String, String, bool),
    /// The dictionary group (0.4.3): only these ids are searched; `None` = all.
    group_ids: Option<HashSet<String>>,
}

/// Suggestions are filled up with fuzzy matches when fewer prefix hits exist.
pub const FUZZY_FILL_BELOW: usize = 10;

impl QueryManager {
    /// New manager, optionally backed by an index.
    pub fn new(index: Option<IndexStore>) -> Self {
        Self {
            dicts: Vec::new(),
            index,
            headword_cache: None,
            failed: Default::default(),
            pair_filter: (String::new(), String::new(), false),
            group_ids: None,
        }
    }

    /// Remember that a dictionary of the list could not be opened.
    pub fn note_failed(&mut self, name: &str, reason: &str) {
        if self.position(name).is_none() {
            self.failed.insert(name.to_string(), reason.to_string());
        }
    }

    /// Every dictionary of the list in list order — also the ones that could
    /// not be opened — so none ever disappears.
    pub fn list_rows(&self) -> Vec<ListRow> {
        let rows = self
            .index
            .as_ref()
            .and_then(|i| i.list_dictionaries(false).ok())
            .unwrap_or_default();
        let mut out = Vec::new();
        let mut listed = std::collections::HashSet::new();
        for r in rows {
            listed.insert(r.name.clone());
            match self.dictionary(&r.name) {
                Some(d) => out.push(ListRow {
                    format: d.metadata().format.clone(),
                    word_count: d.metadata().word_count,
                    enabled: self.is_enabled(&r.name),
                    loaded: true,
                    error: String::new(),
                    name: r.name,
                    path: r.path,
                }),
                None => {
                    let Some(err) = self.failed.get(&r.name) else {
                        continue;
                    }; // still loading
                    out.push(ListRow {
                        format: r.format,
                        word_count: r.word_count.max(0) as usize,
                        enabled: r.enabled,
                        loaded: false,
                        error: err.clone(),
                        name: r.name,
                        path: r.path,
                    });
                }
            }
        }
        for d in &self.dicts {
            let m = d.dict.metadata();
            if !listed.contains(&m.name) {
                out.push(ListRow {
                    name: m.name.clone(),
                    path: m.file_path.clone(),
                    format: m.format.clone(),
                    word_count: m.word_count,
                    enabled: d.enabled,
                    loaded: true,
                    error: String::new(),
                });
            }
        }
        out
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.dicts
            .iter()
            .position(|d| d.dict.metadata().name == name)
    }

    /// Load a dictionary file and append it to the list.
    /// Returns its name.
    pub fn add_dictionary(
        &mut self,
        path: impl AsRef<Path>,
        reindex: bool,
    ) -> Result<String, DictzError> {
        let path = path.as_ref();
        let dict = Self::open_for_add(path, self.data_dir().as_deref(), reindex)?;
        self.add_opened(path, dict, reindex)
    }

    /// The slow half of [`QueryManager::add_dictionary`] — reading the file
    /// and building its article store — without the manager, so a caller
    /// that shares the manager behind a lock (the phone app) can do it while
    /// the manager keeps answering. `data_dir` = [`QueryManager::data_dir`].
    pub fn open_for_add(
        path: &Path,
        data_dir: Option<&Path>,
        reindex: bool,
    ) -> Result<Box<dyn Dictionary>, DictzError> {
        match data_dir {
            Some(dir) => Ok(crate::articles::open_cached(path, dir, reindex)?.0),
            None => Self::open_file(path),
        }
    }

    /// The quick half of [`QueryManager::add_dictionary`]: a dictionary
    /// opened by [`QueryManager::open_for_add`] gets its unique name, its
    /// headword index and its place in the list.
    pub fn add_opened(
        &mut self,
        path: &Path,
        mut dict: Box<dyn Dictionary>,
        reindex: bool,
    ) -> Result<String, DictzError> {
        // the list gives every file a unique name ("Name (2)")
        let name = match self.index.as_mut() {
            Some(index) => {
                let name = index.register_dictionary(dict.as_ref())?;
                dict.metadata_mut().name = name.clone();
                if reindex || !index.is_indexed(&name)? {
                    index.index_dictionary(dict.as_ref())?;
                }
                name
            }
            None => {
                let base = dict.metadata().name.clone();
                let me = crate::registry::norm_path(path);
                let taken: std::collections::HashSet<String> = self
                    .dicts
                    .iter()
                    .filter(|d| crate::registry::norm_path(&d.dict.metadata().file_path) != me)
                    .map(|d| d.dict.metadata().name.clone())
                    .collect();
                let name = crate::registry::unique_name(&base, &taken);
                dict.metadata_mut().name = name.clone();
                name
            }
        };
        if let Some(i) = self.position(&name) {
            self.dicts.remove(i);
        }
        let media = MediaResolver::for_dictionary(path);
        self.dicts.push(Loaded {
            dict,
            enabled: true,
            media,
        });
        self.persist_order();
        self.headword_cache = None;
        Ok(name)
    }

    /// Reload every dictionary recorded in the index (start-up).
    /// Returns (loaded names, errors).
    pub fn restore_from_index(&mut self) -> (Vec<String>, Vec<String>) {
        self.restore_with(&RestoreOptions::default(), |_, _, _| {})
    }

    /// Reload dictionaries recorded in the index. `progress(i, total, name)`
    /// is called before each one.
    pub fn restore_with(
        &mut self,
        opts: &RestoreOptions,
        mut progress: impl FnMut(usize, usize, &str),
    ) -> (Vec<String>, Vec<String>) {
        let rows = match self.index.as_ref().map(|i| i.list_dictionaries(false)) {
            Some(Ok(r)) => r,
            Some(Err(e)) => return (Vec::new(), vec![e.to_string()]),
            None => return (Vec::new(), Vec::new()),
        };
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|r| {
                opts.names
                    .as_ref()
                    .map(|n| n.contains(&r.name))
                    .unwrap_or(true)
            })
            .filter(|r| !opts.enabled_only || r.enabled)
            .filter(|r| self.position(&r.name).is_none())
            .collect();
        let mut ok = Vec::new();
        let mut errors = Vec::new();
        let total = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            progress(i, total, &row.name);
            let dir = self.data_dir();
            let opened = match dir.as_ref() {
                Some(dir) => Self::open_row(&row, dir, self.index.as_ref()),
                None => Self::open_file(&row.path).map(|d| (d, false)),
            };
            match opened {
                Ok((mut dict, built)) => {
                    dict.metadata_mut().name = row.name.clone();
                    if row.changed() && (built || opts.reindex_changed) {
                        if let Some(index) = self.index.as_mut() {
                            let _ = index.index_dictionary(dict.as_ref());
                        }
                    }
                    ok.push(dict.metadata().name.clone());
                    self.attach(dict, &row.path, row.enabled);
                }
                Err(e) => {
                    self.failed.insert(row.name.clone(), e.to_string());
                    errors.push(format!("{}: {}", row.path.display(), e))
                }
            }
        }
        (ok, errors)
    }

    /// Open a dictionary of the list. When its files still have the stamp
    /// kept in `dictionaries.json` nothing but the list is read (no store, no
    /// file); otherwise the store is checked or rebuilt and the list is
    /// brought up to date through `store`.
    pub fn open_row(
        row: &crate::index::DictionaryRow,
        data_dir: &Path,
        store: Option<&IndexStore>,
    ) -> Result<(Box<dyn Dictionary>, bool), DictzError> {
        let (mut d, built, lazy) =
            crate::articles::open_cached_row(&row.path, data_dir, false, Some(row))?;
        d.metadata_mut().name = row.name.clone();
        if let (false, Some(s)) = (lazy, store) {
            let _ = s.register_dictionary(d.as_ref()); // new stamp / counts into the list
        }
        Ok((d, built))
    }

    /// Parse a dictionary file (safe to call from a worker thread).
    pub fn open_file(path: &Path) -> Result<Box<dyn Dictionary>, DictzError> {
        let mut dict = open_dictionary(path)?;
        dict.load()?;
        Ok(dict)
    }

    /// The data folder (article stores), when there is an index on disk.
    pub fn data_dir(&self) -> Option<std::path::PathBuf> {
        self.index.as_ref().and_then(IndexStore::data_dir)
    }

    /// Read a dictionary's file again: new article store and headword index.
    /// Returns the headword count.
    pub fn rebuild(&mut self, name: &str) -> Result<usize, DictzError> {
        let i = self
            .position(name)
            .ok_or_else(|| DictzError::NotFound(name.to_string()))?;
        let path = self.dicts[i].dict.metadata().file_path.clone();
        // Windows: an open store cannot be replaced, so close it first
        self.dicts[i].dict.close();
        let opened = match self.data_dir() {
            Some(dir) => crate::articles::open_cached(&path, &dir, true).map(|(d, _)| d),
            None => Self::open_file(&path),
        };
        let mut d = match opened {
            Ok(d) => d,
            Err(e) => {
                let _ = self.dicts[i].dict.load(); // keep the old one usable
                return Err(e);
            }
        };
        d.metadata_mut().name = name.to_string();
        self.dicts[i].dict = d;
        self.headword_cache = None;
        let d = self.dicts[i].dict.as_ref();
        match self.index.as_mut() {
            Some(index) => index.index_dictionary(d),
            None => Ok(d.metadata().word_count),
        }
    }

    /// Append an already-loaded dictionary (no indexing).
    pub fn attach(&mut self, dict: Box<dyn Dictionary>, path: &Path, enabled: bool) {
        let name = dict.metadata().name.clone();
        self.failed.remove(&name);
        let media = MediaResolver::for_dictionary(path);
        let loaded = Loaded {
            dict,
            enabled,
            media,
        };
        // a rebuilt dictionary (same name) keeps its place
        match self.position(&name) {
            Some(i) => {
                self.dicts[i].dict.close();
                self.dicts[i] = loaded;
            }
            None => self.dicts.push(loaded),
        }
        self.headword_cache = None;
    }

    /// Close a dictionary that a worker is about to rebuild: it answers
    /// nothing until [`QueryManager::attach`] replaces it. Returns its file.
    pub fn suspend(&mut self, name: &str) -> Option<std::path::PathBuf> {
        let i = self.position(name)?;
        self.dicts[i].dict.suspend();
        self.headword_cache = None;
        Some(self.dicts[i].dict.metadata().file_path.clone())
    }

    /// Write list positions and enabled flags to the index.
    pub fn save_order(&self) {
        self.persist_order();
    }

    /// Unload a dictionary and drop it from the index.
    pub fn remove_dictionary(&mut self, name: &str) -> Result<(), DictzError> {
        self.failed.remove(name);
        if let Some(i) = self.position(name) {
            self.dicts[i].dict.close();
            self.dicts.remove(i);
        }
        if let Some(index) = self.index.as_ref() {
            index.remove_dictionary(name)?;
        }
        self.persist_order();
        self.headword_cache = None;
        Ok(())
    }

    /// Enable or disable a dictionary.
    pub fn set_enabled(&mut self, name: &str, enabled: bool) {
        if let Some(i) = self.position(name) {
            self.dicts[i].enabled = enabled;
        }
        if let Some(index) = self.index.as_ref() {
            let _ = index.set_enabled(name, enabled);
        }
        self.headword_cache = None;
    }

    /// `true` when loaded and enabled.
    pub fn is_enabled(&self, name: &str) -> bool {
        self.position(name)
            .map(|i| self.dicts[i].enabled)
            .unwrap_or(false)
    }

    /// Move a dictionary up (`delta < 0`) or down in the list.
    pub fn move_dictionary(&mut self, name: &str, delta: isize) {
        let Some(i) = self.position(name) else { return };
        let j = (i as isize + delta).clamp(0, self.dicts.len() as isize - 1) as usize;
        if i != j {
            let d = self.dicts.remove(i);
            self.dicts.insert(j, d);
            self.persist_order();
            self.headword_cache = None;
        }
    }

    /// Put `name` just before `target` (`None` = at the end) — a drag and
    /// drop in the dictionary bar, the found-in panel or a list.
    pub fn move_before(&mut self, name: &str, target: Option<&str>) {
        if Some(name) == target {
            return;
        }
        let Some(i) = self.position(name) else { return };
        let d = self.dicts.remove(i);
        let j = target
            .and_then(|t| self.position(t))
            .unwrap_or(self.dicts.len());
        self.dicts.insert(j, d);
        if j != i {
            self.persist_order();
            self.headword_cache = None;
        }
    }

    /// Reorder the loaded dictionaries like `names` (unknown names are
    /// ignored; the ones not given keep their order after the given ones).
    pub fn set_order(&mut self, names: &[String]) {
        let before = self.loaded_names();
        let mut taken: Vec<Loaded> = Vec::new();
        for n in names {
            if let Some(i) = self.position(n) {
                taken.push(self.dicts.remove(i));
            }
        }
        taken.append(&mut self.dicts);
        self.dicts = taken;
        if self.loaded_names() != before {
            self.persist_order();
            self.headword_cache = None;
        }
    }

    /// Write the loaded order into the list; dictionaries that are in the
    /// list but not loaded (missing file, failed) keep their place.
    fn persist_order(&self) {
        let Some(index) = self.index.as_ref() else {
            return;
        };
        let all: Vec<String> = index
            .list_dictionaries(false)
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.name)
            .collect();
        let order: Vec<String> = self
            .dicts
            .iter()
            .map(|d| d.dict.metadata().name.clone())
            .collect();
        let loaded: std::collections::HashSet<&String> = order.iter().collect();
        let known: std::collections::HashSet<&String> = all.iter().collect();
        let mut it = order.iter().filter(|n| known.contains(n));
        let mut merged: Vec<String> = all
            .iter()
            .map(|n| {
                if loaded.contains(n) {
                    it.next().cloned().unwrap_or_else(|| n.clone())
                } else {
                    n.clone()
                }
            })
            .collect();
        merged.extend(order.iter().filter(|n| !known.contains(n)).cloned());
        if merged != all {
            let _ = index.set_order(&merged);
        }
    }

    /// Names in list order.
    pub fn loaded_names(&self) -> Vec<String> {
        self.dicts
            .iter()
            .map(|d| d.dict.metadata().name.clone())
            .collect()
    }

    /// The name shown for dictionary `name`: the one given in Yeniden
    /// adlandır, else its own.
    pub fn title(&self, name: &str) -> String {
        self.index
            .as_ref()
            .and_then(|i| i.title_of(name))
            .unwrap_or_else(|| name.to_string())
    }

    /// Show `title` instead of the dictionary's own name (`""` = its own).
    pub fn set_title(&self, name: &str, title: &str) {
        if let Some(i) = self.index.as_ref() {
            i.set_title(name, title);
        }
    }

    /// Dictionary `name`'s pair: set by hand, else its file's languages,
    /// else the one in its name (`EN` → `TR`).
    pub fn langs(&self, name: &str) -> Option<(String, String)> {
        let row = self.index.as_ref().and_then(|i| i.langs_of(name));
        let (src, dst) = match self.dictionary(name) {
            Some(d) => (
                d.metadata().source_language.clone(),
                d.metadata().target_language.clone(),
            ),
            None => row
                .as_ref()
                .map(|r| (r[0].clone(), r[1].clone()))
                .unwrap_or_default(),
        };
        let (ff, ft) = row
            .as_ref()
            .map(|r| (r[2].clone(), r[3].clone()))
            .unwrap_or_default();
        crate::dictident::dict_langs(&src, &dst, name, &ff, &ft)
    }

    /// One of `dictident::KINDS`.
    pub fn kind(&self, name: &str) -> &'static str {
        let fixed = self
            .index
            .as_ref()
            .and_then(|i| i.langs_of(name))
            .map(|r| r[4].clone())
            .unwrap_or_default();
        crate::dictident::dict_kind(name, self.langs(name).as_ref(), &fixed)
    }

    /// What was set by hand: (from, to, kind), "" each when not.
    pub fn langs_fixed(&self, name: &str) -> (String, String, String) {
        self.index
            .as_ref()
            .and_then(|i| i.langs_of(name))
            .map(|r| (r[2].clone(), r[3].clone(), r[4].clone()))
            .unwrap_or_default()
    }

    /// Set languages and kind by hand (`""` = found again).
    pub fn set_langs(&self, name: &str, lang_from: &str, lang_to: &str, kind: &str) {
        if let Some(i) = self.index.as_ref() {
            i.set_langs(name, lang_from, lang_to, kind);
        }
    }

    /// What is set for this dictionary alone.
    pub fn view(&self, name: &str) -> crate::look::View {
        self.index
            .as_ref()
            .map(|i| i.view_of(name))
            .unwrap_or_default()
    }

    /// Set how its articles look, a note ….
    pub fn set_view(&self, name: &str, view: &crate::look::View) {
        if let Some(i) = self.index.as_ref() {
            i.set_view(name, view);
        }
    }

    /// Search only the dictionaries of one pair ("" = any; `both` lets the
    /// reverse direction in too). An empty filter searches all again.
    pub fn set_pair_filter(&mut self, lang_from: &str, lang_to: &str, both: bool) {
        self.pair_filter = (lang_from.to_uppercase(), lang_to.to_uppercase(), both);
        self.headword_cache = None; // fuzzy matches come from other dictionaries now
    }

    /// Does dictionary `name` pass the From / To filter?
    pub fn passes_filter(&self, name: &str) -> bool {
        let (f, t, both) = &self.pair_filter;
        if f.is_empty() && t.is_empty() {
            return true;
        }
        crate::dictident::pair_matches(self.langs(name).as_ref(), f, t, *both)
    }

    /// The dictionary's id in `dictionaries.json` (from its path).
    pub fn dict_id(&self, name: &str) -> String {
        self.path_of(name)
            .map(|p| crate::registry::path_id(&p))
            .unwrap_or_default()
    }

    fn in_group_path(&self, path: &Path) -> bool {
        self.group_ids
            .as_ref()
            .is_none_or(|g| g.contains(&crate::registry::path_id(path)))
    }

    /// Is dictionary `name` in the group searched now?
    pub fn in_group(&self, name: &str) -> bool {
        self.path_of(name).is_none_or(|p| self.in_group_path(&p))
    }

    /// Search only the dictionaries of a group (`None` = every one).
    pub fn set_group(&mut self, ids: Option<&[String]>) {
        self.group_ids = ids.map(|i| i.iter().cloned().collect());
        self.headword_cache = None;
    }

    /// The dictionaries searched now, in list order.
    pub fn active_names(&self) -> Vec<String> {
        self.enabled_names()
    }

    fn active(&self, d: &Loaded) -> bool {
        d.enabled
            && self.in_group_path(&d.dict.metadata().file_path)
            && self.passes_filter(&d.dict.metadata().name)
    }

    /// How many dictionaries each pair has (`("?", "?")` = unknown).
    pub fn pair_counts(&self, enabled_only: bool) -> Vec<((String, String), usize)> {
        let mut out: Vec<((String, String), usize)> = Vec::new();
        for d in &self.dicts {
            if enabled_only && !d.enabled {
                continue;
            }
            let p = self
                .langs(&d.dict.metadata().name)
                .unwrap_or_else(|| ("?".into(), "?".into()));
            match out.iter_mut().find(|(q, _)| *q == p) {
                Some((_, n)) => *n += 1,
                None => out.push((p, 1)),
            }
        }
        out
    }

    /// A loaded dictionary by name.
    pub fn dictionary(&self, name: &str) -> Option<&dyn Dictionary> {
        self.position(name).map(|i| self.dicts[i].dict.as_ref())
    }

    /// Media resolver of a loaded dictionary.
    pub fn media(&self, name: &str) -> Option<&MediaResolver> {
        self.position(name).map(|i| &self.dicts[i].media)
    }

    /// Path of a loaded dictionary.
    pub fn path_of(&self, name: &str) -> Option<PathBuf> {
        self.dictionary(name)
            .map(|d| d.metadata().file_path.clone())
    }

    /// Total headwords in enabled dictionaries.
    pub fn word_count(&self) -> usize {
        self.dicts
            .iter()
            .filter(|d| d.enabled)
            .map(|d| d.dict.metadata().word_count)
            .sum()
    }

    /// Look `word` up in every enabled dictionary, in list order.
    pub fn search(&self, word: &str, exact: bool) -> Vec<DictionaryEntry> {
        self.search_in(word, exact, None, None)
    }

    /// [`QueryManager::search`] limited to `dictionaries` and `max_articles`.
    pub fn search_in(
        &self,
        word: &str,
        exact: bool,
        dictionaries: Option<&[String]>,
        max_articles: Option<usize>,
    ) -> Vec<DictionaryEntry> {
        if word.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for d in self.dicts.iter().filter(|d| self.active(d)) {
            if let Some(names) = dictionaries {
                if !names.iter().any(|n| *n == d.dict.metadata().name) {
                    continue;
                }
            }
            if max_articles.map(|m| out.len() >= m).unwrap_or(false) {
                break;
            }
            out.extend(d.dict.lookup(word, exact));
        }
        if let Some(m) = max_articles {
            out.truncate(m);
        }
        out
    }

    /// Enabled dictionaries that have `word` (exact or case-insensitive).
    pub fn found_in(&self, word: &str) -> Vec<String> {
        self.dicts
            .iter()
            .filter(|d| self.active(d) && !d.dict.lookup(word, true).is_empty())
            .map(|d| d.dict.metadata().name.clone())
            .collect()
    }

    /// Dictionaries that have `word` but are not searched now: switched off,
    /// or left out by the group or the language filter (0.4.4).
    pub fn hidden_in(&self, word: &str) -> Vec<String> {
        self.dicts
            .iter()
            .filter(|d| !self.active(d) && !d.dict.lookup(word, true).is_empty())
            .map(|d| d.dict.metadata().name.clone())
            .collect()
    }

    /// The same article all day (0.4.4): a word of the dictionaries that are
    /// on, chosen by the number of the day; letters only, three to eighteen of
    /// them (one is enough in Chinese and Japanese).
    pub fn word_of_day(&self, day: i64) -> Option<DictionaryEntry> {
        let pool: Vec<&Loaded> = self
            .dicts
            .iter()
            .filter(|d| self.active(d) && !d.dict.words().is_empty())
            .collect();
        if pool.is_empty() {
            return None;
        }
        let mut x = (day as u64).wrapping_mul(2654435761) % 4294967296;
        for _ in 0..60 {
            let words = pool[x as usize % pool.len()].dict.words().sorted();
            x = (x * 1103515245 + 12345) % 4294967296;
            let w = &words[(x >> 8) as usize % words.len()];
            let n = w.chars().count();
            let han = w.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c));
            if n >= if han { 1 } else { 3 } && n <= 18 && w.chars().all(char::is_alphabetic) {
                let hit = pool[(x >> 4) as usize % pool.len()]
                    .dict
                    .lookup(w, true)
                    .into_iter()
                    .next()
                    .or_else(|| self.search_in(w, true, None, Some(1)).into_iter().next());
                if hit.is_some() {
                    return hit;
                }
            }
        }
        None
    }

    /// A random article from one (or any enabled) dictionary.
    pub fn random_entry(&self, dictionary: Option<&str>) -> Option<DictionaryEntry> {
        let pool: Vec<&Loaded> = self
            .dicts
            .iter()
            .filter(|d| match dictionary {
                Some(n) => d.dict.metadata().name == n,
                None => self.active(d),
            })
            .filter(|d| !d.dict.words().is_empty())
            .collect();
        if pool.is_empty() {
            return None;
        }
        let mut r = random_u64();
        let d = pool[(r % pool.len() as u64) as usize];
        r = r.rotate_left(29) ^ 0x9E37_79B9_7F4A_7C15;
        let words = d.dict.words().sorted();
        let w = &words[(r % words.len() as u64) as usize];
        d.dict.lookup(w, true).into_iter().next()
    }

    fn enabled_names(&self) -> Vec<String> {
        self.dicts
            .iter()
            .filter(|d| self.active(d))
            .map(|d| d.dict.metadata().name.clone())
            .collect()
    }

    /// `(name, stamp)` of the enabled dictionaries in list order — what the
    /// suggestion thread works on. The stamp changes when a dictionary is
    /// opened again or its word count changes.
    pub fn enabled_snapshot(&self) -> crate::suggest::Snapshot {
        self.dicts
            .iter()
            .filter(|d| self.active(d))
            .map(|d| {
                let ptr = &*d.dict as *const dyn Dictionary as *const u8 as usize as u64;
                let n = d.dict.metadata().word_count as u64;
                (d.dict.metadata().name.clone(), ptr.rotate_left(24) ^ n)
            })
            .collect()
    }

    fn prepared(&mut self) -> std::sync::Arc<crate::fuzzy::Prepared> {
        if self.headword_cache.is_none() {
            let mut seen: HashSet<String> = HashSet::new();
            let mut out = Vec::new();
            let active: Vec<bool> = self.dicts.iter().map(|d| self.active(d)).collect();
            for (d, _) in self.dicts.iter().zip(active).filter(|(_, a)| *a) {
                // headwords and synonyms, like the index
                for w in d.dict.search_words() {
                    if seen.insert(w.clone()) {
                        out.push(w);
                    }
                }
            }
            self.headword_cache = Some(std::sync::Arc::new(crate::fuzzy::Prepared::new(out)));
        }
        self.headword_cache.clone().unwrap_or_default()
    }

    /// Headwords of all enabled dictionaries (list order, each dictionary
    /// sorted, duplicates removed) — the fuzzy candidate list.
    pub fn all_headwords(&mut self) -> Vec<String> {
        self.prepared().words.clone()
    }

    /// "Did you mean" candidates for `word`, best first.
    pub fn fuzzy(&mut self, word: &str, limit: usize, cutoff: f64) -> Vec<(String, f64)> {
        let word = word.trim().to_string();
        if word.is_empty() {
            return Vec::new();
        }
        let p = self.prepared();
        fuzzy::extract_prepared(&word, &p, limit, cutoff)
    }

    /// Headwords of the enabled dictionaries matching `*` / `?`.
    pub fn wildcard_matches(&mut self, pattern: &str, limit: usize) -> Vec<String> {
        let p = self.prepared();
        crate::matching::wildcard_matches(pattern, &p.words, p.lowered(), limit)
    }

    /// Headwords in which a regular expression is found (0.4.3).
    pub fn regex_matches(&mut self, pattern: &str, limit: usize) -> Vec<String> {
        let p = self.prepared();
        crate::matching::regex_matches(pattern, &p.words, limit)
    }

    /// The headwords a searched phrase is made of (0.4.3): from the left,
    /// always the longest run of words (up to five) some dictionary has;
    /// `forms(word)` gives a single word's base forms. A word nothing is
    /// found for is left out.
    pub fn phrase_parts(&self, text: &str, forms: Option<Forms<'_>>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, hit) in self.phrase_pieces(text, forms) {
            if !hit.is_empty() && !out.contains(&hit) {
                out.push(hit);
            }
        }
        out
    }

    /// Every piece of the phrase in its order: what is written, the headword
    /// found for it ("" = none).
    pub fn phrase_pieces(&self, text: &str, forms: Option<Forms<'_>>) -> Vec<(String, String)> {
        const EDGE: &str = ".,;:!?\"'()[]{}«»“”‘’…،؛؟。、";
        let words: Vec<&str> = text
            .split_whitespace()
            .map(|w| w.trim_matches(|c| EDGE.contains(c)))
            .filter(|w| !w.is_empty())
            .collect();
        let mut out: Vec<(String, String)> = Vec::new();
        if words.len() < 2 {
            return out;
        }
        let has = |w: &str| !self.found_in(w).is_empty();
        let mut i = 0;
        while i < words.len() {
            let mut step = 1;
            let mut found = (words[i].to_string(), String::new());
            for n in (1..=5.min(words.len() - i)).rev() {
                let part = words[i..i + n].join(" ");
                let mut hit = (n < words.len() && has(&part)).then(|| part.clone());
                if hit.is_none() && n == 1 {
                    hit = forms.and_then(|f| f(&part).into_iter().find(|x| has(x)));
                }
                if let Some(h) = hit {
                    found = (part, h);
                    step = n;
                    break;
                }
            }
            out.push(found);
            i += step;
        }
        out
    }

    /// The first dictionary's article of `word` in one line: (text, dictionary).
    pub fn meaning(&self, word: &str, limit: usize) -> (String, String) {
        self.search_in(word, true, None, Some(3))
            .into_iter()
            .map(|e| {
                (
                    crate::html::gist(&e.definition, &e.headword, limit),
                    e.dictionary_id,
                )
            })
            .find(|x| !x.0.is_empty())
            .unwrap_or_default()
    }

    /// Headwords equal to `word` without case, whitespace and punctuation.
    pub fn loose_matches(&mut self, word: &str, limit: usize) -> Vec<String> {
        let p = self.prepared();
        crate::matching::loose_matches(word, &p.words, limit)
    }

    /// Suggestions for the search box: prefix hits ranked closest-first,
    /// filled up with fuzzy matches when there are fewer than
    /// [`FUZZY_FILL_BELOW`].
    pub fn suggest(&mut self, prefix: &str, limit: usize) -> Vec<Suggestion> {
        self.suggest_with(
            prefix,
            limit,
            FUZZY_FILL_BELOW,
            fuzzy::DEFAULT_LIMIT,
            fuzzy::DEFAULT_CUTOFF,
        )
    }

    /// [`QueryManager::suggest`] with explicit fuzzy settings.
    pub fn suggest_with(
        &mut self,
        prefix: &str,
        limit: usize,
        fuzzy_fill_below: usize,
        fuzzy_limit: usize,
        fuzzy_cutoff: f64,
    ) -> Vec<Suggestion> {
        let prefix = prefix.trim().to_string();
        if prefix.is_empty() {
            return Vec::new();
        }
        if let Some(rx) = crate::matching::regex_of(&prefix) {
            return self
                .regex_matches(rx, limit)
                .into_iter()
                .map(|w| Suggestion {
                    word: w,
                    fuzzy: false,
                })
                .collect();
        }
        if crate::matching::has_wildcard(&prefix) {
            return self
                .wildcard_matches(&prefix, limit)
                .into_iter()
                .map(|w| Suggestion {
                    word: w,
                    fuzzy: false,
                })
                .collect();
        }
        let enabled = self.enabled_names();
        let mut words: Vec<String> = Vec::new();
        if let Some(index) = self.index.as_ref() {
            if let Ok(rows) = index.search_headword(&prefix, limit, Some(&enabled)) {
                words = rows.into_iter().map(|(w, _)| w).collect();
            }
        } else {
            let mut seen: HashSet<String> = HashSet::new();
            'outer: for d in self.dicts.iter().filter(|d| self.active(d)) {
                for e in d.dict.lookup(&prefix, false) {
                    if seen.insert(e.headword.clone()) {
                        words.push(e.headword);
                        if words.len() >= limit {
                            break 'outer;
                        }
                    }
                }
            }
        }
        let unique = words.iter().collect::<HashSet<_>>().len();
        let fz = if unique < fuzzy_fill_below {
            self.fuzzy(&prefix, fuzzy_limit, fuzzy_cutoff)
        } else {
            Vec::new()
        };
        crate::suggest::merge_suggestions(&prefix, words, move || fz, limit, fuzzy_fill_below)
    }

    /// Close everything.
    pub fn close_all(&mut self) {
        for d in &mut self.dicts {
            d.dict.close();
        }
        self.dicts.clear();
        self.headword_cache = None;
    }
}

fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stardict::write_stardict;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dictz-qm-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn suggestion_thread_answers_like_suggest() {
        use crate::suggest::{Answer, Params, SuggestWorker};
        let d = tmp("worker");
        let a = write_stardict(
            &d.join("a"),
            "A",
            &[("apple", "elma"), ("apply", "uygula"), ("banana", "muz")],
        )
        .unwrap();
        let db = d.join("index.db");
        let mut qm = QueryManager::new(Some(IndexStore::open(&db).unwrap()));
        qm.add_dictionary(&a, false).unwrap();
        let mut w = SuggestWorker::start(db, Box::new(|| {}));
        let snap = qm.enabled_snapshot();
        let p = Params {
            limit: 30,
            fuzzy_fill_below: 10,
            fuzzy_limit: 10,
            fuzzy_cutoff: 60.0,
            ignore_punctuation: true,
        };
        w.suggest("ap", snap.clone(), p);
        w.fuzzy("aplpe", snap.clone(), Params { limit: 5, ..p });
        let (mut sug, mut fz) = (None, None);
        let t = std::time::Instant::now();
        while (sug.is_none() || fz.is_none()) && t.elapsed().as_secs() < 10 {
            match w.try_recv() {
                Some(Answer::Suggest { query, list }) => sug = Some((query, list)),
                Some(Answer::Fuzzy { query, list }) => fz = Some((query, list)),
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
        let (q, list) = sug.unwrap();
        assert_eq!(q, "ap");
        let want: Vec<String> = qm.suggest("ap", 30).into_iter().map(|s| s.word).collect();
        assert_eq!(list.into_iter().map(|s| s.word).collect::<Vec<_>>(), want);
        assert_eq!(
            fz.unwrap(),
            ("aplpe".to_string(), qm.fuzzy("aplpe", 5, 60.0))
        );
        // the candidate list is kept for this set of dictionaries
        assert_eq!(
            w.ready(&snap).unwrap().words,
            vec!["apple", "apply", "banana"]
        );
        qm.set_enabled("A", false);
        assert!(w.ready(&qm.enabled_snapshot()).is_none());
        w.stop();
    }

    #[test]
    fn search_suggest_fuzzy_order_restore() {
        let d = tmp("all");
        let a =
            write_stardict(&d.join("a"), "A", &[("apple", "elma"), ("apply", "uygula")]).unwrap();
        let b =
            write_stardict(&d.join("b"), "B", &[("apple", "Apfel"), ("banana", "muz")]).unwrap();
        let db = d.join("index.db");
        let mut qm = QueryManager::new(Some(IndexStore::open(&db).unwrap()));
        qm.add_dictionary(&a, false).unwrap();
        qm.add_dictionary(&b, false).unwrap();
        assert_eq!(qm.search("apple", true).len(), 2);
        assert_eq!(qm.loaded_names(), vec!["A", "B"]);
        qm.move_dictionary("B", -1);
        assert_eq!(qm.loaded_names(), vec!["B", "A"]);
        qm.move_before("B", None); // drag to the end
        assert_eq!(qm.loaded_names(), vec!["A", "B"]);
        qm.move_before("B", Some("A")); // drag onto the first one
        assert_eq!(qm.loaded_names(), vec!["B", "A"]);
        qm.set_order(&["A".to_string(), "nope".to_string()]);
        assert_eq!(qm.loaded_names(), vec!["A", "B"]);
        qm.set_order(&["B".to_string(), "A".to_string()]);
        assert_eq!(qm.search("apple", true)[0].definition, "Apfel");
        qm.set_enabled("B", false);
        assert_eq!(qm.search("apple", true).len(), 1);

        let s = qm.suggest("app", 30);
        assert_eq!(s[0].word, "apple");
        assert!(!s[0].fuzzy);
        let f = qm.fuzzy("aple", 5, 60.0);
        assert_eq!(f[0].0, "apple");
        assert!(qm
            .suggest("aplpe", 30)
            .iter()
            .any(|s| s.fuzzy && s.word == "apple"));

        // restart: same order and enabled flags come back
        drop(qm);
        let mut qm2 = QueryManager::new(Some(IndexStore::open(&db).unwrap()));
        let (ok, errors) = qm2.restore_from_index();
        assert!(errors.is_empty(), "{:?}", errors);
        assert_eq!(ok, vec!["B", "A"]);
        assert!(!qm2.is_enabled("B"));
        assert!(qm2.is_enabled("A"));
    }

    #[test]
    fn unsupported_extension() {
        assert!(matches!(
            open_dictionary(Path::new("x.txt")),
            Err(DictzError::Unsupported(_))
        ));
    }

    #[test]
    fn folder_sources_each_with_its_own_subfolder_box() {
        let d = std::env::temp_dir().join(format!("dictz-fsrc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("one/sub")).unwrap();
        std::fs::write(d.join("one/top.ifo"), "x").unwrap();
        std::fs::write(d.join("one/sub/deep.ifo"), "x").unwrap();
        let mut p = crate::settings::Preferences::load(&d.join("settings.json"));
        assert!(add_folder_source(&mut p, &d.join("one"), None));
        assert!(!add_folder_source(&mut p, &d.join("one"), None));
        let names = |p: &crate::settings::Preferences| -> Vec<String> {
            scan_sources(p, None)
                .iter()
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(&p), ["deep.ifo", "top.ifo"]);
        let flat: Vec<(String, bool)> = folder_sources(&p)
            .into_iter()
            .map(|(f, _)| (f, false))
            .collect();
        set_folder_sources(&mut p, &flat);
        assert_eq!(names(&p), ["top.ifo"]);
        assert_eq!(p.list("dictionaries.flat_folders").len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
