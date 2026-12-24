"""DSL (ABBYY Lingvo) dictionary parser.

A dictionary's abbreviations (``NAME_abrv.dsl`` beside ``NAME.dsl``, 0.4.3)
are not a dictionary of their own: what they stand for is shown when the
mouse is over them. The Rust edition does the same (``dictz-rs/src/dsl.rs``).
"""
from __future__ import annotations

import gzip
import html
import re
from pathlib import Path

from .pyglossary_base import PyGlossaryDictionary

ABBREVIATIONS = ("_abrv.dsl", "_abrv.dsl.dz")
_P = re.compile(r'<i class="p">(<font color="green">)(.*?)(</font></i>)', re.S)


def abbreviations_file(path: Path) -> Path | None:
    """``NAME_abrv.dsl`` (or ``.dsl.dz``) of ``NAME.dsl(.dz)``, any case."""
    low = path.name.lower()
    base = low.removesuffix(".dz").removesuffix(".dsl")
    want = [base + e for e in ABBREVIATIONS]
    if low.endswith(ABBREVIATIONS):
        return None
    try:
        found = {e.name.lower(): e for e in path.parent.iterdir() if e.name.lower() in want}
    except OSError:
        return None
    return next((found[w] for w in want if w in found), None)


def _decode(raw: bytes) -> str:
    if raw[:2] in (b"\xff\xfe", b"\xfe\xff"):
        return raw.decode("utf-16", "replace")
    if raw[:3] == b"\xef\xbb\xbf":
        return raw[3:].decode("utf-8", "replace")
    if b"\0" in raw[:200]:
        return raw.decode("utf-16-le" if raw[1:2] == b"\0" else "utf-16-be", "replace")
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return raw.decode("cp1251", "replace")


def read_abbreviations(path: Path) -> dict[str, str]:
    """abbreviation → what it stands for."""
    raw = path.read_bytes()
    if raw[:2] == b"\x1f\x8b":
        raw = gzip.decompress(raw)
    out: dict[str, str] = {}
    heads: list[str] = []
    new = True
    for line in _decode(raw).splitlines():
        text = re.sub(r"\{.*?\}", "", re.sub(r"\[[^\]]*\]", "", line)).replace("\\", "").strip()
        if not text or line.startswith("#"):
            continue
        if line[0] not in " \t":
            heads = [text] if new else [*heads, text]
            new = False
        else:
            for h in heads:
                out[h] = f"{out[h]}; {text}" if new and h in out else text
            new = True
    return out


def explain(definition: str, abbreviations: dict[str, str]) -> str:
    """The ``[p]`` labels of an article with their meanings as tooltips."""
    def one(m: re.Match) -> str:
        full = abbreviations.get(" ".join(html.unescape(re.sub(r"<[^>]*>", "", m.group(2))).split()))
        if not full:
            return m.group(0)
        return f'<i class="p" title="{html.escape(full)}">{m.group(1)}{m.group(2)}{m.group(3)}'

    return _P.sub(one, definition)


class DSLDictionary(PyGlossaryDictionary):
    _format = "ABBYYLingvoDSL"
    format_label = "dsl"
    _unescape_terms = True

    def load(self) -> None:
        if self._loaded:
            return
        super().load()
        f = abbreviations_file(self.path)
        if f is None:
            return
        try:
            abbreviations = read_abbreviations(f)
        except (OSError, EOFError, ValueError):
            return
        for w, d in self._entries.items():
            if '<i class="p">' in d:
                self._entries[w] = explain(d, abbreviations)
