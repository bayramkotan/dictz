"""Staying up (0.4.4): what happens when something goes wrong in the window.

* An error in one click never ends the program: it is written to
  ``crash/errors.log`` and the status bar says so.
* A crash of the program itself (a graphics driver, the web engine, a voice
  engine — code outside dictz) leaves its trace in ``crash/native-*.txt``.
* ``crash/session-<edition>.json`` says what was going on. When the last
  session ended in a crash, the next start restores the tabs and leaves out the
  part that brought it down (``off``), until a newer version or "try again".
* On closing, no thread that still runs is destroyed (Qt aborts the program for
  that); the program saves everything and leaves at once.

The Rust edition has the same (``dictz-rs/src/crash.rs``), with its own files.
"""
from __future__ import annotations

import contextlib
import json
import os
import sys
import threading
import time
import traceback
from collections.abc import Callable
from pathlib import Path

from .. import __version__

FOLDER = "crash"
ERRORS = "errors.log"
MAX_LOG = 200_000
#: What can be left out after a crash.
PARTS = ("gpu", "web", "voice")
#: A session this old has started well.
SETTLED = 15.0


def decide(prev: dict | None, native: bool, version: str) -> tuple[bool, str, dict[str, str]]:
    """What the files of the last session say: did it crash, the part to leave
    out now ("" = none), and everything left out (part → version). Pure; the same
    table is tested in both editions."""
    if not prev:
        return False, "", {}
    off = {k: v for k, v in (prev.get("off") or {}).items() if k in PARTS and v == version}
    if prev.get("clean", False):
        return False, "", off
    doing, state = str(prev.get("doing") or ""), str(prev.get("state") or "")
    # ended by the system or the user (log-off, power, task manager): no trace, nothing going on
    crashed = native or bool(doing) or state == "starting"
    if not crashed:
        return False, "", off
    new = ""
    if doing in PARTS:
        new = doing
    elif state == "starting" or int(prev.get("crashes") or 0) >= 1:
        new = next((p for p in ("gpu", "web") if p not in off), "")
    if new:
        off[new] = version
    return True, new, off


def _alive(pid: int) -> bool:
    if pid <= 0 or pid == os.getpid():
        return False
    if sys.platform == "win32":
        import ctypes

        k = ctypes.windll.kernel32
        h = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return False
        code = ctypes.c_ulong()
        ok = k.GetExitCodeProcess(h, ctypes.byref(code))
        k.CloseHandle(h)
        return bool(ok) and code.value == 259  # STILL_ACTIVE
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except OSError:
        return True
    return True


class Guard:
    """One per program, made before the window."""

    def __init__(self, data_dir: Path, edition: str = "python", version: str = __version__):
        self.dir = Path(data_dir) / FOLDER
        self.edition = edition
        self.version = version
        self.session = self.dir / f"session-{edition}.json"
        self.native = self.dir / f"native-{edition}.txt"
        self.crashed = False      # the last session ended in a crash
        self.switched_off = ""    # … and this part is left out from now on
        self.off: dict[str, str] = {}
        self.on_error: Callable[[str], None] | None = None  # called on any thread
        self._crashes = 0
        self._doing = ""
        self._state = "starting"
        self._file = None
        self._lock = threading.RLock()
        self._ours = True

    # ------------------------------------------------------------ start
    def start(self) -> Guard:
        with contextlib.suppress(OSError):
            self.dir.mkdir(parents=True, exist_ok=True)
        prev = None
        with contextlib.suppress(OSError, ValueError):
            prev = json.loads(self.session.read_text(encoding="utf-8"))
        if not isinstance(prev, dict):
            prev = None
        if prev and not prev.get("clean") and _alive(int(prev.get("pid") or 0)):
            self._ours = False  # a second dictz: the files belong to the first one
            self.off = decide({**prev, "clean": True}, False, self.version)[2]
            return self
        native = False
        with contextlib.suppress(OSError):
            native = self.native.stat().st_size > 0
        self.crashed, self.switched_off, self.off = decide(prev, native, self.version)
        self._crashes = (int((prev or {}).get("crashes") or 0) + 1) if self.crashed else 0
        if native:
            with contextlib.suppress(OSError):
                os.replace(self.native, self.dir / f"last-{self.edition}.txt")
        self._write()
        return self

    def watch(self) -> None:
        """Errors and crashes go to the files from now on."""
        import faulthandler

        if self._ours:
            with contextlib.suppress(OSError, RuntimeError, ValueError):
                self._file = open(self.native, "w", encoding="utf-8")  # noqa: SIM115 — open until the end
                faulthandler.enable(self._file)
        sys.excepthook = self._hook
        threading.excepthook = lambda a: self._hook(a.exc_type, a.exc_value, a.exc_traceback)

    def _hook(self, tp, exc, tb) -> None:
        if tp is not None and issubclass(tp, KeyboardInterrupt):
            sys.__excepthook__(tp, exc, tb)
            return
        text = "".join(traceback.format_exception(tp, exc, tb))
        if sys.stderr is not None:
            with contextlib.suppress(Exception):
                sys.stderr.write(text)
        # a signal that came after its window was closed: nothing is wrong
        if isinstance(exc, RuntimeError) and "already deleted" in str(exc):
            return
        self.log(text)
        if self.on_error is not None:
            with contextlib.suppress(Exception):
                self.on_error(f"{getattr(tp, '__name__', 'Error')}: {exc}"[:200])

    def log(self, text: str) -> None:
        path = self.dir / ERRORS
        with self._lock, contextlib.suppress(OSError):
            if path.exists() and path.stat().st_size > MAX_LOG:
                old = path.read_text(encoding="utf-8", errors="replace")
                path.write_text(old[-MAX_LOG // 2:], encoding="utf-8")
            with path.open("a", encoding="utf-8") as f:
                f.write(f"--- {time.strftime('%Y-%m-%d %H:%M:%S')} {self.edition} {self.version}\n{text}\n")

    # ------------------------------------------------------------ the session file
    def _write(self, clean: bool = False) -> None:
        if not self._ours:
            return
        with self._lock, contextlib.suppress(OSError):
            tmp = self.session.with_suffix(".tmp")
            tmp.write_text(json.dumps({"pid": os.getpid(), "version": self.version, "state": self._state,
                                       "doing": self._doing, "crashes": self._crashes, "off": self.off,
                                       "clean": clean}), encoding="utf-8")
            os.replace(tmp, self.session)

    def settled(self) -> None:
        """The window has been up for a while."""
        self._state = "running"
        self._write()

    @contextlib.contextmanager
    def doing(self, part: str):
        """Around work in code that could take the program down."""
        with self._lock:
            self._doing = part
            self._write()
        try:
            yield
        finally:
            with self._lock:
                self._doing = ""
                self._write()

    def is_off(self, part: str) -> bool:
        return part in self.off

    def try_again(self) -> None:
        """Everything on again at the next start."""
        self.off = {}
        self._crashes = 0
        self._write()

    def close(self) -> None:
        """A normal end."""
        self._doing = ""
        self._write(clean=True)
        if self._file is not None:
            import faulthandler

            faulthandler.disable()
            with contextlib.suppress(OSError):
                self._file.close()
                self.native.unlink()
            self._file = None

    def summary(self) -> list[str]:
        return summary(self.dir)


def summary(folder: Path) -> list[str]:
    """The last errors for a problem report: kind and place only — a message
    could hold a word looked up or a path."""
    out: list[str] = []
    with contextlib.suppress(OSError):
        kind = place = ""
        for line in (folder / ERRORS).read_text(encoding="utf-8", errors="replace").splitlines()[-400:]:
            s = line.strip()
            if s.startswith('File "') and "dictz" in s:
                bits = s.split('"')
                place = Path(bits[1].replace("\\", "/")).name + ":" + s.partition(" line ")[2].partition(",")[0]
            elif s.startswith("panicked at "):
                kind, place = "panic", s.removeprefix("panicked at ").replace("\\", "/").rpartition("/")[2].rstrip(":")
                out.append(f"{kind} {place}")
                place = ""
            elif line and not line.startswith((" ", "-", "Traceback")) and place:
                kind = line.partition(":")[0].strip()
                if kind.replace(".", "").replace("_", "").isalnum():
                    out.append(f"{kind} {place}")
                    place = ""
    for p in sorted(folder.glob("last-*.txt")):
        with contextlib.suppress(OSError):
            first = p.read_text(encoding="utf-8", errors="replace").strip().splitlines()
            if first:
                out.append(f"{p.stem.removeprefix('last-')}: {first[0][:80]}")
    return [f"error: {x}" for x in dict.fromkeys(out[-8:])]


#: The program's guard (``None`` in the command line and in tests).
current: Guard | None = None


def is_off(part: str) -> bool:
    return current is not None and current.is_off(part)


def doing(part: str):
    return current.doing(part) if current is not None else contextlib.nullcontext()
