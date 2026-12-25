"""What the dictionaries hold and how much room they take (0.4.4):
``dct stats`` and the window *Sözlükler → İstatistikler…*. Same numbers as the
Rust edition (``dictz-rs/src/stats.rs``).
"""
from __future__ import annotations

import sqlite3
from collections import Counter
from contextlib import closing
from pathlib import Path

DATABASES = ("dictz_index.db", "dictz_history.db")


def _size(path: Path) -> int:
    try:
        return path.stat().st_size
    except OSError:
        return 0


def build(data_dir: Path | str, index) -> dict:
    """``dictionaries`` of the open IndexStore (name, format, pair, words, files = its own files in
    bytes, data = what dictz made from them, on), ``databases`` in bytes."""
    from ..center.transfer import own_files
    from ..storage import articles, fulltext
    from .dictident import dict_langs

    out = []
    for r in index.list_dictionaries():
        fixed = index.registry.get(r["name"]) or {}
        pair = dict_langs(r["source_lang"], r["target_lang"], r["name"], fixed.get("lang_from", ""),
                          fixed.get("lang_to", ""))
        out.append({
            "name": r["name"], "format": r["format"], "pair": " → ".join(pair) if pair else "",
            "words": r["word_count"], "files": sum(_size(p) for p in own_files(r["path"])),
            "data": _size(articles.store_path(data_dir, r["id"])) + _size(fulltext.index_path(data_dir, r["id"])),
            "on": bool(r["enabled"]),
        })
    return {"dictionaries": out, "databases": sum(_size(Path(data_dir) / n) for n in DATABASES)}


def totals(st: dict, key: str) -> list[tuple[str, int, int]]:
    """Dictionaries and words per ``format`` or ``pair``, the most words first."""
    n, words = Counter(), Counter()
    for d in st["dictionaries"]:
        n[d[key]] += 1
        words[d[key]] += d["words"]
    return sorted(((k, n[k], words[k]) for k in n), key=lambda x: (-x[2], x[0]))


def human(size: int) -> str:
    """``1.4 GB``, ``23 MB``, ``640 KB``."""
    for unit, div in (("GB", 1 << 30), ("MB", 1 << 20)):
        if size >= div:
            v = size / div
            return f"{v:.1f} {unit}" if v < 10 else f"{v:.0f} {unit}"
    return f"{max(1, size >> 10) if size else 0} KB"


def compact(data_dir: Path | str) -> tuple[int, int]:
    """Give the room of deleted rows back to the disk: (bytes, databases that
    were in use). Nothing in them changes."""
    from ..storage import articles, fulltext

    data_dir = Path(data_dir)
    files = [data_dir / n for n in DATABASES]
    for d in (articles.STORE_DIR, fulltext.INDEX_DIR):
        files += sorted((data_dir / d).glob("*.db"))
    freed = busy = 0
    for f in files:
        if not f.is_file():
            continue
        before = _size(f)
        try:
            with closing(sqlite3.connect(f, timeout=2, isolation_level=None)) as con:
                free, = con.execute("PRAGMA freelist_count").fetchone()
                if free:
                    con.execute("VACUUM")
                    con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        except sqlite3.Error:
            busy += 1
            continue
        freed += max(0, before - _size(f))
    return freed, busy
