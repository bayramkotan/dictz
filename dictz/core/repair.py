"""``dictz doctor --fix``: find what is broken and put it right (0.4.3).

Two parts. *Program parts* (this edition only): Python packages dictz works
without, but worse — the web article viewer, sound, the AI voice. *Data*
(the same in the Rust edition, ``dictz-rs/src/repair.rs``): dictionaries whose
file moved, damaged article stores, leftovers of removed dictionaries.
"""
from __future__ import annotations

import contextlib
import importlib
import os
import re
import shutil
import sqlite3
import subprocess
import sys
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from pathlib import Path

from ..storage import articles, fulltext


@dataclass
class Problem:
    kind: str  # part | moved | missing | damaged | duplicate | leftover | database
    name: str
    detail: str
    fix: str = ""  # what --fix does; "" = only the user can
    target: str = ""


# ------------------------------------------------------------------ program parts

@dataclass(frozen=True)
class Part:
    module: str
    package: str
    use: str


PARTS = (
    Part("PySide6.QtWebEngineCore", "PySide6-WebEngine", "web article viewer (pictures, tables, styles)"),
    Part("PySide6.QtMultimedia", "PySide6-Addons", "sound"),
    Part("sherpa_onnx", "sherpa-onnx>=1.12.26,<2", "AI voice of Read aloud"),
    Part("rapidfuzz", "rapidfuzz>=3.6.0", "fast did-you-mean"),
    Part("pyglossary", "pyglossary>=4.7.0,<5.0.0", "DSL and Babylon dictionaries"),
)


def missing_parts() -> list[Part]:
    out = []
    for p in PARTS:
        try:
            importlib.import_module(p.module)
        except Exception:  # noqa: BLE001 — a missing system library raises other errors too
            out.append(p)
    return out


def requirement(part: Part) -> str:
    """Qt parts must be the PySide6 that is here (another one does not load)."""
    if part.package.startswith("PySide6-"):
        with contextlib.suppress(Exception):
            import PySide6

            return f"{part.package}=={'.'.join(PySide6.__version__.split('.')[:2])}.*"
    return part.package


def install_command(parts: Iterable[Part]) -> list[str] | None:
    """The command that adds the parts to *this* copy; ``None`` when it cannot
    be changed from inside (AppImage, portable build)."""
    from .updater import detect_install

    inst = detect_install()
    reqs = [requirement(p) for p in parts]
    if inst.kind in ("appimage", "portable") or not reqs:
        return None
    if inst.kind == "pipx" and shutil.which("pipx"):
        return ["pipx", "inject", "--force", "dictz", *reqs]
    cmd = [sys.executable, "-m", "pip", "install", "--upgrade", *reqs]
    if inst.kind in ("user", "system"):
        cmd += [a for a in inst.command if a in ("--user", "--break-system-packages")]
        if inst.needs_sudo:
            cmd = ["sudo", *cmd]
    return cmd


def install_parts(parts: Iterable[Part], on_line: Callable[[str], None] | None = None) -> bool:
    cmd = install_command(parts)
    if cmd is None:
        return False
    try:
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                             errors="replace", creationflags=0x08000000 if os.name == "nt" else 0)
    except OSError as e:
        if on_line:
            on_line(str(e))
        return False
    assert p.stdout is not None
    for line in p.stdout:
        if on_line:
            on_line(line.rstrip())
    importlib.invalidate_caches()
    return p.wait() == 0


# ------------------------------------------------------------------ data

def _find_moved(path: Path, folders: Iterable[Path], known: set[str]) -> Path | None:
    """The one file with the same name in the dictionary folders."""
    from ..storage.registry import norm_path
    from .query_manager import scan_folder

    hits: dict[str, Path] = {}
    for f in folders:
        for p in scan_folder(f):
            if p.name == path.name and norm_path(p) not in known:
                hits[norm_path(p)] = p
    return next(iter(hits.values())) if len(hits) == 1 else None


def _near(path: Path) -> list[Path]:
    """Where a moved file is looked for besides the dictionary folders: its own
    folder, else the closest folder above it that is still there — never the
    whole home folder or disk."""
    d = path.parent
    while not d.is_dir() and d != d.parent:
        d = d.parent
    home = Path.home()
    return [] if d == d.parent or d == home or d in home.parents else [d]


def _damaged(store: Path) -> bool:
    try:
        con = sqlite3.connect(f"file:{store.as_posix()}?mode=ro", uri=True)
        try:
            return con.execute("PRAGMA quick_check(1)").fetchone()[0] != "ok"
        finally:
            con.close()
    except sqlite3.Error:
        return True


def _start(path: Path) -> bytes:
    try:
        with open(path, "rb") as f:
            return f.read(65536)
    except OSError:
        return b""


def _twin(r: dict, before: list[dict]) -> dict | None:
    """The dictionary of ``before`` that ``r`` repeats: as many words, and the
    same name or the same file (0.4.4)."""
    if not r["enabled"] or not r["word_count"]:
        return None

    def base(x: dict) -> str:
        return re.sub(r" \(\d+\)$", "", x["name"]).strip().lower()

    for b in before:
        if b["enabled"] and b["word_count"] == r["word_count"] and Path(b["path"]).exists() and (
                base(b) == base(r) or _start(Path(b["path"])) == _start(Path(r["path"]))):
            return b
    return None


def check_data(data_dir: Path | str, rows: list[dict], folders: Iterable[Path | str] = (),
               deep: bool = True) -> list[Problem]:
    """Everything wrong with the data folder, in list order."""
    from ..storage.registry import norm_path

    data_dir = Path(data_dir)
    out: list[Problem] = []
    known = {norm_path(r["path"]) for r in rows}
    places = [Path(f) for f in folders]
    for i, r in enumerate(rows):
        path = Path(r["path"])
        if path.exists():
            twin = _twin(r, rows[:i])
            if twin is not None:
                out.append(Problem("duplicate", r["name"], f"the same as {twin['name']}", "switch it off", r["name"]))
            store = articles.store_path(data_dir, r["id"])
            if deep and store.is_file() and _damaged(store):
                out.append(Problem("damaged", r["name"], str(store), "read the dictionary again", r["id"]))
            continue
        found = _find_moved(path, places + _near(path), known)
        if found is not None:
            out.append(Problem("moved", r["name"], str(path), f"use {found}", str(found)))
        else:
            out.append(Problem("missing", r["name"], str(path)))
    ids = {r["id"] for r in rows}
    for d in (articles.STORE_DIR, fulltext.INDEX_DIR):
        for f in sorted((data_dir / d).glob("*.db")):
            if f.stem not in ids:
                size = f.stat().st_size if f.exists() else 0
                out.append(Problem("leftover", f"{d}/{f.name}", f"{size / 1048576:.1f} MB", "delete", str(f)))
    if deep:
        for db in ("dictz_index.db", "dictz_history.db"):
            p = data_dir / db
            if p.is_file() and _damaged(p):
                out.append(Problem("database", db, str(p), "set it aside and start a new one", str(p)))
    return out


def fix_data(problem: Problem, index, reopen: Callable[[str], None] | None = None) -> bool:
    """Put one problem right; ``index`` is the open IndexStore. False = not possible."""
    data_dir = index.db_path.parent
    if problem.kind == "moved":
        from ..storage.registry import path_id
        from .groups import Groups

        row = index.get_dictionary(problem.name)
        index.registry.relocate(problem.name, problem.target)
        if row is not None:
            Groups(data_dir).replace_id(row["id"], path_id(problem.target))
            for p in (articles.store_path(data_dir, row["id"]), fulltext.index_path(data_dir, row["id"])):
                with contextlib.suppress(OSError):
                    p.unlink()
        if reopen is not None:
            reopen(problem.name)
        return True
    if problem.kind == "damaged":
        for p in (articles.store_path(data_dir, problem.target), fulltext.index_path(data_dir, problem.target)):
            with contextlib.suppress(FileNotFoundError):
                p.unlink()
        index.registry._edit(problem.name, stamp="")
        if reopen is not None:
            reopen(problem.name)
        return True
    if problem.kind == "duplicate":
        index.registry.set_enabled(problem.name, False)
        return True
    if problem.kind == "leftover":
        with contextlib.suppress(OSError):
            Path(problem.target).unlink()
            return True
        return False
    if problem.kind == "database":
        index.close()
        p = Path(problem.target)
        with contextlib.suppress(OSError):
            os.replace(p, p.with_name(p.name + ".broken"))
            index.open()
            return True
        index.open()
    return False
