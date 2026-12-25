"""Damaged dictionary files: an error is said, nothing hangs or crashes. The
Rust edition has the same test (``dictz-rs/tests/robust.rs``)."""
from __future__ import annotations

import os
import random
import shutil
import time
from pathlib import Path

import pytest

from dictz.core.query_manager import parser_for
from dictz.parsers.pyglossary_base import PyGlossaryError

SEED = os.environ.get("DICTZ_FUZZ_SEED", "")  # CI: another one every time
DATA = Path(__file__).resolve().parent / "data" / "parity"
SAMPLES = {"zim/sample-zstd.zim": "", "zim/sample-none.zim": "", "slob/sample-lzma2.slob": "",
           "slob/sample-zlib.slob": "", "mdict/sample.mdx": "", "sample.bgl": "", "sample.dsl": "", "sample.xdxf": "",
           "stardict/sample.ifo": ".idx", "stardict/sample.ifo#": ".dict.dz", "dictd/sample.index": ".dict.dz"}


@pytest.mark.parametrize("sample", SAMPLES)
def test_damaged_files(sample: str, tmp_path: Path) -> None:
    src = DATA / sample.rstrip("#")
    rnd = random.Random(sample + SEED)
    start = time.monotonic()
    for round_ in range(25):
        folder = tmp_path / str(round_)
        folder.mkdir()
        for f in src.parent.glob(src.stem + ".*"):
            if f.is_file():
                shutil.copy(f, folder / f.name)
        damaged = folder / (src.stem + SAMPLES[sample] if SAMPLES[sample] else src.name)
        if not damaged.exists():
            damaged = next(folder.glob(src.stem + SAMPLES[sample].split(".dz")[0] + "*"), folder / src.name)
        raw = bytearray(damaged.read_bytes())
        if round_ % 5 == 0:
            del raw[rnd.randrange(len(raw)):]
        for _ in range(rnd.choice((1, 4, 30)) if raw else 0):
            # the header is where a wrong number does most harm
            at = rnd.randrange(min(len(raw), rnd.choice((100, len(raw)))))
            raw[at] = rnd.choice((0, 255, rnd.randrange(256)))
        damaged.write_bytes(raw)
        d = parser_for(folder / src.name)(folder / src.name)
        try:
            d.load()
            for w in d.headwords()[:20]:
                d.lookup(w)
        except (PyGlossaryError, OSError, ValueError):
            pass
        finally:
            d.close()
    assert time.monotonic() - start < 60
