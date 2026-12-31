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
    assert (p.row.streak, p.today, p.cards["en|apple"]["b"]) == (0, 1, 2)
    p.grade("en", "apple", False, now=1_760_000_000 + 3 * day)
    assert (p.row.did, p.cards["en|apple"]["b"]) == ({}, 0)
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


def test_days_in_a_row_like_the_examples():
    """Every edition gives what tests/data/streak.json says."""
    import runpy

    made = runpy.run_path(str(Path(__file__).parent / "data" / "make_streak.py"))["cases"]()
    kept = json.loads((Path(__file__).parent / "data" / "streak.json").read_text(encoding="utf-8"))
    assert json.loads(json.dumps(made)) == kept
    by_name = {c["name"]: c for c in kept}
    assert by_name["a missed day is covered"]["now"] == 8
    assert by_name["two missed, one freeze"]["now"] == 1


def test_a_day_counts_once_and_is_kept(tmp_path):
    p = crs.Progress(tmp_path)
    for w in ("a", "b", "c", "d"):
        p.grade("en", w, True)
    assert p.round_over() is None and p.streak_now() == 0  # four answers are not a day
    p.grade("en", "e", True)
    assert p.round_over(lesson=True).streak == 1
    assert p.round_over(lesson=True) is None
    p.save()
    q = crs.Progress(tmp_path)
    assert (q.streak_now(), q.today, q.row.did["lesson"]) == (1, 5, 2)
    assert q.row.tasks(0, 2) == [("looked", 0, 2), ("lesson", 1, 1)]


def test_ten_answers_are_a_day_and_the_end_tells(tmp_path):
    p = crs.Progress(tmp_path)
    for i in range(12):
        p.grade("en", f"w{i}", True)
    assert p.streak_now() == 1
    assert p.round_over().streak == 1 and p.round_over() is None


def test_a_lost_row_comes_back_and_awards_go_up_once(tmp_path):
    from datetime import date

    from dictz.core import streak as rules

    today = date.today().toordinal()
    p = crs.Progress(tmp_path)
    for i in range(5):
        p.row.round_over(today - 7 + i, 8)
    assert (p.row.now(today), p.row.rescue(today)) == (0, 5)
    assert p.row.news(p.values()) == []  # an older file: no celebration
    for i in range(rules.BACK):
        p.grade("en", f"w{i}", True)
    e = p.round_over()
    assert (e.streak, e.back, p.streak_now(), p.row.rescue(today)) == (6, 5, 6, 0)
    assert [p.row.day(n, today) for n in range(today - 2, today + 1)] == [-1, -1, rules.BACK]
    p.row.did["lesson"] = 1
    assert p.row.fill(today, 0, 0) and not p.row.fill(today, 0, 0)
    assert p.row.news(p.values()) == [("whole", 1)] and p.row.news(p.values()) == []
    p.save()
    q = crs.Progress(tmp_path)
    assert (q.row.wholes, q.row.known["whole"], q.row.write()) == (1, 1, p.row.write())


def test_the_pictures_of_the_row_are_there():
    pytest.importorskip("PySide6.QtWidgets")
    from dictz.core import streak as rules
    from dictz.ui import streak_view as v

    assert set(v.AWARDS) == set(rules.AWARDS) and len(v.FACES) == len(v.FLAME_NAMES) == len(rules.FLAMES) + 1
    for pic in [*v.EMBLEMS, *(a[0] for a in v.AWARDS.values()), *(f"flame{i}" for i in range(6)), "2b50", "1f381"]:
        assert crs.picture(pic).exists(), pic


def test_the_words_looked_up_come_the_next_day():
    p = crs.Progress(None)
    now = 1_790_000_000.0
    items = [{"word": w, "time": t} for w, t in
             (("today", now - 5), ("x", now - 9), ("how do you do", now - 90_000), ("\u732b", now - 90_000),
              ("solicitation", now - 100_000), ("asked", now - 200_000))]
    p.grade("*", "asked", False, now=now - 1000)
    assert p.looked_words(items, now) == ["asked", "\u732b", "solicitation", "today"]


def test_todays_lesson_in_one_go(tmp_path):
    """Old words, words looked up, a lesson, then the day is celebrated once."""
    pytest.importorskip("PySide6.QtWidgets")
    from PySide6.QtWidgets import QApplication

    from dictz.ui import streak_view as row_view
    from dictz.ui.learn_window import LearnWindow

    _app = QApplication.instance() or QApplication([])
    changed = []
    w = LearnWindow(tmp_path, article=lambda x: "" if x == "nothere" else f"{x}: text", changed=lambda: changed.append(1),
                    looked=lambda: [{"word": x, "time": 1_700_000_000.0} for x in ("nothere", "solicitation", "brisk")])
    w._set_lang("de")
    w.progress.grade("de", w.course.units[4].words[0].of("de"), True, now=1_700_000_000)
    w._topics()
    assert w._looked_due() == ["solicitation", "brisk"]
    w._today()
    seen = []
    for _ in range(100):
        if w._card_keys:
            seen.append("card")
            w._card_keys[0]()
            w._card_keys[1](True)
        elif w._steps:
            s = w._steps[w._at]
            seen.append("step")
            if s.ask == "match":
                for i in range(len(s.options)):
                    w._pair_left(i)
                    w._pair_right(w._slots.index(i))
            elif s.ask == "build":
                for c in crs.letters(s.word.of("de")):
                    w._letter(next(k for k, x in enumerate(s.letters) if x == c and k not in w._built))
            elif s.ask != "meet":
                w._pick(next(k for k, o in enumerate(s.options) if o.id == s.word.id))
            w._next()
        elif w._next_parts or w._event is not None:
            w._go_on()
        else:
            break
    assert seen[0] == "step" and seen.count("card") == 2 and seen[-1] == "step"
    assert w.progress.streak_now() == 1 and changed
    assert [n for n, k, of in w.progress.row.tasks(0, 0) if k < of] == []
    assert w.progress.row.wholes == 1 and not w._whole and not w._awards  # celebrated
    w._row_page()
    w.show()
    w.grab()
    month = w.findChildren(row_view.Month)[0]
    for by, moved in ((1, 0), (-1, 1), (-12, 1)):  # not into the future, a year back at most
        before = month.year * 12 + month.month
        month.move(by)
        assert before - month.year * 12 - month.month == moved * -by * (by == -1)
    w.grab()
    w._topics()
    w.close()
