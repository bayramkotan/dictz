"""How articles look: the ready styles and what is set for one dictionary.

Same values as the Rust edition (``dictz-rs/src/look.rs``);
``tests/data/parity/look_golden.json`` compares the two.
"""
from __future__ import annotations

from typing import Any

#: style → factors on the reader's own numbers (line spacing, headword size,
#: air around the text), a serif face, a width in pixels (0 = the reader's)
STYLES: dict[str, dict[str, Any]] = {
    "standard": {"spacing": 1.0, "head": 1.0, "pad": 1.0, "serif": False, "width": 0},
    "compact": {"spacing": 0.86, "head": 0.92, "pad": 0.5, "serif": False, "width": 0},
    "airy": {"spacing": 1.16, "head": 1.15, "pad": 1.6, "serif": False, "width": 0},
    "book": {"spacing": 1.12, "head": 1.25, "pad": 1.4, "serif": True, "width": 760},
}
#: serif faces tried in this order
SERIF = ("Literata", "Noto Serif", "Source Serif 4", "Georgia", "DejaVu Serif", "Liberation Serif", "Times New Roman")
#: scripts with a font of their own: setting key → CSS unicode ranges
SCRIPTS: dict[str, str] = {
    "article.font_arabic": "U+0600-06FF, U+0750-077F, U+08A0-08FF, U+FB50-FDFF, U+FE70-FEFF",
    "article.font_cjk": "U+2E80-2FFF, U+3000-30FF, U+31F0-31FF, U+3400-4DBF, U+4E00-9FFF, U+AC00-D7AF, "
                        "U+F900-FAFF, U+FF00-FFEF",
    "article.font_cyrillic": "U+0370-03FF, U+0400-052F, U+1F00-1FFF, U+2DE0-2DFF, U+A640-A69F",
    "article.font_indic": "U+0900-097F, U+0980-09FF, U+0A00-0DFF, U+1CD0-1CFF, U+A8E0-A8FF",
    "article.font_hebrew": "U+0590-05FF, U+FB1D-FB4F",
}

#: what can be set for one dictionary (``view`` in dictionaries.json), in the
#: order it is written: on / off ones, then the others
VIEW_FLAGS = ("closed", "no_images", "rtl", "no_fulltext")
#: ``voice``: the language its headwords are read in ("off" = no speaker)
VIEW_TEXTS = ("font", "note", "voice")
VIEW_KEYS = (*VIEW_FLAGS, "scale", *VIEW_TEXTS)


def style(name: str) -> dict[str, Any]:
    return STYLES.get(name, STYLES["standard"])


def clean_view(d: Any) -> dict[str, Any]:
    """Only what differs from the defaults, the right types and order."""
    out: dict[str, Any] = {}
    if not isinstance(d, dict):
        return out
    for k in VIEW_FLAGS:
        if d.get(k) is True:
            out[k] = True
    scale = d.get("scale")
    if isinstance(scale, (int, float)) and not isinstance(scale, bool):
        n = max(50, min(300, int(scale)))
        if n != 100:
            out["scale"] = n
    for k in VIEW_TEXTS:
        v = d.get(k)
        if isinstance(v, str) and v.strip():
            out[k] = v.strip()
    return out
