//! The `.dict` / `.dict.dz` data of a StarDict dictionary, read article by
//! article instead of all at once (0.2.9): a plain `.dict` is read at the
//! article's offset; a dictzip `.dict.dz` (gzip with the `RA` chunk table,
//! what `dictzip` and dictz's own builds write) decompresses only the chunks
//! an article lies in. Any other gzip is read whole, as before.
//!
//! Same rules as `dictz/parsers/dictdata.py`.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use crate::{read_maybe_gzip, DictzError};

/// How many decompressed chunks are kept (a chunk is about 58 KB).
const CACHE: usize = 8;

/// Where an article's bytes come from.
pub enum DictData {
    /// Read whole (a gzip without a chunk table, or tests).
    Memory(Vec<u8>),
    /// A plain `.dict`, read at the offset.
    Plain {
        /// The open file.
        file: Mutex<File>,
        /// Its length.
        len: u64,
    },
    /// A dictzip `.dict.dz`.
    Dictzip(Mutex<Dz>),
}

/// The open dictzip file, its chunk table and the last chunks read.
pub struct Dz {
    file: File,
    chunk_len: usize,
    /// File offset of every chunk, plus the end of the last one.
    starts: Vec<u64>,
    cache: VecDeque<(usize, Vec<u8>)>,
}

impl DictData {
    /// Open the plain file when there is one, else the `.dz`.
    pub fn open(plain: &Path, dz: &Path) -> Result<Self, DictzError> {
        if plain.exists() {
            let file = File::open(plain)?;
            let len = file.metadata()?.len();
            return Ok(Self::Plain {
                file: Mutex::new(file),
                len,
            });
        }
        if !dz.exists() {
            return Err(DictzError::NotFound(format!(
                "Missing .dict or .dict.dz file near {}",
                plain.display()
            )));
        }
        let mut file = File::open(dz)?;
        match dictzip_table(&mut file) {
            Some((chunk_len, starts)) => Ok(Self::Dictzip(Mutex::new(Dz {
                file,
                chunk_len,
                starts,
                cache: VecDeque::new(),
            }))),
            None => Ok(Self::Memory(read_maybe_gzip(dz)?)),
        }
    }

    /// The bytes `offset .. offset + size` (shorter at the end of the data).
    pub fn read(&self, offset: usize, size: usize) -> Vec<u8> {
        match self {
            Self::Memory(v) => {
                let end = offset.saturating_add(size).min(v.len());
                v[offset.min(end)..end].to_vec()
            }
            Self::Plain { file, len } => {
                let end = (offset as u64).saturating_add(size as u64).min(*len);
                let start = (offset as u64).min(end);
                let mut buf = vec![0u8; (end - start) as usize];
                let Ok(mut f) = file.lock() else {
                    return Vec::new();
                };
                if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
                    return Vec::new();
                }
                buf
            }
            Self::Dictzip(dz) => dz
                .lock()
                .map(|mut d| d.read(offset, size))
                .unwrap_or_default(),
        }
    }
}

impl Dz {
    fn chunk(&mut self, i: usize) -> Option<Vec<u8>> {
        if let Some((_, c)) = self.cache.iter().find(|(n, _)| *n == i) {
            return Some(c.clone());
        }
        let (a, b) = (*self.starts.get(i)?, *self.starts.get(i + 1)?);
        let mut raw = vec![0u8; (b - a) as usize];
        self.file.seek(SeekFrom::Start(a)).ok()?;
        self.file.read_exact(&mut raw).ok()?;
        // a chunk ends with a full flush, not with the end of the stream
        let mut out = Vec::with_capacity(self.chunk_len + 64);
        let mut z = flate2::Decompress::new(false);
        z.decompress_vec(&raw, &mut out, flate2::FlushDecompress::Sync)
            .ok()?;
        if self.cache.len() >= CACHE {
            self.cache.pop_front();
        }
        self.cache.push_back((i, out.clone()));
        Some(out)
    }

    fn read(&mut self, offset: usize, size: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(size.min(1 << 20));
        let mut pos = offset;
        let end = offset.saturating_add(size);
        while pos < end {
            let i = pos / self.chunk_len;
            let Some(c) = self.chunk(i) else { break };
            let from = pos - i * self.chunk_len;
            if from >= c.len() {
                break;
            }
            let to = (end - i * self.chunk_len).min(c.len());
            out.extend_from_slice(&c[from..to]);
            pos = i * self.chunk_len + to;
        }
        out
    }
}

/// The chunk length and the file offsets of the chunks of a dictzip file;
/// `None` for any other file.
fn dictzip_table(f: &mut File) -> Option<(usize, Vec<u64>)> {
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    // gzip, deflate, FEXTRA
    if head[0] != 0x1f || head[1] != 0x8b || head[2] != 8 || head[3] & 4 == 0 {
        return None;
    }
    let flags = head[3];
    let xlen = u16::from_le_bytes([head[10], head[11]]) as usize;
    let mut extra = vec![0u8; xlen];
    f.read_exact(&mut extra).ok()?;
    let mut table: Option<(usize, Vec<u16>)> = None;
    let mut p = 0;
    while p + 4 <= extra.len() {
        let (si1, si2) = (extra[p], extra[p + 1]);
        let len = u16::from_le_bytes([extra[p + 2], extra[p + 3]]) as usize;
        let body = extra.get(p + 4..p + 4 + len)?;
        if si1 == b'R' && si2 == b'A' && body.len() >= 6 {
            let chlen = u16::from_le_bytes([body[2], body[3]]) as usize;
            let chcnt = u16::from_le_bytes([body[4], body[5]]) as usize;
            if body.len() < 6 + 2 * chcnt || chlen == 0 {
                return None;
            }
            let sizes = (0..chcnt)
                .map(|i| u16::from_le_bytes([body[6 + 2 * i], body[7 + 2 * i]]))
                .collect();
            table = Some((chlen, sizes));
        }
        p += 4 + len;
    }
    let (chlen, sizes) = table?;
    let mut pos = 12 + xlen as u64;
    // FNAME, FCOMMENT: zero-terminated; FHCRC: 2 bytes
    for flag in [8u8, 16] {
        if flags & flag != 0 {
            let mut b = [0u8; 1];
            loop {
                f.read_exact(&mut b).ok()?;
                pos += 1;
                if b[0] == 0 {
                    break;
                }
            }
        }
    }
    if flags & 2 != 0 {
        pos += 2;
    }
    let mut starts = Vec::with_capacity(sizes.len() + 1);
    starts.push(pos);
    for s in sizes {
        pos += s as u64;
        starts.push(pos);
    }
    Some((chlen, starts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A dictzip file the way `dictzip` / the dictz builder write it.
    pub(crate) fn write_dictzip(data: &[u8], chunk_len: usize, path: &Path) {
        let mut chunks = Vec::new();
        let mut z = flate2::Compress::new(flate2::Compression::default(), false);
        for part in data.chunks(chunk_len) {
            let mut out = Vec::with_capacity(part.len() + 128);
            let before = z.total_in();
            z.compress_vec(part, &mut out, flate2::FlushCompress::Full)
                .unwrap();
            assert_eq!((z.total_in() - before) as usize, part.len());
            chunks.push(out);
        }
        let mut fin = Vec::with_capacity(64);
        z.compress_vec(&[], &mut fin, flate2::FlushCompress::Finish)
            .unwrap();
        let mut ra = vec![1, 0];
        ra.extend((chunk_len as u16).to_le_bytes());
        ra.extend((chunks.len() as u16).to_le_bytes());
        for c in &chunks {
            ra.extend((c.len() as u16).to_le_bytes());
        }
        let mut extra = vec![b'R', b'A'];
        extra.extend((ra.len() as u16).to_le_bytes());
        extra.extend(ra);
        let mut f = File::create(path).unwrap();
        f.write_all(&[0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 2, 3]).unwrap();
        f.write_all(&(extra.len() as u16).to_le_bytes()).unwrap();
        f.write_all(&extra).unwrap();
        for c in &chunks {
            f.write_all(c).unwrap();
        }
        f.write_all(&fin).unwrap();
        let crc = {
            let mut h = flate2::Crc::new();
            h.update(data);
            h.sum()
        };
        f.write_all(&crc.to_le_bytes()).unwrap();
        f.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
    }

    #[test]
    fn dictzip_reads_any_span_and_is_still_a_gzip() {
        let dir = std::env::temp_dir().join(format!("dictz-dz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..200_000u32)
            .flat_map(|i| (i % 251).to_le_bytes())
            .collect();
        let dz = dir.join("t.dict.dz");
        write_dictzip(&data, 1000, &dz);
        let d = DictData::open(&dir.join("t.dict"), &dz).unwrap();
        assert!(matches!(d, DictData::Dictzip(_)));
        for (o, s) in [(0, 10), (995, 10), (12_345, 4000), (799_990, 50), (5, 0)] {
            let want = &data[o.min(data.len())..(o + s).min(data.len())];
            assert_eq!(d.read(o, s), want, "{o} {s}");
        }
        // an ordinary gzip reader sees the same bytes
        assert_eq!(read_maybe_gzip(&dz).unwrap(), data);
        // plain file
        std::fs::write(dir.join("p.dict"), &data).unwrap();
        let p = DictData::open(&dir.join("p.dict"), &dir.join("p.dict.dz")).unwrap();
        assert_eq!(p.read(12_345, 4000), &data[12_345..16_345]);
        // a gzip without a chunk table is read whole
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&data).unwrap();
        std::fs::write(dir.join("g.dict.dz"), enc.finish().unwrap()).unwrap();
        let g = DictData::open(&dir.join("g.dict"), &dir.join("g.dict.dz")).unwrap();
        assert!(matches!(g, DictData::Memory(_)));
        assert_eq!(g.read(12_345, 4000), &data[12_345..16_345]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
