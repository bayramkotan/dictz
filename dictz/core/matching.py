"""Looser ways to find a headword, like GoldenDict's: ignore punctuation and
whitespace ("ice-cream" finds "ice cream" and "icecream"), and wildcards
(``*`` = any run of letters, ``?`` = one letter) in the search box.

Mirrors ``dictz-rs/src/matching.rs``: the same punctuation set and the same
matcher, so both editions find the same words.
"""
from __future__ import annotations

# Punctuation and symbols left out of a "loose" key (whitespace is left out too).
PUNCTUATION = frozenset(
    "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"
    "¡¿«»‹›“”„‟‘’‚‛′″·•…‐‑‒–—―§¶†‡°"
    "、。，．・：；！？「」『』（）【】《》〈〉〔〕［］｛｝〜～"
    "،؛؟٪۔"
    "־׳״"
)


def loose_key(s: str) -> str:
    """``s`` lower-cased without whitespace and punctuation."""
    return "".join(c for c in s.lower() if not c.isspace() and c not in PUNCTUATION)


def regex_of(s: str) -> str | None:
    """``/pattern/`` typed in the search box is a regular expression (0.4.3)."""
    s = s.strip()
    return s[1:-1] if len(s) > 2 and s.startswith("/") and s.endswith("/") else None


def regex_matches(pattern: str, words: list[str], limit: int) -> list[str]:
    """Headwords in which ``pattern`` is found, without regard to case, in
    candidate order. An unfinished or wrong pattern matches nothing."""
    import re

    try:
        rx = re.compile(pattern, re.IGNORECASE)
    except re.error:
        return []
    out: list[str] = []
    for w in words:
        if rx.search(w):
            out.append(w)
            if len(out) >= limit:
                break
    return out


def has_wildcard(s: str) -> bool:
    return "*" in s or "?" in s


def wildcard_match(pattern: str, word: str) -> bool:
    """``pattern`` (``*``, ``?``) matches all of ``word``; both already lower-cased."""
    p, w = list(pattern), list(word)
    pi = wi = 0
    star, mark = -1, 0
    while wi < len(w):
        if pi < len(p) and (p[pi] == "?" or p[pi] == w[wi]):
            pi += 1
            wi += 1
        elif pi < len(p) and p[pi] == "*":
            star, mark = pi, wi
            pi += 1
        elif star >= 0:
            pi = star + 1
            mark += 1
            wi = mark
        else:
            return False
    while pi < len(p) and p[pi] == "*":
        pi += 1
    return pi == len(p)


def wildcard_matches(pattern: str, words: list[str], lowered: list[str], limit: int) -> list[str]:
    """Headwords matching ``pattern`` (case-insensitive), in candidate order."""
    pat = pattern.strip().lower()
    if not pat or pat.strip("*?") == "" and "*" in pat and "?" not in pat:
        return []  # "*" alone would list the whole dictionary
    out = []
    for w, low in zip(words, lowered, strict=True):
        if wildcard_match(pat, low):
            out.append(w)
            if len(out) >= limit:
                break
    return out


def loose_matches(word: str, words: list[str], limit: int) -> list[str]:
    """Headwords equal to ``word`` once case, whitespace and punctuation are
    ignored (the word itself left out), in candidate order."""
    key = loose_key(word)
    if not key:
        return []
    out = []
    for w in words:
        if w != word and len(w) >= len(key) and loose_key(w) == key:
            out.append(w)
            if len(out) >= limit:
                break
    return out
