"""Teaching words (0.4.7): core/study.py and its pages."""
from __future__ import annotations

import json
import os
import time
from pathlib import Path

import pytest

from dictz.core import course, study

GOLDEN = json.loads((Path(__file__).parent / "data" / "parity" / "study_golden.json").read_text(encoding="utf-8"))


def test_facts_like_rust():
    for g in GOLDEN["facts"]:
        w = study.StudyWord(g["lang"] or "*", g["lang"], g["word"])
        f = study.facts(w.word, w.lang, g["native"], GOLDEN["entries"][w.word])
        s = study.Studied(w, f)
        assert json.loads(json.dumps([f.senses, f.examples, f.ipa, f.forms, f.near, f.source, s.meaning, s.gap, s.is_form])) == [
            g[k] for k in ("senses", "examples", "ipa", "forms", "near", "source", "meaning", "gap", "form")]


def test_what_a_dictionary_teaches():
    e = GOLDEN["entries"]["house"]
    de, tr = study.facts("house", "en", "de", e), study.facts("house", "en", "tr", e)
    assert de.source == "English–German" and de.own and de.senses[0][0] == "Haus"
    assert de.examples[0] == ("In this house lives a family.", "In diesem Haus wohnt eine Familie.")
    assert de.ipa == "/haʊs/"  # not the empty `[…]`
    assert tr.source == "Simple English"  # not the name `House`
    assert study.facts("house", "en", "tr", e[1:2]).senses[0][0] == "Bir soyadı."  # unless nothing else has it
    assert "ev" in study.facts("house", "", "tr", e[3:]).senses[0][0]
    assert not any("so house of you" in x for f in (de, tr) for x, _ in f.examples)  # slang
    assert not study.facts("house", "fr", "tr", e[:3]).senses


def test_topics_and_lists():
    c = course.load()
    topics = study.topics(c, "en", "tr")
    assert len(topics) == 27 and sum(len(g.words) for g in topics) > 1800
    for lang, native in (("en", "tr"), ("tr", "en"), ("en", "de"), ("ja", "tr")):
        for g in study.topics(c, lang, native):
            words = [w.word.lower() for w in g.words]
            assert words and len(words) - len(set(words)) <= 3, g.id
            assert all(w.meaning for w in g.words) or native not in ("en", "tr")
    assert len(study.topics(c, "ja", "tr")) == 19
    assert [g.title for g in study.lists(c, "zh", "tr")][:1] and not study.lists(c, "nl", "tr")


def test_the_boxes():
    p, now = course.Progress(None), time.time()
    w = [study.StudyWord("en", "en", x) for x in ("a", "b", "c", "d")]
    study.settle(p, w[0], 0, now)
    study.settle(p, w[1], 1, now)
    study.settle(p, w[2], 2, now)
    assert [p.cards[x.id]["b"] for x in w[:3]] == [1, 0, 0] and p.today == 0
    assert p.cards["en|b"]["d"] > now * 1000 + 80_000_000 > p.cards["en|c"]["d"]
    study.settle(p, w[0], 0, now)  # before its time and known: it stays
    assert p.cards["en|a"] == {"b": 1, "d": p.cards["en|a"]["d"], "s": 1, "r": 1}
    p.know("en", "d", now)
    p.tried(now)
    assert study.standing(p, w) == (1, 3, 0) and p.today == 1
    assert study.hard_words(p, "en") == [("en", "b"), ("en", "c")]
    assert study.due_words(p, "en", now + 200) == [("en", "c")]


def test_the_pages(tmp_path):
    pytest.importorskip("PySide6.QtWidgets")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtCore import Qt
    from PySide6.QtTest import QTest
    from PySide6.QtWidgets import QApplication, QDialog, QWidget

    from dictz.ui.learn_window import LearnWindow
    app = QApplication.instance() or QApplication([])
    shown = []
    win = LearnWindow(tmp_path, lambda *_: True, lambda _l: True, words=lambda: ["house"],
                      study_words=lambda ws: [GOLDEN["entries"]["house"]] * len(ws), lookup=shown.append)
    assert isinstance(win, QDialog)
    win._set_lang("en")
    win.show()
    g = study.topics(win.course, "en", win.native)[6]
    win._group_page(g, "#3b6cf6")
    win._word_page(g.words[30])
    win._learn_group(g, "#3b6cf6")
    first = win._round[0]
    assert first.drill == "card"
    win._round_known()
    assert win.progress.cards[first.item.word.id]["b"] == 4
    for _ in range(80):
        if not win._round:
            break
        s = win._round[win._at]
        if s.options:
            win._round_pick([o is s.item for o in s.options].index(True))
        elif s.drill == "letters":
            left = list(range(len(s.letters)))
            for c in course.letters(s.item.word.word):
                i = next(k for k in left if s.letters[k] == c)
                left.remove(i)
                win._round_letter(i)
        elif s.drill == "write":
            win._typed.setText(s.item.word.word)
            win._round_next()
        QTest.keyClick(win, Qt.Key.Key_Return)
    assert not win._round and len(win._settled) == 4
    assert all(win.progress.cards[x.word.id]["b"] == 1 for x in win._settled)
    for d in study.DRILLS:  # no sentence here has an animal in it: nothing to leave out
        assert win._practise(g, d, "#3b6cf6") == (d != "gap") == bool(win._round)
        if win._round:
            win._round_stop()
    win._show_tab("lessons")
    win.show_row()
    assert win._row_open
    win.close()
    assert isinstance(win, QWidget) and app is not None
