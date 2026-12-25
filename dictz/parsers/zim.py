"""ZIM files (Kiwix: offline Wikipedia, Wiktionary …, ``.zim``), formats II.

Read by dictz itself; the Rust edition (``dictz-rs/src/zim.rs``) gives the
same headwords and articles. A ZIM is a header, a list of entries sorted by
path and clusters of compressed blobs. It can be 100 GB, so it is never
unpacked into the article store: the store keeps the titles, and an article
is read from the ZIM when it is shown (``z = 2`` in
:mod:`dictz.storage.articles`: the number of its entry).

HTML pages are the articles (their title is the headword), redirects are
synonyms, links to other pages become ``bword://`` links; pictures are found
by :func:`zim_lookup`.
"""
from __future__ import annotations

import bz2
import lzma
import re
import struct
import threading
import zlib
from pathlib import Path
from typing import Iterator

from .base import Dictionary, DictionaryEntry, sort_synonyms, synonym_targets
from .dictdata import read_part
from .pyglossary_base import PyGlossaryError
from .slob import article_html

MAGIC = 72173914
REDIRECT = 0xFFFF
_HEADER = "<IHH16sIIQQQQIIQ"
_BLOCK = 1024  # the first read of an entry (path and title are short)
_ERRORS = (OSError, ValueError, struct.error, IndexError, KeyError, lzma.LZMAError, zlib.error, EOFError)


def _zstd(data: bytes) -> bytes:
    try:
        import zstandard
    except ImportError as e:
        raise ValueError("this ZIM needs the Python package zstandard (pip install zstandard)") from e
    try:
        return zstandard.ZstdDecompressor().decompressobj().decompress(data)
    except zstandard.ZstdError as e:
        raise ValueError(f"broken ZIM: {e}") from e


_UNPACK = {0: bytes, 1: bytes, 2: lambda d: zlib.decompressobj().decompress(d),
           3: lambda d: bz2.BZ2Decompressor().decompress(d),
           4: lambda d: lzma.LZMADecompressor().decompress(d), 5: _zstd}


class ZimFile:
    """The entries of a ZIM and their contents on demand."""

    def __init__(self, path: Path | str):
        self.path = Path(path)
        self._lock = threading.Lock()
        self._f = open(self.path, "rb")  # noqa: SIM115 — kept open: an article is read when shown
        try:
            head = self._f.read(struct.calcsize(_HEADER))
            (magic, self.major, self.minor, _uuid, self.count, self._clusters, self._paths, _titles, self._places,
             mimes, _main, _layout, checksum) = struct.unpack(_HEADER, head)
            if magic != MAGIC:
                raise ValueError("not a ZIM file")
            self._f.seek(0, 2)
            self._size = self._f.tell()
            if self.count * 8 > self._size or self._clusters * 8 > self._size:
                raise ValueError("broken ZIM: more entries than the file can hold")
            self._end = checksum if 0 < checksum <= self._size else self._size
            self._f.seek(mimes)
            raw = self._f.read(1 << 16)
            self.types = [t.decode("utf-8", "replace").lower() for t in raw[:raw.index(b"\0\0")].split(b"\0")]
            self._cache: list[tuple[int, list[bytes]]] = []
            # 6.1 and later: every page is in C; before it, articles in A
            self.pages = "C" if self.major >= 6 and self.minor >= 1 else "A"
        except _ERRORS as e:
            self._f.close()
            raise ValueError(str(e) if isinstance(e, ValueError) else f"broken ZIM: {e}") from e

    def close(self) -> None:
        self._f.close()

    def _at(self, pos: int, n: int) -> bytes:
        with self._lock:
            self._f.seek(pos)
            return read_part(self._f, n)

    def _u64(self, table: int, i: int) -> int:
        return struct.unpack("<Q", self._at(table + 8 * i, 8))[0]

    def entry(self, i: int) -> tuple[int, str, tuple[int, int], str, str]:
        """(type, namespace, (cluster, blob) or (entry, 0), path, title)."""
        if not 0 <= i < self.count:
            raise IndexError("no such entry")
        pos = self._u64(self._paths, i)
        n = _BLOCK
        while True:
            raw = self._at(pos, n)
            got = self._parse(raw)
            if got is not None:
                return got
            if len(raw) < n or n > 1 << 20:
                raise ValueError("broken ZIM: an entry without an end")
            n *= 8

    @staticmethod
    def _parse(raw: bytes) -> tuple[int, str, tuple[int, int], str, str] | None:
        kind, _extra, ns, _rev = struct.unpack_from("<HBcI", raw)
        if kind == REDIRECT:
            where, at = (struct.unpack_from("<I", raw, 8)[0], 0), 12
        else:
            where, at = struct.unpack_from("<II", raw, 8), 16
        a = raw.find(b"\0", at)
        b = raw.find(b"\0", a + 1) if a >= 0 else -1
        if b < 0:
            return None
        path = raw[at:a].decode("utf-8", "replace")
        return kind, ns.decode("latin-1"), where, path, raw[a + 1:b].decode("utf-8", "replace") or path

    def cluster(self, i: int) -> list[bytes]:
        with self._lock:
            for k, blobs in self._cache:
                if k == i:
                    return blobs
        if not 0 <= i < self._clusters:
            raise IndexError("no such cluster")
        start = self._u64(self._places, i)
        end = self._u64(self._places, i + 1) if i + 1 < self._clusters else self._end
        if end <= start:  # clusters may be stored in any order
            end = self._end
        raw = self._at(start, end - start)
        data = _UNPACK[raw[0] & 15](raw[1:])
        w, code = (8, "Q") if raw[0] & 16 else (4, "I")
        first = struct.unpack_from(f"<{code}", data)[0]
        if first % w or not w <= first <= len(data):
            raise ValueError("broken ZIM: a cluster without a list")
        at = struct.unpack_from(f"<{first // w}{code}", data)
        blobs = [data[a:b] for a, b in zip(at, at[1:], strict=False)]
        with self._lock:
            self._cache = [(i, blobs), *self._cache[:7]]
        return blobs

    def content(self, i: int) -> tuple[str, bytes]:
        """(content type, bytes) of an entry; a redirect is followed."""
        for _ in range(8):
            kind, _ns, where, _path, _title = self.entry(i)
            if kind != REDIRECT:
                return (self.types[kind] if kind < len(self.types) else ""), self.cluster(where[0])[where[1]]
            i = where[0]
        raise ValueError("broken ZIM: redirects in a circle")

    def find(self, ns: str, path: str) -> int | None:
        """The number of an entry by its path (they are sorted by it)."""
        want = (ns + path).encode("utf-8")
        lo, hi = 0, self.count
        while lo < hi:
            mid = (lo + hi) // 2
            _k, n, _w, p, _t = self.entry(mid)
            have = (n + p).encode("utf-8")
            if have == want:
                return mid
            lo, hi = (mid + 1, hi) if have < want else (lo, mid)
        return None

    def meta(self, name: str) -> str:
        i = self.find("M", name)
        return self.content(i)[1].decode("utf-8", "replace").strip() if i is not None else ""

    def page(self, i: int) -> str:
        """The article of an entry."""
        _kind, data = self.content(i)
        return page_html(data.decode("utf-8", "replace"))


_STYLE = re.compile(r"<style\b.*?</style\s*>|<!--.*?-->|</?(?:main|noscript)\b[^>]*>", re.I | re.S)
_WORD = re.compile(r'(href="bword://)([^"]*)"')
_UP = re.compile(r'((?:href|src)=")(?:bword://)?((?:\.\./)+)([^"]*)"')


def page_html(text: str) -> str:
    """A ZIM's page as an article: links to its other pages (their path, "_"
    for a space) and pictures by their path."""
    def up(m: re.Match) -> str:
        path = m.group(3)
        if m.group(1).startswith("href"):
            return f'{m.group(1)}bword://{path.removeprefix("A/")}"'
        return f'{m.group(1)}{path}"'

    out = _UP.sub(up, article_html(_STYLE.sub("", text)))
    return _WORD.sub(lambda m: f'{m.group(1)}{m.group(2).replace("_", " ")}"', out).strip()


_open: dict[Path, ZimFile] = {}
_open_lock = threading.Lock()


def _shared(path: Path) -> ZimFile:
    with _open_lock:
        f = _open.get(path)
        if f is None:
            f = _open[path] = ZimFile(path)
        return f


def release(path: Path | str) -> None:
    """Close the shared file (Windows cannot delete an open one)."""
    with _open_lock:
        f = _open.pop(Path(path), None)
    if f is not None:
        f.close()


def zim_article(path: Path, ref: str) -> str:
    """The article a store refers to (``z = 2``)."""
    try:
        return _shared(path).page(int(ref))
    except _ERRORS:
        return ""


def zim_lookup(path: Path, name: str) -> bytes | None:
    """A picture or another resource of a ZIM."""
    name = name.replace("\\", "/")
    try:
        f = _shared(path)
        for ns, p in ((f.pages, name), ("I", name.removeprefix("I/")), ("-", name.removeprefix("-/"))):
            i = f.find(ns, p)
            if i is not None:
                return f.content(i)[1]
    except _ERRORS:
        pass
    return None


class ZimDictionary(Dictionary):
    """The titles of a ZIM; an article is read when asked for."""

    def __init__(self, path: Path | str):
        super().__init__(path)
        self.metadata.format = "zim"
        self._refs: dict[str, int] = {}
        self._sorted_words: list[str] = []
        self._syn: list[tuple[str, str]] = []

    def load(self) -> None:
        if self._loaded:
            return
        if not self.path.exists():
            raise PyGlossaryError(f"File not found: {self.path}")
        try:
            f = ZimFile(self.path)
            try:
                self._read(f)
            finally:
                f.close()
        except _ERRORS as exc:
            raise PyGlossaryError(f"{self.path}: {exc}") from exc
        self._loaded = True

    def _read(self, f: ZimFile) -> None:
        m = self.metadata
        m.name = f.meta("Title") or self.path.stem
        m.description = " ".join((f.meta("Description") or "").split())
        m.author = f.meta("Creator")
        lang = f.meta("Language").split(",")[0].strip()
        m.source_language = m.target_language = lang
        html = {i for i, t in enumerate(f.types) if t.startswith("text/html")}
        names: dict[int, str] = {}
        away: list[tuple[str, int]] = []
        for i in range(f.count):
            kind, ns, where, _path, title = f.entry(i)
            title = title.strip()
            if ns != f.pages or not title:
                continue
            if kind == REDIRECT:
                away.append((title, where[0]))
            elif kind in html:
                names[i] = title
                self._refs.setdefault(title, i)
        ahead = {}
        for title, to in away:
            ahead.setdefault(title, to)
        pairs = []
        for title, to in ahead.items():
            if title not in self._refs and to in names:
                pairs.append((title, names[to]))
        self._syn = sort_synonyms(pairs)
        self._sorted_words = sorted(self._refs, key=str.lower)
        m.word_count = len(self._sorted_words)

    def reference(self, word: str) -> str:
        """What the article store keeps instead of the article."""
        return str(self._refs[word])

    def synonyms(self) -> list[tuple[str, str]]:
        return list(self._syn)

    def _entry(self, word: str) -> DictionaryEntry:
        return DictionaryEntry(word, zim_article(self.path, self.reference(word)), self.metadata.name)

    def lookup(self, word: str, exact: bool = True) -> list[DictionaryEntry]:
        if not self._loaded:
            self.load()
        if word in self._refs:
            return [self._entry(word)]
        low = word.lower()
        hit = next((w for w in self._sorted_words if w.lower() == low), None)
        if hit is not None:
            return [self._entry(hit)]
        found = synonym_targets(self._syn, word)
        if not found and not exact:
            found = [w for w in self._sorted_words if w.lower().startswith(low)][:50]
        return [self._entry(w) for w in found]

    def iter_entries(self) -> Iterator[DictionaryEntry]:
        if not self._loaded:
            self.load()
        for w in self._sorted_words:
            yield self._entry(w)

    def close(self) -> None:
        release(self.path)
        super().close()
