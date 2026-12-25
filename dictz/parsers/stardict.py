"""StarDict format parser."""
from __future__ import annotations

import gzip
import html
import struct
from pathlib import Path
from typing import Iterator

from .base import Dictionary, DictionaryEntry, sort_synonyms, synonym_targets
from .dictdata import DictData


class StarDictError(Exception):
    """Raised when a StarDict file is malformed or unsupported."""


class StarDictDictionary(Dictionary):
    def __init__(self, path: Path | str):
        super().__init__(path)
        if self.path.suffix.lower() != ".ifo":
            ifo_candidate = self.path.with_suffix(".ifo")
            if ifo_candidate.exists():
                self.path = ifo_candidate
            else:
                raise StarDictError(f"No .ifo file found alongside {self.path}")

        self._basepath = self.path.with_suffix("")
        self._idx_offset_bits = 32
        self._index: dict[str, tuple[int, int]] = {}
        self._sorted_words: list[str] = []
        self._idx_order: list[str] = []  # every .idx entry in file order (the .syn refers to it)
        self._synonyms: list[tuple[str, str]] = []
        self._dict_data: DictData | None = None  # read article by article (0.2.9)
        self._type_seq = ""  # sametypesequence from the .ifo ("" = each field carries its type)
        self.metadata.format = "stardict"

    def load(self) -> None:
        if self._loaded:
            return
        self._parse_ifo()
        self._parse_idx()
        self._parse_syn()
        self._load_dict_data()
        self.metadata.word_count = len(self._index)
        self._sorted_words = sorted(self._index.keys(), key=str.lower)
        self._loaded = True

    def _parse_ifo(self) -> None:
        ifo_path = self._basepath.with_suffix(".ifo")
        raw = ifo_path.read_bytes()
        try:
            text = raw.decode("utf-8")
        except UnicodeDecodeError:  # old dictionaries were written in a legacy code page
            text = raw.decode("latin-1")
        text = text.removeprefix("\ufeff")
        lines = text.splitlines()
        if not lines or not lines[0].startswith("StarDict's dict ifo file"):
            raise StarDictError(f"Not a valid StarDict .ifo: {ifo_path}")
        kv: dict[str, str] = {}
        for line in lines[1:]:
            if "=" not in line:
                continue
            key, _, value = line.partition("=")
            kv[key.strip()] = value.strip()
        self.metadata.name = kv.get("bookname", self.path.stem)
        self.metadata.description = kv.get("description", "")
        self.metadata.author = kv.get("author", "")
        self._type_seq = kv.get("sametypesequence", "")
        offset_bits = kv.get("idxoffsetbits", "32")
        try:
            self._idx_offset_bits = int(offset_bits)
        except ValueError:
            self._idx_offset_bits = 32
        if self._idx_offset_bits not in (32, 64):
            raise StarDictError(f"Unsupported idxoffsetbits: {self._idx_offset_bits}")

    def _parse_idx(self) -> None:
        idx_path = self._basepath.with_suffix(".idx")
        if not idx_path.exists():
            gz_path = self._basepath.with_suffix(".idx.gz")
            if gz_path.exists():
                with gzip.open(gz_path, "rb") as f:
                    data = f.read()
            else:
                raise StarDictError(f"Missing .idx file: {idx_path}")
        else:
            data = idx_path.read_bytes()
        offset_size = self._idx_offset_bits // 8
        entry_tail_size = offset_size + 4
        offset_fmt = ">I" if self._idx_offset_bits == 32 else ">Q"
        pos = 0
        n = len(data)
        while pos < n:
            null_pos = data.find(b"\x00", pos)
            if null_pos == -1 or null_pos + 1 + entry_tail_size > n:
                break
            try:
                word = data[pos:null_pos].decode("utf-8")
            except UnicodeDecodeError:
                word = data[pos:null_pos].decode("utf-8", errors="replace")
            tail_start = null_pos + 1
            offset = struct.unpack(offset_fmt, data[tail_start : tail_start + offset_size])[0]
            size = struct.unpack(">I", data[tail_start + offset_size : tail_start + entry_tail_size])[0]
            if word and word not in self._index:
                self._index[word] = (offset, size)
            self._idx_order.append(word)
            pos = tail_start + entry_tail_size

    def _parse_syn(self) -> None:
        """``.syn``: ``synonym\\0`` + the 32-bit number of an ``.idx`` entry
        (in file order). A synonym that is a headword itself is left out."""
        data = b""
        for ext in (".syn", ".syn.dz"):
            p = Path(str(self._basepath) + ext)
            if p.is_file():
                if ext.endswith(".dz"):
                    with gzip.open(p, "rb") as f:
                        data = f.read()
                else:
                    data = p.read_bytes()
                break
        pairs = []
        pos, n = 0, len(data)
        while pos < n:
            nul = data.find(b"\x00", pos)
            if nul == -1 or nul + 5 > n:
                break
            word = data[pos:nul].decode("utf-8", errors="replace")
            (i,) = struct.unpack(">I", data[nul + 1:nul + 5])
            pos = nul + 5
            if word and i < len(self._idx_order) and word not in self._index:
                target = self._idx_order[i]
                if target in self._index:
                    pairs.append((word, target))
        self._synonyms = sort_synonyms(pairs)

    def synonyms(self) -> list[tuple[str, str]]:
        if not self._loaded:
            self.load()
        return list(self._synonyms)

    def _load_dict_data(self) -> None:
        dict_path = self._basepath.with_suffix(".dict")
        dz_path = Path(str(self._basepath) + ".dict.dz")
        try:
            self._dict_data = DictData(dict_path, dz_path)
        except FileNotFoundError:
            raise StarDictError(f"Missing .dict or .dict.dz file near {self._basepath}") from None

    def lookup(self, word: str, exact: bool = True) -> list[DictionaryEntry]:
        if not self._loaded:
            self.load()
        results: list[DictionaryEntry] = []
        if word in self._index:
            results.append(self._entry_for(word))
        if not results:
            word_lower = word.lower()
            for indexed_word in self._sorted_words:
                if indexed_word.lower() == word_lower:
                    results.append(self._entry_for(indexed_word))
                    break
        if not results and self._synonyms:
            results = [self._entry_for(t) for t in synonym_targets(self._synonyms, word)]
        if not exact and not results:
            word_lower = word.lower()
            for indexed_word in self._sorted_words:
                if indexed_word.lower().startswith(word_lower):
                    results.append(self._entry_for(indexed_word))
                    if len(results) >= 50:
                        break
        return results

    def _entry_for(self, word: str) -> DictionaryEntry:
        offset, size = self._index[word]
        assert self._dict_data is not None
        raw = self._dict_data.read(offset, size)
        definition = render_fields(split_fields(raw, self._type_seq))
        return DictionaryEntry(
            headword=word,
            definition=definition,
            dictionary_id=self.metadata.name,
            score=1.0,
        )

    def iter_entries(self) -> Iterator[DictionaryEntry]:
        if not self._loaded:
            self.load()
        for word in self._sorted_words:
            yield self._entry_for(word)

    def close(self) -> None:
        if self._dict_data is not None:
            self._dict_data.close()
        self._dict_data = None
        self._index.clear()
        self._sorted_words.clear()
        self._idx_order.clear()
        self._synonyms = []
        super().close()


# Field types whose data is text (StarDict docs: m l g t x y k w h n r).
_TEXT_TYPES = "mlgtxykwhn"
_HTML_TYPES = "hg"


def split_fields(raw: bytes, seq: str) -> list[tuple[str, bytes]]:
    """Split one ``.dict`` article into ``(type, data)`` fields.

    With ``sametypesequence`` the types come from the ``.ifo`` and the last
    field has no terminator. Without it every field starts with its type
    letter; when the data does not follow that layout exactly (many
    dictionaries simply store the text), the whole article is plain text."""
    if seq:
        fields, pos = [], 0
        for i, t in enumerate(seq):
            last = i == len(seq) - 1
            if t.isupper():
                if last:
                    data, pos = raw[pos:], len(raw)
                elif pos + 4 <= len(raw):
                    (size,) = struct.unpack(">I", raw[pos:pos + 4])
                    data, pos = raw[pos + 4:pos + 4 + size], pos + 4 + size
                else:
                    break
            elif last:
                data, pos = raw[pos:], len(raw)
            else:
                nul = raw.find(b"\x00", pos)
                end = len(raw) if nul == -1 else nul
                data, pos = raw[pos:end], end + 1
            fields.append((t, data))
        return fields
    fields, pos, n = [], 0, len(raw)
    while pos < n:
        t = chr(raw[pos])
        if t.isupper() and t in "WPX":
            if pos + 5 > n:
                break
            (size,) = struct.unpack(">I", raw[pos + 1:pos + 5])
            if pos + 5 + size > n:
                break
            fields.append((t, raw[pos + 5:pos + 5 + size]))
            pos += 5 + size
        elif t in _TEXT_TYPES or t == "r":
            nul = raw.find(b"\x00", pos + 1)
            if nul == -1:
                break
            fields.append((t, raw[pos + 1:nul]))
            pos = nul + 1
        else:
            break
    if pos != n or not fields:
        return [("m", raw)]
    return fields


def render_fields(fields: list[tuple[str, bytes]]) -> str:
    """Join the text fields of an article; binary fields are left out. When
    one of them is HTML, the plain ones are escaped so the result stays HTML."""
    parts = [(t, d.decode("utf-8", errors="replace")) for t, d in fields if t in _TEXT_TYPES]
    if len(parts) == 1 and parts[0][0] != "t":
        return parts[0][1]
    if any(t in _HTML_TYPES for t, _ in parts):
        out = []
        for t, text in parts:
            if t in _HTML_TYPES:
                out.append(text)
            else:
                esc = html.escape(text).replace("\n", "<br>")
                out.append(f"[{esc}]" if t == "t" else esc)
        return "<br>".join(out)
    return "\n".join(f"[{text}]" if t == "t" else text for t, text in parts)
