//! The dictz icon pixels — the same bytes as the Python edition's
//! `dictz/core/icon.py::app_icon_rgba`.
//!
//! The picture (an open book with "A" and "z" on a blue gradient, an amber
//! ribbon) is drawn in `packaging/icons/dictz-icon.svg` and rendered by
//! `packaging/icons/make_icons.py` into `src/icon.rgba.z`: RGBA images of
//! 16, 24, 32, 48, 64, 128 and 256 px one after the other, zlib-compressed.

use std::io::Read;
use std::sync::OnceLock;

/// The rendered sizes.
pub const SIZES: [usize; 7] = [16, 24, 32, 48, 64, 128, 256];

fn all() -> &'static Vec<Vec<u8>> {
    static ALL: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut raw = Vec::new();
        let _ = flate2::read::ZlibDecoder::new(&include_bytes!("icon.rgba.z")[..])
            .read_to_end(&mut raw);
        let mut at = 0;
        SIZES
            .iter()
            .map(|&n| {
                let end = (at + n * n * 4).min(raw.len());
                let v = raw[at.min(end)..end].to_vec();
                at = end;
                v
            })
            .collect()
    })
}

/// `n`×`n` RGBA pixels: one of the rendered sizes, or the next bigger one
/// scaled down (nearest pixel) — the same pixels as the Python edition.
pub fn app_icon_rgba(n: usize) -> Vec<u8> {
    let pics = all();
    if let Some(i) = SIZES.iter().position(|&s| s == n) {
        return pics[i].clone();
    }
    let i = SIZES
        .iter()
        .position(|&s| s >= n)
        .unwrap_or(SIZES.len() - 1);
    let (src, pic) = (SIZES[i], &pics[i]);
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        let sy = y * src / n;
        for x in 0..n {
            let sx = x * src / n;
            let (a, b) = ((y * n + x) * 4, (sy * src + sx) * 4);
            out[a..a + 4].copy_from_slice(&pic[b..b + 4]);
        }
    }
    out
}

/// FNV-1a 64 of the icon pixels (parity check with the Python edition).
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_is_there() {
        for n in SIZES {
            let p = app_icon_rgba(n);
            assert_eq!(p.len(), n * n * 4);
            // the corners are clear, the middle is drawn
            assert_eq!(p[3], 0);
            assert_eq!(p[((n / 2) * n + n / 2) * 4 + 3], 255);
        }
        assert_eq!(app_icon_rgba(40).len(), 40 * 40 * 4);
    }
}
