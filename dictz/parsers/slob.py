"""Slob (Aard 2, ``.slob``) dictionaries (0.4.3, formats I c).

Read by dictz itself; the Rust edition (``dictz-rs/src/slob.rs``) gives the
same headwords and articles. A slob is a header, a sorted list of references
(key → bin, item, fragment) and a store of compressed bins with the articles
and their resources (pictures, style sheets). HTML and plain-text items are
the articles; the rest is found by :func:`slob_lookup` (pictures, sounds).
Links to other articles become ``bword://`` links. The same key twice: one
article with a line between.
"""
from __future__ import annotations

import bz2
import lzma
import re
import struct
import threading
import zlib
from pathlib import Path
from urllib.parse import unquote

from .dictdata import read_part
from .simple import _SimpleDictionary

MAGIC = b"!-1SLOB\x1f"


def _lzma2(data: bytes) -> bytes:
    return lzma.decompress(data, format=lzma.FORMAT_RAW, filters=[{"id": lzma.FILTER_LZMA2}])


_UNPACK = {"": bytes, "zlib": zlib.decompress, "bz2": bz2.decompress, "lzma2": _lzma2}


class SlobFile:
    """The references of a slob and its items on demand."""

    def __init__(self, path: Path | str):
        self.path = Path(path)
        self._lock = threading.Lock()
        self._bin: tuple[int, list[tuple[int, bytes]]] | None = None
        with open(self.path, "rb") as f:
            self._f = f
            if f.read(8) != MAGIC:
                raise ValueError("not a slob file")
            f.read(16)
            self.encoding = f.read(f.read(1)[0]).decode("utf-8")
            compression = self._text(1)
            if compression not in _UNPACK:
                raise ValueError(f"unknown slob compression {compression!r}")
            self._unpack = _UNPACK[compression]
            self.tags = {}
            for _ in range(f.read(1)[0]):
                key = self._text(1)
                self.tags[key] = self._text(1)
            self.types = [self._text(2) for _ in range(f.read(1)[0])]
            _blobs, store, _size = struct.unpack(">LQQ", f.read(20))
            count = struct.unpack(">L", f.read(4))[0]
            f.seek(8 * count, 1)  # the references follow each other
            self.refs: list[tuple[str, int, int]] = []
            for _ in range(count):
                key = self._text(2)
                bin_, item = struct.unpack(">LH", f.read(6))
                self._text(1)
                self.refs.append((key, bin_, item))
            f.seek(store)
            n = struct.unpack(">L", f.read(4))[0]
            at = store + 4 + 8 * n
            self._bins = [at + p for p in struct.unpack(f">{n}Q", f.read(8 * n))]
        del self._f

    def _text(self, size: int) -> str:
        n = int.from_bytes(self._f.read(size), "big")
        raw = read_part(self._f, n)
        if n == (1 << 8 * size) - 1:  # an editable value, padded with zeros
            raw = raw.split(b"\0", 1)[0]
        return raw.decode(self.encoding, "replace")

    def bin(self, i: int) -> list[tuple[int, bytes]]:
        """The items of a bin: (content type, bytes)."""
        with self._lock:
            if self._bin is not None and self._bin[0] == i:
                return self._bin[1]
        with open(self.path, "rb") as f:
            f.seek(self._bins[i])
            n = struct.unpack(">L", f.read(4))[0]
            kinds = f.read(n)
            data = self._unpack(read_part(f, struct.unpack(">L", f.read(4))[0]))
        out = []
        for kind, pos in zip(kinds, struct.unpack_from(f">{n}L", data), strict=True):
            at = 4 * n + pos
            size = struct.unpack_from(">L", data, at)[0]
            out.append((kind, data[at + 4:at + 4 + size]))
        with self._lock:
            self._bin = (i, out)
        return out


_DROP = re.compile(r"<!doctype[^>]*>|<\?xml[^>]*>|</?(?:html|body)\b[^>]*>|<head\b.*?</head\s*>|"
                   r"<script\b.*?</script\b[^>]*>|<(?:link|meta)\b[^>]*>", re.I | re.S)
_REF = re.compile(r"""(<[^<>]*?\s)(href|src)=("([^"]*)"|'([^']*)')""", re.I | re.S)


def article_html(text: str) -> str:
    """A slob's page as an article: links to its words and its pictures."""
    def ref(m: re.Match) -> str:
        to = m.group(4) if m.group(4) is not None else m.group(5)
        if re.match(r"[a-zA-Z][\w+.-]*:|#|//|$", to):
            return m.group(0)
        name = unquote(to.replace("&amp;", "&"))
        name = name.removeprefix("~/").removeprefix("./").replace('"', "&quot;")
        if m.group(2).lower() == "href":
            name = "bword://" + name.split("#", 1)[0]
        return f'{m.group(1)}{m.group(2)}="{name}"'

    return _REF.sub(ref, _DROP.sub("", text)).strip()


def read_slob(path: Path) -> tuple[dict[str, str], list[tuple[str, str]]]:
    """(info, [(headword, article)]) of a slob."""
    try:
        s = SlobFile(path)
        order: dict[str, list[tuple[int, int]]] = {}
        bins: dict[int, set[int]] = {}
        for key, b, i in s.refs:
            order.setdefault(key.strip(), []).append((b, i))
            bins.setdefault(b, set()).add(i)
        texts: dict[tuple[int, int], str] = {}
        for b in sorted(bins):
            items = s.bin(b)
            for i in bins[b]:
                kind, data = items[i]
                name = s.types[kind].lower()
                if name.startswith(("text/html", "text/plain")):
                    text = data.decode(s.encoding, "replace")
                    texts[b, i] = article_html(text) if name.startswith("text/html") else text.strip()
    except (struct.error, IndexError, lzma.LZMAError, zlib.error) as e:
        raise ValueError(f"broken slob: {e}") from e
    out = []
    for word, places in order.items():
        found = list(dict.fromkeys(texts[p] for p in places if texts.get(p)))
        if word and found:
            out.append((word, "<hr>".join(found)))
    t = s.tags
    return {"name": t.get("label", "").strip(), "description": t.get("source", "").strip()}, out


class SlobDictionary(_SimpleDictionary):
    format_label = "slob"
    _reader = staticmethod(read_slob)


_open: dict[Path, tuple[SlobFile, dict[str, tuple[int, int]]]] = {}


def slob_lookup(path: Path, name: str) -> bytes | None:
    """A picture or another resource of a slob."""
    entry = _open.get(path)
    if entry is None:
        try:
            f = SlobFile(path)
        except (OSError, ValueError, struct.error, IndexError):
            return None
        index: dict[str, tuple[int, int]] = {}
        for key, b, i in f.refs:
            index.setdefault(key.removeprefix("~/").lower(), (b, i))
        entry = _open[path] = (f, index)
    f, index = entry
    at = index.get(name.replace("\\", "/").removeprefix("~/").lower())
    if at is None:
        return None
    try:
        return f.bin(at[0])[at[1]][1]
    except (OSError, struct.error, IndexError, lzma.LZMAError, zlib.error):
        return None
