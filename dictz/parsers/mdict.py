"""MDict ``.mdx`` dictionaries and ``.mdd`` resource files (0.3.5, formats I b).

Read by dictz itself (no extra package), the same way as
``dictz-rs/src/mdict.rs``; ``tests/data/parity/mdict_golden.json`` checks both.

The file: a UTF-16 header (``<Dictionary GeneratedByEngineVersion="2.0"
Encrypted="2" Encoding="UTF-8" Title=… Description=…>``), the key section
(block table, then blocks of ``record offset + key``), the record section
(block table, then the compressed records). Version 2 uses 8-byte numbers,
1.x 4-byte. Blocks are stored (type 0), LZO (type 1, 0.4.3) or zlib (type 2);
record encryption (``Encrypted`` bit 1, a registration key) are not supported
and say so. ``Encrypted`` bit 2 only scrambles the key table and is undone.

Only the keys are read when the dictionary opens; a record block is
decompressed when an article in it is shown (the last one is kept).
``@@@LINK=word`` articles show that word's article; the same headword more
than once gives one article, ``<hr>`` between.
"""
from __future__ import annotations

import re
import struct
import threading
import zlib
from pathlib import Path

from .dictdata import read_part
from .pyglossary_base import BROKEN, PyGlossaryDictionary, PyGlossaryError

# --------------------------------------------------------------- ripemd-128

_R = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5, 2, 14, 11, 8,
      3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4, 13, 3, 7, 15, 14, 5, 6, 2]
_RP = [5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12, 4, 9, 1, 2,
       15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5, 12, 2, 13, 9, 7, 10, 14]
_S = [11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15, 9, 11, 7, 13, 12,
      11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14, 15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12]
_SP = [8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12, 7, 6, 15, 13, 11,
       9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14, 6, 14, 6, 9, 12, 9, 12, 5, 15, 8]
_M = 0xFFFFFFFF


def _f(j: int, x: int, y: int, z: int) -> int:
    if j < 16:
        return x ^ y ^ z
    if j < 32:
        return (x & y) | (z & ~x & _M)
    if j < 48:
        return (x | (~y & _M)) ^ z
    return (x & z) | (y & ~z & _M)


def _rol(s: int, x: int) -> int:
    return ((x << s) | (x >> (32 - s))) & _M


def ripemd128(message: bytes) -> bytes:
    """RIPEMD-128 (MDict derives its key-table key with it)."""
    k = (0x00000000, 0x5A827999, 0x6ED9EBA1, 0x8F1BBCDC)
    kp = (0x50A28BE6, 0x5C4DD124, 0x6D703EF3, 0x00000000)
    h = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476]
    pad = 64 - ((len(message) - 56) % 64)
    msg = message + b"\x80" + b"\x00" * (pad - 1) + struct.pack("<Q", len(message) * 8)
    for off in range(0, len(msg), 64):
        x = struct.unpack("<16L", msg[off:off + 64])
        a, b, c, d = h
        ap, bp, cp, dp = h
        for j in range(64):
            t = _rol(_S[j], (a + _f(j, b, c, d) + x[_R[j]] + k[j // 16]) & _M)
            a, d, c, b = d, c, b, t
            t = _rol(_SP[j], (ap + _f(63 - j, bp, cp, dp) + x[_RP[j]] + kp[j // 16]) & _M)
            ap, dp, cp, bp = dp, cp, bp, t
        t = (h[1] + c + dp) & _M
        h[1] = (h[2] + d + ap) & _M
        h[2] = (h[3] + a + bp) & _M
        h[3] = (h[0] + b + cp) & _M
        h[0] = t
    return struct.pack("<4L", *h)


# --------------------------------------------------------------- the file


class MdictError(PyGlossaryError):
    pass


def lzo1x(data: bytes) -> bytes:
    """Unpack an LZO1X block (type 1 of older MDicts; 0.4.3)."""
    out = bytearray()
    at = 0

    def byte() -> int:
        nonlocal at
        at += 1
        return data[at - 1]

    def longer(low: int) -> int:
        """A length continued in the next bytes (0 = 255 more)."""
        n = 0
        while (b := byte()) == 0:
            n += 255
        return n + low + b

    def literal(n: int) -> None:
        nonlocal at
        if at + n > len(data):
            raise IndexError
        out.extend(data[at:at + n])
        at += n

    try:
        state = 0  # literals copied just before: 0 … 3, or 4 = a run
        if data[0] > 17:
            n = byte() - 17
            literal(n)
            state = min(n, 4)
        while True:
            t = byte()
            if t < 16:
                if state == 0:
                    literal((t or longer(15)) + 3)
                    state = 4
                    continue
                back = 1 + (t >> 2) + (byte() << 2)
                n = 2
                if state == 4:
                    back += 0x800
                    n = 3
                state = t & 3
            elif t >= 64:
                back = 1 + ((t >> 2) & 7) + (byte() << 3)
                n = (t >> 5) + 1
                state = t & 3
            else:
                if t >= 32:
                    n = ((t & 31) or longer(31)) + 2
                    back = 1
                else:
                    n = ((t & 7) or longer(7)) + 2
                    back = (t & 8) << 11
                low = byte()
                low |= byte() << 8
                back += low >> 2
                state = low & 3
                if t < 32:
                    if back == 0:
                        return bytes(out)
                    back += 0x4000
            if back > len(out):
                raise IndexError
            for _ in range(n):  # may overlap what it writes
                out.append(out[-back])
            literal(state)
    except IndexError:
        raise MdictError("broken LZO block") from None


def _block(data: bytes) -> bytes:
    """One stored / zlib block (4-byte type, 4-byte checksum, data)."""
    kind = struct.unpack("<L", data[:4])[0] if len(data) >= 4 else -1
    if kind == 0:
        return data[8:]
    if kind == 2:
        return zlib.decompress(data[8:])
    if kind == 1:
        return lzo1x(data[8:])
    raise MdictError(f"unknown MDict block type {kind}")


def _unscramble(info: bytes) -> bytes:
    """Undo ``Encrypted`` bit 2 on the key-block table."""
    key = ripemd128(info[4:8] + struct.pack("<L", 0x3695))
    out = bytearray()
    prev = 0x36
    for i, b in enumerate(info[8:]):
        t = ((b >> 4) | (b << 4)) & 0xFF
        out.append(t ^ prev ^ (i & 0xFF) ^ key[i % len(key)])
        prev = b
    return info[:8] + bytes(out)


def _header(raw: bytes) -> dict[str, str]:
    text = raw.decode("utf-16-le", "replace").rstrip("\x00")
    import html

    return {k: html.unescape(v) for k, v in re.findall(r'(\w+)="([^"]*)"', text)}


def _codec(name: str, is_mdd: bool) -> str:
    if is_mdd:
        return "utf-16-le"
    n = name.strip().upper()
    if n in ("", "UTF8", "UTF-8"):
        return "utf-8"
    if n.startswith("UTF-16") or n == "UTF16":
        return "utf-16-le"
    if n in ("GBK", "GB2312", "GB18030"):
        return "gb18030"
    if n == "BIG5":
        return "big5"
    return "utf-8"


class MdictFile:
    """The keys of an .mdx / .mdd and its records on demand."""

    def __init__(self, path: Path):
        self.path = Path(path)
        self.is_mdd = self.path.suffix.lower() == ".mdd"
        self._lock = threading.Lock()
        self._cache: tuple[int, bytes] | None = None
        with open(self.path, "rb") as fh:
            data = fh.read(4)
            n = struct.unpack(">L", data)[0]
            self.info = _header(read_part(fh, n))
            fh.read(4)
            try:
                self.version = float(self.info.get("GeneratedByEngineVersion", "2.0") or "2.0")
            except ValueError:
                self.version = 2.0
            enc = self.info.get("Encrypted", "0") or "0"
            self.encrypted = 1 if enc.lower() == "yes" else (int(enc) if enc.isdigit() else 0)
            self.codec = _codec(self.info.get("Encoding", ""), self.is_mdd)
            self.keys = self._read_keys(fh)
            self._read_record_table(fh)

    def _num(self, b: bytes, at: int) -> int:
        w = 8 if self.version >= 2 else 4
        return int.from_bytes(b[at:at + w], "big")

    def _read_keys(self, fh) -> list[tuple[int, str]]:
        v2 = self.version >= 2
        w = 8 if v2 else 4
        head = fh.read(5 * w if v2 else 4 * w)
        if v2:
            fh.read(4)
            nblocks, _nentries, _info_dec, info_size, kb_size = (self._num(head, i * w) for i in range(5))
        else:
            nblocks, _nentries, info_size, kb_size = (self._num(head, i * w) for i in range(4))
        info = read_part(fh, info_size)
        if v2:
            if self.encrypted & 2:
                info = _unscramble(info)
            info = _block(info)
        wide = self.codec == "utf-16-le"
        cw = 2 if wide else 1
        sizes: list[int] = []
        i = 0
        for _ in range(nblocks):
            if i >= len(info):
                break
            i += w  # entries in the block
            for _end in range(2):  # first and last key
                if v2:
                    n = int.from_bytes(info[i:i + 2], "big")
                    i += 2 + (n + 1) * cw
                else:
                    n = info[i]
                    i += 1 + n * cw
            sizes.append(self._num(info, i))
            i += 2 * w
        blocks = read_part(fh, kb_size)
        keys: list[tuple[int, str]] = []
        pos = 0
        for comp in sizes:
            raw = _block(blocks[pos:pos + comp])
            pos += comp
            j = 0
            while j < len(raw):
                off = self._num(raw, j)
                j += w
                if wide:
                    e = j
                    while True:  # the next aligned 2-byte NUL
                        e = raw.find(b"\x00\x00", e)
                        if e < 0:
                            e = len(raw)
                            break
                        if (e - j) % 2 == 0:
                            break
                        e += 1
                    text = raw[j:e].decode("utf-16-le", "replace")
                    j = e + 2
                else:
                    e = raw.find(b"\x00", j)
                    e = len(raw) if e < 0 else e
                    text = raw[j:e].decode(self.codec, "replace")
                    j = e + 1
                keys.append((off, text))
        return keys

    def _read_record_table(self, fh) -> None:
        w = 8 if self.version >= 2 else 4
        head = fh.read(4 * w)
        nblocks, _n, info_size, _size = (self._num(head, i * w) for i in range(4))
        info = read_part(fh, info_size)
        self.blocks: list[tuple[int, int, int, int]] = []  # file offset, comp, decomp start, decomp size
        file_at = fh.tell()
        dec_at = 0
        for b in range(min(nblocks, len(info) // (2 * w))):
            comp, dec = self._num(info, b * 2 * w), self._num(info, b * 2 * w + w)
            self.blocks.append((file_at, comp, dec_at, dec))
            file_at += comp
            dec_at += dec
        self.total = dec_at
        ends = sorted({off for off, _ in self.keys} | {self.total})
        self._next = dict(zip(ends, ends[1:], strict=False))

    def record(self, offset: int) -> bytes:
        """The record that starts at ``offset`` (in the decompressed stream)."""
        end = self._next.get(offset, self.total)
        out = b""
        with self._lock:
            for k, (file_at, comp, start, size) in enumerate(self.blocks):
                if start + size <= offset or start >= end:
                    continue
                if self._cache and self._cache[0] == k:
                    data = self._cache[1]
                else:
                    with open(self.path, "rb") as fh:
                        fh.seek(file_at)
                        try:
                            data = _block(read_part(fh, comp))
                        except BROKEN:
                            data = b""  # a damaged block: the other articles still open
                    self._cache = (k, data)
                out += data[max(0, offset - start):end - start]
        return out

    def text(self, offset: int) -> str:
        return self.record(offset).decode(self.codec, "replace").rstrip("\x00").strip()


class MdictDictionary(PyGlossaryDictionary):
    """An .mdx; its .mdd (same name) gives pictures, sounds and CSS."""

    format_label = "mdict"

    def load(self) -> None:
        if self._loaded:
            return
        if not self.path.exists():
            raise PyGlossaryError(f"File not found: {self.path}")
        try:
            self._mdx = MdictFile(self.path)
        except BROKEN as exc:
            raise PyGlossaryError(f"{self.path}: {exc}") from exc
        info = self._mdx.info
        title = (info.get("Title") or "").strip()
        if not title or title.lower() in ("title (no html code allowed)", "title"):
            title = self.path.stem
        self.metadata.name = title
        desc = info.get("Description") or ""
        self.metadata.description = " ".join(re.sub(r"<[^>]*>", "", desc).split())
        self._offsets: dict[str, list[int]] = {}
        for off, key in self._mdx.keys:
            word = key.strip()
            if not word:
                continue
            self._offsets.setdefault(word, []).append(off)
            self._entries.setdefault(word, "")
        self.metadata.word_count = len(self._entries)
        self._sorted_words = sorted(self._entries.keys(), key=str.lower)
        self._loaded = True

    def article(self, word: str, depth: int = 0) -> str:
        parts = []
        for off in self._offsets.get(word, []):
            t = self._mdx.text(off)
            if t.startswith("@@@LINK=") and depth < 5:
                target = t[8:].strip()
                t = self.article(target, depth + 1) if target in self._offsets else target
            parts.append(t)
        return "<hr>".join(parts)

    def _entry_for(self, word: str):
        from .base import DictionaryEntry

        return DictionaryEntry(headword=word, definition=self.article(word), dictionary_id=self.metadata.name,
                               score=1.0)


def mdd_lookup(mdd: Path, name: str) -> bytes | None:
    """A resource file of an .mdd ("apple.png", "\\\\img\\\\a.png" …) or None."""
    try:
        f = _mdd_cache(mdd)
    except (OSError, ValueError, struct.error, zlib.error, MdictError):
        return None
    want = "\\" + name.replace("/", "\\").lstrip("\\")
    off = f[1].get(want.lower())
    return f[0].record(off) if off is not None else None


_MDD: dict[str, tuple[MdictFile, dict[str, int]]] = {}


def _mdd_cache(mdd: Path) -> tuple[MdictFile, dict[str, int]]:
    key = str(mdd)
    if key not in _MDD:
        m = MdictFile(mdd)
        _MDD[key] = (m, {k.lower(): off for off, k in m.keys})
    return _MDD[key]
