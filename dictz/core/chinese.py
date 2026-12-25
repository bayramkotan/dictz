"""Simplified ↔ traditional Chinese (0.4.4): 漢語 finds 汉语 and the other way
round, whichever writing a dictionary uses.

The characters come from OpenCC (Apache 2.0): ``resources/chinese.txt``, first
line traditional-simplified pairs, second line groups "one simplified, then
its traditional ones" (发 → 發 髮). The Rust edition has the same module and
the same file (``dictz-rs/src/chinese.rs``).
"""
from __future__ import annotations

from functools import lru_cache
from pathlib import Path

FILE = Path(__file__).resolve().parent.parent / "resources" / "chinese.txt"
MOST = 8  # spellings tried for one word


@lru_cache(maxsize=1)
def _tables() -> tuple[dict[str, str], dict[str, str]]:
    pairs, groups = FILE.read_text(encoding="utf-8").split("\n")[:2]
    return dict(zip(pairs[::2], pairs[1::2], strict=True)), {g[0]: g[1:] for g in groups.split(" ")}


def simplified(word: str) -> str:
    to = _tables()[0]
    return "".join(to.get(c, c) for c in word)


def traditional(word: str) -> list[str]:
    """Every traditional spelling, the usual one first, at most :data:`MOST`."""
    to = _tables()[1]
    out = [""]
    for c in word:
        some = to.get(c, c)
        if len(out) * len(some) > MOST:
            some = some[0]
        out = [w + x for w in out for x in some]
    return out


def alternatives(word: str) -> list[str]:
    """``word`` in the other writing; empty for a word without Chinese characters."""
    word = word.strip()
    if len(word) > 40 or not any("\u3400" <= c <= "\u9fff" for c in word):
        return []
    return [w for w in dict.fromkeys([simplified(word), *traditional(word)]) if w != word]
