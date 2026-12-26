"""Databases of dictz's own that open again after a power cut (0.4.4).

A damaged file is put aside as ``NAME.broken`` (one is kept) and a new one is
made: the index is built again from the dictionaries, of the history and the
favourites everything that can still be read is copied over. Before 0.4.4 dictz
did not start any more. Same as ``dictz-rs/src/safedb.rs``.
"""
from __future__ import annotations

import os
import sqlite3
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path
from typing import TypeVar

T = TypeVar("T")
_SIDE = ("-wal", "-shm", "-journal")


def damaged(exc: BaseException) -> bool:
    """Is the file itself broken (not: locked, disk full, no permission)?"""
    code = getattr(exc, "sqlite_errorcode", None)  # Python 3.11+
    if code is not None:
        return code & 0xFF in (11, 26)  # SQLITE_CORRUPT, SQLITE_NOTADB
    text = str(exc)
    return isinstance(exc, sqlite3.DatabaseError) and ("malformed" in text or "not a database" in text)


def put_aside(path: Path) -> Path:
    """``dictz_index.db`` → ``dictz_index.db.broken``."""
    broken = path.with_name(path.name + ".broken")
    for s in _SIDE:
        with suppress(OSError):
            os.replace(f"{path}{s}", f"{broken}{s}")
    os.replace(path, broken)
    return broken


def check(path: Path) -> bool:
    """A thorough look (after a crash): ``False`` = damaged."""
    if not path.is_file():
        return True
    try:
        con = sqlite3.connect(str(path))
        try:
            return con.execute("PRAGMA quick_check(1)").fetchone()[0] == "ok"
        finally:
            con.close()
    except sqlite3.DatabaseError as exc:
        return not damaged(exc)


def open_or_renew(path: Path, connect: Callable[[], T], thorough: bool = False) -> tuple[T, Path | None]:
    """``connect()``; when the file is damaged: it is put aside and ``connect()``
    makes a new one. Returns the damaged file too (``None`` = all was well)."""
    if thorough and not check(path):
        broken = put_aside(path)
        return connect(), broken
    try:
        return connect(), None
    except sqlite3.DatabaseError as exc:
        if not damaged(exc):
            raise
    broken = put_aside(path)
    return connect(), broken


def rows_left(broken: Path, sql: str) -> list[tuple]:
    """The rows of ``sql`` that can still be read, up to the damaged place."""
    out: list[tuple] = []
    try:
        con = sqlite3.connect(str(broken))
    except sqlite3.Error:
        return out
    try:
        for row in con.execute(sql):
            out.append(tuple(row))
    except sqlite3.Error:
        pass
    finally:
        con.close()
    return out
