"""Öğren → Kelimeler (0.4.7): words taught with the reader's own dictionaries.

A part of the learn window (``learn_window.py``): the words' page (the next
words, how many are known, my words, topics, lists), a group's page (its words
and six exercises), a word with all about it, and the round itself — card,
meaning, word, listening, letters, a sentence with a gap, writing. What is
asked and when is in ``core.study``; the phone and the Rust edition
(``gui/app/study.rs``) play the same rounds. Keys: 1 … 4 choose, letters
spell, Enter goes on, Esc goes back.
"""
from __future__ import annotations

import random
import time
from collections.abc import Callable
from functools import lru_cache
from html import escape

from PySide6.QtCore import QRectF, QSize, Qt, QTimer
from PySide6.QtGui import QColor, QFont, QFontMetrics, QIcon, QPainter, QPalette, QPixmap
from PySide6.QtWidgets import (
    QAbstractButton,
    QAbstractItemView,
    QGridLayout,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QLineEdit,
    QSizePolicy,
    QToolButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..core import course as crs
from ..core import study
from ..core.i18n import t
from .learn_draw import BAD, GOOD, draw_picture, mix

BLUE, AMBER = QColor("#3b6cf6"), QColor("#f59e0b")
MINE = {"mine:fav": ("★", "#f59e0b"), "mine:looked": ("⌕", "#0ea5b7"), "mine:hard": ("!", "#e5487d")}
DRILL_NAMES = {"meaning": "Anlam", "word": "Kelime", "listen": "Dinle", "letters": "Harfler", "gap": "Cümle", "write": "Yaz"}
ASKS = {"card": "Yeni kelime", "meaning": "Doğru anlamı seç", "word": "Doğru kelimeyi seç", "listen": "Duyduğunu seç",
        "letters": "Harfleri sırayla diz", "gap": "Boşluğa hangi kelime gelir?", "write": "Kelimeyi yaz"}
SERIF = "'Literata', 'Noto Serif', 'Georgia', serif"


@lru_cache(maxsize=16)
def strength(box: int, off: str) -> QIcon:
    """The box of a word as five small bars (-1: not seen yet)."""
    pm = QPixmap(60, 36)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.RenderHint.Antialiasing)
    p.setPen(Qt.PenStyle.NoPen)
    on = GOOD if box >= 4 else BLUE if box >= 2 else AMBER
    for i in range(5):
        p.setBrush(on if i < (0 if box < 0 else max(box, 1)) else QColor(off))
        h = 12 + 5 * i
        p.drawRoundedRect(QRectF(6 + i * 10, 34 - h, 7, h), 2, 2)
    p.end()
    return QIcon(pm)


def draw_stand(p: QPainter, r: QRectF, s: tuple[int, int, int], off: QColor, rtl: bool = False) -> None:
    """Known, on the way, not seen: one bar."""
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(off)
    p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
    x, total = 0.0, max(sum(s), 1)
    for n, c in zip(s, (GOOD, BLUE), strict=False):
        if n:
            w = max(r.width() * n / total, r.height())
            left = r.right() - x - w if rtl else r.left() + x
            p.setBrush(c)
            p.drawRoundedRect(QRectF(left, r.top(), w, r.height()), r.height() / 2, r.height() / 2)
            x += r.width() * n / total


class Stand(QWidget):
    def __init__(self, s: tuple[int, int, int], height: int = 12, parent: QWidget | None = None):
        super().__init__(parent)
        self.s = s
        self.setFixedHeight(height)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        draw_stand(p, QRectF(self.rect()), self.s, mix(pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText), 0.14),
                   self.layoutDirection() == Qt.LayoutDirection.RightToLeft)


class Tile(QAbstractButton):
    """A group of words: its picture or sign, name, how many, how far."""

    def __init__(self, title: str, note: str, hue: str, s: tuple[int, int, int] | None, pic: str = "", sign: str = "",
                 parent: QWidget | None = None):
        super().__init__(parent)
        self.setText(title)
        self.note, self.hue, self.s, self.pic, self.sign = note, QColor(hue), s, pic, sign
        self.setFixedHeight(92)
        self.setMinimumWidth(170)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setToolTip(note)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        bg, ink = pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText)
        rtl = self.layoutDirection() == Qt.LayoutDirection.RightToLeft
        if not self.isEnabled():
            p.setOpacity(0.55)
        face = mix(bg, self.hue, 0.24 if self.underMouse() and self.isEnabled() else 0.15)
        r = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(face)
        p.drawRoundedRect(r, 14, 14)
        if self.hasFocus():
            p.setPen(pal.color(QPalette.ColorRole.Highlight))
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.drawRoundedRect(r, 14, 14)
        x, right = r.left() + 14, r.right() - 14
        if self.pic or self.sign:
            box = QRectF(right - 40 if rtl else x, r.top() + 12, 40, 40)
            if self.pic:
                draw_picture(p, self.pic, box)
            else:
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(self.hue)
                p.drawRoundedRect(box, 12, 12)
                f = QFont(self.font())
                f.setPixelSize(24)
                f.setBold(True)
                p.setFont(f)
                p.setPen(QColor("white"))
                p.drawText(box, Qt.AlignmentFlag.AlignCenter, self.sign)
            if rtl:
                right -= 52
            else:
                x += 52
        side = Qt.AlignmentFlag.AlignRight if rtl else Qt.AlignmentFlag.AlignLeft
        side |= Qt.AlignmentFlag.AlignAbsolute | Qt.AlignmentFlag.AlignVCenter
        f = QFont(self.font())
        f.setPixelSize(15)
        f.setBold(True)
        p.setFont(f)
        p.setPen(ink)
        w = right - x
        p.drawText(QRectF(x, r.top() + 12, w, 21), side, p.fontMetrics().elidedText(self.text(), Qt.TextElideMode.ElideRight, int(w)))
        f.setBold(False)
        f.setPixelSize(13)
        p.setFont(f)
        p.setPen(mix(bg, ink, 0.68))
        p.drawText(QRectF(x, r.top() + 33, w, 19), side, p.fontMetrics().elidedText(self.note, Qt.TextElideMode.ElideRight, int(w)))
        if self.s is not None:
            draw_stand(p, QRectF(r.left() + 14, r.bottom() - 20, r.width() - 28, 7), self.s, mix(face, ink, 0.16), rtl)


class NextCard(QWidget):
    """The next words on the group's colour, and the button to begin."""

    def __init__(self, title: str, words: str, note: str, hue: str, pic: str, button: QWidget, parent: QWidget | None = None):
        super().__init__(parent)
        self.hue, self.pic = QColor(hue).darker(118), pic
        col = QVBoxLayout(self)
        col.setContentsMargins(24, 18, 24, 20)
        col.setSpacing(6)
        for text, css in ((title, "font-size: 17pt; font-weight: 700;"), (words, f"font-size: 17pt; font-weight: 600; font-family: {SERIF};"),
                          (note, "font-size: 11pt; font-weight: 600;")):
            if text:
                x = QLabel(text)
                x.setStyleSheet(f"color: white; background: transparent; {css}")
                x.setWordWrap(True)
                # the picture stands at the other end, whatever way the page is read
                rtl, room = self.layoutDirection() == Qt.LayoutDirection.RightToLeft, 70 if "17pt" in css else 0
                x.setContentsMargins(room if rtl else 0, 0, 0 if rtl else room, 0)
                if rtl:
                    x.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignAbsolute | Qt.AlignmentFlag.AlignVCenter)
                col.addWidget(x)
        col.addSpacing(6)
        col.addWidget(button)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(self.hue)
        p.drawRoundedRect(self.rect(), 20, 20)
        if self.pic:
            x = 24 if self.layoutDirection() == Qt.LayoutDirection.RightToLeft else self.width() - 78
            draw_picture(p, self.pic, QRectF(x, 16, 54, 54))


class Words:
    """The pages; mixed into ``LearnWindow``."""

    def _start_words(self, study_words: Callable[[list[str]], list[list[dict]]] | None,
                     lookup: Callable[[str], None] | None) -> None:
        self._articles = study_words or (lambda words: [[] for _ in words])
        self._lookup = lookup
        self._tab = "words"
        self._group: study.Group | None = None
        self._round: list[study.Step] = []
        self._face_open = False
        self._silent = False

    # ------------------------------------------------------------ words
    def _groups(self) -> tuple[list, list, list]:
        c, lang, native, p = self.course, self.lang, self.native, self.progress
        looked = list(dict.fromkeys(x["word"] for x in self._looked()
                                    if (len(x["word"]) > 1 or x["word"] > "\x7f") and len(x["word"]) <= 40 and x["word"].count(" ") < 3))

        def mine(name: str, title: str, words: list) -> study.Group:
            return study.Group(name, "mine", title, words)

        own = [mine("mine:fav", "Favoriler", [study.word_of(c, "*", w, native) for w in self._favorites()]),
               mine("mine:looked", "Aradıklarım", [study.word_of(c, "*", w, native) for w in looked]),
               mine("mine:hard", "Zorlandıklarım", [study.word_of(c, k, w, native) for k, w in study.hard_words(p, lang)])]
        return own, study.topics(c, lang, native), study.lists(c, lang, native)

    def _studied(self, words: list[study.StudyWord]) -> list[study.Studied]:
        found = self._articles([w.word for w in words])
        return [study.Studied(w, study.facts(w.word, w.lang, self.native, e)) for w, e in zip(words, found, strict=True)]

    def _told(self, words: list, want: int, ok: Callable[[study.Studied], bool] | None = None) -> list[study.Studied]:
        """The first ``want`` of ``words`` that something explains."""
        out: list[study.Studied] = []
        for i in range(0, min(len(words), 90), 15):
            out += [w for w in self._studied(words[i:i + 15]) if w.meaning and (ok is None or ok(w))]
            if len(out) >= want:
                break
        return out[:want]

    def _is_new(self, w: study.StudyWord) -> bool:
        return not (self.progress.cards.get(w.id) or {}).get("s")

    def _group_hue(self, g: study.Group, i: int = 0) -> str:
        from .learn_window import HUES
        return MINE[g.id][1] if g.kind == "mine" else HUES[i % len(HUES)]

    def _name(self, g: study.Group) -> str:
        return f"{t(g.family)}: {g.title}" if g.kind == "list" else t(g.title)

    # ------------------------------------------------------------ the first page
    def _words_page(self) -> None:
        from .learn_window import Chunky, label, scroll
        own, topics, lists = self._groups()
        p = self.progress
        stands = {g.id: study.standing(p, g.words) for g in own + topics + lists}
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 6, 0)
        col.addLayout(self._top_row())
        body = QWidget()
        page = QVBoxLayout(body)
        page.setContentsMargins(0, 6, 12, 18)
        page.setSpacing(10)
        every = [(g, self._group_hue(g, i)) for i, g in enumerate(topics)] + [(g, self._group_hue(g, i)) for i, g in enumerate(lists)]
        now = next((x for x in every if x[0].id == p.group and stands[x[0].id][2]), None) or next((x for x in every if stands[x[0].id][2]), None)
        due = study.due_words(p, self.lang, time.time())
        fresh = [x for x in now[0].words if self._is_new(x)][:study.NEW] if now else []
        go = Chunky(t("Öğrenmeye başla"), None, size=13)
        go.clicked.connect(lambda: self._learn_group(*(now or every[0])))
        note = ",  ".join([t("{n} yeni kelime", n=len(fresh))] * bool(fresh) + [t("{n} tekrar", n=min(len(due), study.OLD))] * bool(due))
        page.addWidget(NextCard(self._name(now[0]) if now else t("Eski kelimeleri tekrar et"), ",  ".join(x.word for x in fresh), note,
                                now[1] if now else "#0ea5b7", now[0].pic if now else "", go))
        total = [0, 0, 0]
        for k, c in p.cards.items():
            if c.get("s") and k.split("|")[0] in (self.lang, "*"):
                b = c.get("b", 0)
                total[0 if b >= 4 else 1 if b >= 2 else 2] += 1
        if sum(total):
            row = QHBoxLayout()
            for n, text, c in zip(total, ("iyi biliyorsun", "pekişiyor", "henüz yeni"), (GOOD, BLUE, AMBER), strict=True):
                x = QLabel(f'<span style="font-size:16pt; font-weight:700; color:{c.name()}">{n}</span>&nbsp; {escape(t(text))}')
                row.addWidget(x, 1)
            page.addLayout(row)

        def section(title: str, groups: list, columns: int, source: str = "") -> None:
            page.addSpacing(4)
            page.addWidget(label(t(title), 14, bold=True, center=False))
            grid = QGridLayout()
            grid.setSpacing(8)
            for c in range(columns):
                grid.setColumnStretch(c, 1)
            for i, g in enumerate(groups):
                empty = {"mine:fav": "Henüz favori yok.", "mine:looked": "Henüz bir kelime aranmadı.",
                         "mine:hard": "Yanlış bildiğin kelimeler burada toplanır."}.get(g.id, "")
                hue = self._group_hue(g, i)
                tile = Tile(t(g.title), t("{n} kelime", n=len(g.words)) if g.words else t(empty), hue, stands[g.id] if g.words else None,
                            g.pic, MINE[g.id][0] if g.kind == "mine" else "")
                tile.setEnabled(bool(g.words))
                tile.clicked.connect(lambda _=False, g=g, hue=hue: self._group_page(g, hue))
                grid.addWidget(tile, i // columns, i % columns)
            page.addLayout(grid)
            if source:
                page.addWidget(label(source, 8.5, muted=True, center=False))

        section("Kelimelerim", own, 3)
        section("Konular", topics, 3)
        for family in dict.fromkeys(g.family for g in lists):
            some = [g for g in lists if g.family == family]
            section(family, some, 3, some[0].source)
        page.addStretch(1)
        area = scroll(body)
        area.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        col.addWidget(area, 1)
        self._page(w)

    # ------------------------------------------------------------ rounds
    def _learn_group(self, g: study.Group, hue: str, review: bool = True) -> bool:
        """Old words whose time has come, then new ones of ``g``."""
        p, seed = self.progress, random.randrange(1 << 30)
        fresh = self._told([w for w in g.words if self._is_new(w)], study.NEW + 6, lambda w: g.kind != "list" or not w.is_form)
        old = []
        if review:
            due = [study.word_of(self.course, k, w, self.native) for k, w in study.due_words(p, self.lang, time.time())[:2 * study.OLD]]
            old = [(w, p.cards[w.word.id].get("b", 0)) for w in self._told(due, study.OLD)]
        now = fresh[:study.NEW]
        pool = self._pool(fresh + [w for w, _ in old], g, seed)
        steps = study.plan(now, old, pool, self.native, crs.Dice(seed), self._can_hear(self.lang))
        return self._play_round(steps, pool, hue, seed)

    def _practise(self, g: study.Group, drill: str, hue: str) -> bool:
        """One kind of question: seen words first, new ones are shown before they are asked."""
        p, seed, voice = self.progress, random.randrange(1 << 30), self._can_hear(self.lang)
        seen = sorted((w for w in g.words if not self._is_new(w)), key=lambda w: p.cards[w.id].get("d", 0))
        some = self._told(seen + [w for w in g.words if self._is_new(w)], study.PRACTICE,
                               lambda w: study.fits(drill, w, self.native, voice))
        pool, dice = self._pool(list(some), g, seed), crs.Dice(seed)
        steps = []
        for w in some:
            if self._is_new(w.word):
                steps.append(study.step("card", w, pool, dice))
            steps.append(study.step(drill, w, pool, dice))
        return self._play_round(steps, pool, hue, seed)

    def _pool(self, pool: list, g: study.Group, seed: int) -> list:
        """Wrong answers need a few more words than are asked."""
        if len(pool) < 8:
            pool += self._told(crs.Dice(seed).mixed(g.words)[:15], 10)
        return pool

    def _play_round(self, steps: list, pool: list, hue: str, seed: int) -> bool:
        if not steps:
            self._no_words()
            return False
        self._round, self._round_pool, self._dice, self.hue = list(steps), pool, crs.Dice(seed + 1), hue
        self._at, self._asked, self._right = 0, 0, 0
        self._slips: dict[str, int] = {}
        self._settled: list[study.Studied] = []
        self._lesson_page(self._round_stop)
        self._round_open()
        return True

    def _no_words(self) -> None:
        from PySide6.QtWidgets import QToolTip
        QToolTip.showText(self.mapToGlobal(self.rect().center()), t("Bu listenin kelimeleri sözlüklerinizde bulunamadı."), self)

    def _round_stop(self) -> None:
        self._round = []
        self._event, self.progress.event = self.progress.event or self._event, None
        self.progress.save()
        self._changed()
        self._go_on()

    def _hear_word(self, w: study.Studied) -> None:
        if w.lang and self._can_hear(w.lang):
            self._say(w.lang, w.word.word)

    def _round_open(self) -> None:
        from .learn_window import Chunky, label, scroll
        s = self._round[self._at]
        self._clear_step(len(self._round))
        self._typed = None
        w = QWidget()
        col = QVBoxLayout(w)
        col.setSpacing(8)
        col.addWidget(label(t(ASKS[s.drill]), 14, bold=True, center=False))
        self._go.setVisible(s.drill in ("card", "write"))
        self._go.setText(t("Kontrol et") if s.drill == "write" else t("Devam"))
        self._know.setVisible(s.drill == "card")
        if s.drill == "card":
            col.addWidget(scroll(self._face(s.item)), 1)
        else:
            col.addStretch(1)
            if s.drill == "meaning":
                col.addLayout(self._word_head(s.item, 26))
            elif s.drill == "listen":
                b = self._sound_button(s.item, 84)
                col.addWidget(b, 0, Qt.AlignmentFlag.AlignHCenter)
            elif s.drill == "gap":
                self._gap_label = QLabel()
                self._gap_label.setWordWrap(True)
                self._show_gap(s.item, None)
                col.addWidget(self._gap_label)
            else:
                col.addLayout(self._meaning_head(s.item))
            col.addSpacing(14)
            if s.options:
                for i, o in enumerate(s.options):
                    b = Chunky(f"{i + 1}   {o.meaning if s.drill == 'meaning' else o.word.word}", size=12.5)
                    b.clicked.connect(lambda _=False, i=i: self._round_pick(i))
                    self._buttons.append(b)
                    col.addWidget(b)
            elif s.drill == "letters":
                self._made = label("", 24, bold=True)
                self._made.setMinimumHeight(52)
                col.addWidget(self._made)
                row = QHBoxLayout()
                row.addStretch(1)
                rtl = s.item.lang in crs.RTL
                box = QWidget()
                box.setLayoutDirection(Qt.LayoutDirection.RightToLeft if rtl else Qt.LayoutDirection.LeftToRight)
                tiles = QHBoxLayout(box)
                for i, c in enumerate(s.letters):
                    b = Chunky(c, size=17)
                    b.setFixedSize(54, 56)
                    b.clicked.connect(lambda _=False, i=i: self._round_letter(i))
                    self._buttons.append(b)
                    tiles.addWidget(b)
                row.addWidget(box)
                row.addStretch(1)
                col.addLayout(row)
            else:
                self._typed = QLineEdit()
                self._typed.setStyleSheet(f"font-size: 20pt; font-family: {SERIF}; padding: 10px 14px; border-radius: 12px;")
                self._typed.returnPressed.connect(self._round_next)
                col.addWidget(self._typed)
            col.addStretch(2)
        self._place.addWidget(w)
        if s.drill in ("card", "listen"):
            QTimer.singleShot(250, lambda: self._round and self._at < len(self._round) and self._round[self._at] is s and self._hear_word(s.item))
        (self._typed or self).setFocus()

    def _round_letter(self, i: int) -> None:
        s = self._round[self._at]
        if self._answered:
            return
        self._built.remove(i) if i in self._built else self._built.append(i)
        for k, b in enumerate(self._buttons):
            b.set_state(faded=k in self._built)
        made = "".join(s.letters[k] for k in self._built)
        self._made.setText(made)
        if len(self._built) == len(s.letters):
            self._round_answer(made == s.item.word.word)

    def _round_pick(self, i: int) -> None:
        if self._answered or i >= len(self._buttons):
            return
        s = self._round[self._at]
        for k, (b, o) in enumerate(zip(self._buttons, s.options, strict=True)):
            right = o is s.item
            b.set_state(GOOD if right else BAD if k == i else None, faded=not right and k != i)
        self._round_answer(s.options[i] is s.item)

    def _round_answer(self, ok: bool, nearly: bool = False) -> None:
        s, p = self._round[self._at], self.progress
        w = s.item
        if not s.again:
            self._asked += 1
            self._right += ok
        if not ok:
            self._slips[w.word.id] = self._slips.get(w.word.id, 0) + 1
            self._round.append(study.step(s.drill, w, self._round_pool, self._dice, again=True))
        p.tried()
        if s.drill != "listen":
            self._hear_word(w)
        if s.drill == "gap":
            self._show_gap(w, ok)
        example = "" if s.drill == "gap" or not w.facts.examples else "\n" + w.facts.examples[0][0]
        self._go.setText(t("Devam"))
        self._show_answer(ok, f"{w.word.word}  =  {w.meaning}{example}", nearly)
        self._settle_word(w)

    def _settle_word(self, w: study.Studied) -> None:
        if w in self._settled or any(x.item is w for x in self._round[self._at + 1:]):
            return
        self._settled.append(w)
        study.settle(self.progress, w.word, self._slips.get(w.word.id, 0), time.time())
        self.progress.save()

    def _round_known(self) -> None:
        """"I know this one": its steps go, it is asked again much later."""
        w = self._round[self._at].item
        self.progress.know(w.word.key, w.word.word)
        self.progress.save()
        self._round = [s for s in self._round if s.item is not w]
        self._round_open() if self._at < len(self._round) else self._round_end()

    def _round_next(self) -> None:
        if not self._round:
            return
        s = self._round[self._at]
        if s.drill == "write" and not self._answered:
            if self._typed.text().strip():
                r = study.written(self._typed.text(), s.item.word.word)
                self._typed.setReadOnly(True)
                self._round_answer(r > 0, r == 1)
                self.setFocus()
            return
        self._go.hue = QColor(self.hue)
        self._at += 1
        self._round_open() if self._at < len(self._round) else self._round_end()

    def _round_end(self) -> None:
        from .learn_window import Chunky, label, scroll
        if self._asked:
            self._over()
        self._round = []
        self.progress.save()
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        col.addSpacing(10)
        col.addWidget(label(t("Bu turda çalıştıkların"), 22, bold=True))
        if self._asked:
            col.addWidget(label(t("{r} / {n} doğru", r=self._right, n=self._asked), 13, muted=True))
        body = QWidget()
        rows = QGridLayout(body)
        rows.setHorizontalSpacing(16)
        rows.setVerticalSpacing(12)
        rows.setColumnStretch(2, 1)
        for i, x in enumerate(self._settled):
            c = self.progress.cards.get(x.word.id, {})
            days = round((c.get("d", 0) / 1000 - time.time()) / 86400)
            sign = QLabel()
            sign.setPixmap(strength(c.get("b", 0), self._off()).pixmap(40, 24))
            rows.addWidget(sign, i, 0)
            rows.addWidget(label(x.word.word, 14, bold=True, center=False), i, 1)
            rows.addWidget(label(x.meaning, 12, center=False), i, 2)
            rows.addWidget(label(t("{n} gün sonra", n=days) if days > 0 else t("Bugün yine"), 10.5, muted=True, center=False), i, 3)
        rows.setRowStretch(len(self._settled), 1)
        col.addWidget(scroll(body), 1)
        go = Chunky(t("Devam"), self.hue, size=13)
        go.clicked.connect(self._leave)
        self._go = go
        col.addWidget(go)
        self._page(w)
        go.setFocus()

    # ------------------------------------------------------------ a word
    def _off(self) -> str:
        pal = self.palette()
        return mix(pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText), 0.2).name()

    def _sound_button(self, w: study.Studied, size: int = 46):
        from .learn_window import Chunky
        b = Chunky("", self.hue)
        b.symbol = "sound"
        b.setFixedSize(size, size)
        b.setToolTip(t("Dinle"))
        b.clicked.connect(lambda: self._hear_word(w))
        return b

    def _word_head(self, w: study.Studied, size: float) -> QHBoxLayout:
        from .learn_window import label
        row = QHBoxLayout()
        row.setSpacing(14)
        text = QVBoxLayout()
        text.setSpacing(0)
        name = label(w.word.word, size, bold=True, center=False)
        name.setStyleSheet(name.styleSheet() + f"font-family: {SERIF};")
        text.addWidget(name)
        if w.reading:
            text.addWidget(label(w.reading, 12, muted=True, center=False))
        row.addLayout(text, 1)
        if w.lang and self._can_hear(w.lang):
            row.addWidget(self._sound_button(w))
        return row

    def _meaning_head(self, w: study.Studied) -> QHBoxLayout:
        from .learn_window import label, picture_label
        row = QHBoxLayout()
        row.setSpacing(16)
        if w.word.pic:
            row.addWidget(picture_label(w.word.pic, 72))
        row.addWidget(label(w.meaning, 20, bold=True, center=False), 1)
        return row

    def _show_gap(self, w: study.Studied, ok: bool | None) -> None:
        a, word, b, tr = w.gap
        mid = "&nbsp;_______&nbsp;" if ok is None else f'<b style="color:{(GOOD if ok else BAD).name()}">{escape(word)}</b>'
        muted = mix(self.palette().color(QPalette.ColorRole.Window), self.palette().color(QPalette.ColorRole.WindowText), 0.66).name()
        side = "rtl" if w.lang in crs.RTL else "ltr"
        self._gap_label.setText(
            f'<div dir="{side}" style="font-family:{SERIF}; font-size:17pt">{escape(a)}{mid}{escape(b)}</div>'
            f'<div style="font-size:12pt; color:{muted}">{escape(tr or w.meaning)}</div>')

    def _face(self, w: study.Studied) -> QWidget:
        """All that is known about a word."""
        from .learn_window import label, picture_label
        f = w.facts
        pal = self.palette()
        bg, ink = pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText)
        hue = QColor(self.hue)
        if bg.lightness() < 128:
            hue = mix(hue, QColor("white"), 0.3)
        muted = mix(bg, ink, 0.66).name()
        box = QWidget()
        col = QVBoxLayout(box)
        col.setContentsMargins(2, 6, 14, 10)
        col.setSpacing(6)
        head = QHBoxLayout()
        head.setSpacing(18)
        if w.word.pic:
            head.addWidget(picture_label(w.word.pic, 92))
        head.addLayout(self._word_head(w, 30), 1)
        col.addLayout(head)
        col.addWidget(label(w.meaning, 19, bold=True, center=False))

        def part(title: str) -> None:
            col.addSpacing(10)
            col.addWidget(label(t(title), 10.5, bold=True, muted=True, center=False))

        side = "rtl" if w.lang in crs.RTL else "ltr"
        if f.examples:
            part("Örnek cümleler")
            for text, tr in f.examples:
                at = next((a for a in (study.spot(text, x, w.lang) for x in [w.word.word, *f.forms]) if a), (0, 0))
                shown = (f'{escape(text[:at[0]])}<b style="color:{hue.name()}">{escape(text[at[0]:at[1]])}</b>{escape(text[at[1]:])}')
                row = QHBoxLayout()
                x = QLabel(f'<div dir="{side}" style="font-family:{SERIF}; font-size:14pt">{shown}</div>'
                           + (f'<div style="font-size:11.5pt; color:{muted}">{escape(tr)}</div>' if tr else ""))
                x.setWordWrap(True)
                x.setObjectName("example")
                x.setStyleSheet(f"#example {{ border-{'right' if self.layoutDirection() == Qt.LayoutDirection.RightToLeft else 'left'}:"
                                f" 4px solid {QColor(self.hue).name()}; padding: 1px 12px; background: transparent; }}")
                row.addWidget(x, 1)
                if w.lang and self._can_hear(w.lang):
                    b = QToolButton()
                    b.setText("♪")
                    b.setAutoRaise(True)
                    b.setToolTip(t("Dinle"))
                    b.clicked.connect(lambda _=False, s=text: self._say(w.lang, s))
                    row.addWidget(b, 0, Qt.AlignmentFlag.AlignTop)
                col.addLayout(row)
        if len(f.senses) > 1 or (f.senses and study.brief(f.senses[0][0]) != w.meaning):
            part("Bütün anlamları")
            html, last = "", None
            for i, (text, pos) in enumerate(f.senses, 1):
                if pos and pos != last:
                    html += f'<tr><td colspan=2><i style="color:{hue.name()}">{escape(pos)}</i></td></tr>'
                last = pos
                html += f'<tr><td style="padding-right:10px; color:{hue.name()}"><b>{i}</b></td><td>{escape(text)}</td></tr>'
            x = QLabel(f'<table style="font-family:{SERIF}; font-size:13pt" cellspacing=2>{html}</table>')
            x.setWordWrap(True)
            col.addWidget(x)
        if f.forms:
            part("Biçimleri")
            x = label(",  ".join(f.forms), 13, center=False)
            col.addWidget(x)
        if f.near:
            part("İlgili kelimeler")
            if self._lookup and not self._round:
                x = QLabel(",  ".join(f'<a href="{escape(n)}" style="color:{hue.name()}">{escape(n)}</a>' for n in f.near))
                x.linkActivated.connect(self._lookup)
            else:
                x = QLabel(escape(",  ".join(f.near)))
            x.setWordWrap(True)
            x.setStyleSheet("font-size: 13pt; background: transparent;")
            col.addWidget(x)
        if f.source:
            col.addSpacing(8)
            col.addWidget(label(f.source, 9.5, muted=True, center=False))
        col.addStretch(1)
        return box

    # ------------------------------------------------------------ a group
    def _group_page(self, g: study.Group, hue: str) -> None:
        from .learn_window import Chunky, label
        self._group, self.hue, self._face_open = g, hue, False
        s = study.standing(self.progress, g.words)
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 14)
        top = QHBoxLayout()
        top.addWidget(self._back(self._topics))
        top.addWidget(label(self._name(g), 19, bold=True, center=False), 1)
        col.addLayout(top)
        col.addWidget(Stand(s))
        col.addWidget(label(f"{t('{n} kelime', n=len(g.words))},  {s[0]} {t('iyi biliyorsun')},  {s[1]} {t('pekişiyor')}", 11, muted=True, center=False))
        go = Chunky(t("{n} yeni kelime öğren", n=min(s[2], study.NEW)) if s[2] else t("Hepsini tekrar et"), hue, size=13)

        def start() -> None:
            if g.kind != "mine":
                self.progress.group = g.id
            self._learn_group(g, hue, review=False) if s[2] else self._practise(g, "word", hue)

        go.clicked.connect(start)
        col.addWidget(go)
        col.addSpacing(4)
        col.addWidget(label(t("Bu kelimelerle alıştırma"), 12, bold=True, center=False))
        row = QHBoxLayout()
        row.setSpacing(8)
        for d in study.DRILLS:
            b = Chunky(t(DRILL_NAMES[d]), size=11.5)
            b.setEnabled(d != "listen" or self._can_hear(self.lang))
            if not b.isEnabled():
                b.set_state(faded=True)
                b.setToolTip(t("Bu dil için ses yok"))
            b.clicked.connect(lambda _=False, d=d: self._practise(g, d, hue))
            row.addWidget(b)
        col.addLayout(row)
        col.addWidget(self._word_table(g), 1)
        self._page(w)

    def _word_table(self, g: study.Group) -> QTreeWidget:
        table = QTreeWidget()
        table.setHeaderHidden(True)
        table.setRootIsDecorated(False)
        table.setUniformRowHeights(True)
        table.setColumnCount(3)
        table.setIconSize(QSize(34, 24))
        table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        table.setVerticalScrollMode(QAbstractItemView.ScrollMode.ScrollPerPixel)
        big = QFont(table.font())
        big.setPointSizeF(13)
        big.setBold(True)
        off, items = self._off(), []
        for w in g.words:
            c = self.progress.cards.get(w.id) or {}
            it = QTreeWidgetItem([w.word, "   ".join(x for x in (w.reading, w.meaning) if x), ""])
            it.setFont(0, big)
            it.setIcon(2, strength(c.get("b", 0) if c.get("s") else -1, off))
            it.setSizeHint(0, QSize(10, 36))
            items.append(it)
        table.addTopLevelItems(items)
        head = table.header()
        head.setStretchLastSection(False)
        head.setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        head.setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        head.setSectionResizeMode(2, QHeaderView.ResizeMode.Fixed)
        m = QFontMetrics(big)
        table.setColumnWidth(0, min(300, 36 + max((m.horizontalAdvance(w.word) for w in g.words), default=80)))
        table.setColumnWidth(2, 48)
        todo = {i for i, w in enumerate(g.words) if not w.meaning}

        def fill() -> None:
            """Meanings of the rows in sight, asked of the dictionaries."""
            first = table.indexAt(table.viewport().rect().topLeft() + table.viewport().rect().topLeft()).row()
            rows = [i for i in range(max(first, 0), max(first, 0) + table.viewport().height() // 30 + 2) if i in todo][:10]
            if not rows:
                return
            for i, x in zip(rows, self._studied([g.words[i] for i in rows]), strict=True):
                todo.discard(i)
                items[i].setText(1, "   ".join(y for y in (g.words[i].reading, x.meaning) if y))
            later.start(15)

        later = QTimer(table)
        later.setSingleShot(True)
        later.timeout.connect(fill)
        table.verticalScrollBar().valueChanged.connect(lambda _v: later.start(80))
        later.start(30)
        table.itemActivated.connect(lambda it, _c: self._word_page(g.words[table.indexOfTopLevelItem(it)]))
        table.itemClicked.connect(lambda it, _c: self._word_page(g.words[table.indexOfTopLevelItem(it)]))
        return table

    def _word_page(self, w: study.StudyWord) -> None:
        from .learn_window import Chunky, scroll
        g, hue = self._group, self.hue
        x = self._studied([w])[0]
        page = QWidget()
        col = QVBoxLayout(page)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(lambda: self._group_page(g, hue)))
        top.addStretch(1)
        col.addLayout(top)
        col.addWidget(scroll(self._face(x)), 1)
        if self._lookup:
            b = Chunky(t("Sözlükte aç"), hue, size=13)
            b.clicked.connect(lambda: self._lookup(w.word))
            col.addWidget(b)
        self._page(page)
        self._face_open = True
        self._hear_word(x)

    # ------------------------------------------------------------ keys
    def _words_key(self, key: int, text: str) -> bool:
        """A key on these pages; False: not for them."""
        enter = key in (Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space)
        if self._round:
            s = self._round[self._at]
            if key == Qt.Key.Key_Escape:
                self._round_stop()
            elif enter and self._go.isVisible():
                self._round_next()
            elif s.options and text in ("1", "2", "3", "4"):
                self._round_pick(int(text) - 1)
            elif s.drill == "letters" and not self._answered:
                if key == Qt.Key.Key_Backspace and self._built:
                    self._round_letter(self._built[-1])
                elif text:
                    i = next((k for k, c in enumerate(s.letters) if k not in self._built and crs.same(c, text)), None)
                    if i is not None:
                        self._round_letter(i)
            return True
        if key == Qt.Key.Key_Escape and self._group is not None:
            self._group_page(self._group, self.hue) if self._face_open else self._topics()
            return True
        return False
