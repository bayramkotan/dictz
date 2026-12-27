//! Pictures and sounds referenced by dictionary articles.
//!
//! Lookup order (same as the Python edition, `dictz/core/media.py`; the
//! same names GoldenDict tries):
//!
//! 1. folders `<name>.files/` for every base name of the file — for
//!    `En-Tr.dsl.dz`: `En-Tr.dsl.dz.files/`, `En-Tr.dsl.files/`,
//!    `En-Tr.files/` (a plain `.dsl` tries the same three) — then
//!    StarDict's `res/` next to the `.ifo`
//! 2. zips `<name>.files.zip` for the same base names
//! 3. the dictionary's own folder
//!
//! Folder and zip names match without regard to case. Inside each place the
//! exact name is tried first, then a case-insensitive match (zips: also by
//! base name, ignoring sub-folders). A zip's list of names is read once and
//! kept (big media zips hold 100 000+ files).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Extensions shown as pictures (compared in lower case; same list as
/// `IMAGE_EXTENSIONS` in Python).
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "gif", "tif", "tiff", "png", "bmp", "webp"];
/// Extensions played as sound (compared in lower case). Lingvo / GoldenDict
/// sound packs use `.wav` (often ADPCM), `.ogg`, `.spx` (Speex), `.opus` …;
/// what the built-in player cannot decode goes to an external player.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "wav", "mp3", "ogg", "oga", "opus", "spx", "flac", "m4a", "aac", "wma",
];

/// Kind of a media file, judged by its extension (case-insensitive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// A picture.
    Image,
    /// A sound.
    Audio,
    /// Anything else.
    Other,
}

/// Classify `name` by extension.
pub fn media_kind(name: &str) -> MediaKind {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        MediaKind::Image
    } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        MediaKind::Audio
    } else {
        MediaKind::Other
    }
}

struct ZipIndex {
    mtime: std::time::SystemTime,
    archive: zip::ZipArchive<std::fs::File>,
    lower: HashMap<String, String>, // lower-case name → name
    base: HashMap<String, String>,  // lower-case base name → name
}

impl std::fmt::Debug for ZipIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZipIndex({} names)", self.lower.len())
    }
}

/// Finds media files for one dictionary.
#[derive(Debug, Clone)]
pub struct MediaResolver {
    dirs: Vec<PathBuf>,
    zips: Vec<PathBuf>,
    /// An MDict's `.mdd` files (`X.mdd`, `X.1.mdd` …; 0.3.5).
    mdds: Vec<PathBuf>,
    /// A slob's own pictures (0.4.3).
    slob: Option<PathBuf>,
    /// A ZIM's own pictures.
    zim: Option<PathBuf>,
    index: Arc<Mutex<HashMap<PathBuf, ZipIndex>>>,
}

fn append(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// Reject absolute paths and `..` so a dictionary cannot read arbitrary files.
pub(crate) fn safe_relative(name: &str) -> Option<PathBuf> {
    let name = name.trim().trim_start_matches("./").replace('\\', "/");
    if name.is_empty() {
        return None;
    }
    let p = PathBuf::from(&name);
    if p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(p)
}

/// `X.dsl.dz` → `X.dsl.dz`, `X.dsl`, `X`; `X.dsl` → the same three;
/// `X.ifo` → `X.ifo`, `X`.
fn base_names(path: &Path) -> Vec<PathBuf> {
    let mut out = vec![path.to_path_buf()];
    let mut p = path.to_path_buf();
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dz")) {
        p = p.with_extension("");
        out.push(p.clone());
    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dsl")) {
        // GoldenDict tries X.dsl.dz.files(.zip) for a plain .dsl too
        out.insert(0, append(&p, ".dz"));
    }
    out.push(p.with_extension(""));
    out.dedup();
    out
}

/// `path` itself, or the entry of its folder with the same name in another
/// case (`X.DSL.FILES.ZIP`).
fn sibling(path: PathBuf, listing: &HashMap<String, PathBuf>) -> PathBuf {
    if path.exists() {
        return path;
    }
    let key = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    listing.get(&key).cloned().unwrap_or(path)
}

/// `x.mdd`, `x.1.mdd`, `x.2.mdd` … for the dictionary `x.mdx` (lower case).
fn is_mdd_of(name: &str, stem: &str) -> bool {
    let Some(mid) = name.strip_suffix(".mdd") else {
        return false;
    };
    mid == stem
        || mid
            .strip_prefix(stem)
            .and_then(|r| r.strip_prefix('.'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn push_unique(v: &mut Vec<PathBuf>, p: PathBuf) {
    if !v.contains(&p) {
        v.push(p);
    }
}

impl MediaResolver {
    /// Resolver for the dictionary file at `dict_path`.
    pub fn for_dictionary(dict_path: &Path) -> Self {
        let parent = dict_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let listing: HashMap<String, PathBuf> = std::fs::read_dir(&parent)
            .map(|rd| {
                rd.flatten()
                    .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
                    .collect()
            })
            .unwrap_or_default();
        let bases = base_names(dict_path);
        let mut dirs = Vec::new();
        for b in &bases {
            push_unique(&mut dirs, sibling(append(b, ".files"), &listing));
        }
        push_unique(&mut dirs, sibling(parent.join("res"), &listing));
        dirs.push(parent);
        let mut zips = Vec::new();
        for b in &bases {
            push_unique(&mut zips, sibling(append(b, ".files.zip"), &listing));
        }
        let mut mdds = Vec::new();
        if dict_path
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("mdx"))
        {
            let stem = dict_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let mut found: Vec<(String, PathBuf)> = listing
                .iter()
                .filter(|(n, _)| is_mdd_of(n, &stem))
                .map(|(n, p)| (n.clone(), p.clone()))
                .collect();
            found.sort();
            mdds = found.into_iter().map(|(_, p)| p).collect();
        }
        Self {
            dirs,
            zips,
            mdds,
            slob: dict_path
                .extension()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("slob"))
                .then(|| dict_path.to_path_buf()),
            zim: dict_path
                .extension()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("zim"))
                .then(|| dict_path.to_path_buf()),
            index: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Read a media file, or `None` when it cannot be found.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        if name.starts_with("https://") || name.starts_with("http://") {
            return remote_sound(name);
        }
        let rel = safe_relative(name)?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        // 1. folders (before zips, except the dictionary folder itself)
        let (own_dir, media_dirs) = self.dirs.split_last()?;
        for dir in media_dirs {
            if let Some(b) = read_from_dir(dir, &rel) {
                return Some(b);
            }
        }
        for z in &self.zips {
            if let Some(b) = self.read_from_zip(z, &rel_str) {
                return Some(b);
            }
        }
        if let Some(b) = self
            .zim
            .as_ref()
            .and_then(|z| crate::zim::zim_lookup(z, &rel_str))
        {
            return Some(b);
        }
        if let Some(s) = &self.slob {
            if let Some(b) = crate::slob::slob_lookup(s, &rel_str) {
                return Some(b);
            }
        }
        for m in &self.mdds {
            if let Some(b) = crate::mdict::mdd_lookup(m, &rel_str) {
                return Some(b);
            }
        }
        read_from_dir(own_dir, &rel)
    }

    /// Where [`MediaResolver::read`] looks, in order (for diagnostics).
    pub fn search_locations(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.dirs[..self.dirs.len() - 1].to_vec();
        v.extend(self.zips.iter().cloned());
        v.extend(self.dirs.last().cloned());
        v
    }

    fn read_from_zip(&self, zip_path: &Path, rel: &str) -> Option<Vec<u8>> {
        let mtime = std::fs::metadata(zip_path)
            .and_then(|m| m.modified())
            .ok()?;
        // the zip stays open with its list of names (opened once, not per picture)
        let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if !idx.get(zip_path).is_some_and(|e| e.mtime == mtime) {
            let file = std::fs::File::open(zip_path).ok()?;
            let archive = zip::ZipArchive::new(file).ok()?;
            let mut lower = HashMap::new();
            let mut base = HashMap::new();
            for n in archive.file_names().flatten() {
                let l = n.to_lowercase();
                let b = l.rsplit('/').next().unwrap_or(&l).to_string();
                base.entry(b).or_insert_with(|| n.to_string());
                lower.entry(l).or_insert_with(|| n.to_string());
            }
            idx.insert(
                zip_path.to_path_buf(),
                ZipIndex {
                    mtime,
                    archive,
                    lower,
                    base,
                },
            );
        }
        let z = idx.get_mut(zip_path)?;
        let pick = if z.archive.index_for_name(rel).is_some() {
            rel.to_string() // the exact name wins over another case
        } else {
            let want = rel.to_lowercase();
            let b = want.rsplit('/').next().unwrap_or(&want);
            z.lower.get(&want).or_else(|| z.base.get(b))?.clone()
        };
        let mut f = z.archive.by_name(&pick).ok()?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).ok()?;
        Some(buf)
    }
}

fn read_from_dir(dir: &Path, rel: &Path) -> Option<Vec<u8>> {
    if !dir.is_dir() {
        return None;
    }
    let exact = dir.join(rel);
    if exact.is_file() {
        return std::fs::read(exact).ok();
    }
    // case-insensitive match of the file name inside its folder
    let parent = exact.parent()?;
    let wanted = rel.file_name()?.to_string_lossy().to_lowercase();
    for entry in std::fs::read_dir(parent).ok()?.flatten() {
        if entry.file_name().to_string_lossy().to_lowercase() == wanted && entry.path().is_file() {
            return std::fs::read(entry.path()).ok();
        }
    }
    None
}

/// The biggest sound file [`remote_sound`] downloads.
#[cfg(feature = "center")]
const REMOTE_MAX: u64 = 10 << 20;

/// A sound a dictionary links to on the web (`sound://https://…`, as the
/// Wiktionary dictionaries of the dictz catalog do: the pronunciations of
/// Wikimedia Commons). Only `https` and sound files; downloaded once into
/// the temporary folder (`dictz-sounds`), then played from there.
pub fn remote_sound(url: &str) -> Option<Vec<u8>> {
    let url = url.trim();
    if !url.starts_with("https://") || media_kind(url) != MediaKind::Audio {
        return None;
    }
    let ext = Path::new(url)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // FNV-1a: a stable file name for the address
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let dir = std::env::temp_dir().join("dictz-sounds");
    let file = dir.join(format!("{h:016x}.{ext}"));
    if let Ok(b) = std::fs::read(&file) {
        if !b.is_empty() {
            return Some(b);
        }
    }
    let bytes = download(url)?;
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(&file, &bytes);
    }
    Some(bytes)
}

#[cfg(feature = "center")]
fn download(url: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let agent = crate::tls::agent_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(&crate::center::net::user_agent())
        .build();
    let r = agent.get(url).call().ok()?;
    let mut out = Vec::new();
    r.into_reader()
        .take(REMOTE_MAX + 1)
        .read_to_end(&mut out)
        .ok()?;
    (!out.is_empty() && out.len() as u64 <= REMOTE_MAX).then_some(out)
}

#[cfg(not(feature = "center"))]
fn download(_url: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn kinds() {
        assert_eq!(media_kind("a.PNG"), MediaKind::Image);
        assert_eq!(media_kind("x/y.wav"), MediaKind::Audio);
        assert_eq!(media_kind("z.txt"), MediaKind::Other);
    }

    #[test]
    fn resolves_dir_zip_and_rejects_escape() {
        let d = std::env::temp_dir().join(format!("dictz-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("En.dsl.files")).unwrap();
        std::fs::write(d.join("En.dsl.files").join("Pic.PNG"), b"png").unwrap();
        let zf = std::fs::File::create(d.join("En.dsl.files.zip")).unwrap();
        let mut zw = zip::ZipWriter::new(zf);
        zw.start_file("snd/hello.wav", zip::write::SimpleFileOptions::default())
            .unwrap();
        zw.write_all(b"wav").unwrap();
        zw.finish().unwrap();
        std::fs::write(d.join("secret.txt"), b"s").unwrap();

        let r = MediaResolver::for_dictionary(&d.join("En.dsl.dz"));
        assert_eq!(r.read("pic.png").as_deref(), Some(&b"png"[..]));
        assert_eq!(r.read("Hello.WAV").as_deref(), Some(&b"wav"[..]));
        assert_eq!(r.read("secret.txt").as_deref(), Some(&b"s"[..]));
        assert!(r.read("../etc/passwd").is_none());
        assert!(r.read("/etc/passwd").is_none());
        assert!(r.read("missing.png").is_none());
    }

    #[test]
    fn finds_goldendict_zip_names() {
        // X.dsl.dz with X.dsl.dz.files.zip (the usual GoldenDict packs, e.g. OALD8)
        for (i, zname) in [
            "OALD.dsl.dz.files.zip",
            "OALD.DSL.DZ.FILES.ZIP",
            "OALD.files.zip",
        ]
        .iter()
        .enumerate()
        {
            let d =
                std::env::temp_dir().join(format!("dictz-media-gd-{}-{}", std::process::id(), i));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("OALD.dsl.dz"), b"").unwrap();
            let zf = std::fs::File::create(d.join(zname)).unwrap();
            let mut zw = zip::ZipWriter::new(zf);
            zw.start_file(
                "z_house__gb_2.wav",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zw.write_all(b"wav").unwrap();
            zw.start_file(
                "pics/x_verb_forms_house.jpg",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zw.write_all(b"jpg").unwrap();
            zw.finish().unwrap();
            let r = MediaResolver::for_dictionary(&d.join("OALD.dsl.dz"));
            assert_eq!(
                r.read("z_house__gb_2.wav").as_deref(),
                Some(&b"wav"[..]),
                "{zname}"
            );
            assert_eq!(
                r.read("X_VERB_FORMS_HOUSE.JPG").as_deref(),
                Some(&b"jpg"[..])
            );
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
