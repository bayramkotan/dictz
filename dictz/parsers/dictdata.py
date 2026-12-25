"""The ``.dict`` / ``.dict.dz`` data of a StarDict dictionary, read article
by article instead of all at once (0.2.9): a plain ``.dict`` is read at the
article's offset; a dictzip ``.dict.dz`` (gzip with the ``RA`` chunk table,
what ``dictzip`` and dictz's own builds write) decompresses only the chunks an
article lies in. Any other gzip is read whole, as before.

Same rules as ``dictz-rs/src/dictdata.rs``.
"""
from __future__ import annotations

import gzip
import os
import struct
import threading
import zlib
from collections import OrderedDict
from pathlib import Path

CACHE = 8  # decompressed chunks kept (a chunk is about 58 KB)


def read_part(f, n: int) -> bytes:
    """At most ``n`` bytes. ``f.read(n)`` makes room for all of them first,
    and a damaged file can say that a word's article is 4 GB long."""
    if n > 1 << 20:
        n = max(0, min(n, os.fstat(f.fileno()).st_size - f.tell()))
    return f.read(n)


class DictData:
    """``read(offset, size)`` → the article's bytes."""

    def __init__(self, plain: Path, dz: Path):
        self._lock = threading.Lock()
        self._mem: bytes | None = None
        self._path: Path | None = None  # opened for each read: no file stays locked on Windows
        self._chunk_len = 0
        self._starts: list[int] = []
        self._cache: OrderedDict[int, bytes] = OrderedDict()
        if plain.exists():
            self._path = plain
            self.kind = "plain"
            return
        if not dz.exists():
            raise FileNotFoundError(f"Missing .dict or .dict.dz file near {plain}")
        with open(dz, "rb") as f:
            table = dictzip_table(f)
        if table is None:
            with gzip.open(dz, "rb") as g:
                self._mem = g.read()
            self.kind = "memory"
        else:
            self._path = dz
            self._chunk_len, self._starts = table
            self.kind = "dictzip"

    @classmethod
    def from_bytes(cls, data: bytes) -> DictData:
        d = cls.__new__(cls)
        d._lock = threading.Lock()
        d._mem, d._path, d._chunk_len, d._starts, d._cache = data, None, 0, [], OrderedDict()
        d.kind = "memory"
        return d

    def read(self, offset: int, size: int) -> bytes:
        if self._mem is not None:
            return self._mem[offset:offset + size]
        with self._lock:
            if self._path is None:
                return b""
            try:
                with open(self._path, "rb") as f:
                    if self.kind == "plain":
                        f.seek(offset)
                        return read_part(f, size)
                    return self._read_dz(f, offset, size)
            except OSError:
                return b""

    def _read_dz(self, f, offset: int, size: int) -> bytes:
        out = bytearray()
        pos, end = offset, offset + size
        while pos < end:
            i = pos // self._chunk_len
            c = self._chunk(f, i)
            start = pos - i * self._chunk_len
            if c is None or start >= len(c):
                break
            stop = min(end - i * self._chunk_len, len(c))
            out += c[start:stop]
            pos = i * self._chunk_len + stop
        return bytes(out)

    def _chunk(self, f, i: int) -> bytes | None:
        if i in self._cache:
            self._cache.move_to_end(i)
            return self._cache[i]
        if i + 1 >= len(self._starts):
            return None
        a, b = self._starts[i], self._starts[i + 1]
        f.seek(a)
        raw = read_part(f, b - a)
        try:
            data = zlib.decompressobj(-15).decompress(raw)
        except zlib.error:
            return None
        self._cache[i] = data
        if len(self._cache) > CACHE:
            self._cache.popitem(last=False)
        return data

    def close(self) -> None:
        with self._lock:
            self._path = None
            self._mem = None
            self._cache.clear()


def dictzip_table(f) -> tuple[int, list[int]] | None:
    """The chunk length and the file offsets of the chunks of a dictzip
    file (plus the end of the last one); ``None`` for any other file."""
    head = f.read(12)
    if len(head) < 12 or head[:3] != b"\x1f\x8b\x08" or not head[3] & 4:
        return None
    flags = head[3]
    (xlen,) = struct.unpack("<H", head[10:12])
    extra = f.read(xlen)
    table = None
    p = 0
    while p + 4 <= len(extra):
        si, (n,) = extra[p:p + 2], struct.unpack("<H", extra[p + 2:p + 4])
        body = extra[p + 4:p + 4 + n]
        if si == b"RA" and len(body) >= 6:
            _ver, chlen, chcnt = struct.unpack("<HHH", body[:6])
            if len(body) < 6 + 2 * chcnt or not chlen:
                return None
            table = (chlen, list(struct.unpack(f"<{chcnt}H", body[6:6 + 2 * chcnt])))
        p += 4 + n
    if table is None:
        return None
    pos = 12 + xlen
    for flag in (8, 16):  # FNAME, FCOMMENT: zero-terminated
        if flags & flag:
            while True:
                b = f.read(1)
                pos += 1
                if not b or b == b"\x00":
                    break
    if flags & 2:  # FHCRC
        pos += 2
    chlen, sizes = table
    starts = [pos]
    for s in sizes:
        pos += s
        starts.append(pos)
    return chlen, starts


def write_dictzip(data: bytes, path: Path, chunk_len: int = 58315) -> None:
    """Write ``data`` as a dictzip ``.dict.dz`` (what ``dictzip`` writes; any
    gzip reader reads it too). Used by tests and ``tools/wiktionary_build.py``."""
    z = zlib.compressobj(9, zlib.DEFLATED, -15)
    chunks = []
    for i in range(0, len(data), chunk_len):
        chunks.append(z.compress(data[i:i + chunk_len]) + z.flush(zlib.Z_FULL_FLUSH))
    tail = z.flush(zlib.Z_FINISH)
    # the RA field holds at most (65535 - 10) / 2 chunk sizes
    if len(chunks) > 32000 or any(len(c) > 0xFFFF for c in chunks):
        raise ValueError("too big for one dictzip file")
    ra = struct.pack("<HHH", 1, chunk_len, len(chunks)) + b"".join(struct.pack("<H", len(c)) for c in chunks)
    extra = b"RA" + struct.pack("<H", len(ra)) + ra
    with open(path, "wb") as f:
        f.write(b"\x1f\x8b\x08\x04\x00\x00\x00\x00\x02\x03")
        f.write(struct.pack("<H", len(extra)) + extra)
        for c in chunks:
            f.write(c)
        f.write(tail)
        f.write(struct.pack("<II", zlib.crc32(data) & 0xFFFFFFFF, len(data) & 0xFFFFFFFF))
