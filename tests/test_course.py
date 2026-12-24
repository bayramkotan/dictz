"""The picture course, its window and the on-screen keyboard (0.4.3)."""
from __future__ import annotations

import json
import os
from pathlib import Path

import pytest

from dictz.core import course as crs
from dictz.core import i18n

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
DATA = Path(__file__).parent / "data" / "parity"


def test_every_word_is_there():
    c = crs.load()
    assert len(c.langs) == 28 and len(c.units) == 19
    ids = [w.id for u in c.units for w in u.words]
    assert len(ids) == len(set(ids)) >= 150
    for u in c.units:
        assert crs.picture(u.pic).exists()
        for lang in ("en", "de", "ar"):
            i18n_title = i18n.t(u.title)
            assert i18n_title
            assert len({w.of(lang) for w in u.words}) == len(u.words), (u.id, lang)
        for w in u.words:
            assert crs.picture(w.pic).exists()
            assert all(w.names[x].strip() == w.names[x] != "" for x, _ in c.langs), w.id


def test_plans_like_rust():
    g = json.loads((DATA / "course_golden.json").read_text(encoding="utf-8"))
    c = crs.load()
    for key, want in g["plans"].items():
        lang, unit, n = key.split("|")
        got = crs.plan(c.unit(unit), int(n), lang, 7 + int(n), voice=n != "1")
        assert [[s.ask, s.word.id, [o.id for o in s.options], s.letters] for s in got] == want, key


def test_a_lesson_asks_every_word():
    c = crs.load()
    for lang, _ in c.langs:
        for u in c.units:
            for n in range(crs.LESSONS):
                steps = crs.plan(u, n, lang, 3)
                asked = {s.word.id for s in steps if s.ask not in ("meet", "match")}
                assert asked == {w.id for w in u.lesson(n)}
                for s in steps:
                    if s.ask == "build":
                        assert "".join(sorted(s.letters)) == "".join(sorted(crs.letters(s.word.of(lang))))
                    if s.options and s.ask != "match":
                        assert s.word in s.options and len({o.of(lang) for o in s.options}) == len(s.options)


def test_progress(tmp_path):
    p = crs.Progress(tmp_path)
    p.lang = "en"
    day = 86400
    p.grade("en", "apple", True, now=1_760_000_000)
    p.grade("en", "apple", True, now=1_760_000_000 + day)
    assert (p.streak, p.today, p.cards["en|apple"]["b"]) == (2, 1, 2)
    p.grade("en", "apple", False, now=1_760_000_000 + 3 * day)
    assert (p.streak, p.cards["en|apple"]["b"]) == (1, 0)
    p.finish("en", "fruit", 0, 3)
    p.finish("en", "fruit", 0, 1)
    p.save()
    q = crs.Progress(tmp_path)
    assert (q.lang, q.stars_of("en", "fruit", 0), q.done("en", "fruit")) == ("en", 3, 1)
    assert [w.id for w in q.due(crs.load(), "en")] == ["fru-apple"]
    (tmp_path / "learn.json").write_text("{broken")
    assert crs.Progress(tmp_path).cards == {}


def test_window_plays_a_whole_lesson(tmp_path):
    pytest.importorskip("PySide6.QtWidgets")
    from PySide6.QtWidgets import QApplication

    from dictz.ui.learn_window import LearnWindow

    _app = QApplication.instance() or QApplication([])
    said = []
    w = LearnWindow(tmp_path, lambda lang, word: said.append((lang, word)) or True, lambda _lang: True)
    w._set_lang("de")
    w._topic(4)
    for lesson in range(crs.LESSONS):
        w.play(lesson, seed=lesson + 1)
        wrong_left = 1
        for _ in range(100):
            if not w._steps:
                break
            s = w._steps[w._at]
            if s.ask == "match":
                for i in range(len(s.options)):
                    w._pair_left(i)
                    w._pair_right(w._slots.index(i))
            elif s.ask == "build":
                for c in crs.letters(s.word.of("de")):
                    w._letter(next(k for k, x in enumerate(s.letters) if x == c and k not in w._built))
            elif s.ask != "meet":
                right = next(k for k, o in enumerate(s.options) if o.id == s.word.id)
                w._pick(right if not wrong_left else (right + 1) % 4)
                wrong_left = 0
            w._next()
        assert not w._steps, "the lesson ends"
        assert w.progress.stars_of("de", "fruit", lesson) in (2, 3)
        w._leave()
    assert w.progress.done("de", "fruit") == 3 and said
    w.close()


def test_keyboard_types_into_the_box():
    pytest.importorskip("PySide6.QtWidgets")
    from PySide6.QtWidgets import QApplication, QLineEdit

    from dictz.ui.keyboard import Keyboard, first_layout, layouts

    _app = QApplication.instance() or QApplication([])
    assert first_layout("tr") == "ota" and first_layout("ru") == "ru" and first_layout("xx") == "ar"
    assert all(k for x in layouts() for row in x["rows"] for k in row)
    box = QLineEdit()
    typed = []
    box.textEdited.connect(typed.append)
    k = Keyboard(box)
    k.type("ك")
    k.type("ت")
    assert box.text() == "كت" and typed == ["ك", "كت"]
