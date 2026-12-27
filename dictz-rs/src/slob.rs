//! Slob (Aard 2, `.slob`) dictionaries (0.4.3, formats I c). Same rules and
//! output as `dictz/parsers/slob.py`: HTML and plain-text items are the
//! articles, links to other articles become `bword://` links, pictures are
//! found by [`slob_lookup`]. `tests/data/parity/slob_golden.json` compares
//! the two.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use regex::{Captures, Regex};

use crate::simple::Parsed;
use crate::text::py_strip;
use crate::DictzError;

const MAGIC: &[u8] = b"!-1SLOB\x1f";

fn bad(e: impl std::fmt::Display) -> DictzError {
    DictzError::Malformed(format!("broken slob: {e}"))
}

struct Reader(BufReader<File>);

impl Reader {
    fn bytes(&mut self, n: usize) -> Result<Vec<u8>, DictzError> {
        let mut out = Vec::new();
        (&mut self.0)
            .take(n as u64)
            .read_to_end(&mut out)
            .map_err(bad)?;
        if out.len() < n {
            return Err(bad("the file ends early"));
        }
        Ok(out)
    }
    fn num(&mut self, n: usize) -> Result<u64, DictzError> {
        Ok(self
            .bytes(n)?
            .iter()
            .fold(0, |a, b| (a << 8) | u64::from(*b)))
    }
    fn text(&mut self, size: usize) -> Result<String, DictzError> {
        let n = self.num(size)? as usize;
        let mut raw = self.bytes(n)?;
        if n == (1 << (8 * size)) - 1 {
            // an editable value, padded with zeros
            raw.truncate(raw.iter().position(|b| *b == 0).unwrap_or(raw.len()));
        }
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }
}

/// The items of a bin: (content type, bytes).
type Bin = Vec<(u8, Vec<u8>)>;

/// The references of a slob and its items on demand.
pub struct SlobFile {
    path: PathBuf,
    compression: String,
    tags: HashMap<String, String>,
    types: Vec<String>,
    /// (key, bin, item)
    refs: Vec<(String, u32, u16)>,
    bins: Vec<u64>,
    last: Mutex<Option<(u32, Arc<Bin>)>>,
}

fn unpack(compression: &str, data: Vec<u8>) -> Result<Vec<u8>, DictzError> {
    let mut out = Vec::new();
    match compression {
        "" => return Ok(data),
        "zlib" => {
            flate2::read::ZlibDecoder::new(&data[..])
                .read_to_end(&mut out)
                .map_err(bad)?;
        }
        #[cfg(feature = "center")]
        "bz2" => {
            bzip2::read::BzDecoder::new(&data[..])
                .read_to_end(&mut out)
                .map_err(bad)?;
        }
        #[cfg(feature = "center")]
        "lzma2" => {
            lzma_rs::lzma2_decompress(&mut &data[..], &mut out)
                .map_err(|e| bad(format!("{e:?}")))?;
        }
        c => return Err(bad(format!("unknown compression {c}"))),
    }
    Ok(out)
}

impl SlobFile {
    /// Read the header and the references.
    pub fn open(path: &Path) -> Result<Self, DictzError> {
        let file =
            File::open(path).map_err(|_| DictzError::NotFound(path.display().to_string()))?;
        let mut r = Reader(BufReader::with_capacity(1 << 16, file));
        if r.bytes(8)? != MAGIC {
            return Err(bad("not a slob file"));
        }
        r.bytes(16)?;
        r.text(1)?; // the encoding: always UTF-8 in practice
        let compression = r.text(1)?;
        let mut tags = HashMap::new();
        for _ in 0..r.num(1)? {
            let key = r.text(1)?;
            tags.insert(key, r.text(1)?);
        }
        let types = (0..r.num(1)?)
            .map(|_| r.text(2))
            .collect::<Result<Vec<_>, _>>()?;
        r.num(4)?;
        let store = r.num(8)?;
        r.num(8)?;
        let count = r.num(4)?;
        r.0.seek_relative(8 * count as i64).map_err(bad)?;
        let mut refs = Vec::new();
        for _ in 0..count {
            let key = r.text(2)?;
            let bin = r.num(4)? as u32;
            let item = r.num(2)? as u16;
            r.text(1)?;
            refs.push((key, bin, item));
        }
        r.0.seek(SeekFrom::Start(store)).map_err(bad)?;
        let n = r.num(4)?;
        let at = store + 4 + 8 * n;
        let bins = (0..n)
            .map(|_| r.num(8).map(|p| at + p))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            path: path.to_path_buf(),
            compression,
            tags,
            types,
            refs,
            bins,
            last: Mutex::new(None),
        })
    }

    fn bin(&self, i: u32) -> Result<Arc<Bin>, DictzError> {
        if let Some((k, b)) = &*self.last.lock().map_err(bad)? {
            if *k == i {
                return Ok(b.clone());
            }
        }
        let at = *self
            .bins
            .get(i as usize)
            .ok_or_else(|| bad("no such bin"))?;
        let mut r = Reader(BufReader::new(File::open(&self.path).map_err(bad)?));
        r.0.seek(SeekFrom::Start(at)).map_err(bad)?;
        let n = r.num(4)? as usize;
        let kinds = r.bytes(n)?;
        let size = r.num(4)? as usize;
        let data = unpack(&self.compression, r.bytes(size)?)?;
        let num = |at: usize| -> Result<usize, DictzError> {
            data.get(at..at + 4)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
                .ok_or_else(|| bad("short bin"))
        };
        let mut out = Vec::with_capacity(n);
        for (k, kind) in kinds.iter().enumerate() {
            let at = 4 * n + num(4 * k)?;
            let size = num(at)?;
            let end = (at + 4).saturating_add(size).min(data.len());
            let item = data.get(at + 4..end).ok_or_else(|| bad("short bin"))?;
            out.push((*kind, item.to_vec()));
        }
        let out = Arc::new(out);
        *self.last.lock().map_err(bad)? = Some((i, out.clone()));
        Ok(out)
    }
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A slob's page as an article: links to its words and its pictures.
pub fn article_html(text: &str) -> String {
    static DROP: OnceLock<Regex> = OnceLock::new();
    static REF: OnceLock<Regex> = OnceLock::new();
    static KEEP: OnceLock<Regex> = OnceLock::new();
    let rx = |c: &'static OnceLock<Regex>, p: &str| {
        c.get_or_init(|| Regex::new(p).expect("a fixed pattern"))
    };
    let drop = rx(
        &DROP,
        r"(?is)<!doctype[^>]*>|<\?xml[^>]*>|</?(?:html|body)\b[^>]*>|<head\b.*?</head\s*>|<script\b.*?</script\b[^>]*>|<(?:link|meta)\b[^>]*>",
    );
    let link = rx(&REF, r#"(?is)(<[^<>]*?\s)(href|src)=("([^"]*)"|'([^']*)')"#);
    let keep = rx(&KEEP, r"^(?:[a-zA-Z][\w+.-]*:|#|//|$)");
    let text = drop.replace_all(text, "");
    let out = link.replace_all(&text, |c: &Captures| {
        let to = c.get(4).or(c.get(5)).map_or("", |m| m.as_str());
        if keep.is_match(to) {
            return c[0].to_string();
        }
        let name = unquote(&to.replace("&amp;", "&"));
        let name = name.strip_prefix("~/").unwrap_or(&name);
        let mut name = name
            .strip_prefix("./")
            .unwrap_or(name)
            .replace('"', "&quot;");
        if c[2].eq_ignore_ascii_case("href") {
            name = format!("bword://{}", name.split('#').next().unwrap_or(""));
        }
        format!("{}{}=\"{}\"", &c[1], &c[2], name)
    });
    py_strip(&out).to_string()
}

/// The articles of a slob.
pub fn read_slob(path: &Path) -> Result<Parsed, DictzError> {
    let s = SlobFile::open(path)?;
    let mut order: Vec<&str> = Vec::new();
    let mut places: HashMap<&str, Vec<(u32, u16)>> = HashMap::new();
    let mut bins: BTreeMap<u32, BTreeSet<u16>> = BTreeMap::new();
    for (key, b, i) in &s.refs {
        let key = py_strip(key);
        places
            .entry(key)
            .or_insert_with(|| {
                order.push(key);
                Vec::new()
            })
            .push((*b, *i));
        bins.entry(*b).or_default().insert(*i);
    }
    let mut texts: HashMap<(u32, u16), String> = HashMap::new();
    for (b, items) in bins {
        let bin = s.bin(b)?;
        for i in items {
            let (kind, data) = bin.get(i as usize).ok_or_else(|| bad("no such item"))?;
            let kind = s
                .types
                .get(*kind as usize)
                .map(|t| t.to_lowercase())
                .unwrap_or_default();
            let text = String::from_utf8_lossy(data);
            if kind.starts_with("text/html") {
                texts.insert((b, i), article_html(&text));
            } else if kind.starts_with("text/plain") {
                texts.insert((b, i), py_strip(&text).to_string());
            }
        }
    }
    let tag = |k: &str| {
        s.tags
            .get(k)
            .map(|t| py_strip(t).to_string())
            .unwrap_or_default()
    };
    let mut p = Parsed {
        name: tag("label"),
        description: tag("source"),
        ..Default::default()
    };
    for word in order {
        let mut found: Vec<&str> = Vec::new();
        for at in &places[word] {
            if let Some(t) = texts.get(at) {
                if !t.is_empty() && !found.contains(&t.as_str()) {
                    found.push(t);
                }
            }
        }
        if !word.is_empty() && !found.is_empty() {
            p.entries.push((word.to_string(), found.join("<hr>")));
        }
    }
    Ok(p)
}

/// A picture or another resource of a slob.
pub fn slob_lookup(path: &Path, name: &str) -> Option<Vec<u8>> {
    type Cached = (SlobFile, HashMap<String, (u32, u16)>);
    static OPEN: Mutex<Option<HashMap<PathBuf, Arc<Cached>>>> = Mutex::new(None);
    let entry = {
        let mut g = OPEN.lock().ok()?;
        let map = g.get_or_insert_with(HashMap::new);
        match map.get(path) {
            Some(e) => e.clone(),
            None => {
                let f = SlobFile::open(path).ok()?;
                let mut index = HashMap::new();
                for (key, b, i) in &f.refs {
                    index
                        .entry(key.strip_prefix("~/").unwrap_or(key).to_lowercase())
                        .or_insert((*b, *i));
                }
                let e = Arc::new((f, index));
                map.insert(path.to_path_buf(), e.clone());
                e
            }
        }
    };
    let want = name.replace('\\', "/");
    let want = want.strip_prefix("~/").unwrap_or(&want).to_lowercase();
    let (b, i) = *entry.1.get(&want)?;
    entry.0.bin(b).ok()?.get(i as usize).map(|x| x.1.clone())
}
