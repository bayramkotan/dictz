"""``dct tui`` (0.4.5): the whole dictionary in a terminal.

This file only thinks: keys go in (:meth:`Screen.key`), lines come out
(:meth:`Screen.frame`). What it knows comes from a :class:`Source`; reading keys
and writing to the terminal is ``termio.py``. The same as ``dictz-rs/src/tui.rs``
key by key (``tui_golden.json``).
"""
from __future__ import annotations

from typing import Protocol

from .term import Line, article, cut, fit, pad, width

TABS = ("words", "favourites", "history", "dictionaries")
#: Narrower than this: the list or the article, not both.
NARROW = 64
HELP = [
    ("type", "search as you type; * and ? stand for any letters"),
    ("Up Down", "choose a word"),
    ("Enter", "read it; again: back to the list"),
    ("PgUp PgDn", "turn the pages of the article"),
    ("Tab", "words, favourites, history, dictionaries"),
    ("Ctrl+D", "keep the word (favourite), or let it go"),
    ("Ctrl+P", "hear it"),
    ("Ctrl+R", "a word by chance"),
    ("Ctrl+B Ctrl+N", "back and forward"),
    ("Ctrl+U", "empty the search line"),
    ("Space", "in dictionaries: switch on or off"),
    ("Esc", "one step back; at the start: leave"),
]


class Source(Protocol):
    """What the screen asks for."""

    def words(self, text: str) -> list[tuple[str, bool]]: ...  # word, only a guess
    def articles(self, word: str) -> list[tuple[str, str, str, str]]: ...  # dictionary, languages, headword, text
    def pieces(self, text: str) -> list[tuple[str, str]]: ...  # a sentence: headword, meaning
    def favourites(self) -> list[str]: ...
    def history(self) -> list[str]: ...
    def dictionaries(self) -> list[tuple[str, bool, int]]: ...  # name, on, words
    def is_favourite(self, word: str) -> bool: ...
    def toggle_favourite(self, word: str) -> bool: ...
    def switch(self, name: str) -> None: ...
    def record(self, word: str) -> None: ...
    def random(self) -> str: ...
    def say(self, word: str) -> str: ...  # "" or what went wrong


class Screen:
    def __init__(self, source: Source):
        self.source = source
        self.text = ""
        self.at = 0           # the cursor in the search line
        self.tab = 0
        self.items: list[tuple[str, bool]] = []
        self.sel = 0
        self.top = 0          # the first shown item
        self.reading = False  # the keys turn the article
        self.scroll = 0
        self.word = ""        # the shown article's
        self.note = ""
        self.help = False
        self.done = False
        self.trail: list[str] = []
        self.step = -1
        self.dirty = False    # typed since the last search
        self.rows = 20
        self._shown: tuple[str, int, list[Line]] = ("\0", 0, [])
        self._length = 0
        self._list()

    # ------------------------------------------------------------ what is listed
    def _list(self) -> None:
        s, text = self.source, self.text.strip()
        name = TABS[self.tab]
        if name == "words":
            self.items = s.words(text) if text else []
            if " " in text and all(guess for _, guess in self.items):
                self.items = []  # a sentence: its words, not a word that looks like it
        elif name == "dictionaries":
            self.items = [(n, not on) for n, on, _ in s.dictionaries()]
        else:
            low = text.lower()
            self.items = [(w, False) for w in (s.favourites() if name == "favourites" else s.history())
                          if low in w.lower()]
        self.sel = min(self.sel, max(0, len(self.items) - 1))
        self.top = 0
        self.dirty = False
        self._follow()

    def _follow(self) -> None:
        """The article of the chosen word; of a dictionary: nothing."""
        self.scroll = 0
        if TABS[self.tab] == "dictionaries":
            self.word = ""
        elif self.items:
            self.word = self.items[self.sel][0]
        else:
            self.word = self.text.strip() if TABS[self.tab] == "words" else ""

    def search(self) -> None:
        """Now (the driver waits a moment while keys come fast)."""
        if self.dirty:
            self.sel = 0
            self._list()

    def open(self, word: str, trail: bool = True) -> None:
        self.tab, self.text, self.at, self.sel = 0, word, len(word), 0
        self._list()
        if word and word != self.word and any(w == word for w, _ in self.items):
            self.sel = next(i for i, (w, _) in enumerate(self.items) if w == word)
            self._follow()
        self._read(trail)

    def _read(self, trail: bool = True) -> None:
        if not self.word:
            return
        self.reading = True
        self.scroll = 0
        if self.source.articles(self.word):
            self.source.record(self.word)
            if trail and (self.step < 0 or self.trail[self.step] != self.word):
                self.trail = [*self.trail[:self.step + 1], self.word]
                self.step = len(self.trail) - 1

    # ------------------------------------------------------------ keys
    def key(self, k: str) -> None:
        self.note = ""
        if self.help:
            self.help = False
            if k in ("esc", "f1", "enter"):
                return
        if k in ("enter", "up", "down", "pgup", "pgdn", "ctrl-d", "ctrl-p", "tab", "right"):
            self.search()
        page = max(1, self.rows - 1)
        if k == "esc":
            if self.reading:
                self.reading = False
            elif self.tab:
                self.tab, self.sel = 0, 0
                self._list()
            elif self.text:
                self._typed("")
            else:
                self.done = True
        elif k in ("ctrl-c", "ctrl-q"):
            self.done = True
        elif k == "f1":
            self.help = True
        elif k in ("tab", "backtab"):
            self.tab = (self.tab + (1 if k == "tab" else len(TABS) - 1)) % len(TABS)
            self.sel, self.reading = 0, False
            self._list()
        elif k == "enter":
            if TABS[self.tab] == "dictionaries":
                self._switch()
            elif self.reading:
                self.reading = False
            else:
                self._read()
        elif k in ("up", "down") and not self.reading:
            if self.items:
                self.sel = max(0, min(len(self.items) - 1, self.sel + (1 if k == "down" else -1)))
                self._follow()
        elif k in ("up", "down", "pgup", "pgdn"):
            by = {"up": -1, "down": 1, "pgup": -page, "pgdn": page}[k]
            self.scroll = max(0, min(max(0, self._length - page), self.scroll + by))
        elif k in ("home", "end") and self.reading:
            self.scroll = 0 if k == "home" else max(0, self._length - page)
        elif k == "home":
            self.at = 0
        elif k == "end":
            self.at = len(self.text)
        elif k in ("left", "right") and not self.reading:
            self.at = max(0, min(len(self.text), self.at + (1 if k == "right" else -1)))
        elif k == "backspace":
            if self.at:
                self._typed(self.text[:self.at - 1] + self.text[self.at:], self.at - 1)
        elif k == "delete":
            self._typed(self.text[:self.at] + self.text[self.at + 1:], self.at)
        elif k == "ctrl-u":
            self._typed("")
        elif k == "ctrl-w":
            head = self.text[:self.at].rstrip(" ")
            head = head[:head.rfind(" ") + 1]
            self._typed(head + self.text[self.at:], len(head))
        elif k == "ctrl-d":
            if self.word and TABS[self.tab] != "dictionaries":
                on = self.source.toggle_favourite(self.word)
                self.note = f"{self.word}: " + ("kept" if on else "let go")
                if TABS[self.tab] == "favourites":
                    self._list()
        elif k == "ctrl-p":
            if self.word:
                self.note = self.source.say(self.word) or f"listen: {self.word}"
        elif k == "ctrl-r":
            if word := self.source.random():
                self.open(word)
        elif k in ("ctrl-b", "ctrl-n"):
            to = self.step + (1 if k == "ctrl-n" else -1)
            if 0 <= to < len(self.trail):
                self.step = to
                self.open(self.trail[to], trail=False)
        elif k == " " and TABS[self.tab] == "dictionaries":
            self._switch()
        elif len(k) == 1 and k >= " ":
            self._typed(self.text[:self.at] + k + self.text[self.at:], self.at + 1)

    def _typed(self, text: str, at: int = 0) -> None:
        self.text, self.at, self.reading, self.dirty = text, at, False, True
        if not text:
            self.search()

    def _switch(self) -> None:
        if self.items:
            self.source.switch(self.items[self.sel][0])
            self._list()

    # ------------------------------------------------------------ drawing
    def _article(self, room: int) -> list[Line]:
        key = (f"{self.tab}|{self.word}", room)
        if self._shown[:2] != key:
            self._shown = (*key, self._draw_article(room))
        return self._shown[2]

    def _draw_article(self, room: int) -> list[Line]:
        s = self.source
        if TABS[self.tab] == "dictionaries":
            rows = s.dictionaries()
            on = sum(r[1] for r in rows)
            words = sum(r[2] for r in rows if r[1])
            return [[(f"{on} of {len(rows)} on", "head")], [], [(f"{words:,} words are searched.", "")], [],
                    [("Space switches the chosen one on or off.", "dim")]]
        if not self.word:
            return self._welcome(room)
        out: list[Line] = []
        last = None
        for name, langs, head, text in s.articles(self.word):
            if name != last:
                if out:
                    out.append([])
                last = name
                title = cut(name, room - width(langs) - 2)
                gap = max(1, room - width(title) - width(langs))
                out += [[(title, "head"), (" " * gap, ""), (langs, "dim")], [("─" * room, "bar")]]
            else:
                out.append([])
            out += article(head, text, room)
        if out:
            return out
        out = [[("Nothing found for ", ""), (cut(self.word, max(1, room - 20)), "b")], []]
        pieces = s.pieces(self.word)
        wide = min(max((width(w) for w, _ in pieces), default=0), 18)
        for w, meaning in pieces:
            out.append([(pad(w, wide), "word"), ("  ", ""), (cut(meaning, max(1, room - wide - 2)), "")])
        return out

    def _welcome(self, room: int) -> list[Line]:
        if TABS[self.tab] == "favourites":
            return [[("No favourites yet.", "")], [], [("Ctrl+D keeps the word you read.", "dim")]]
        if TABS[self.tab] == "history":
            return [[("Nothing looked up yet.", "")]]
        rows = [r for r in self.source.dictionaries() if r[1]]
        if not rows:
            return [[("No dictionaries yet.", "b")], [], [("Leave with Esc and add some:", "")],
                    [("  dct add FILE", "key")], [("  dct install --starter en tr", "key")]]
        return [[("Type a word.", "b")], [],
                [(f"{sum(r[2] for r in rows):,} words in {len(rows)} dictionaries", "dim")],
                [("Ctrl+R", "key"), (" a word by chance   ", "dim"), ("F1", "key"), (" all keys", "dim")]]

    def frame(self, cols: int, rows: int) -> tuple[list[Line], int]:
        """The lines of the screen, each exactly ``cols`` wide, and the cursor's
        column in the search line (-1 = hidden)."""
        cols, rows = max(cols, 20), max(rows, 6)
        body = self.rows = rows - 4
        head = " dictz "
        room = cols - len(head) - 2
        start = 0  # a long search line: the part around the cursor
        while width(self.text[start:self.at]) > room - 1:
            start += 1
        shown = self.text[start:]
        top: Line = [(head, "sel"), (" ", ""), (cut(shown, room), "b") if shown else ("search", "dim")]
        out = [fit(top, cols)]
        tabs: Line = [(" ", "")]
        for i, name in enumerate(TABS):
            tabs += [(f" {name} ", "key" if i == self.tab else "dim")]
        star = [("★ ", "star")] if self.word and self.source.is_favourite(self.word) else []
        out.append(fit(tabs, cols - 2 * len(star)) + (star and [("★ ", "star")]))
        narrow = cols < NARROW
        left = cols if narrow else max(22, min(36, cols // 3))
        right = cols if narrow else cols - left - 3
        if self.help:
            wide = max(len(k) for k, _ in HELP) + 2
            page: list[Line] = [[("  ", ""), (pad(k, wide), "key"), (v, "")] for k, v in HELP]
            lines = [fit(x, cols) for x in page[:body]]
        else:
            text = self._article(right)
            self._length = len(text)
            view = [fit(x, right) for x in text[self.scroll:self.scroll + body]]
            view += [fit([], right)] * (body - len(view))
            listed = self._listed(left, body)
            if narrow:
                lines = view if self.reading or not self.items else listed
            else:
                bar = "┃" if self.reading else "│"
                lines = [[*a, (f" {bar} ", "head" if self.reading else "bar"), *b]
                         for a, b in zip(listed, view, strict=True)]
        lines += [fit([], cols)] * (body - len(lines))
        out += lines
        more = self._length - self.scroll - body
        state = f"{self.scroll + body} of {self._length} lines " if self.reading and more > 0 else ""
        out.append(fit([(" ", ""), (cut(self.note, cols - 2), "ok")] if self.note else [("─" * cols, "bar")], cols))
        keys = ([("↑↓", "turn"), ("Enter", "list")] if self.reading
                else [("↑↓", "choose"), ("Enter", "read")]) + [("Tab", "lists"), ("^D", "keep"), ("^P", "hear"),
                                                              ("F1", "help"), ("Esc", "back")]
        foot: Line = [(" ", "")]
        for k, v in keys:
            foot += [(k, "key"), (f" {v}  ", "dim")]
        room = cols - width(state)
        out.append(fit(foot, room) + ([(state, "dim")] if state else []))
        at = len(head) + 1 + width(self.text[start:self.at])
        return out, -1 if self.reading or self.help else at

    def _listed(self, room: int, body: int) -> list[Line]:
        if self.sel < self.top:
            self.top = self.sel
        if self.sel >= self.top + body:
            self.top = self.sel - body + 1
        out: list[Line] = []
        dicts = TABS[self.tab] == "dictionaries"
        for i, (w, off) in enumerate(self.items[self.top:self.top + body], self.top):
            mark = ("○ " if off else "● ") if dicts else ("≈ " if off else "  ")
            text = f" {mark}{w}"
            out.append([(pad(text, room), "sel" if i == self.sel else "dim" if off else "")])
        return out + [fit([], room)] * (body - len(out))
