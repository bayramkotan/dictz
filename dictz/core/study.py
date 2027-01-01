"""Teaching words (0.4.7, Öğren → Kelimeler), as the phone does since 0.4.5.

dictz is a dictionary: a word is taught with what the reader's own
dictionaries say about it. :func:`facts` takes their articles apart — the
numbered meanings, how it is read, its forms, words close to it, and example
sentences that really have the word in them, with their translation when it is
in the reader's language.

Where the words come from (:class:`Group`): the reader's own (favourites,
looked up, the hard ones), topics (the course's pictures and, for English and
Turkish, the ``more`` of ``course.json``: 25 topics, 1850 words) and the word
lists of ``resources/wordlists.zip`` (the most frequent words, HSK, JLPT,
TOPIK). :func:`plan` makes the steps: a new word is shown first, then asked
three times, each time harder; an old one is asked as hard as its box says.

``dictz-rs/src/study.rs`` is the same module; ``tests/data/parity/
study_golden.json`` holds both to the same answers.
"""
from __future__ import annotations

import json
import re
import zipfile
from dataclasses import dataclass, field
from functools import lru_cache
from pathlib import Path

from .course import _MARKS, Course, Dice, Progress, buildable, letters, same

ROOT = Path(__file__).resolve().parent.parent / "resources"
DRILLS = ("meaning", "word", "listen", "letters", "gap", "write")
NEW, OLD, PRACTICE = 5, 8, 10  # words of a round


@dataclass(frozen=True)
class StudyWord:
    """``key``: its progress is kept under it (a language, ``*`` = the reader's own words)."""

    key: str
    lang: str
    word: str
    reading: str = ""
    meaning: str = ""
    pic: str = ""
    sure: bool = False  # the meaning fits the topic: no dictionary's is better

    @property
    def id(self) -> str:
        return f"{self.key}|{self.word}"


@dataclass
class Facts:
    """What the dictionaries say about a word."""

    senses: list = field(default_factory=list)  # (text, part of speech)
    examples: list = field(default_factory=list)  # (sentence, translation)
    ipa: str = ""
    forms: list = field(default_factory=list)
    near: list = field(default_factory=list)
    source: str = ""
    lang: str = ""
    own: bool = False  # explained in the reader's own language


_TAG = re.compile(r"<[^>]*>")
_BREAK = re.compile(r"<br\s*/?>|</(?:p|div|li)>", re.I)
_SEMI = re.compile(r"(?:\s*;\s*)+")
_SPACE = re.compile(r"\s+")
_HR = re.compile(r"<hr\s*/?>")
_POS = re.compile(r'<i class="dz-pos">(.*?)</i>', re.S)
_LI = re.compile(r"<li>(.*?)</li>", re.S)
_ASIDE = re.compile(r'<div class="dz-(?:ex|forms|ety)[^"]*">.*?</div>', re.S)
_EX = re.compile(r'<div class="dz-ex"><i>(.*?)</i>(?:\s*<span class="dz-tr">(.*?)</span>)?|<span class="ex">(.*?)</span>', re.S)
_FORM = re.compile(r"<b>([^<]{2,40})</b>\s*<i>[^<]+</i>")
_LINK = re.compile(r'href="bword://([^"]{2,40})"')
_IPA = re.compile(r'class="(?:dz-ipa|dsl_t)"[^>]*>([^<]{2,60})<')
_TAGS = re.compile(r'class="dz-tag">([^<]*)<')
_TAGGED = re.compile(r'<small class="dz-tag">[^<]*</small>')
_ROUGH = ("slang", "vulgar", "offensive", "derogatory", "obsolete", "archaic", "dated", "argo", "kaba", "eskimiş", "derb",
          "vulgär", "abwertend", "veraltet", "injurieux", "désuet", "груб", "жарг", "устар", "бран")
_NAME = ("özel ad", "proper", "eigenname", "nachname", "vorname", "prénom", "patronyme", "nombre propio", "nome proprio",
         "nome próprio", "eigennaam", "nazwa własna", "собствен", "власна", "固有", "专有", "고유", "علم")
_NO_SPACES = frozenset({"zh", "ja", "th", "lo", "km", "my"})


def plain(html: str) -> str:
    """A piece of an article as one line of text."""
    s = _TAG.sub("", _BREAK.sub(" ; ", html))
    for a, b in (("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", '"'), ("&#39;", "'"), ("&amp;", "&")):
        s = s.replace(a, b)
    return _SPACE.sub(" ", _SEMI.sub("; ", s)).strip("; \t\n")


def _low(s: str) -> list[str]:
    return [c.lower()[:1] for c in s]


def _part(c: str) -> bool:
    return c.isalnum() or bool(_MARKS.match(c))


def spot(text: str, word: str, lang: str) -> tuple[int, int] | None:
    """Where ``word`` stands in ``text`` as a word of its own (start, end)."""
    a, b = _low(text), _low(word)
    if not b:
        return None
    joined = lang in _NO_SPACES or all("\u2e80" <= c <= "\u9fff" for c in word)
    for i in range(len(a) - len(b) + 1):
        if a[i:i + len(b)] == b:
            j = i + len(b)
            if joined or not ((i and _part(text[i - 1])) or (j < len(a) and _part(text[j]))):
                return i, j
    return None


def _cut(s: str, n: int) -> str:
    return s if len(s) <= n else s[:n - 1].rstrip() + "…"


def _rough(part: str) -> bool:
    return any(r in x.lower() for x in _TAGS.findall(part) for r in _ROUGH)


def _senses(html: str, word: str) -> list:
    """The numbered meanings; slang, bad and old ones only when there is no other."""
    out, rest = [], []
    if "dz-senses" in html:
        for block in _HR.split(html):
            m = _POS.search(block)
            pos = plain(m[1]) if m else ""
            for li in _LI.findall(block):
                text = plain(_TAGGED.sub("", _ASIDE.sub("", li)))
                if text:
                    (rest if _rough(li) else out).append((_cut(text, 200), pos))
        if out or rest:
            return out or rest
    text = plain(_ASIDE.sub("", re.sub(r'<span class="ex">.*?</span>', "", html, flags=re.S)))
    if _low(text)[:len(word)] == _low(word):
        text = text[len(word):]
    text = text.lstrip(";:,. \t")
    return [(_cut(text, 200), "")] if text else []


def facts(word: str, lang: str, native: str, entries: list[dict]) -> Facts:
    """``entries``: title, headword, html, pair (``(from, to)`` or None) of the
    articles, in the reader's order. Dictionaries of another language are left
    out; the one that explains in ``native`` comes first."""
    ranked = []
    for i, e in enumerate(entries):
        src, to = (x.lower() for x in e["pair"] or ("", ""))
        if lang and src and src != lang:
            continue
        m = _POS.search(e["html"])
        pos = m[1].lower() if m else ""
        other = e["headword"] != word or any(x in pos for x in _NAME)  # `Bird` does not explain `bird`
        by = 0 if to == native else 2 if to in ("", lang) else 4 if to == "en" else 6
        ranked.append((by + (not src) + 10 * other, i, e, src, to))
    ranked.sort(key=lambda x: x[:2])
    f = Facts(lang=lang)
    found: list = []
    seen: set[str] = set()
    for _, _, e, src, to in ranked:
        html = e["html"]
        if not f.senses:
            f.senses = _senses(html, word)[:6]
            if f.senses:
                f.source, f.own = e["title"], to == native
                f.lang = lang or src
        if not f.ipa:
            f.ipa = next((x for x in map(plain, _IPA.findall(html)) if x and "…" not in x and "..." not in x), "")
        for x in map(plain, _FORM.findall(html)):
            if _low(x) != _low(word) and _low(x)[:2] == _low(word)[:2] and "." not in x and x not in f.forms:
                f.forms.append(x)
        for x in map(plain, _LINK.findall(html)):
            if _low(x) != _low(word) and "://" not in x and "%" not in x and x not in f.near:
                f.near.append(x)
        # the first meanings teach a word; slang and bad words do not
        for n, part in enumerate(_LI.findall(html) or [html]):
            if _rough(part):
                continue
            for m in _EX.finditer(part):
                text = plain(m[1] or m[3] or "")
                tr = plain(m[2] or "").lstrip("—–- ") if to == native else ""
                key = "".join(c for c in _low(text) if c.isalnum())
                if not 8 <= len(text) <= 170 or key in seen:
                    continue
                seen.add(key)
                at = spot(text, word, lang)
                if at is None and not any(spot(text, x, lang) for x in f.forms):
                    continue
                found.append((8 * (not tr) + 2 * min(n, 3) + 2 * (at is None) + (len(text) > 100), text, tr))
    found.sort(key=lambda x: x[0])
    f.examples = [(a, b) for _, a, b in found[:4]]
    f.forms, f.near = f.forms[:6], f.near[:8]
    return f


def unsaid(text: str, word: str, lang: str) -> str:
    """``text`` without ``word``: "A camel is a desert animal" would answer
    its own question."""
    while len(text) > len(word) + 2 and (at := spot(text, word, lang)):
        text = f"{text[:at[0]]}…{text[at[1]:]}"
    return text


def brief(s: str) -> str:
    """A meaning in a few words, cut at a whole part."""
    out = _SPACE.sub(" ", s).strip()
    if len(out) > 64:
        parts = [p for p in re.split(r"(?<=[;；。])\s*", out) if p]
        out = parts[0]
        for p in parts[1:]:
            if len(out) + len(p) > 60:
                break
            out = f"{out} {p}"
    if len(out) > 90:
        out = out[:88].rstrip() + "…"
    return out.rstrip(";；。., ")


@dataclass
class Studied:
    """A word with its facts, ready to be taught."""

    word: StudyWord
    facts: Facts
    meaning: str = ""

    def __post_init__(self) -> None:
        w, said = self.word, self.facts.senses[0][0] if self.facts.senses else ""
        if w.meaning and w.sure:
            self.meaning = w.meaning
        else:
            if said and not self.facts.own:
                said = unsaid(said, w.word, self.lang)
            self.meaning = brief(said if not w.meaning or (self.facts.own and said) else w.meaning)

    @property
    def lang(self) -> str:
        return self.word.lang or self.facts.lang

    @property
    def reading(self) -> str:
        return self.word.reading or self.facts.ipa

    @property
    def gap(self) -> tuple | None:
        """A sentence to take the word out of: (before, word, after, its
        translation). The word must not stand in it twice."""
        for text, tr in self.facts.examples:
            at = spot(text, self.word.word, self.lang)
            if at and "".join(_low(self.word.word)) not in "".join(_low(text[at[1]:])):
                return text[:at[0]], text[at[0]:at[1]], text[at[1]:], tr
        return None

    @property
    def is_form(self) -> bool:
        """Only a form of another word (``filled``: "past of fill")."""
        w = self.word.word.lower()
        for x in re.findall(r"[^\W\d_]+", self.meaning.lower())[:6]:
            m = re.match(r"[a-z]{3,}", x)
            y = m[0] if m else x
            if len(y) > 2 and y != w and w.startswith(y) and not x.startswith(w):
                return True
        return False


# ------------------------------------------------------------ the steps

_LATIN = frozenset(["en", "tr", "de", "fr", "es", "it", "pt", "nl", "pl", "az", "uz", "tk", "id", "ms", "sw", "kmr"])
_SCRIPTS = (frozenset({"ru", "uk", "kk", "ky"}), frozenset({"ar", "fa", "ur", "ckb"}))


def typable(lang: str, native: str) -> bool:
    """Can someone whose keyboard writes ``native`` write ``lang``?"""
    return lang == native or lang in _LATIN or any(lang in s and native in s for s in _SCRIPTS)


def fits(drill: str, w: Studied, native: str, voice: bool = True) -> bool:
    if drill == "card":
        return True
    if drill == "listen":
        return voice and bool(w.lang)
    if drill == "gap":
        return w.gap is not None
    if drill == "letters":
        return bool(w.meaning) and buildable(w.word.word)
    if drill == "write":
        return bool(w.meaning) and typable(w.lang, native) and " " not in w.word.word and len(w.word.word) < 16
    return bool(w.meaning)


@dataclass
class Step:
    drill: str
    item: Studied
    options: list = field(default_factory=list)
    letters: list = field(default_factory=list)
    again: bool = False


def step(drill: str, w: Studied, pool: list[Studied], dice: Dice, again: bool = False) -> Step:
    if drill == "letters":
        right = letters(w.word.word)
        mixed = dice.mixed(right)
        for _ in range(6):
            if mixed != right:
                break
            mixed = dice.mixed(right)
        return Step(drill, w, letters=mixed, again=again)
    if drill in ("card", "write"):
        return Step(drill, w, again=again)
    out = [w]
    for o in dice.mixed(pool):
        if len(out) == 4:
            break
        if not o.meaning or (o.lang != w.lang and drill != "meaning"):
            continue
        if all(_low(x.word.word) != _low(o.word.word) and _low(x.meaning) != _low(o.meaning) for x in out):
            out.append(o)
    return Step(drill, w, options=dice.mixed(out), again=again)


def plan(fresh: list[Studied], old: list[tuple[Studied, int]], pool: list[Studied], native: str, dice: Dice,
         voice: bool = True) -> list[Step]:
    """A round: old words by their box; new ones are shown two at a time and
    asked at once, then in two harder turns."""
    out: list[Step] = []

    def ask(wanted: str, w: Studied) -> None:
        d = next((d for d in wanted.split() if fits(d, w, native, voice)), None)
        if d:
            out.append(step(d, w, pool, dice))

    for i, (w, box) in enumerate(old):
        even = i % 2 == 0
        if box <= 1:
            ask("meaning" if even else "listen meaning", w)
        elif box == 2:
            ask("word" if even else "listen word", w)
        elif box == 3:
            ask("gap letters word" if even else "letters gap word", w)
        else:
            ask("write letters word" if even else "gap write letters word", w)
    for i in range(0, len(fresh), 2):
        two = fresh[i:i + 2]
        out += [step("card", w, pool, dice) for w in two]
        for w in reversed(two):
            ask("meaning", w)
    for i, w in enumerate(dice.mixed(fresh)):
        ask("listen word" if i % 2 == 0 else "word", w)
    for i, w in enumerate(dice.mixed(fresh)):
        ask("gap letters write word" if i % 2 == 0 else "letters write gap word", w)
    return out


def written(typed: str, word: str) -> int:
    """2: the word; 1: but for an accent or the like; 0: another one."""
    a, b = typed.strip(), word.strip()
    if a and _low(a) == _low(b):
        return 2
    return int(bool(a) and same(a, b))


# ------------------------------------------------------------ the groups

@dataclass
class Group:
    """Words that belong together: ``kind`` mine, topic or list."""

    id: str
    kind: str
    title: str  # Turkish (translated by i18n) or a level
    words: list
    pic: str = ""
    family: str = ""  # of a list: "En sık kelimeler", HSK …
    source: str = ""


def topics(course: Course, lang: str, native: str) -> list[Group]:
    """The course's topics with the words ``more`` adds (English ↔ Turkish)."""
    at = {"en": 0, "tr": 1}.get(lang)
    more = {m["id"]: m for m in course.more} if at is not None else {}
    out = []

    def added(m: dict, have: set) -> list:
        words = []
        for pair in m["words"]:
            if pair[at].lower() not in have:
                have.add(pair[at].lower())
                known = native == ("tr", "en")[at]
                words.append(StudyWord(lang, lang, pair[at], meaning=pair[1 - at] if known else "", sure=known))
        return words

    for u in course.units:
        words = [StudyWord(lang, lang, w.of(lang), w.reading(lang), w.of(native), w.pic, True) for w in u.words]
        m = more.pop(u.id, None)
        if m:
            words += added(m, {w.word.lower() for w in words})
        out.append(Group(f"topic:{u.id}", "topic", m["title"] if m else u.title, words, u.pic))
    return out + [Group(f"topic:{m['id']}", "topic", m["title"], added(m, set()), m["pic"]) for m in more.values()]


@lru_cache(maxsize=1)
def _index() -> list[dict]:
    with zipfile.ZipFile(ROOT / "wordlists.zip") as z:
        return json.loads(z.read("index.json"))


@lru_cache(maxsize=8)
def _cards(name: str) -> tuple:
    with zipfile.ZipFile(ROOT / "wordlists.zip") as z:
        rows = z.read(f"{name}.tsv").decode("utf-8").splitlines()
    return tuple(tuple(x.strip() for x in (r + "\t\t").split("\t")[:3]) for r in rows if r.strip())


def lists(course: Course, lang: str, native: str) -> list[Group]:
    """The word lists of ``lang``."""
    known = {w.of(lang).lower(): w for u in course.units for w in u.words} if course.has(lang) else {}
    out = []
    for m in _index():
        if m["lang"] != lang:
            continue
        words = []
        for word, reading, meaning in _cards(m["id"]):
            w = known.get(word.lower())
            words.append(StudyWord(lang, lang, word, reading, meaning or (w.of(native) if w else ""), w.pic if w else ""))
        out.append(Group(f"list:{m['id']}", "list", m["level"], words, family=m["group"], source=f"{m['source']} · {m['licence']}"))
    return out


def word_of(course: Course, key: str, word: str, native: str) -> StudyWord:
    """A word kept under ``key`` as a word to be learnt."""
    lang = "" if key == "*" else key
    if lang and course.has(lang):
        for u in course.units:
            for w in u.words:
                if w.of(lang) == word:
                    return StudyWord(key, lang, word, w.reading(lang), w.of(native), w.pic, True)
        at = {"en": 0, "tr": 1}.get(lang)
        if at is not None and native == ("tr", "en")[at]:
            for m in course.more:
                for pair in m["words"]:
                    if pair[at] == word:
                        return StudyWord(key, lang, word, meaning=pair[1 - at], sure=True)
    return StudyWord(key, lang, word)


def standing(p: Progress, words: list[StudyWord]) -> tuple[int, int, int]:
    """(known: box 4 and up, on the way, not seen yet)."""
    known = way = 0
    for w in words:
        c = p.cards.get(w.id)
        if c and c.get("s"):
            known += c.get("b", 0) >= 4
            way += c.get("b", 0) < 4
    return known, way, len(words) - known - way


def hard_words(p: Progress, lang: str) -> list[tuple[str, str]]:
    """(key, word) missed most: in the first box again, or wrong more often than right."""
    out = []
    for k, c in p.cards.items():
        key, _, word = k.partition("|")
        seen = c.get("s", 0)
        if not seen or not word or key not in (lang, "*"):
            continue
        part = c.get("r", 0) / seen
        if c.get("b", 0) == 0 or (seen > 2 and part < 0.5):
            out.append((part, key, word))
    out.sort()
    return [(k, w) for _, k, w in out]


def due_words(p: Progress, lang: str, now: float) -> list[tuple[str, str]]:
    """(key, word) whose time has come, the longest waiting first."""
    out = []
    for k, c in p.cards.items():
        key, _, word = k.partition("|")
        if word and key in (lang, "*") and c.get("s") and c.get("d", 0) <= now * 1000:
            out.append((c.get("d", 0), key, word))
    out.sort()
    return [(k, w) for _, k, w in out]


def settle(p: Progress, w: StudyWord, slips: int, now: float) -> None:
    """A word's last step is done: move it between the boxes, once. Practised
    before its time it only moves when it was missed."""
    c = p.cards.get(w.id)
    if slips == 0 and c and c.get("s") and c.get("d", 0) > now * 1000:
        return
    p.grade(w.key, w.word, slips == 0, now, counted=False, keep=slips == 1)
