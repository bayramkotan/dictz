"""Sorun bildir (0.4.4): what a problem report says about this computer, and
the page it is sent from. No word looked up, no path and no dictionary name is
in it; the user sees the text before anything is sent. The Rust edition has
the same (``dictz-rs/src/report.rs``)."""
from __future__ import annotations

import contextlib
import platform
import sys
from collections import Counter
from urllib.parse import quote

from .. import __version__

ISSUES = "https://github.com/kotan-tech/dictz/issues/new"


def build(edition: str, system: str, language: str, rows: list[dict], problems: list, extra: list[str] = ()) -> str:
    """The text under the user's own words."""
    kinds = Counter(r["format"] for r in rows)
    lines = [f"- dictz {__version__} ({edition})", f"- {system}", f"- interface: {language}",
             f"- dictionaries: {len(rows)}, on: {sum(bool(r['enabled']) for r in rows)}"
             + "".join(f", {k}: {n}" for k, n in sorted(kinds.items()))]
    lines += [f"- {x}" for x in extra]
    lines += [f"- doctor: {k} × {n}" for k, n in sorted(Counter(p.kind for p in problems).items())]
    return "\n".join(lines) + "\n"


def here() -> tuple[str, str, list[str]]:
    """Edition, operating system, versions of the parts."""
    extra = [f"Python {platform.python_version()}"]
    try:
        import PySide6

        extra.append(f"PySide6 {PySide6.__version__}")
    except ImportError:
        pass
    name = platform.system().replace("Darwin", "macOS")
    if sys.platform.startswith("linux"):
        with contextlib.suppress(OSError):
            name = platform.freedesktop_os_release().get("PRETTY_NAME", name)
    return "python", f"{name} {platform.release()} {platform.machine()}", extra


def issue_url(title: str, text: str) -> str:
    """The new-issue page with the text filled in (a browser takes about 8000 letters)."""
    return f"{ISSUES}?title={quote(title[:120], safe='')}&body={quote(text[:3000], safe='')}"
