"""Full-text search: find words inside the articles (0.4.3).

Same files and rules as the Rust edition (``dictz-rs/src/fulltext.rs``).

Each dictionary gets its own small index, ``fulltext/<id>.db`` in the data
folder, built from its article store (``articles/<id>.db``) the first time it
is searched. The index holds no text of its own (an FTS5 *contentless* table):
its row numbers are the article store's, so an article is read from there.

Tables::

    meta(key TEXT PRIMARY KEY, value TEXT)          version, stamp, count
    body USING fts5(text, content='', tokenize='unicode61 remove_diacritics 2')

``stamp`` is the article store's; another stamp or version = built again.
Chinese and Japanese are written without spaces, so every such character is
indexed as a word of its own and a searched run of them becomes a phrase.
"""
from __future__ import annotations

import contextlib
import os
import re
import sqlite3
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from pathlib import Path

from ..core.htmltext import decode_entities
from . import articles

INDEX_VERSION = "1"
INDEX_DIR = "fulltext"
MODES = ("all", "any", "phrase", "near", "regex")
NEAR = 10  # words between, at most, in mode "near"
OPEN, CLOSE = "\x02", "\x03"  # around the found words in a snippet
_TOKENS = "tokenize='unicode61 remove_diacritics 2'"

_DROP = re.compile(r"<script\b.*?</script\b[^>]*>|<style\b.*?</style\b[^>]*>", re.IGNORECASE | re.DOTALL)
_INLINE = re.compile(r"</?(?:b|i|u|em|strong|font|span|sub|sup|a|small|big|c|k|tt|s)(?:\s[^>]*)?>", re.IGNORECASE)
_TAG = re.compile(r"<[^>]*>")


def _cjk(c: str) -> bool:
    return ("\u3040" <= c <= "\u30ff" or "\u3400" <= c <= "\u4dbf" or "\u4e00" <= c <= "\u9fff"
            or "\uf900" <= c <= "\ufaff")


_CJK_RUN = re.compile("([\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff])")


def split_cjk(text: str) -> str:
    """A space around every Chinese character and kana."""
    return _CJK_RUN.sub(r" \1 ", text)


def index_text(definition: str) -> str:
    """The words of an article: tags gone (a tag inside a word does not split
    it, a block does), entities decoded."""
    s = definition
    if "<" in s:
        s = _DROP.sub(" ", s)
        s = _INLINE.sub("", s)
        s = _TAG.sub(" ", s)
    return split_cjk(decode_entities(s))


def _word(s: str) -> str:
    return '"' + split_cjk(s).strip().replace('"', '""') + '"'


def _has_word(s: str) -> bool:
    return any(c.isalnum() for c in s)


def match_query(query: str, mode: str = "all") -> str:
    """What the user typed → an FTS5 query ("" = nothing to search).

    ``"two words"`` is a phrase, ``wor*`` a beginning, ``-word`` must not be
    there. ``mode`` joins the rest: every word (``all``), one of them
    (``any``), the whole text as it is (``phrase``), close together (``near``).
    """
    if mode == "phrase":
        q = query.replace('"', " ").strip()
        return _word(q) if _has_word(q) else ""
    want: list[str] = []
    drop: list[str] = []
    for m in re.finditer(r'(-?)"([^"]*)"|(\S+)', query):
        if m.group(3) is None:
            minus, text, star = m.group(1), m.group(2), ""
        else:
            text = m.group(3)
            minus = "-" if text.startswith("-") and len(text) > 1 else ""
            text = text[len(minus):].replace('"', "")
            star = "*" if text.endswith("*") else ""
            text = text.rstrip("*")
        if _has_word(text):
            (drop if minus else want).append(_word(text) + star)
    if not want:
        return ""
    if mode == "near" and len(want) > 1:
        q = f"NEAR({' '.join(want)}, {NEAR})"
    else:
        q = (" OR " if mode == "any" else " AND ").join(want)
    if drop:
        q = f"({q})" + "".join(f" NOT {d}" for d in drop)
    return q


@dataclass
class Hit:
    dictionary: str
    headword: str
    snippet: str  # the found words between OPEN and CLOSE


class Cancelled(Exception):  # noqa: N818
    pass


def index_path(data_dir: Path | str, dict_id: str) -> Path:
    return Path(data_dir) / INDEX_DIR / f"{dict_id}.db"


def is_ready(data_dir: Path | str, dict_id: str) -> bool:
    """The dictionary's index exists and fits its article store."""
    meta = articles.read_meta(index_path(data_dir, dict_id))
    store = articles.read_meta(articles.store_path(data_dir, dict_id))
    return bool(meta and store and meta.get("version") == INDEX_VERSION and meta.get("stamp") == store.get("stamp"))


def _source(data_dir: Path | str, dict_id: str) -> Path | None:
    """The dictionary file of a store (ZIM articles are read from it)."""
    from .registry import Registry

    row = next((r for r in Registry(Path(data_dir) / "dictionaries.json").items if r.get("id") == dict_id), None)
    return Path(row["path"]) if row and row.get("path") else None


def build(data_dir: Path | str, dict_id: str, progress: Callable[[int, int], None] | None = None,
          cancelled: Callable[[], bool] | None = None) -> int:
    """Index one dictionary's articles; returns their count. Written to a
    temporary file and renamed: a stopped build leaves nothing half done."""
    store = articles.store_path(data_dir, dict_id)
    meta = articles.read_meta(store)
    if meta is None:
        raise FileNotFoundError(str(store))
    source = _source(data_dir, dict_id) if meta.get("format") == "zim" else None
    total = int(meta.get("word_count") or 0)
    target = index_path(data_dir, dict_id)
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_name(f".{target.name}.{os.getpid()}.tmp")
    with contextlib.suppress(OSError):
        tmp.unlink()
    src = sqlite3.connect(f"file:{store.as_posix()}?mode=ro", uri=True)
    con = sqlite3.connect(str(tmp))
    n = 0
    try:
        con.execute("PRAGMA journal_mode=OFF")
        con.execute("PRAGMA synchronous=OFF")
        con.execute("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        con.execute(f"CREATE VIRTUAL TABLE body USING fts5(text, content='', {_TOKENS})")
        cur = src.execute("SELECT id, z, body FROM articles ORDER BY id")
        while rows := cur.fetchmany(2000):
            if cancelled is not None and cancelled():
                raise Cancelled
            con.executemany("INSERT INTO body (rowid, text) VALUES (?, ?)",
                            [(i, index_text(articles._unpack(z, b, source))) for i, z, b in rows])
            n += len(rows)
            if progress is not None:
                progress(n, max(total, n))
        con.executemany("INSERT INTO meta VALUES (?, ?)",
                        [("version", INDEX_VERSION), ("stamp", meta.get("stamp", "")), ("count", str(n))])
        con.commit()
    except BaseException:
        con.close()
        src.close()
        with contextlib.suppress(OSError):
            tmp.unlink()
        raise
    con.close()
    src.close()
    os.replace(tmp, target)
    return n


def _snippets(rows: list[tuple[str, str]], query: str) -> list[str]:
    """SQLite's own snippets, so both editions show the same."""
    mem = sqlite3.connect(":memory:")
    try:
        mem.execute(f"CREATE VIRTUAL TABLE s USING fts5(text, {_TOKENS})")
        mem.executemany("INSERT INTO s (rowid, text) VALUES (?, ?)",
                        [(i + 1, " ".join(index_text(d).split())) for i, (_w, d) in enumerate(rows)])
        got = dict(mem.execute("SELECT rowid, snippet(s, 0, ?, ?, '…', 18) FROM s WHERE s MATCH ?",
                               (OPEN, CLOSE, query)).fetchall())
    finally:
        mem.close()
    return [_join_cjk(got.get(i + 1, "")) for i in range(len(rows))]


def _join_cjk(s: str) -> str:
    """Take back the spaces :func:`split_cjk` put between characters."""
    out: list[str] = []
    for i, c in enumerate(s):
        if c == " ":
            before = next((x for x in reversed(out) if x not in (OPEN, CLOSE)), "")
            after = next((x for x in s[i + 1:i + 4] if x not in (OPEN, CLOSE)), "")
            if before and after and (_cjk(before) and (_cjk(after) or not after.isalnum()) or
                                     _cjk(after) and not before.isalnum()):
                continue
        out.append(c)
    return "".join(out)


def search_one(data_dir: Path | str, dict_id: str, name: str, query: str, limit: int = 20) -> list[Hit]:
    """Best articles of one dictionary for an FTS5 ``query`` (:func:`match_query`)."""
    if not query:
        return []
    con = sqlite3.connect(f"file:{index_path(data_dir, dict_id).as_posix()}?mode=ro", uri=True)
    try:
        ids = [i for (i,) in con.execute("SELECT rowid FROM body WHERE body MATCH ? ORDER BY rank, rowid LIMIT ?",
                                         (query, limit))]
    finally:
        con.close()
    if not ids:
        return []
    src = sqlite3.connect(f"file:{articles.store_path(data_dir, dict_id).as_posix()}?mode=ro", uri=True)
    source = _source(data_dir, dict_id)
    try:
        rows = []
        for i in ids:
            r = src.execute("SELECT word, z, body FROM articles WHERE id = ?", (i,)).fetchone()
            if r is not None:
                rows.append((r[0], articles._unpack(r[1], r[2], source)))
    finally:
        src.close()
    return [Hit(name, w, s) for (w, _d), s in zip(rows, _snippets(rows, query), strict=True)]


def _around(text: str, a: int, b: int) -> str:
    """The found part marked, with some words around it."""
    start, end = max(0, a - 60), min(len(text), b + 80)
    while start > 0 and not text[start - 1].isspace() and a - start < 80:
        start -= 1
    while end < len(text) and not text[end].isspace() and end - b < 100:
        end += 1
    return (("…" if start else "") + text[start:a] + OPEN + text[a:b] + CLOSE + text[b:end]
            + ("…" if end < len(text) else ""))


def search_regex(data_dir: Path | str, dict_id: str, name: str, rx: re.Pattern, limit: int = 20,
                 progress: Callable[[int, int], None] | None = None,
                 cancelled: Callable[[], bool] | None = None) -> list[Hit]:
    """Articles whose text ``rx`` matches, in the dictionary's order. Reads
    every article (no index can answer this), stops at ``limit``."""
    store = articles.store_path(data_dir, dict_id)
    total = int((articles.read_meta(store) or {}).get("word_count") or 0)
    source = _source(data_dir, dict_id)
    out: list[Hit] = []
    src = sqlite3.connect(f"file:{store.as_posix()}?mode=ro", uri=True)
    try:
        for n, (w, z, b) in enumerate(src.execute("SELECT word, z, body FROM articles ORDER BY id")):
            if n % 2000 == 0:
                if cancelled is not None and cancelled():
                    raise Cancelled
                if progress is not None:
                    progress(n, max(total, n + 1))
            text = _join_cjk(" ".join(index_text(articles._unpack(z, b, source)).split()))
            m = rx.search(text)
            if m is not None and m.end() > m.start():
                out.append(Hit(name, w, _around(text, m.start(), m.end())))
                if len(out) >= limit:
                    break
    finally:
        src.close()
    if progress is not None:
        progress(max(total, 1), max(total, 1))
    return out


def _left_out(data_dir: Path | str) -> set[str]:
    """Dictionaries the reader took out of this search (``no_fulltext``)."""
    from .registry import Registry

    items = Registry(Path(data_dir) / "dictionaries.json").items
    return {d["id"] for d in items if d.get("view", {}).get("no_fulltext")}


def search(data_dir: Path | str, rows: Iterable[tuple[str, str]], text: str, mode: str = "all",
           limit: int = 20, on_build: Callable[[str, int, int], None] | None = None,
           cancelled: Callable[[], bool] | None = None) -> list[Hit]:
    """Search dictionaries ``(id, name)`` in order, at most ``limit`` articles
    each. A missing index is built first (``on_build(name, done, total)``).
    ``regex``: a regular expression, read from the articles themselves."""
    rows = list(rows)
    if len(rows) > 1:
        left_out = _left_out(data_dir)
        rows = [r for r in rows if r[0] not in left_out]
    out: list[Hit] = []
    if mode == "regex":
        try:
            rx = re.compile(text.strip(), re.IGNORECASE)
        except re.error:
            return out
        for dict_id, name in rows if text.strip() else ():
            with contextlib.suppress(OSError, sqlite3.Error):
                out += search_regex(data_dir, dict_id, name, rx, limit,
                                    (lambda d, t, n=name: on_build(n, d, t)) if on_build else None, cancelled)
        return out
    q = match_query(text, mode)
    if not q:
        return out
    for dict_id, name in rows:
        if cancelled is not None and cancelled():
            raise Cancelled
        if not is_ready(data_dir, dict_id):
            try:
                build(data_dir, dict_id, (lambda d, t, n=name: on_build(n, d, t)) if on_build else None, cancelled)
            except (OSError, sqlite3.Error):
                continue  # its article store is missing or unreadable: nothing to search
        out += search_one(data_dir, dict_id, name, q, limit)
    return out


def remove_orphans(data_dir: Path | str, ids: set[str]) -> int:
    """Delete the indexes of dictionaries that are no longer in the list;
    returns the bytes freed."""
    freed = 0
    for f in (Path(data_dir) / INDEX_DIR).glob("*.db"):
        if f.stem not in ids:
            with contextlib.suppress(OSError):
                size = f.stat().st_size
                f.unlink()
                freed += size
    return freed
