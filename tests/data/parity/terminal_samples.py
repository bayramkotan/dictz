"""What ``term_golden.json`` holds (0.4.5): text for a terminal, ``dct tui``
key by key with a made-up dictionary, rhymes, anagrams, words of a text."""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

RUN = """run /rʌn/ v. (ran, run)
  1. to move quickly on foot, faster than walking
      He runs every day before breakfast, even when it rains.
  2. (of a machine) to work
IV. noun a period of running

a) ＡＢＣ 走る走る走る走る走る走る走る走る走る走る e\u0301clair \U0001f600!"""
ARTICLES = {
    "apple": [("Büyük Sözlük", "EN → TR", "apple", "apple /ˈæp.əl/ n.\n  elma\n    an apple a day — günde bir elma")],
    "apply": [("Büyük Sözlük", "EN → TR", "apply", "apply v.\n  1. başvurmak\n  2. uygulamak")],
    "run": [("Büyük Sözlük", "EN → TR", "run", "run v.\n  koşmak"), ("English Explained", "EN → EN", "run", RUN),
            ("English Explained", "EN → EN", "run-up", "the time before an event [♪ https://a.b/c.mp3]\U0001f50a")],
    "किताब": [("हिन्दी", "HI → EN", "किताब", "किताब n.\n  book")],
}


class Fake:
    """The same made-up dictionary as in ``dictz-rs/src/tui.rs``."""

    def __init__(self) -> None:
        self.fav, self.past = ["run"], ["apply", "run"]
        self.dicts = [["Büyük Sözlük", True, 1500], ["English Explained", True, 23], ["हिन्दी", False, 1]]

    def words(self, text):
        return [(w, False) for w in ARTICLES if w.startswith(text)] or [
            (w, True) for w in ARTICLES if w[:2] == text[:2]]

    def articles(self, word):
        return ARTICLES.get(word, [])

    def pieces(self, text):
        return [(w, ARTICLES[w][0][3].split("\n")[1].strip()) for w in text.split() if w in ARTICLES]

    def favourites(self):
        return list(self.fav)

    def history(self):
        return list(self.past)

    def dictionaries(self):
        return [tuple(d) for d in self.dicts]

    def is_favourite(self, word):
        return word in self.fav

    def toggle_favourite(self, word):
        on = word not in self.fav
        self.fav = [word, *self.fav] if on else [w for w in self.fav if w != word]
        return on

    def switch(self, name):
        for d in self.dicts:
            if d[0] == name:
                d[1] = not d[1]

    def record(self, word):
        self.past = [word, *(w for w in self.past if w != word)]

    def random(self):
        return "किताब"

    def say(self, word):
        return "" if word == "run" else "No voice reads this language."


#: Keys, one frame after each group; a number pair changes the size.
KEYS: list = [
    [], ["a", "p"], ["SEARCH"], ["down"], ["enter"], ["ctrl-d"], ["ctrl-p"], ["esc"], ["ctrl-u"], ["r", "u", "n"],
    ["enter"], ["down", "down"], ["pgdn"], ["end"], ["home", "ctrl-p"], [40, 12], ["enter"], ["enter"], ["up"],
    ["f1"], ["x"], ["ctrl-w"], ["tab"], ["ctrl-d"], ["enter"], ["tab"], ["down", "enter"], ["tab"], ["down", " "],
    ["down", "enter"], ["a"], ["ctrl-u"], ["backtab"], [90, 9], ["esc"], ["ctrl-r"], ["ctrl-b"], ["ctrl-b"], ["ctrl-n"],
    ["enter", "home", "delete", "delete"], ["left", "right", "z", "end", "backspace"], ["ctrl-u", "a", "p", "p", "o"],
    ["ctrl-u", *"run apple with everything that is longer than the line of this small terminal can ever show at once"],
    ["enter"], ["home"], ["esc"], ["esc"], ["esc"], [18, 5], ["q"], ["esc", "esc"],
]


def terminal_golden() -> dict:
    from dictz.cli_terminal import anagrams, rhymes, split_line, tokens
    from dictz.core import term
    from dictz.core.tui import Screen

    texts = ["plain", "走る", "e\u0301", "कि", "\U0001f44d\U0001f3fd", "a\tb\nc", "سَلام", "ｗｉｄｅ", ""]
    screen, size, frames = Screen(Fake()), (80, 14), []
    for keys in KEYS:
        if keys and isinstance(keys[0], int):
            size = tuple(keys)
        else:
            for k in keys:
                screen.search() if k == "SEARCH" else screen.key(k)
        lines, at = screen.frame(*size)
        assert all(term.line_width(x) == max(size[0], 20) for x in lines), keys
        assert len(lines) == max(size[1], 6)
        frames.append({"keys": keys, "at": at, "done": screen.done,
                       "lines": ["|".join(f"{st}:{t}" for t, st in x) for x in lines]})
    words = ["night", "light", "Knight", "right", "tonight", "delight", "fright", "late", "listen", "silent", "enlist",
             "tinsel", "Inlets", "net", "nest", "tile", "good night", "elma", "alma", "sarma", "dolma", "kalem", "çınar"]
    return {
        "width": [[t, term.width(t), term.cut(t, 3), term.pad(t, 6)] for t in texts],
        "article": [[[list(s) for s in x] for x in term.article("run", RUN, w)] for w in (24, 60)],
        "paint": term.paint(term.article("run", RUN, 60)[0]),
        "tokens": tokens("Don't pay 3 euros’ for किताब, l’été—x2 'quoted'"),
        "split": [[x, split_line(x)] for x in (r"add C:\Dicts\a.dsl 'my file.ifo'", 'gloss "it\'s  me" now', "  ", "don't '' x")],
        "rhymes": {w: rhymes(w, words, 9) for w in ("night", "elma", "xyz", "kalem")},
        "anagrams": [[q, short, anagrams(q, words, short, 9)] for q, short in
                     (("listen", False), ("l?sten", False), ("nets", True), ("?????", False), ("ranıç", False))],
        "frames": frames,
    }
