"""The picture course (0.4.3): 19 topics of everyday words in 28 languages.

One file (``resources/course/course.json``) for both desktop editions and the
phone: any language can be learnt from any other one, without a dictionary
and without the internet. A topic has three lessons — the first half of its
words, the second half, and a review of all of them. :func:`plan` makes the
steps of a lesson; :class:`Progress` keeps what was learnt (``learn.json`` in
the data folder, the phone's ``quiz.json`` format). The Rust edition has the
same module (``dictz-rs/src/course.rs``); the plans are equal, number by
number, for the same seed.
"""
from __future__ import annotations

import json
import re
import time
from dataclasses import dataclass, field
from datetime import date
from functools import lru_cache
from pathlib import Path

from .streak import Event, Streak

ROOT = Path(__file__).resolve().parent.parent / "resources" / "course"
LESSONS = 3
DAYS = (0, 1, 3, 7, 16, 35)  # until a card of each box comes again
GOALS = (10, 20, 30, 50)
RTL = frozenset({"ar", "fa", "ur", "ckb"})


@dataclass(frozen=True)
class Word:
    id: str
    pic: str
    names: dict
    readings: dict

    def of(self, lang: str) -> str:
        return self.names.get(lang) or self.names["en"]

    def reading(self, lang: str) -> str:
        return self.readings.get(lang, "")


@dataclass(frozen=True)
class Unit:
    id: str
    pic: str
    title: str
    words: list

    def lesson(self, n: int) -> list:
        """The words lesson ``n`` teaches (0, 1: a half each; 2: all)."""
        half = (len(self.words) + 1) // 2
        return [self.words[:half], self.words[half:], self.words][n]


@dataclass(frozen=True)
class Course:
    langs: list  # (id, own name)
    units: list
    more: list = field(default_factory=list)  # topics of English and Turkish words without pictures (core/study.py)

    def has(self, lang: str) -> bool:
        return any(x == lang for x, _ in self.langs)

    def name(self, lang: str) -> str:
        return dict(self.langs).get(lang, lang)

    def unit(self, text: str) -> Unit | None:
        """A topic by its id, number (from 1) or the beginning of its id."""
        if text.isdigit():
            i = int(text) - 1
            return self.units[i] if 0 <= i < len(self.units) else None
        text = text.lower()
        return (next((u for u in self.units if u.id == text), None)
                or next((u for u in self.units if text and u.id.startswith(text)), None))


@lru_cache(maxsize=1)
def load() -> Course:
    raw = json.loads((ROOT / "course.json").read_text(encoding="utf-8"))
    ids = [x["id"] for x in raw["langs"]]
    return Course(
        [(x["id"], x["name"]) for x in raw["langs"]],
        [Unit(u["id"], u["pic"], u["title"],
              [Word(w["id"], w["pic"], dict(zip(ids, w["w"], strict=True)), w["r"]) for w in u["words"]])
         for u in raw["units"]], raw["more"])


def picture(pic: str) -> Path:
    return ROOT / "pics" / f"{pic}.png"


def explained_in(course: Course, lang: str, interface: str) -> str:
    """The language the words of ``lang`` are explained in."""
    ui = interface if course.has(interface) else "en"
    if ui != lang:
        return ui
    return "tr" if lang == "en" else "en"


# ------------------------------------------------------------ letters

_MARKS = re.compile("[\u0300-\u036f\u064b-\u065f\u0900-\u0903\u093a-\u094f\u0962\u0963\ufe0f]")


def letters(word: str) -> list[str]:
    """The letters of a word as tiles; a letter keeps its marks."""
    out: list[str] = []
    for c in word:
        if out and (_MARKS.match(c) or out[-1].endswith("\u094d")):
            out[-1] += c
        else:
            out.append(c)
    return out


def buildable(word: str) -> bool:
    """Good for "put the letters in order"?"""
    return " " not in word and 3 <= len(letters(word)) <= 10


# ------------------------------------------------------------ a lesson

class Dice:
    """Small and equal in both editions (not for secrets)."""

    def __init__(self, seed: int):
        self.n = seed & 0x7FFFFFFF

    def below(self, n: int) -> int:
        self.n = (self.n * 1103515245 + 12345) & 0x7FFFFFFF
        return (self.n >> 8) % n

    def mixed(self, items) -> list:
        out = list(items)
        for i in range(len(out) - 1, 0, -1):
            j = self.below(i + 1)
            out[i], out[j] = out[j], out[i]
        return out


@dataclass
class Step:
    """What a step asks: meet, picture, word, listen, build, match."""

    ask: str
    word: Word
    options: list = field(default_factory=list)  # to choose from, or the pairs
    letters: list = field(default_factory=list)
    again: bool = False


def step(ask: str, word: Word, unit: Unit, lang: str, dice: Dice, again: bool = False) -> Step:
    if ask == "build":
        right = letters(word.of(lang))
        tiles = dice.mixed(right)
        for _ in range(6):
            if tiles != right:
                break
            tiles = dice.mixed(right)
        return Step(ask, word, letters=tiles, again=again)
    if ask == "meet":
        return Step(ask, word, again=again)
    options = [word]
    for o in dice.mixed(unit.words):
        if len(options) == 4:
            break
        if all(o.id != x.id and o.of(lang) != x.of(lang) for x in options):
            options.append(o)
    return Step(ask, word, options=dice.mixed(options), again=again)


def _pairs(words: list, lang: str) -> list[Step]:
    seen: set[str] = set()
    out = [w for w in words if not (w.of(lang) in seen or seen.add(w.of(lang)))][:5]
    return [Step("match", out[0], options=out)] if len(out) > 1 else []


def plan(unit: Unit, lesson: int, lang: str, seed: int, voice: bool = True) -> list[Step]:
    """New words are met two at a time and asked at once, then come listening,
    letters and pairs. Without a ``voice`` nothing is asked by ear."""
    dice = Dice(seed)
    words = unit.lesson(lesson)
    ear = "listen" if voice else "picture"
    out: list[Step] = []

    def add(ask: str, w: Word) -> None:
        out.append(step(ask, w, unit, lang, dice))

    def spell(w: Word) -> str:
        return "build" if buildable(w.of(lang)) else "word"

    if lesson < 2:
        for i in range(0, len(words), 2):
            pair = words[i:i + 2]
            for w in pair:
                add("meet", w)
            for ask, w in zip(("picture", "word"), pair, strict=False):
                add(ask, w)
        out += _pairs(words, lang)
        for i, w in enumerate(dice.mixed(words)):
            add(ear if i % 2 == 0 else spell(w), w)
    else:
        mixed = dice.mixed(words)
        for i, w in enumerate(mixed):
            if i == len(mixed) // 2:
                out += _pairs(dice.mixed(words), lang)
            add((ear, spell(w), "word", "picture")[i % 4], w)
        out += _pairs(dice.mixed(words), lang)
    return out


def stars_for(right: int, asked: int) -> int:
    part = right / max(asked, 1)
    return 3 if part >= 0.9 else 2 if part >= 0.65 else 1


# ------------------------------------------------------------ progress

class Progress:
    """Leitner boxes, stars, days in a row (``learn.json``)."""

    def __init__(self, folder: Path | None):
        self.file = folder / "learn.json" if folder is not None else None
        self.cards: dict[str, dict] = {}
        self.stars: dict[str, int] = {}
        self.row = Streak()
        self.event: Event | None = None  # what the day just done brought
        self.today = 0
        self.last_day = ""
        self.goal = 20
        self.lang = ""
        self.group = ""  # where new words come from (0.4.7)
        try:
            m = json.loads(self.file.read_text(encoding="utf-8")) if self.file else {}
        except (OSError, ValueError):
            m = {}
        if isinstance(m, dict):
            self.cards = {k: v for k, v in (m.get("cards") or {}).items() if isinstance(v, dict)}
            self.stars = {k: int(v) for k, v in (m.get("stars") or {}).items()}
            self.row = Streak.read(m)
            self.last_day = str(m.get("last_day") or "")
            self.today = int(m.get("today") or 0)
            self.new_day()
            self.goal = int(m.get("goal") or 20)
            self.lang = str(m.get("lang") or "")
            self.group = str(m.get("group") or "")

    def save(self) -> None:
        if self.file is None:
            return
        self.file.parent.mkdir(parents=True, exist_ok=True)
        part = self.file.with_suffix(".json.part")
        part.write_text(json.dumps({
            "lang": self.lang, "group": self.group, "goal": self.goal, "today": self.today, "last_day": self.last_day,
            **self.row.write(), "stars": self.stars, "cards": self.cards,
        }, ensure_ascii=False), encoding="utf-8")
        part.replace(self.file)

    def tried(self, now: float | None = None) -> None:
        """An exercise of a word was done (0.4.7: a taught word is graded once,
        after its last step)."""
        day = date.fromtimestamp(time.time() if now is None else now)
        self.new_day(day)
        self.today += 1
        self.event = self.row.answered(day.toordinal(), self.today) or self.event

    def know(self, lang: str, word: str, now: float | None = None) -> None:
        """"I know this one": not taught, only asked again much later."""
        now = time.time() if now is None else now
        c = self.cards.setdefault(f"{lang}|{word}", {"b": 0, "d": 0, "s": 0, "r": 0})
        c["s"] += 1
        c["r"] += 1
        c["b"] = max(c["b"], 4)
        c["d"] = int((now + DAYS[4] * 86400) * 1000)

    def grade(self, lang: str, word: str, right: bool, now: float | None = None, counted: bool = True,
              keep: bool = False) -> None:
        """``keep``: not quite known, it stays in its box."""
        now = time.time() if now is None else now
        c = self.cards.setdefault(f"{lang}|{word}", {"b": 0, "d": 0, "s": 0, "r": 0})
        day = date.fromtimestamp(now)
        self.new_day(day)
        if c["s"] and c["d"] <= now * 1000:
            self.row.did["review"] = self.row.did.get("review", 0) + 1
        c["s"] += 1
        if right:
            c["r"] += 1
            c["b"] = min(c["b"] + 1, len(DAYS) - 1)
        elif not keep:
            c["b"] = 0
        c["d"] = int((now + (max(DAYS[c["b"]], 1) * 86400 if right or keep else 120)) * 1000)
        if not counted:
            return
        self.today += 1
        self.event = self.row.answered(day.toordinal(), self.today) or self.event

    def new_day(self, day: date | None = None) -> None:
        """Midnight has passed: today's counts begin again."""
        day = day or date.today()
        if self.last_day != day.isoformat():
            self.last_day, self.today, self.row.did = day.isoformat(), 0, {}

    def looked_up(self) -> None:
        """A word looked up in a dictionary was asked."""
        self.row.did["looked"] = self.row.did.get("looked", 0) + 1

    def round_over(self, lesson: bool = False) -> Event | None:
        """A lesson or a round has ended: what the day brought, once."""
        self.new_day()
        if lesson:
            self.row.did["lesson"] = self.row.did.get("lesson", 0) + 1
        event = self.row.round_over(date.today().toordinal(), self.today) or self.event
        self.event = None
        return event

    def stars_of(self, lang: str, unit: str, lesson: int) -> int:
        return self.stars.get(f"{lang}|{unit}|{lesson}", 0)

    def finish(self, lang: str, unit: str, lesson: int, stars: int) -> None:
        """Keep the best result of a lesson."""
        if stars > self.stars_of(lang, unit, lesson):
            self.stars[f"{lang}|{unit}|{lesson}"] = stars

    def done(self, lang: str, unit: str) -> int:
        return sum(self.stars_of(lang, unit, i) > 0 for i in range(LESSONS))

    def current(self, course: Course, lang: str) -> int:
        """The topic to go on with: the first one not finished."""
        return next((i for i, u in enumerate(course.units) if self.done(lang, u.id) < LESSONS),
                    len(course.units) - 1)

    def learnt(self, lang: str) -> int:
        return sum(k.startswith(f"{lang}|") and c.get("b", 0) >= 2 for k, c in self.cards.items())

    def streak_now(self) -> int:
        return self.row.now(date.today().toordinal())

    def values(self) -> dict[str, int]:
        """What the awards are counted from: words learnt in every language,
        words looked up and learnt, and the row's own counts."""
        good = [k for k, c in self.cards.items() if c.get("b", 0) >= 2]
        looked = sum(k.startswith("*|") for k in good)
        return self.row.values(sum(not k.startswith(("*|", "fav|")) for k in good), looked)

    def next_lesson(self, course: Course, lang: str) -> tuple[Unit, int]:
        """The lesson to go on with."""
        u = course.units[self.current(course, lang)]
        return u, next((i for i in range(LESSONS) if not self.stars_of(lang, u.id, i)), LESSONS - 1)

    def looked_words(self, items: list[dict], now: float | None = None) -> list[str]:
        """The words looked up (``{word, time}``, the newest first) whose time
        has come: the ones already asked first, then those of earlier days,
        then today's. Sentences are left out."""
        now = time.time() if now is None else now
        today = date.fromtimestamp(now)
        words = [x for x in items if (len(x["word"]) > 1 or x["word"] > "\x7f") and len(x["word"]) <= 40
                 and x["word"].count(" ") < 3]
        old = [x["word"] for x in words if date.fromtimestamp(x["time"]) != today]
        return self.due_words("*", old + [x["word"] for x in words if x["word"] not in set(old)], now)

    def due_words(self, lang: str, words: list[str], now: float | None = None) -> list[str]:
        """Of ``words`` (the favourites): those whose time has come, the longest
        waiting first, then the ones never asked, in their order (0.4.4)."""
        t = (time.time() if now is None else now) * 1000
        old, new = [], []
        for w in words:
            c = self.cards.get(f"{lang}|{w}")
            if not c or not c.get("s"):
                new.append(w)
            elif c.get("d", 0) <= t:
                old.append((c["d"], w))
        return [w for _, w in sorted(old, key=lambda x: x[0])] + new

    def due(self, course: Course, lang: str, now: float | None = None) -> list[Word]:
        """The course's words whose time has come, the longest waiting first."""
        t = (time.time() if now is None else now) * 1000
        out = []
        for u in course.units:
            for w in u.words:
                c = self.cards.get(f"{lang}|{w.of(lang)}")
                if c and c.get("s") and c.get("d", 0) <= t:
                    out.append((c["d"], w))
        return [w for _, w in sorted(out, key=lambda x: x[0])]


_PLAIN = {c: p for p, group in (
    ("a", "àáâãäåāăą"), ("c", "çćĉċč"), ("d", "ďđ"), ("e", "èéêëēĕėęěə"), ("g", "ĝğġģ"), ("h", "ĥħ"),
    ("i", "ìíîïĩīĭįı"), ("j", "ĵ"), ("k", "ķ"), ("l", "ĺļľł"), ("n", "ñńņň"), ("o", "òóôõöøōŏő"), ("r", "ŕŗř"),
    ("s", "śŝşšș"), ("t", "ţťŧț"), ("u", "ùúûüũūŭůűų"), ("w", "ŵ"), ("y", "ýÿŷ"), ("z", "źżž"), ("е", "ё"),
    ("ss", "ß"), ("oe", "œ"), ("ae", "æ")) for c in group}


def same(a: str, b: str) -> bool:
    """An answer typed by hand: case, accents, spaces and signs do not matter."""
    def key(s: str) -> str:
        low = s.lower().replace("i\u0307", "i")
        return "".join(_PLAIN.get(c, c) for c in low if c.isalnum() or _MARKS.match(c))
    return key(a) == key(b)
