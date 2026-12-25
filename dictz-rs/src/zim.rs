//! ZIM files (Kiwix: offline Wikipedia, Wiktionary …, `.zim`), formats II.
//! Same rules and output as `dictz/parsers/zim.py`: HTML pages are the
//! articles (their title is the headword), redirects are synonyms, links to
//! other pages become `bword://` links, pictures are found by
//! [`zim_lookup`]. A ZIM can be 100 GB: the article store keeps only the
//! number of a page (`z = 2`), the page is read when it is shown
//! ([`zim_article`]).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use regex::{Captures, Regex};

use crate::slob::article_html;
use crate::text::py_strip;
use crate::{sort_synonyms, Dictionary, DictionaryMetadata, DictzError, WordTable};

const MAGIC: u32 = 72_173_914;
const REDIRECT: u16 = 0xFFFF;
const BLOCK: usize = 1024;

fn bad(e: impl std::fmt::Display) -> DictzError {
    DictzError::Malformed(format!("broken ZIM: {e}"))
}

fn num(b: &[u8], at: usize, n: usize) -> Result<u64, DictzError> {
    let s = b
        .get(at..at + n)
        .ok_or_else(|| bad("the file ends early"))?;
    Ok(s.iter().rev().fold(0, |a, x| (a << 8) | u64::from(*x)))
}

/// One entry of a ZIM.
pub struct Entry {
    kind: u16,
    ns: char,
    /// (cluster, blob), or (entry, 0) of a redirect
    to: (u32, u32),
    path: String,
    title: String,
}

/// A cluster's blobs.
type Blobs = Arc<Vec<Vec<u8>>>;

/// The entries of a ZIM and their contents on demand.
pub struct ZimFile {
    file: Mutex<File>,
    types: Vec<String>,
    count: u32,
    clusters: u32,
    paths: u64,
    places: u64,
    end: u64,
    /// The namespace of the pages: `C` since version 6.1, `A` before.
    pages: char,
    cache: Mutex<Vec<(u32, Blobs)>>,
}

fn unpack(kind: u8, data: &[u8]) -> Result<Vec<u8>, DictzError> {
    let mut out = Vec::new();
    match kind {
        0 | 1 => return Ok(data.to_vec()),
        2 => {
            flate2::read::ZlibDecoder::new(data)
                .read_to_end(&mut out)
                .map_err(bad)?;
        }
        #[cfg(feature = "center")]
        3 => {
            bzip2::read::BzDecoder::new(data)
                .read_to_end(&mut out)
                .map_err(bad)?;
        }
        #[cfg(feature = "center")]
        4 => {
            lzma_rs::xz_decompress(&mut &data[..], &mut out).map_err(|e| bad(format!("{e:?}")))?;
        }
        #[cfg(feature = "center")]
        5 => {
            ruzstd::decoding::StreamingDecoder::new(data)
                .map_err(bad)?
                .read_to_end(&mut out)
                .map_err(bad)?;
        }
        k => return Err(bad(format!("unknown compression {k}"))),
    }
    Ok(out)
}

impl ZimFile {
    /// Read the header and the content types.
    pub fn open(path: &Path) -> Result<Self, DictzError> {
        let mut f =
            File::open(path).map_err(|_| DictzError::NotFound(path.display().to_string()))?;
        let size = f.metadata()?.len();
        let mut h = Vec::new();
        (&mut f).take(80).read_to_end(&mut h)?;
        if num(&h, 0, 4)? != u64::from(MAGIC) {
            return Err(bad("not a ZIM file"));
        }
        let (major, minor) = (num(&h, 4, 2)?, num(&h, 6, 2)?);
        let (count, clusters) = (num(&h, 24, 4)?, num(&h, 28, 4)?);
        let checksum = num(&h, 72, 8)?;
        if count * 8 > size || clusters * 8 > size {
            return Err(bad("more entries than the file can hold"));
        }
        f.seek(SeekFrom::Start(num(&h, 56, 8)?)).map_err(bad)?;
        let mut raw = Vec::new();
        (&mut f).take(1 << 16).read_to_end(&mut raw)?;
        let end = raw
            .windows(2)
            .position(|w| w == [0, 0])
            .ok_or_else(|| bad("no content types"))?;
        let types = raw[..end]
            .split(|b| *b == 0)
            .map(|t| String::from_utf8_lossy(t).to_lowercase())
            .collect();
        Ok(Self {
            types,
            count: count as u32,
            clusters: clusters as u32,
            paths: num(&h, 32, 8)?,
            places: num(&h, 48, 8)?,
            end: if checksum > 0 && checksum <= size {
                checksum
            } else {
                size
            },
            pages: if major >= 6 && minor >= 1 { 'C' } else { 'A' },
            file: Mutex::new(f),
            cache: Mutex::new(Vec::new()),
        })
    }

    fn at(&self, pos: u64, n: usize) -> Result<Vec<u8>, DictzError> {
        let mut f = self.file.lock().map_err(bad)?;
        f.seek(SeekFrom::Start(pos)).map_err(bad)?;
        let mut out = Vec::new();
        (&mut *f).take(n as u64).read_to_end(&mut out)?;
        Ok(out)
    }

    fn pointer(&self, table: u64, i: u32) -> Result<u64, DictzError> {
        let pos = table
            .checked_add(8 * u64::from(i))
            .ok_or_else(|| bad("a table outside the file"))?;
        num(&self.at(pos, 8)?, 0, 8)
    }

    /// The entry with this number.
    pub fn entry(&self, i: u32) -> Result<Entry, DictzError> {
        if i >= self.count {
            return Err(bad("no such entry"));
        }
        let pos = self.pointer(self.paths, i)?;
        let mut n = BLOCK;
        loop {
            let raw = self.at(pos, n)?;
            if let Some(e) = Self::parse(&raw)? {
                return Ok(e);
            }
            if raw.len() < n || n > 1 << 20 {
                return Err(bad("an entry without an end"));
            }
            n *= 8;
        }
    }

    fn parse(raw: &[u8]) -> Result<Option<Entry>, DictzError> {
        let kind = num(raw, 0, 2)? as u16;
        let ns = char::from(num(raw, 3, 1)? as u8);
        let first = num(raw, 8, 4)? as u32;
        let (to, at) = if kind == REDIRECT {
            ((first, 0), 12)
        } else {
            ((first, num(raw, 12, 4)? as u32), 16)
        };
        let zero = |from: usize| {
            raw.get(from..)
                .and_then(|s| s.iter().position(|b| *b == 0))
                .map(|p| from + p)
        };
        let Some(a) = zero(at) else { return Ok(None) };
        let Some(b) = zero(a + 1) else {
            return Ok(None);
        };
        let path = String::from_utf8_lossy(&raw[at..a]).into_owned();
        let title = String::from_utf8_lossy(&raw[a + 1..b]).into_owned();
        Ok(Some(Entry {
            kind,
            ns,
            to,
            title: if title.is_empty() {
                path.clone()
            } else {
                title
            },
            path,
        }))
    }

    fn cluster(&self, i: u32) -> Result<Blobs, DictzError> {
        if let Some((_, b)) = self
            .cache
            .lock()
            .map_err(bad)?
            .iter()
            .find(|(k, _)| *k == i)
        {
            return Ok(b.clone());
        }
        if i >= self.clusters {
            return Err(bad("no such cluster"));
        }
        let start = self.pointer(self.places, i)?;
        let mut end = if i + 1 < self.clusters {
            self.pointer(self.places, i + 1)?
        } else {
            self.end
        };
        if end <= start || end > self.end {
            end = self.end; // clusters may be stored in any order
        }
        let raw = self.at(start, end.saturating_sub(start) as usize)?;
        let info = *raw.first().ok_or_else(|| bad("an empty cluster"))?;
        let data = unpack(info & 15, &raw[1..])?;
        let w = if info & 16 != 0 { 8 } else { 4 };
        let first = num(&data, 0, w)? as usize;
        if !first.is_multiple_of(w) || first < w || first > data.len() {
            return Err(bad("a cluster without a list"));
        }
        let at = (0..first / w)
            .map(|k| num(&data, k * w, w).map(|x| x as usize))
            .collect::<Result<Vec<_>, _>>()?;
        let blobs: Blobs = Arc::new(
            at.windows(2)
                .map(|p| {
                    let b = p[1].min(data.len());
                    data[p[0].min(b)..b].to_vec()
                })
                .collect(),
        );
        let mut cache = self.cache.lock().map_err(bad)?;
        cache.insert(0, (i, blobs.clone()));
        cache.truncate(8);
        Ok(blobs)
    }

    /// (content type, bytes) of an entry; a redirect is followed.
    pub fn content(&self, mut i: u32) -> Result<(String, Vec<u8>), DictzError> {
        for _ in 0..8 {
            let e = self.entry(i)?;
            if e.kind != REDIRECT {
                let kind = self.types.get(e.kind as usize).cloned().unwrap_or_default();
                let blob = self.cluster(e.to.0)?.get(e.to.1 as usize).cloned();
                return Ok((kind, blob.ok_or_else(|| bad("no such blob"))?));
            }
            i = e.to.0;
        }
        Err(bad("redirects in a circle"))
    }

    /// The number of an entry by its path (they are sorted by it).
    pub fn find(&self, ns: char, path: &str) -> Result<Option<u32>, DictzError> {
        let want = format!("{ns}{path}");
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let e = self.entry(mid)?;
            match format!("{}{}", e.ns, e.path)
                .as_bytes()
                .cmp(want.as_bytes())
            {
                std::cmp::Ordering::Equal => return Ok(Some(mid)),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Ok(None)
    }

    fn meta(&self, name: &str) -> Result<String, DictzError> {
        Ok(match self.find('M', name)? {
            Some(i) => py_strip(&String::from_utf8_lossy(&self.content(i)?.1)).to_string(),
            None => String::new(),
        })
    }
}

/// A ZIM's page as an article: links to its other pages (their path, "_" for
/// a space) and pictures by their path.
pub fn page_html(text: &str) -> String {
    static STYLE: OnceLock<Regex> = OnceLock::new();
    static UP: OnceLock<Regex> = OnceLock::new();
    static WORD: OnceLock<Regex> = OnceLock::new();
    let rx = |c: &'static OnceLock<Regex>, p: &str| {
        c.get_or_init(|| Regex::new(p).expect("a fixed pattern"))
    };
    let text = rx(
        &STYLE,
        r"(?is)<style\b.*?</style\s*>|<!--.*?-->|</?(?:main|noscript)\b[^>]*>",
    )
    .replace_all(text, "");
    let html = article_html(&text);
    let out = rx(&UP, r#"((?:href|src)=")(?:bword://)?((?:\.\./)+)([^"]*)""#).replace_all(
        &html,
        |c: &Captures| {
            if c[1].starts_with("href") {
                let p = c[3].strip_prefix("A/").unwrap_or(&c[3]);
                format!("{}bword://{}\"", &c[1], p)
            } else {
                format!("{}{}\"", &c[1], &c[3])
            }
        },
    );
    let out = rx(&WORD, r#"(href="bword://)([^"]*)""#).replace_all(&out, |c: &Captures| {
        format!("{}{}\"", &c[1], c[2].replace('_', " "))
    });
    py_strip(&out).to_string()
}

static OPEN: Mutex<Option<HashMap<PathBuf, Arc<ZimFile>>>> = Mutex::new(None);

fn shared(path: &Path) -> Result<Arc<ZimFile>, DictzError> {
    let mut g = OPEN.lock().map_err(bad)?;
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(f) = map.get(path) {
        return Ok(f.clone());
    }
    let f = Arc::new(ZimFile::open(path)?);
    map.insert(path.to_path_buf(), f.clone());
    Ok(f)
}

/// Close the shared file (Windows cannot delete an open one).
pub fn release(path: &Path) {
    if let Ok(mut g) = OPEN.lock() {
        if let Some(map) = g.as_mut() {
            map.remove(path);
        }
    }
}

/// The article a store refers to (`z = 2`); empty when it cannot be read.
pub fn zim_article(path: &Path, reference: &str) -> String {
    let read = || -> Result<String, DictzError> {
        let (_, data) = shared(path)?.content(reference.parse().map_err(bad)?)?;
        Ok(page_html(&String::from_utf8_lossy(&data)))
    };
    read().unwrap_or_default()
}

/// A picture or another resource of a ZIM.
pub fn zim_lookup(path: &Path, name: &str) -> Option<Vec<u8>> {
    let name = name.replace('\\', "/");
    let f = shared(path).ok()?;
    for (ns, p) in [
        (f.pages, name.as_str()),
        ('I', name.strip_prefix("I/").unwrap_or(&name)),
        ('-', name.strip_prefix("-/").unwrap_or(&name)),
    ] {
        if let Some(i) = f.find(ns, p).ok()? {
            return f.content(i).ok().map(|c| c.1);
        }
    }
    None
}

/// The titles of a ZIM; an article is read when asked for.
pub struct ZimDictionary {
    path: PathBuf,
    meta: DictionaryMetadata,
    words: WordTable,
    refs: Vec<u32>,
    syn: Vec<(String, String)>,
    loaded: bool,
}

impl ZimDictionary {
    /// The ZIM at `path`, not read yet.
    pub fn new(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        Self {
            meta: DictionaryMetadata {
                name: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                file_path: path.clone(),
                format: "zim".into(),
                ..Default::default()
            },
            path,
            words: WordTable::new(),
            refs: Vec::new(),
            syn: Vec::new(),
            loaded: false,
        }
    }
}

impl Dictionary for ZimDictionary {
    fn load(&mut self) -> Result<(), DictzError> {
        if self.loaded {
            return Ok(());
        }
        let f = ZimFile::open(&self.path)?;
        let title = f.meta("Title")?;
        if !title.is_empty() {
            self.meta.name = title;
        }
        self.meta.description = f
            .meta("Description")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        self.meta.author = f.meta("Creator")?;
        let lang = f.meta("Language")?;
        let lang = py_strip(lang.split(',').next().unwrap_or("")).to_string();
        self.meta.source_language = lang.clone();
        self.meta.target_language = lang;
        let html: Vec<bool> = f.types.iter().map(|t| t.starts_with("text/html")).collect();
        let mut names: HashMap<u32, String> = HashMap::new();
        let mut away: Vec<(String, u32)> = Vec::new();
        for i in 0..f.count {
            let e = f.entry(i)?;
            let title = py_strip(&e.title);
            if e.ns != f.pages || title.is_empty() {
                continue;
            }
            if e.kind == REDIRECT {
                away.push((title.to_string(), e.to.0));
            } else if html.get(e.kind as usize) == Some(&true) {
                names.insert(i, title.to_string());
                if self.words.insert(title).is_some() {
                    self.refs.push(i);
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        let mut pairs = Vec::new();
        for (title, to) in away {
            if seen.insert(title.clone()) && !self.words.contains(&title) {
                if let Some(t) = names.get(&to) {
                    pairs.push((title, t.clone()));
                }
            }
        }
        self.syn = sort_synonyms(pairs);
        self.words.finish();
        self.meta.word_count = self.words.len();
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn metadata(&self) -> &DictionaryMetadata {
        &self.meta
    }

    fn metadata_mut(&mut self) -> &mut DictionaryMetadata {
        &mut self.meta
    }

    fn words(&self) -> &WordTable {
        &self.words
    }

    fn definition(&self, headword: &str) -> Option<String> {
        Some(zim_article(&self.path, &self.reference(headword)?))
    }

    fn reference(&self, headword: &str) -> Option<String> {
        self.refs
            .get(self.words.slot(headword)?)
            .map(|i| i.to_string())
    }

    fn synonyms(&self) -> Vec<(String, String)> {
        self.syn.clone()
    }

    fn close(&mut self) {
        release(&self.path);
        self.words.clear();
        self.refs.clear();
        self.syn.clear();
        self.loaded = false;
    }
}
