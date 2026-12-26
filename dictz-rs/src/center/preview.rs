//! A look into a dictionary before it is installed (0.4.5): it is downloaded
//! into a folder of its own, a few articles are read, the folder goes away.
//! The same as `dictz/center/preview.py`.

use std::path::Path;

use super::install::{InstallError, Installer};
use super::model::Entry;
use super::net::Http;
use super::sources::Sources;
use crate::query::QueryManager;

/// Bigger downloads are not fetched for a look (the command line can, `--yes`).
pub const MOST: u64 = 60 * 1024 * 1024;

/// What was seen.
#[derive(Debug, Clone, Default)]
pub struct Preview {
    /// The dictionary's own name.
    pub name: String,
    /// Number of headwords.
    pub words: usize,
    /// (headword, article)
    pub articles: Vec<(String, String)>,
}

/// `limit` headwords spread over the list, words before signs and numbers.
pub fn samples(words: &[String], limit: usize) -> Vec<String> {
    let mut good: Vec<&String> = words
        .iter()
        .filter(|w| w.chars().count() > 2 && w.chars().next().is_some_and(char::is_alphabetic))
        .collect();
    if good.is_empty() {
        good = words.iter().collect();
    }
    let n = good.len();
    let picked: Vec<&String> = if n <= limit {
        good
    } else {
        (0..limit)
            .map(|i| good[n * (i + 1) / (limit + 1)])
            .collect()
    };
    let mut out: Vec<String> = Vec::new();
    for w in picked {
        if !out.contains(w) {
            out.push(w.clone());
        }
    }
    out
}

/// With `word`: the articles of that word, else a few from the whole list.
pub fn preview(
    data_dir: &Path,
    http: Http,
    e: &Entry,
    word: &str,
    limit: usize,
    progress: &mut dyn FnMut(&str, u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<Preview, InstallError> {
    if e.supported == Some(false) {
        return Err(InstallError::from(format!(
            "{}: dictz cannot open this format yet",
            e.name
        )));
    }
    let root = super::sources::center_dir(data_dir).join("preview");
    let _ = std::fs::remove_dir_all(&root);
    let out = look(data_dir, &root, http, e, word, limit, progress, cancelled);
    let _ = std::fs::remove_dir_all(&root);
    out
}

#[allow(clippy::too_many_arguments)]
fn look(
    data_dir: &Path,
    root: &Path,
    http: Http,
    e: &Entry,
    word: &str,
    limit: usize,
    progress: &mut dyn FnMut(&str, u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<Preview, InstallError> {
    let folder = root.join("d");
    let mut inst = Installer::new(root, http, &folder.to_string_lossy(), true, false);
    inst.sources = Sources::new(data_dir);
    let rec = inst.install(e, progress, cancelled)?;
    let file = rec["files"][0].as_str().unwrap_or("").to_string();
    let mut book =
        QueryManager::open_file(Path::new(&file)).map_err(|x| InstallError::from(x.to_string()))?;
    let mut words: Vec<String> = book.words().sorted().to_vec();
    words.sort();
    let picked = if word.is_empty() {
        samples(&words, limit)
    } else {
        vec![word.to_string()]
    };
    let most = if word.is_empty() { 1 } else { limit };
    let mut articles = Vec::new();
    for w in picked {
        let hits = book.lookup(&w, true).into_iter().take(most);
        articles.extend(hits.map(|x| (x.headword, x.definition)));
    }
    let own = book.metadata().name.clone();
    book.close();
    Ok(Preview {
        name: if own.is_empty() { e.name.clone() } else { own },
        words: words.len(),
        articles,
    })
}
