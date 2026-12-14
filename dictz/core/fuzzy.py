""""Did you mean" matching.

The score is RapidFuzz's ``fuzz.ratio`` (normalised InDel similarity × 100) on
lower-cased strings. The Rust edition (``dictz-rs/src/fuzzy.rs``) computes the
same number, and ``tests/data/parity/fuzzy_golden.json`` checks both.

Since 0.4.1 the candidates that pass the cutoff are ordered by the number of
typing mistakes first (optimal string alignment distance: a wrong, missing,
extra or swapped letter counts one), then by the score, so a one-letter slip
comes first: "recieve" → receive, "fuly" → fully.
"""
from __future__ import annotations

from collections.abc import Iterable

from rapidfuzz import fuzz, process
from rapidfuzz.distance import OSA

DEFAULT_CUTOFF = 60.0
DEFAULT_LIMIT = 10


def ratio(a: str, b: str) -> float:
    """Case-insensitive similarity of two strings, 0–100."""
    return fuzz.ratio(a.lower(), b.lower())


def osa(a: str, b: str) -> int:
    """Typing mistakes between two words, case-insensitive (insert, delete,
    substitute, swap two neighbours)."""
    return OSA.distance(a.lower(), b.lower())


def prefer_suggestion(query: str, prefix_words: list[str], best: str) -> bool:
    """A word that matched nothing, whose "starts with" hits are not what was
    meant: the best "did you mean" candidate is a typing slip away (at most
    two mistakes), is not one of those hits, is not just the start of the
    word and is closer to it than any of them. "fuly" → fully, not "fulyie";
    "hous" keeps "house"; "categ" keeps "category" (0.4.1)."""
    lb = best.lower()
    if any(w.lower() == lb for w in prefix_words) or query.lower().startswith(lb) or osa(query, best) > 2:
        return False
    near = ratio(query, best)
    return all(ratio(query, w) < near for w in prefix_words)


def closest_first(query: str, items: list, headword=lambda x: x) -> list:
    """"Starts with" articles closest-first by their headword, equally close
    ones in their order: "hous" shows house before housage (0.4.1)."""
    q = query.lower()
    return sorted(items, key=lambda x: -fuzz.ratio(q, headword(x).lower()))


def extract(query: str, candidates: Iterable[str], limit: int = DEFAULT_LIMIT,
            cutoff: float = DEFAULT_CUTOFF) -> list[tuple[str, float]]:
    """Best ``limit`` candidates scoring at least ``cutoff``: fewest typing
    mistakes first (:func:`osa`), then the highest score; ties keep candidate
    order."""
    words = list(candidates)
    return extract_prepared(query, words, [w.lower() for w in words], limit, cutoff)


def extract_prepared(query: str, words: list[str], lowered: list[str], limit: int = DEFAULT_LIMIT,
                     cutoff: float = DEFAULT_CUTOFF) -> list[tuple[str, float]]:
    """:func:`extract` on a candidate list whose lower-cased copy is already
    made (``suggest.Candidates`` keeps both)."""
    if not words:
        return []
    q = query.lower()
    hits = process.extract(q, lowered, scorer=fuzz.ratio, limit=None, score_cutoff=cutoff)
    hits.sort(key=lambda h: (OSA.distance(q, h[0]), -h[1], h[2]))
    return [(words[idx], score) for _, score, idx in hits[:limit]]


def rank(query: str, words: list[str]) -> list[str]:
    """Order prefix suggestions closest-first: score descending, then shorter,
    then case-insensitive alphabetical, then exact string."""
    q = query.lower()
    return sorted(words, key=lambda w: (-fuzz.ratio(q, w.lower()), len(w), w.lower(), w))
