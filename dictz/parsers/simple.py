"""DictD (``.index`` + ``.dict`` / ``.dict.dz``) and XDXF (``.xdxf``,
``.xdxf.dz``) dictionaries (0.3.4, formats I).

Both are read by dictz itself, not through PyGlossary, so the Rust edition
(``dictz-rs/src/simple.rs``) gives exactly the same headwords and articles;
``tests/data/parity/simple_golden.json`` checks that.

* DictD: each ``.index`` line is ``headword TAB offset TAB length`` with the
  numbers in DictD's base 64; the text is in ``.dict`` (or gzip-compressed
  ``.dict.dz``). ``00-database-short`` is the title; the other ``00-database``
  entries are skipped. The same headword twice: one article, blank line
  between.
* XDXF: every ``<ar>…</ar>`` is an article, its ``<k>`` elements the
  headwords; the rest is the definition (XDXF's own tags ``abr``, ``ex``,
  ``co``, ``kref``, ``dtrn`` are coloured by the article view). The title is
  ``<full_name>`` (or ``<title>``), the languages ``lang_from`` / ``lang_to``.
"""
from __future__ import annotations

import gzip
import html
import re
from pathlib import Path

from ..core.htmltext import looks_like_html
from .pyglossary_base import PyGlossaryDictionary, PyGlossaryError

_B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
_TAG = re.compile(r"<[^>]*>")


def dictd_number(s: str) -> int:
    """DictD's base-64 number (big-endian, ``A`` = 0); -1 when broken."""
    n = 0
    for c in s:
        v = _B64.find(c)
        if v < 0:
            return -1
        n = n * 64 + v
    return n


def _text(fragment: str) -> str:
    """Tags out, entities decoded, whitespace collapsed."""
    return " ".join(html.unescape(_TAG.sub("", fragment)).split())


def _gunzip_if(path: Path, raw: bytes) -> bytes:
    if path.name.lower().endswith((".dz", ".gz")):
        return gzip.decompress(raw)
    return raw


def read_dictd(index: Path) -> tuple[dict[str, str], list[tuple[str, str]]]:
    """(info, [(headword, article)]) of a DictD dictionary."""
    base = str(index)[: -len(".index")]
    data = None
    for ext in (".dict.dz", ".dict"):
        p = Path(base + ext)
        if p.exists():
            data = _gunzip_if(p, p.read_bytes())
            break
    if data is None:
        raise PyGlossaryError(f"{index}: no .dict / .dict.dz next to it")
    info = {"name": Path(base).name}
    order: list[str] = []
    texts: dict[str, list[str]] = {}
    for line in index.read_bytes().decode("utf-8", "replace").replace("\r\n", "\n").split("\n"):
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        off, size = dictd_number(parts[1]), dictd_number(parts[2])
        if off < 0 or size < 0:
            continue
        word = parts[0].strip()
        body = data[off:off + size].decode("utf-8", "replace").rstrip()
        if word.startswith(("00-database-", "00database")):
            if word == "00-database-short":
                lines = [x.strip() for x in body.split("\n") if x.strip()]
                if lines:
                    info["name"] = lines[-1]
            continue
        if not word:
            continue
        if word not in texts:
            texts[word] = []
            order.append(word)
        texts[word].append(body)
    return info, [(w, "\n\n".join(texts[w])) for w in order]


def _attr(tag: str, name: str) -> str:
    m = re.search(r'\b' + name + r'\s*=\s*"([^"]*)"', tag)
    return m.group(1) if m else ""


def read_xdxf(path: Path) -> tuple[dict[str, str], list[tuple[str, str]]]:
    """(info, [(headword, article)]) of an XDXF dictionary."""
    s = _gunzip_if(path, path.read_bytes()).decode("utf-8", "replace").replace("\r\n", "\n")
    info = {"name": path.name.split(".")[0], "description": "", "source": "", "target": ""}
    head = s.find("<xdxf")
    if head >= 0:
        tag = s[head:s.find(">", head) + 1]
        info["source"], info["target"] = _attr(tag, "lang_from"), _attr(tag, "lang_to")
    for key in ("full_name", "title"):
        a = s.find(f"<{key}>")
        if a >= 0:
            b = s.find(f"</{key}>", a)
            if b > a and _text(s[a + len(key) + 2:b]):
                info["name"] = _text(s[a + len(key) + 2:b])
                break
    a = s.find("<description>")
    if a >= 0:
        b = s.find("</description>", a)
        if b > a:
            info["description"] = _text(s[a + 13:b])
    order: list[str] = []
    defs: dict[str, list[str]] = {}
    pos = 0
    while True:
        a = s.find("<ar", pos)
        if a < 0:
            break
        after = s[a + 3:a + 4]
        if after not in (">", " ", "\n", "\t"):
            pos = a + 3
            continue
        open_end = s.find(">", a)
        close = s.find("</ar>", open_end)
        if open_end < 0 or close < 0:
            break
        inner = s[open_end + 1:close]
        pos = close + 5
        keys: list[str] = []
        body = []
        i = 0
        while True:
            k = inner.find("<k", i)
            if k < 0 or inner[k + 2:k + 3] not in (">", " "):
                body.append(inner[i:] if k < 0 else inner[i:k + 2])
                if k < 0:
                    break
                i = k + 2
                continue
            k_end = inner.find("</k>", k)
            if k_end < 0:
                body.append(inner[i:])
                break
            body.append(inner[i:k])
            word = _text(inner[inner.find(">", k) + 1:k_end])
            if word:
                keys.append(word)
            i = k_end + 4
        text = "".join(body).strip()
        for w in keys:
            if w not in defs:
                defs[w] = []
                order.append(w)
            defs[w].append(text)
    out = []
    for w in order:
        d = "\n\n".join(defs[w])
        if looks_like_html(d):
            d = d.replace("\n", "<br>")
        out.append((w, d))
    return info, out


class _SimpleDictionary(PyGlossaryDictionary):
    """In memory like the PyGlossary formats, but read by dictz."""

    _format = "dictz"
    _reader = staticmethod(read_dictd)

    def load(self) -> None:
        if self._loaded:
            return
        if not self.path.exists():
            raise PyGlossaryError(f"File not found: {self.path}")
        try:
            info, entries = self._reader(self.path)
        except (OSError, EOFError, ValueError) as exc:
            raise PyGlossaryError(f"{self.path}: {exc}") from exc
        self.metadata.name = info.get("name") or self.path.stem
        self.metadata.description = info.get("description", "")
        self.metadata.source_language = info.get("source", "")
        self.metadata.target_language = info.get("target", "")
        for word, defi in entries:
            if word not in self._entries:
                self._entries[word] = defi
        self.metadata.word_count = len(self._entries)
        self._sorted_words = sorted(self._entries.keys(), key=str.lower)
        self._loaded = True


class DictdDictionary(_SimpleDictionary):
    format_label = "dictd"
    _reader = staticmethod(read_dictd)


class XdxfDictionary(_SimpleDictionary):
    format_label = "xdxf"
    _reader = staticmethod(read_xdxf)
