//! Damaged dictionary files: an error, never a crash or a hang. The Python
//! edition has the same test (`tests/test_robust.py`).

use std::path::{Path, PathBuf};

struct Rnd(u64);
impl Rnd {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn siblings(src: &Path) -> Vec<PathBuf> {
    let stem = src.file_stem().unwrap().to_string_lossy().into_owned() + ".";
    std::fs::read_dir(src.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().unwrap().to_string_lossy().starts_with(&stem))
        .collect()
}

#[test]
fn damaged_files() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/parity");
    let tmp = std::env::temp_dir().join(format!("dictz-robust-{}", std::process::id()));
    // CI gives another seed every time
    let seed: u64 = std::env::var("DICTZ_FUZZ_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut rnd = Rnd(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x0100_0000_01B3));
    for (name, part) in [
        ("zim/sample-zstd.zim", ""),
        ("zim/sample-none.zim", ""),
        ("slob/sample-lzma2.slob", ""),
        ("slob/sample-zlib.slob", ""),
        ("slob/sample-bz2.slob", ""),
        ("mdict/sample.mdx", ""),
        ("sample.bgl", ""),
        ("sample.dsl", ""),
        ("sample.xdxf", ""),
        ("stardict/sample.ifo", ".idx"),
        ("stardict/sample.ifo", ".dict"),
        ("dictd/sample.index", ".dict"),
    ] {
        let src = data.join(name);
        for round in 0..60 {
            eprintln!("{name} {part} {round}");
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&tmp).unwrap();
            let main = tmp.join(src.file_name().unwrap());
            let mut damaged = main.clone();
            for f in siblings(&src) {
                let to = tmp.join(f.file_name().unwrap());
                std::fs::copy(&f, &to).unwrap();
                if !part.is_empty() && to.to_string_lossy().contains(part) {
                    damaged = to;
                }
            }
            let mut raw = std::fs::read(&damaged).unwrap();
            if round % 5 == 0 {
                let n = rnd.below(raw.len());
                raw.truncate(n);
            }
            if !raw.is_empty() {
                for _ in 0..[1, 4, 30][rnd.below(3)] {
                    // the header is where a wrong number does most harm
                    let span = [100, raw.len()][rnd.below(2)].min(raw.len());
                    let at = rnd.below(span);
                    raw[at] = [0, 255, rnd.below(256) as u8][rnd.below(3)];
                }
            }
            std::fs::write(&damaged, raw).unwrap();
            let Ok(mut d) = dictz::query::open_dictionary(&main) else {
                continue;
            };
            if d.load().is_ok() {
                let words: Vec<String> = d.words().sorted().iter().take(20).cloned().collect();
                for w in words {
                    d.lookup(&w, true);
                }
            }
            d.close();
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
