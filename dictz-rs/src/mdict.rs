//! MDict `.mdx` dictionaries and `.mdd` resource files (0.3.5, formats I b).
//! The same reader as `dictz/parsers/mdict.py` (see there for the layout);
//! `tests/parity.rs` compares both with `tests/data/parity/mdict_golden.json`.
//!
//! Only the keys are read when the dictionary opens; a record block is
//! decompressed when an article in it is shown (the last one is kept).
//! `@@@LINK=word` shows that word's article; the same headword more than once
//! gives one article with `<hr>` between. Record encryption
//! are not supported and say so.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::wordtable::WordTable;
use crate::{Dictionary, DictionaryMetadata, DictzError};

const R: [usize; 64] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5,
    2, 14, 11, 8, 3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4,
    13, 3, 7, 15, 14, 5, 6, 2,
];
const RP: [usize; 64] = [
    5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12,
    4, 9, 1, 2, 15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5,
    12, 2, 13, 9, 7, 10, 14,
];
const S: [u32; 64] = [
    11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15,
    9, 11, 7, 13, 12, 11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14,
    15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12,
];
const SP: [u32; 64] = [
    8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12,
    7, 6, 15, 13, 11, 9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14,
    6, 14, 6, 9, 12, 9, 12, 5, 15, 8,
];

fn f(j: usize, x: u32, y: u32, z: u32) -> u32 {
    match j {
        0..=15 => x ^ y ^ z,
        16..=31 => (x & y) | (z & !x),
        32..=47 => (x | !y) ^ z,
        _ => (x & z) | (y & !z),
    }
}

/// RIPEMD-128 (MDict derives its key-table key with it).
pub fn ripemd128(message: &[u8]) -> [u8; 16] {
    const K: [u32; 4] = [0x0000_0000, 0x5A82_7999, 0x6ED9_EBA1, 0x8F1B_BCDC];
    const KP: [u32; 4] = [0x50A2_8BE6, 0x5C4D_D124, 0x6D70_3EF3, 0x0000_0000];
    let mut h: [u32; 4] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let mut msg = message.to_vec();
    let pad = 64 - ((message.len() as i64 - 56).rem_euclid(64)) as usize;
    msg.push(0x80);
    msg.extend(std::iter::repeat_n(0u8, pad - 1));
    msg.extend_from_slice(&((message.len() as u64) * 8).to_le_bytes());
    for chunk in msg.chunks(64) {
        let x: Vec<u32> = chunk
            .chunks(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        let (mut ap, mut bp, mut cp, mut dp) = (h[0], h[1], h[2], h[3]);
        for j in 0..64 {
            let t = a
                .wrapping_add(f(j, b, c, d))
                .wrapping_add(x[R[j]])
                .wrapping_add(K[j / 16])
                .rotate_left(S[j]);
            (a, d, c, b) = (d, c, b, t);
            let t = ap
                .wrapping_add(f(63 - j, bp, cp, dp))
                .wrapping_add(x[RP[j]])
                .wrapping_add(KP[j / 16])
                .rotate_left(SP[j]);
            (ap, dp, cp, bp) = (dp, cp, bp, t);
        }
        let t = h[1].wrapping_add(c).wrapping_add(dp);
        h[1] = h[2].wrapping_add(d).wrapping_add(ap);
        h[2] = h[3].wrapping_add(a).wrapping_add(bp);
        h[3] = h[0].wrapping_add(b).wrapping_add(cp);
        h[0] = t;
    }
    let mut out = [0u8; 16];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

fn bad(s: impl Into<String>) -> DictzError {
    DictzError::Malformed(s.into())
}

/// Unpack an LZO1X block (type 1 of older MDicts; 0.4.3). `None` = broken.
pub fn lzo1x(data: &[u8]) -> Option<Vec<u8>> {
    struct In<'a>(&'a [u8], usize);
    impl In<'_> {
        fn byte(&mut self) -> Option<usize> {
            self.1 += 1;
            self.0.get(self.1 - 1).map(|b| *b as usize)
        }
        /// A length continued in the next bytes (0 = 255 more).
        fn longer(&mut self, low: usize) -> Option<usize> {
            let mut n = 0;
            loop {
                match self.byte()? {
                    0 => n += 255,
                    b => return Some(n + low + b),
                }
            }
        }
        fn literal(&mut self, n: usize, out: &mut Vec<u8>) -> Option<()> {
            out.extend_from_slice(self.0.get(self.1..self.1 + n)?);
            self.1 += n;
            Some(())
        }
    }
    let mut input = In(data, 0);
    let mut out = Vec::new();
    // literals copied just before: 0 … 3, or 4 = a run
    let mut state = 0;
    if *data.first()? > 17 {
        let n = input.byte()? - 17;
        input.literal(n, &mut out)?;
        state = n.min(4);
    }
    loop {
        let t = input.byte()?;
        let (mut back, n);
        if t < 16 {
            if state == 0 {
                let run = if t == 0 { input.longer(15)? } else { t };
                input.literal(run + 3, &mut out)?;
                state = 4;
                continue;
            }
            back = 1 + (t >> 2) + (input.byte()? << 2);
            n = if state == 4 {
                back += 0x800;
                3
            } else {
                2
            };
            state = t & 3;
        } else if t >= 64 {
            back = 1 + ((t >> 2) & 7) + (input.byte()? << 3);
            n = (t >> 5) + 1;
            state = t & 3;
        } else {
            let mask = if t >= 32 { 31 } else { 7 };
            let len = match t & mask {
                0 => input.longer(mask)?,
                l => l,
            };
            n = len + 2;
            back = if t >= 32 { 1 } else { (t & 8) << 11 };
            let low = input.byte()? | (input.byte()? << 8);
            back += low >> 2;
            state = low & 3;
            if t < 32 {
                if back == 0 {
                    return Some(out);
                }
                back += 0x4000;
            }
        }
        let from = out.len().checked_sub(back)?;
        for i in 0..n {
            out.push(out[from + i]); // may overlap what it writes
        }
        input.literal(state, &mut out)?;
    }
}

/// One stored / LZO / zlib block (4-byte type, 4-byte checksum, data).
fn block(data: &[u8]) -> Result<Vec<u8>, DictzError> {
    if data.len() < 8 {
        return Err(bad("short MDict block"));
    }
    match u32::from_le_bytes([data[0], data[1], data[2], data[3]]) {
        0 => Ok(data[8..].to_vec()),
        2 => {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(&data[8..])
                .read_to_end(&mut out)
                .map_err(|e| bad(format!("MDict zlib: {e}")))?;
            Ok(out)
        }
        1 => lzo1x(&data[8..]).ok_or_else(|| bad("broken LZO block")),
        k => Err(bad(format!("unknown MDict block type {k}"))),
    }
}

/// Undo `Encrypted` bit 2 on the key-block table.
fn unscramble(info: &[u8]) -> Vec<u8> {
    if info.len() < 8 {
        return info.to_vec();
    }
    let mut seed = info[4..8].to_vec();
    seed.extend_from_slice(&0x3695u32.to_le_bytes());
    let key = ripemd128(&seed);
    let mut out = info[..8].to_vec();
    let mut prev: u8 = 0x36;
    for (i, &b) in info[8..].iter().enumerate() {
        let t = b.rotate_left(4);
        out.push(t ^ prev ^ (i as u8) ^ key[i % key.len()]);
        prev = b;
    }
    out
}

fn decode_html_entities(s: &str) -> String {
    crate::html::decode_entities(s)
}

fn header(raw: &[u8]) -> HashMap<String, String> {
    let u: Vec<u16> = raw
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let text = String::from_utf16_lossy(&u);
    let text = text.trim_end_matches('\0');
    let mut out = HashMap::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        // a run of word characters followed by ="…"
        if b[i].is_ascii_alphanumeric() || b[i] == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            if text[i..].starts_with("=\"") {
                let vs = i + 2;
                if let Some(e) = text[vs..].find('"') {
                    out.insert(
                        text[start..i].to_string(),
                        decode_html_entities(&text[vs..vs + e]),
                    );
                    i = vs + e + 1;
                    continue;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Codec {
    Utf8,
    Utf16,
    Gb18030,
    Big5,
}

fn codec(name: &str, is_mdd: bool) -> Codec {
    if is_mdd {
        return Codec::Utf16;
    }
    let n = name.trim().to_uppercase();
    match n.as_str() {
        "" | "UTF8" | "UTF-8" => Codec::Utf8,
        "GBK" | "GB2312" | "GB18030" => Codec::Gb18030,
        "BIG5" => Codec::Big5,
        _ if n.starts_with("UTF-16") || n == "UTF16" => Codec::Utf16,
        _ => Codec::Utf8,
    }
}

fn decode(c: Codec, b: &[u8]) -> String {
    match c {
        Codec::Utf16 => {
            let u: Vec<u16> = b
                .chunks(2)
                .filter(|x| x.len() == 2)
                .map(|x| u16::from_le_bytes([x[0], x[1]]))
                .collect();
            String::from_utf16_lossy(&u)
        }
        // GBK / Big5 dictionaries are rare; shown as far as they are UTF-8
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// The keys of an .mdx / .mdd and its records on demand.
pub struct MdictFile {
    path: PathBuf,
    /// Header attributes (Title, Description, Encoding …).
    pub info: HashMap<String, String>,
    version: f64,
    codec: Codec,
    /// (record offset, key) in file order.
    pub keys: Vec<(u64, String)>,
    blocks: Vec<(u64, u64, u64, u64)>,
    total: u64,
    next: HashMap<u64, u64>,
    cache: Mutex<Option<(usize, Vec<u8>)>>,
}

impl MdictFile {
    /// Open and read the keys.
    pub fn open(path: &Path) -> Result<Self, DictzError> {
        let is_mdd = path
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("mdd"));
        let mut fh = std::fs::File::open(path).map_err(DictzError::Io)?;
        let mut n4 = [0u8; 4];
        fh.read_exact(&mut n4).map_err(DictzError::Io)?;
        let n = u32::from_be_bytes(n4) as usize;
        let raw = Self::read_n(&mut fh, n)?;
        let info = header(&raw);
        fh.read_exact(&mut n4).map_err(DictzError::Io)?;
        let version: f64 = info
            .get("GeneratedByEngineVersion")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(2.0);
        let enc = info.get("Encrypted").cloned().unwrap_or_default();
        let encrypted: u32 = if enc.eq_ignore_ascii_case("yes") {
            1
        } else {
            enc.trim().parse().unwrap_or(0)
        };
        let codec = codec(
            info.get("Encoding").map(String::as_str).unwrap_or(""),
            is_mdd,
        );
        let mut me = Self {
            path: path.to_path_buf(),
            info,
            version,
            codec,
            keys: Vec::new(),
            blocks: Vec::new(),
            total: 0,
            next: HashMap::new(),
            cache: Mutex::new(None),
        };
        me.keys = me.read_keys(&mut fh, encrypted)?;
        me.read_record_table(&mut fh)?;
        Ok(me)
    }

    fn width(&self) -> usize {
        if self.version >= 2.0 {
            8
        } else {
            4
        }
    }

    fn num(&self, b: &[u8], at: usize) -> u64 {
        let w = self.width();
        b.get(at..at + w)
            .map(|s| s.iter().fold(0u64, |n, &x| (n << 8) | x as u64))
            .unwrap_or(0)
    }

    fn read_n(fh: &mut std::fs::File, n: usize) -> Result<Vec<u8>, DictzError> {
        // a damaged file may ask for more than it has: never allocate `n` first
        let mut v = Vec::new();
        fh.take(n as u64)
            .read_to_end(&mut v)
            .map_err(DictzError::Io)?;
        if v.len() < n {
            return Err(DictzError::Malformed("the MDict file ends early".into()));
        }
        Ok(v)
    }

    fn read_keys(
        &self,
        fh: &mut std::fs::File,
        encrypted: u32,
    ) -> Result<Vec<(u64, String)>, DictzError> {
        let v2 = self.version >= 2.0;
        let w = self.width();
        let head = Self::read_n(fh, if v2 { 5 * w } else { 4 * w })?;
        let (nblocks, info_size, kb_size) = if v2 {
            Self::read_n(fh, 4)?;
            (
                self.num(&head, 0),
                self.num(&head, 3 * w),
                self.num(&head, 4 * w),
            )
        } else {
            (
                self.num(&head, 0),
                self.num(&head, 2 * w),
                self.num(&head, 3 * w),
            )
        };
        let mut info = Self::read_n(fh, info_size as usize)?;
        if v2 {
            if encrypted & 2 != 0 {
                info = unscramble(&info);
            }
            info = block(&info)?;
        }
        let wide = self.codec == Codec::Utf16;
        let cw = if wide { 2 } else { 1 };
        let mut sizes = Vec::new();
        let mut i = 0usize;
        for _ in 0..nblocks {
            if i >= info.len() {
                break;
            }
            i += w;
            for _ in 0..2 {
                if v2 {
                    let n = info
                        .get(i..i + 2)
                        .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
                        .unwrap_or(0);
                    i += 2 + (n + 1) * cw;
                } else {
                    let n = *info.get(i).unwrap_or(&0) as usize;
                    i += 1 + n * cw;
                }
            }
            sizes.push(self.num(&info, i));
            i += 2 * w;
        }
        let blocks = Self::read_n(fh, kb_size as usize)?;
        let mut keys = Vec::new();
        let mut pos = 0usize;
        for comp in sizes {
            let end = pos.saturating_add(comp as usize).min(blocks.len());
            let raw = block(&blocks[pos..end])?;
            pos = end;
            let mut j = 0usize;
            while j < raw.len() {
                let off = self.num(&raw, j);
                j += w;
                let text;
                if wide {
                    let mut e = j;
                    while e + 1 < raw.len() && raw[e..e + 2] != [0, 0] {
                        e += 2;
                    }
                    text = decode(Codec::Utf16, &raw[j.min(e)..e]);
                    j = e + 2;
                } else {
                    let e = raw[j.min(raw.len())..]
                        .iter()
                        .position(|&b| b == 0)
                        .map(|p| j + p)
                        .unwrap_or(raw.len());
                    text = decode(self.codec, &raw[j.min(e)..e]);
                    j = e + 1;
                }
                keys.push((off, text));
            }
        }
        Ok(keys)
    }

    fn read_record_table(&mut self, fh: &mut std::fs::File) -> Result<(), DictzError> {
        let w = self.width();
        let head = Self::read_n(fh, 4 * w)?;
        let nblocks = self.num(&head, 0);
        let info_size = self.num(&head, 2 * w);
        let info = Self::read_n(fh, info_size as usize)?;
        let mut file_at = fh.stream_position().map_err(DictzError::Io)?;
        let mut dec_at = 0u64;
        for b in 0..(nblocks as usize).min(info.len() / (2 * w)) {
            let comp = self.num(&info, b * 2 * w);
            let dec = self.num(&info, b * 2 * w + w);
            self.blocks.push((file_at, comp, dec_at, dec));
            file_at = file_at.saturating_add(comp);
            dec_at = dec_at.saturating_add(dec);
        }
        self.total = dec_at;
        let mut ends: Vec<u64> = self.keys.iter().map(|k| k.0).collect();
        ends.push(self.total);
        ends.sort_unstable();
        ends.dedup();
        self.next = ends.windows(2).map(|p| (p[0], p[1])).collect();
        Ok(())
    }

    /// The record that starts at `offset` (in the decompressed stream).
    pub fn record(&self, offset: u64) -> Vec<u8> {
        let end = self.next.get(&offset).copied().unwrap_or(self.total);
        let mut out = Vec::new();
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        for (k, &(file_at, comp, start, size)) in self.blocks.iter().enumerate() {
            if start.saturating_add(size) <= offset || start >= end {
                continue;
            }
            let hit = matches!(cache.as_ref(), Some((c, _)) if *c == k);
            if !hit {
                let data = std::fs::File::open(&self.path)
                    .and_then(|mut fh| {
                        fh.seek(SeekFrom::Start(file_at))?;
                        let mut v = Vec::new();
                        fh.take(comp).read_to_end(&mut v)?;
                        Ok(v)
                    })
                    .ok()
                    .and_then(|v| block(&v).ok())
                    .unwrap_or_default();
                *cache = Some((k, data));
            }
            if let Some((_, data)) = cache.as_ref() {
                let a = (offset.saturating_sub(start) as usize).min(data.len());
                let b = ((end - start) as usize).min(data.len());
                out.extend_from_slice(&data[a..b.max(a)]);
            }
        }
        out
    }

    /// The record as text (NULs and outer whitespace off).
    pub fn text(&self, offset: u64) -> String {
        let t = decode(self.codec, &self.record(offset));
        crate::text::py_strip(t.trim_end_matches('\0')).to_string()
    }
}

/// An .mdx dictionary; its .mdd (same name) gives pictures, sounds and CSS.
pub struct MdictDictionary {
    path: PathBuf,
    meta: DictionaryMetadata,
    words: WordTable,
    offsets: Vec<Vec<u64>>,
    mdx: Option<MdictFile>,
    loaded: bool,
}

impl MdictDictionary {
    /// Prepare to read `path`.
    pub fn new(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let meta = DictionaryMetadata {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            file_path: path.clone(),
            format: "mdict".into(),
            ..Default::default()
        };
        Self {
            path,
            meta,
            words: WordTable::new(),
            offsets: Vec::new(),
            mdx: None,
            loaded: false,
        }
    }

    fn article(&self, word: &str, depth: u8) -> Option<String> {
        let slot = self.words.slot(word)?;
        let mdx = self.mdx.as_ref()?;
        let mut parts = Vec::new();
        for &off in &self.offsets[slot] {
            let mut t = mdx.text(off);
            if let Some(target) = t.strip_prefix("@@@LINK=").filter(|_| depth < 5) {
                let target = crate::text::py_strip(target).to_string();
                {
                    t = match self.words.slot(&target) {
                        Some(_) => self.article(&target, depth + 1).unwrap_or(target),
                        None => target,
                    };
                }
            }
            parts.push(t);
        }
        Some(parts.join("<hr>"))
    }
}

impl Dictionary for MdictDictionary {
    fn load(&mut self) -> Result<(), DictzError> {
        if self.loaded {
            return Ok(());
        }
        if !self.path.exists() {
            return Err(DictzError::NotFound(self.path.display().to_string()));
        }
        let mdx = MdictFile::open(&self.path)?;
        let title = mdx
            .info
            .get("Title")
            .map(|t| t.trim().to_string())
            .unwrap_or_default();
        if !title.is_empty()
            && !matches!(
                title.to_lowercase().as_str(),
                "title (no html code allowed)" | "title"
            )
        {
            self.meta.name = title;
        }
        let desc = mdx.info.get("Description").cloned().unwrap_or_default();
        let mut plain = String::new();
        let mut in_tag = false;
        for c in desc.chars() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => in_tag = false,
                _ if !in_tag => plain.push(c),
                _ => {}
            }
        }
        self.meta.description = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        for (off, key) in &mdx.keys {
            let word = crate::text::py_strip(key);
            if word.is_empty() {
                continue;
            }
            match self.words.insert(word) {
                Some(slot) => {
                    debug_assert_eq!(slot, self.offsets.len());
                    self.offsets.push(vec![*off]);
                }
                None => {
                    if let Some(slot) = self.words.slot(word) {
                        self.offsets[slot].push(*off);
                    }
                }
            }
        }
        self.words.finish();
        self.meta.word_count = self.words.len();
        self.mdx = Some(mdx);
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
        self.article(headword, 0)
    }

    fn close(&mut self) {
        self.words.clear();
        self.offsets.clear();
        self.mdx = None;
        self.loaded = false;
    }
}

/// A resource file of an .mdd ("apple.png", "\\img\\a.png" …) or `None`.
pub fn mdd_lookup(mdd: &Path, name: &str) -> Option<Vec<u8>> {
    type Cached = (MdictFile, HashMap<String, u64>);
    static MDDS: Mutex<Option<HashMap<PathBuf, std::sync::Arc<Cached>>>> = Mutex::new(None);
    let entry = {
        let mut g = MDDS.lock().ok()?;
        let map = g.get_or_insert_with(HashMap::new);
        match map.get(mdd) {
            Some(e) => e.clone(),
            None => {
                let f = MdictFile::open(mdd).ok()?;
                let idx = f.keys.iter().map(|(o, k)| (k.to_lowercase(), *o)).collect();
                let e = std::sync::Arc::new((f, idx));
                map.insert(mdd.to_path_buf(), e.clone());
                e
            }
        }
    };
    let want = format!("\\{}", name.replace('/', "\\").trim_start_matches('\\')).to_lowercase();
    entry.1.get(&want).map(|off| entry.0.record(*off))
}

#[cfg(test)]
mod tests {
    #[test]
    fn ripemd128_known_value() {
        let d = super::ripemd128(b"The quick brown fox jumps over the lazy dog");
        let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "3fa9b57f053c053fbe2735b2380db596");
        let e: String = super::ripemd128(b"")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(e, "cdf26213a150dc3ecb610f18f6b38b46");
    }
}
