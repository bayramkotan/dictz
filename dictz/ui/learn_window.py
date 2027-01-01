"""Öğren (0.4.3): the picture course as a window.

Three pages in one window: the topics (a picture button each, with a ring of
its three lessons), a topic (its words — a click reads them — and its
lessons) and a lesson, one thing at a time: a new word, which picture, which
word, listening, letters to put in order, pairs. An answer raises a green or
a red strip; a missed word comes again at the end. Keys: 1 … 4 choose, letters
spell, Enter goes on, Esc goes back. The course and the progress are in
``core.course``; the phone and the Rust edition (``gui/app/learn.rs``) play
the same lessons.

0.4.5: the days in a row. A card above the topics says what is left for today
and "Bugünün dersi" plays it in one go: old words, words looked up in the
dictionaries, a new lesson. A day that was just done is celebrated once; a
click on the flame opens "Serim" with the calendar, the savers and badges.

0.4.6: a much bigger "Serim" (``streak_view.py``): a flame that grows, the
road to the next mark, months with golden days and a medal, this week beside
the last one, awards in steps, and a broken row that can come back.

0.4.7: *Kelimeler* (``study_view.py``) is the first page: words of topics, lists
and the reader's own, taught with the dictionaries; the course is *Dersler*.
"""
from __future__ import annotations

import math
import random
from collections.abc import Callable
from datetime import date
from functools import lru_cache
from pathlib import Path

from PySide6.QtCore import QEvent, QPointF, QRectF, QSize, Qt, QTimer
from PySide6.QtGui import (
    QColor,
    QFont,
    QFontMetrics,
    QIcon,
    QPainter,
    QPainterPath,
    QPalette,
    QPen,
)
from PySide6.QtWidgets import (
    QAbstractButton,
    QComboBox,
    QDialog,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QScrollArea,
    QSizePolicy,
    QStackedWidget,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from ..core import course as crs
from ..core import streak as rules
from ..core.i18n import current, t
from ..core.streak import MOST, Event
from . import streak_view as row_view
from .icons import icon
from .learn_draw import (
    BAD,
    COVER,
    FIRE,
    GOLD,
    GOOD,
    draw_picture,
    draw_shield,
    draw_star,
    draw_tick,
    mix,
    picture,
    round_pen,
)
from .study_view import Words

HUES = ("#3b6cf6", "#8b5cf6", "#0ea5b7", "#16a34a", "#eb8a00", "#e5487d", "#ef6a3a")
FLAGS = Path(__file__).resolve().parent.parent / "resources" / "flags"


@lru_cache(maxsize=12)
def streak_icon(done: bool, level: int = 2) -> QIcon:
    """The flame of the row; without its colours while today does not count yet."""
    return QIcon(picture(f"flame{max(level, 1)}" if done else "flame0"))


class Chunky(QAbstractButton):
    """A button with a thick lower edge that sinks when it is pressed."""

    DEPTH = 4

    def __init__(self, text: str = "", hue: str | QColor | None = None, pic: str = "", size: float = 12.0,
                 round_: bool = False, parent: QWidget | None = None):
        super().__init__(parent)
        self.setText(text)
        self.hue = QColor(hue) if hue is not None else None
        self.pic, self.points, self.round = pic, size, round_
        self.symbol = ""  # a toolbar icon instead of a text
        self.tint: QColor | None = None  # right, wrong, chosen
        self.faded = False
        self.stars: int | None = None
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setMinimumHeight(46)

    def set_state(self, tint: QColor | None = None, faded: bool = False) -> None:
        self.tint, self.faded = tint, faded
        self.update()

    def sizeHint(self) -> QSize:  # noqa: N802
        f = QFont(self.font())
        f.setPointSizeF(self.points)
        return QSize(QFontMetrics(f).horizontalAdvance(self.text()) + 40, max(46, self.minimumHeight()))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        base, ink = pal.color(QPalette.ColorRole.Base), pal.color(QPalette.ColorRole.Text)
        if self.faded:
            p.setOpacity(0.4)
        if self.hue is not None:
            face, edge, text = self.hue, self.hue.darker(135), QColor("white")
        else:
            edge = self.tint or mix(base, ink, 0.2)
            face, text = mix(base, self.tint, 0.22) if self.tint else base, ink
        if self.underMouse() and self.isEnabled() and not self.tint:
            face = mix(face, QColor("white") if self.hue else ink, 0.07)
        sunk = self.DEPTH - 1 if self.isDown() else 0
        box = QRectF(self.rect()).adjusted(1, 1 + sunk, -1, -1 - self.DEPTH + sunk)
        radius = box.height() / 2 if self.round else 13
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(edge)
        p.drawRoundedRect(box.adjusted(0, 4, 0, self.DEPTH - sunk), radius, radius)
        p.setBrush(face)
        p.setPen(Qt.PenStyle.NoPen if self.hue else QPen(edge, 1.6))
        p.drawRoundedRect(box, radius, radius)
        if self.hasFocus():
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.setPen(QPen(pal.color(QPalette.ColorRole.Highlight), 2))
            p.drawRoundedRect(box.adjusted(2, 2, -2, -2), radius - 2, radius - 2)
        f = QFont(self.font())
        f.setPointSizeF(self.points)
        f.setBold(True)
        p.setFont(f)
        p.setPen(text)
        if self.pic and self.text():
            s = min(box.height() - 10, 40.0)
            draw_picture(p, self.pic, QRectF(box.left() + 10, box.center().y() - s / 2, s, s))
            p.drawText(box.adjusted(s + 18, 0, -8, 0), Qt.AlignmentFlag.AlignVCenter, self.text())
        elif self.symbol:
            s = min(box.width(), box.height()) * 0.56
            icon(self.symbol, text.name()).paint(p, QRectF(box.center().x() - s / 2, box.center().y() - s / 2, s, s).toRect())
        elif self.pic:
            s = min(box.width(), box.height()) * 0.72
            draw_picture(p, self.pic, QRectF(box.center().x() - s / 2, box.center().y() - s / 2, s, s))
        elif self.stars is not None:
            p.drawText(box.adjusted(18, 0, -90, 0), Qt.AlignmentFlag.AlignVCenter, self.text())
            for i in range(3):
                c = GOLD if i < self.stars else mix(face, text, 0.25)
                draw_star(p, QPointF(box.right() - 72 + i * 24, box.center().y()), 10, c)
        else:
            p.drawText(box.adjusted(8, 0, -8, 0), Qt.AlignmentFlag.AlignCenter, self.text())
        p.end()


class Stars(QWidget):
    def __init__(self, n: int, parent: QWidget | None = None):
        super().__init__(parent)
        self.n = n
        self.setFixedSize(190, 74)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        off = mix(pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText), 0.16)
        for i in range(3):
            draw_star(p, QPointF(35 + i * 60, 32 if i == 1 else 42), 28 if i == 1 else 22, GOLD if i < self.n else off)


class Days(QWidget):
    """Weeks of days, Monday first: done, covered by a saver, today, to come."""

    def __init__(self, row: crs.Streak, today: int, weeks: int = 1, cell: int = 40, numbers: bool = False,
                 parent: QWidget | None = None):
        super().__init__(parent)
        self.row, self.today, self.weeks, self.cell, self.numbers = row, today, weeks, cell, numbers
        self.names = t("Pt|Sa|Ça|Pe|Cu|Ct|Pa").split("|")
        self.setFixedSize(cell * 7, 18 + cell * weeks)
        monday = today - (today - 1) % 7
        self.first = monday - 7 * (weeks - 1)
        done = sum(row.day(self.first + i, today) != 0 for i in range(7 * weeks))
        self.setAccessibleName(f"{t('{n} gün', n=done)}")

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        bg, ink = pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText)
        rtl = self.layoutDirection() == Qt.LayoutDirection.RightToLeft
        f = QFont(self.font())
        f.setPointSizeF(8.5)
        r = self.cell * 0.36
        for i in range(7 * self.weeks):
            c = 6 - i % 7 if rtl else i % 7
            at = QPointF((c + 0.5) * self.cell, 18 + (i // 7 + 0.5) * self.cell)
            if i < 7:
                f.setBold(False)
                p.setFont(f)
                p.setPen(mix(bg, ink, 0.66))
                box = QRectF(at.x() - self.cell / 2 + 1, 0, self.cell - 2, 16)
                p.drawText(box, Qt.AlignmentFlag.AlignCenter,
                           p.fontMetrics().elidedText(self.names[i], Qt.TextElideMode.ElideRight, self.cell - 2))
            day = self.first + i
            n = self.row.day(day, self.today)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(FIRE if n > 0 else mix(bg, COVER, 0.24) if n < 0 else mix(bg, ink, 0.05 if day > self.today else 0.11))
            p.drawEllipse(at, r, r)
            if n > 0:
                draw_tick(p, at, r)
            elif n < 0:
                draw_shield(p, at, r * 0.62, COVER)
            elif self.numbers and day <= self.today:
                f.setBold(day == self.today)
                p.setFont(f)
                p.setPen(mix(bg, ink, 0.66))
                p.drawText(QRectF(at.x() - r, at.y() - r, 2 * r, 2 * r), Qt.AlignmentFlag.AlignCenter,
                           str(date.fromordinal(day).day))
            if day == self.today:
                p.setPen(round_pen(FIRE, 2))
                p.setBrush(Qt.BrushStyle.NoBrush)
                p.drawEllipse(at, r + 2.5, r + 2.5)


class Card(QWidget):
    """A warm box around today (painted: a style sheet would not know the theme's colours yet)."""

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        bg = self.palette().color(QPalette.ColorRole.Window)
        p.setPen(QPen(mix(bg, FIRE, 0.34), 1))
        p.setBrush(mix(bg, FIRE, 0.09))
        p.drawRoundedRect(QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5), 14, 14)


class Sign(QWidget):
    """A small drawing: the savers kept (shields), a task's box, a badge."""

    def __init__(self, kind: str, value: int, size: int = 30, on: bool = True, parent: QWidget | None = None):
        super().__init__(parent)
        self.kind, self.value, self.on = kind, value, on
        self.setFixedSize(size * MOST if kind == "savers" else size, size)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        off = mix(pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText), 0.16)
        s = self.height()
        mid = QPointF(s / 2, s / 2)
        if self.kind == "savers":
            for i in range(MOST):
                draw_shield(p, QPointF((i + 0.5) * s, s / 2), s * 0.4, COVER if i < self.value else off)
        elif self.kind == "task":
            p.setPen(Qt.PenStyle.NoPen if self.on else QPen(off, 2))
            p.setBrush(GOOD if self.on else Qt.BrushStyle.NoBrush)
            p.drawEllipse(mid, s * 0.42, s * 0.42)
            if self.on:
                draw_tick(p, mid, s * 0.42)
        else:
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(GOLD if self.on else off)
            path = QPainterPath()
            for i in range(24):
                a, q = i * math.pi / 12, s * (0.48 if i % 2 == 0 else 0.42)
                at = mid + QPointF(math.cos(a) * q, math.sin(a) * q)
                path.moveTo(at) if i == 0 else path.lineTo(at)
            path.closeSubpath()
            p.drawPath(path)
            f = QFont(self.font())
            f.setBold(True)
            f.setPixelSize(round(s * (0.3 if self.value > 99 else 0.36)))
            p.setFont(f)
            p.setPen(QColor("#5b3a00") if self.on else mix(off, pal.color(QPalette.ColorRole.WindowText), 0.6))
            p.drawText(self.rect(), Qt.AlignmentFlag.AlignCenter, str(self.value))


TASK_TEXTS = {"review": "Eski kelimeleri tekrar et", "looked": "Aradığın kelimeleri öğren", "lesson": "Bir ders bitir"}


class TopicButton(QAbstractButton):
    """A topic: its picture on its colour, a ring of its three lessons, its name."""

    def __init__(self, unit: crs.Unit, hue: str, done: list[int], now: bool, parent: QWidget | None = None):
        super().__init__(parent)
        self.unit, self.hue, self.done, self.now = unit, QColor(hue), done, now
        self.setFixedSize(168, 172)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setText(t(unit.title))
        self.setToolTip(t("{n} kelime", n=len(unit.words)))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        bg, ink = pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText)
        mid = QPointF(self.width() / 2, 66)
        ahead = not self.now and not any(self.done)
        for i, stars in enumerate(self.done):
            p.setPen(round_pen(GOLD if stars else mix(bg, ink, 0.14), 6.5))
            p.drawArc(QRectF(mid.x() - 56, mid.y() - 56, 112, 112), round((90 - i * 120 - 8) * 16), round(-104 * 16))
        face = mix(bg, self.hue, 0.34) if ahead else mix(self.hue, QColor("white"), 0.1)
        if self.underMouse():
            face = mix(face, QColor("white"), 0.14)
        sunk = 4 if self.isDown() else 0
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(face.darker(125))
        p.drawEllipse(mid + QPointF(0, 4), 44, 44)
        p.setBrush(face)
        p.drawEllipse(mid + QPointF(0, sunk - 2), 44, 44)
        draw_picture(p, self.unit.pic, QRectF(mid.x() - 27, mid.y() - 29 + sunk, 54, 54))
        if all(self.done):
            p.setBrush(bg)
            p.drawEllipse(mid + QPointF(36, 34), 15, 15)
            draw_star(p, mid + QPointF(36, 34), 9, GOLD)
        f = QFont(self.font())
        f.setBold(True)
        if f.pixelSize() > 0:  # the theme's size is in pixels
            f.setPixelSize(f.pixelSize() + 1)
        else:
            f.setPointSizeF(f.pointSizeF() + 0.5)
        p.setFont(f)
        p.setPen(ink if not ahead else mix(bg, ink, 0.72))
        p.drawText(QRectF(2, 126, self.width() - 4, 20), Qt.AlignmentFlag.AlignCenter,
                   p.fontMetrics().elidedText(self.text(), Qt.TextElideMode.ElideRight, self.width() - 6))
        if self.now:
            p.setPen(Qt.PenStyle.NoPen)
            w = p.fontMetrics().horizontalAdvance(t("Başla")) + 24
            pill = QRectF((self.width() - w) / 2, 148, w, 21)
            p.setBrush(self.hue)
            p.drawRoundedRect(pill, 10.5, 10.5)
            p.setPen(QColor("white"))
            p.drawText(pill, Qt.AlignmentFlag.AlignCenter, t("Başla"))


class Bar(QWidget):
    """How far the lesson is."""

    def __init__(self, parent: QWidget | None = None):
        super().__init__(parent)
        self.part, self.hue = 0.0, QColor(HUES[0])
        self.setFixedHeight(16)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(mix(pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText), 0.13))
        p.drawRoundedRect(self.rect(), 8, 8)
        if self.part <= 0:
            return
        w = max(16.0, self.width() * min(self.part, 1.0))
        x = self.width() - w if self.layoutDirection() == Qt.LayoutDirection.RightToLeft else 0
        p.setBrush(self.hue)
        p.drawRoundedRect(QRectF(x, 0, w, 16), 8, 8)
        if w > 26:
            p.setBrush(QColor(255, 255, 255, 90))
            p.drawRoundedRect(QRectF(x + 9, 4, w - 18, 3), 1.5, 1.5)


def label(text: str, size: float, bold: bool = False, muted: bool = False, center: bool = True) -> QLabel:
    w = QLabel(text)
    # a style sheet: the theme's own one would win over setFont
    w.setStyleSheet(f"font-size: {size}pt; font-weight: {700 if bold else 400}; background: transparent;")
    w.setWordWrap(True)
    if center:
        w.setAlignment(Qt.AlignmentFlag.AlignCenter)
    if muted:
        w.setForegroundRole(QPalette.ColorRole.PlaceholderText)
    return w


def picture_label(pic: str, size: int) -> QLabel:
    w = QLabel()
    ratio = w.devicePixelRatioF()
    pm = picture(pic).scaled(round(size * ratio), round(size * ratio), Qt.AspectRatioMode.KeepAspectRatio,
                             Qt.TransformationMode.SmoothTransformation)
    pm.setDevicePixelRatio(ratio)
    w.setPixmap(pm)
    w.setAlignment(Qt.AlignmentFlag.AlignCenter)
    return w


def scroll(widget: QWidget) -> QScrollArea:
    a = QScrollArea()
    a.setWidgetResizable(True)
    a.setFrameShape(QScrollArea.Shape.NoFrame)
    a.setWidget(widget)
    return a


class LearnWindow(Words, QDialog):
    """``say(lang, word) -> bool`` reads a word aloud (False = it will not)."""

    def __init__(self, data_dir: Path | None, say: Callable[[str, str], bool] | None = None,
                 can_hear: Callable[[str], bool] | None = None, parent: QWidget | None = None,
                 words: Callable[[], list[str]] | None = None, article: Callable[[str], str] | None = None,
                 looked: Callable[[], list[dict]] | None = None, changed: Callable[[], None] | None = None,
                 study_words: Callable[[list[str]], list[list[dict]]] | None = None,
                 lookup: Callable[[str], None] | None = None):
        super().__init__(parent)
        self._favorites = words or list
        self._looked = looked or list  # the history: {word, time}, the newest first
        self._changed = changed or (lambda: None)  # the days in a row may be others now
        self._event: Event | None = None
        self._next_parts: list[Callable[[], None]] = []  # of today's lesson
        self._deck_looked = False
        self._whole = False  # today has just become whole
        self._awards: list[tuple[str, int]] = []  # the awards that have just gone up
        self._explained: dict[str, bool] = {}
        self._article = article or (lambda _w: "")
        self._start_words(study_words, lookup)
        self.setWindowTitle(t("Öğren"))
        self.setWindowFlag(Qt.WindowType.WindowMaximizeButtonHint)
        self.resize(820, 740)
        self.course = crs.load()
        self.progress = crs.Progress(data_dir)
        self._say = say or (lambda *_: False)
        self._can_hear = can_hear or (lambda _lang: False)
        self.unit: crs.Unit | None = None
        self.hue = HUES[0]
        if not self.course.has(self.progress.lang):
            self.progress.lang = "en" if current() != "en" else "de"

        self.stack = QStackedWidget()
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.addWidget(self.stack)
        self._steps: list[crs.Step] = []
        self._card_keys = None
        self._topics()

    def today_again(self) -> None:
        """Opened again: another day may have begun."""
        if self.isHidden() and not self._steps and not self._round and not self._card_keys:
            self._topics()

    def show_row(self) -> None:
        """Serim (the flame in the toolbar); an open lesson goes on."""
        if not self._steps and not self._round and not self._card_keys:
            self._row_page()

    # ------------------------------------------------------------ helpers
    @property
    def lang(self) -> str:
        return self.progress.lang

    @property
    def native(self) -> str:
        return crs.explained_in(self.course, self.lang, current())

    def _page(self, w: QWidget) -> None:
        """Show ``w`` instead of the page now open."""
        self._row_open = False
        old = self.stack.currentWidget()
        self.stack.addWidget(w)
        self.stack.setCurrentWidget(w)
        if old is not None:
            self.stack.removeWidget(old)
            old.deleteLater()

    def _back(self, then: Callable[[], None]) -> QToolButton:
        b = QToolButton()
        b.setText("‹" if self.layoutDirection() == Qt.LayoutDirection.LeftToRight else "›")
        b.setStyleSheet("font-size: 20pt; padding: 0 8px 4px 8px; border: none;")
        b.setAutoRaise(True)
        b.setToolTip(t("Geri"))
        b.clicked.connect(then)
        return b

    # ------------------------------------------------------------ the topics
    def _topics(self) -> None:
        self.unit, self._event, self._steps, self._next_parts, self._in_today = None, None, [], [], False
        self.progress.new_day()
        self._changed()
        self._group = None
        if self._tab == "words":
            self._words_page()
            return
        p = self.progress
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 0)
        col.addLayout(self._top_row())
        due = p.due(self.course, self.lang)
        done = p.row.done(date.today().toordinal())
        col.addWidget(self._today_card(due, done))
        if due and done:  # else they are in today's lesson
            b = Chunky(t("Tekrar zamanı") + " · " + t("{n} kelime seni bekliyor", n=len(due)), "#0ea5b7", size=11.5)
            b.clicked.connect(lambda: self._review(due))
            col.addWidget(b)
        mine = p.due_words("*", self._favorites())
        if mine and done:
            b = Chunky("★  " + t("Favorilerinden kartlar") + " · " + t("{n} kelime", n=len(mine)), "#e5487d", size=11.5)
            b.clicked.connect(lambda: self._cards(mine[:20]))
            col.addWidget(b)
        grid_box = QWidget()
        grid = QGridLayout(grid_box)
        grid.setSpacing(4)
        now = p.current(self.course, self.lang)
        for i, u in enumerate(self.course.units):
            stars = [p.stars_of(self.lang, u.id, k) for k in range(crs.LESSONS)]
            b = TopicButton(u, HUES[i % len(HUES)], stars, i == now)
            b.clicked.connect(lambda _=False, i=i: self._topic(i))
            grid.addWidget(b, i // 4, i % 4, Qt.AlignmentFlag.AlignCenter)
        grid.setRowStretch(grid.rowCount(), 1)
        area = scroll(grid_box)
        col.addWidget(area, 1)
        self._page(w)
        QTimer.singleShot(0, lambda: area.verticalScrollBar().setValue(max(0, (now // 4 - 1) * 172)))

    def _top_row(self) -> QHBoxLayout:
        """The language, the two halves, words learnt and the day's goal."""
        top = QHBoxLayout()
        box = QComboBox()
        box.setIconSize(QSize(24, 17))
        for code, name in self.course.langs:
            if code != current():
                flag = FLAGS / f"{code}.png"
                box.addItem(QIcon(str(flag)) if flag.exists() else QIcon(), name, code)
        box.setCurrentIndex(max(box.findData(self.lang), 0))
        box.setMinimumHeight(32)
        box.setToolTip(t("Hangi dili öğrenmek istiyorsun?"))
        box.activated.connect(lambda i: self._set_lang(box.itemData(i)))
        top.addWidget(box)
        top.addSpacing(12)
        for name, text in (("words", "Kelimeler"), ("lessons", "Dersler")):
            b = Chunky(t(text), HUES[0] if self._tab == name else None, size=11.5)
            b.setSizePolicy(QSizePolicy.Policy.Minimum, QSizePolicy.Policy.Fixed)
            b.clicked.connect(lambda _=False, name=name: self._show_tab(name))
            top.addWidget(b)
        top.addStretch(1)
        p = self.progress
        for text, tip in ((f"★ {p.learnt(self.lang)}", t("öğrenildi")),
                          (f"{p.today} / {p.goal}", t("Günlük hedef"))):
            x = label(text, 12.5, bold=True)
            x.setToolTip(tip)
            top.addWidget(x)
            top.addSpacing(10)
        return top

    def _show_tab(self, name: str) -> None:
        self._tab = name
        self._topics()

    def _set_lang(self, lang: str) -> None:
        self.progress.lang = lang
        self.progress.save()
        self._topics()

    # ------------------------------------------------------------ today and the days in a row (0.4.5)
    def _looked_due(self) -> list[str]:
        """The next words looked up, five at most, that a dictionary explains."""
        out: list[str] = []
        for w in self.progress.looked_words(self._looked())[:15]:
            if w not in self._explained:
                self._explained[w] = bool(self._article(w))
            if self._explained[w]:
                out.append(w)
            if len(out) == 5:
                break
        return out

    def _today_card(self, due: list, done: bool) -> QWidget:
        """The flame, this week, what is left for today and one button."""
        p, today = self.progress, date.today().toordinal()
        card = Card()
        col = QVBoxLayout(card)
        col.setContentsMargins(14, 10, 14, 10)
        top = QHBoxLayout()
        top.setSpacing(12)
        n = p.row.now(today)
        flame = QToolButton()
        flame.setIcon(streak_icon(True, rules.flame(n)) if n else streak_icon(False))
        flame.setIconSize(QSize(44, 44))
        flame.setAutoRaise(True)
        flame.setStyleSheet("background: transparent; border: none;")
        flame.setCursor(Qt.CursorShape.PointingHandCursor)
        flame.setToolTip(t("Serim"))
        flame.setAccessibleName(t("Serim"))
        flame.clicked.connect(self._row_page)
        top.addWidget(flame)
        names = QVBoxLayout()
        names.setSpacing(0)
        names.addWidget(label(t("{n} günlük seri", n=n) if n else t("Serine bugün başla"), 14, bold=True, center=False))
        whole = p.row.done_day in p.row.whole and done
        goal = p.row.goal(today)[1]
        names.addWidget(label(t("Tam gün") + " ★" if whole else t("Bugün tamam!") if done else t("Birkaç dakika yeter"),
                              10.5, center=False))
        if n and goal:
            names.addWidget(label(t("Sıradaki hedef: {n} gün", n=goal), 9.5, muted=True, center=False))
        top.addLayout(names, 1)
        week = Days(p.row, today, cell=34)
        week.setCursor(Qt.CursorShape.PointingHandCursor)
        week.mousePressEvent = lambda _e: self._row_page()
        top.addWidget(week)
        tasks = p.row.tasks(len(due), len(self._looked_due()))
        left = any(k < of for _n, k, of in tasks)
        self.today_button = go = Chunky(t("Devam") if done or p.today else t("Bugünün dersi"), FIRE.darker(118), size=12)
        go.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
        go.clicked.connect(self._today)
        go.setVisible(left or not done)
        top.addWidget(go)
        col.addLayout(top)
        col.addWidget(row_view.Tasks(tasks, whole, TASK_TEXTS, self._row_page))
        lost = p.row.rescue(today)
        if lost:
            col.addSpacing(4)
            col.addWidget(row_view.Rescue(lost, p.today))
        return card

    def _today(self) -> None:
        """What is left for today in one go; short days get a lesson too."""
        p = self.progress
        due, looked = p.due(self.course, self.lang), self._looked_due()
        open_ = {n for n, k, of in p.row.tasks(len(due), len(looked)) if k < of}
        parts, answers = [], 0
        if "review" in open_ and due:
            parts.append(lambda: self._review(due[:8]))
            answers += min(len(due), 8)
        if "looked" in open_ and looked:
            parts.append(lambda: self._cards(looked, looked=True))
            answers += len(looked)
        if answers < 8:
            def lesson() -> None:
                self.unit, n = p.next_lesson(self.course, self.lang)
                self.hue = HUES[self.course.units.index(self.unit) % len(HUES)]
                self.play(n)
            parts.append(lesson)
        self._next_parts, self._in_today = parts, True
        self._go_on()

    def _go_on(self) -> None:
        """After a part: the next one, then the day is celebrated, or back."""
        if self._next_parts:
            self._next_parts.pop(0)()
        elif self._day_news():
            event, self._event = self._event, None
            self._celebrate(event)
        elif self.unit is not None and not self._in_today:
            self._topic(self.course.units.index(self.unit))
        else:
            self._topics()

    def _day_news(self) -> bool:
        """Is there something to celebrate: the day, a whole day, an award?"""
        p, today = self.progress, date.today().toordinal()
        self._whole |= p.row.fill(today, len(p.due(self.course, self.lang)), len(self._looked_due()))
        self._awards += p.row.news(p.values())
        p.save()
        return self._event is not None or self._whole or bool(self._awards)

    def _over(self, lesson: bool = False) -> None:
        self._event = self.progress.round_over(lesson) or self._event
        self.progress.save()
        self._changed()

    def _celebrate(self, e: Event | None) -> None:
        """What the day brought: the flame, this week, then line by line."""
        row, today = self.progress.row, date.today().toordinal()
        whole, awards, self._whole, self._awards = self._whole, self._awards, False, []
        n = e.streak if e else row.now(today)
        before = max(n - 1, e.back if e else 0) if e else n
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        col.setSpacing(8)
        col.addStretch(2)
        big = row_view.BigFlame(n, before)
        col.addWidget(big, 0, Qt.AlignmentFlag.AlignHCenter)
        number = label(t("{n} günlük seri", n=n), 27, bold=True)
        big.anim.valueChanged.connect(
            lambda v: number.setText(t("{n} günlük seri", n=round(before + (n - before) * v))))
        col.addWidget(number)
        col.addWidget(label(t("Bugünün bütün görevleri tamam!") if whole else t("Bugün tamam!") if row.done(today)
                            else t("Başarılar"), 13.5))
        col.addSpacing(6)
        col.addWidget(Days(row, today, cell=52), 0, Qt.AlignmentFlag.AlignHCenter)
        col.addSpacing(6)

        def line(sign: QWidget, text: str) -> None:
            box = QHBoxLayout()
            box.addStretch(1)
            box.addWidget(sign)
            x = label(text, 12.5, bold=True, center=False)
            x.setWordWrap(False)
            box.addWidget(x)
            box.addStretch(1)
            col.addLayout(box)

        if e and e.back:
            line(picture_label("flame2", 34), t("Seri geri geldi!"))
        if rules.flame(n) > rules.flame(before) and n > 1:
            line(picture_label(f"flame{rules.flame(n)}", 34),
                 t("Alevin büyüdü: {name}", name=t(row_view.FLAME_NAMES[rules.flame(n)])))
        if whole:
            line(picture_label("2b50", 32), t("Tam gün"))
        if e and e.badge:
            line(Sign("badge", e.badge, 42), t("Yeni rozet: {n} gün", n=e.badge))
        if e and e.saved:
            line(Sign("savers", row.freezes, 26), t("Seri koruması kaçırdığın günü kurtardı"))
        if e and e.freeze:
            line(Sign("savers", row.freezes, 26), t("Seri koruması kazandın"))
        for name, goal in [a for a in awards if a[0] != "row" and not (a[0] == "whole" and whole and a[1] == 1)][:3]:
            pic, title = row_view.AWARDS[name]
            line(picture_label(pic, 34), f"{t(title)}: {goal}")
        col.addStretch(3)
        self._go = go = Chunky(t("Devam"), FIRE.darker(118), size=13)
        go.clicked.connect(self._go_on)
        col.addWidget(go)
        self._page(w)
        go.setFocus()
        self._flame = big
        big.play()

    def _row_page(self) -> None:
        """Serim: the flame and its road, months and medals, weeks, savers, awards."""
        p, today = self.progress, date.today().toordinal()
        row = p.row
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 6, 0)
        top = QHBoxLayout()
        top.addWidget(self._back(self._topics))
        top.addWidget(label(t("Serim"), 19, bold=True, center=False), 1)
        col.addLayout(top)
        body = QWidget()
        page = QVBoxLayout(body)
        page.setContentsMargins(0, 6, 12, 18)
        page.setSpacing(14)
        page.addWidget(row_view.Hero(row, today))
        lost = row.rescue(today)
        if lost:
            page.addWidget(row_view.Rescue(lost, p.today))
        two = QHBoxLayout()
        two.setSpacing(14)
        two.addWidget(row_view.Month(row, today), 1)
        right = QVBoxLayout()
        right.setSpacing(14)
        right.addWidget(row_view.Week(row, today))
        right.addWidget(row_view.SaverCard(row, today))
        right.addWidget(label(t(
            "Kaçırdığın bir günde serini korur. Her 7 günde bir kazanılır, en çok 2 tane birikir."), 9.5, center=False))
        right.addStretch(1)
        two.addLayout(right, 1)
        page.addLayout(two)
        page.addWidget(label(t("Başarılar"), 14, bold=True, center=False))
        grid = QGridLayout()
        grid.setSpacing(12)
        for i, (name, value) in enumerate(p.values().items()):
            grid.addWidget(row_view.Award(name, value), i // 3, i % 3)
        page.addLayout(grid)
        page.addWidget(label(t("Madalyalarım"), 14, bold=True, center=False))
        page.addWidget(row_view.Shelf(row, today))
        page.addWidget(label(t("Bir ders bitirince ya da 10 kelime cevaplayınca gün sayılır.") + " " + t(
            "Tam gün: günün bütün görevleri"), 9.5, center=False))
        area = scroll(body)
        area.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        col.addWidget(area, 1)
        self._page(w)
        self._row_open = True

    # ------------------------------------------------------------ cards from the favourites (0.4.4)
    def _cards(self, words: list[str], looked: bool = False) -> None:
        """A favourite (or a word looked up), its article behind "Göster",
        known or not: the boxes of the course decide when it comes again."""
        self._deck_looked = looked
        self._deck, self._deck_all, self._deck_known = list(words), len(words), 0
        self._card()

    def _card(self) -> None:
        word = self._deck[0]
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(self._cards_stop))
        bar = Bar()
        bar.hue, bar.part = QColor("#e5487d"), 1 - len(self._deck) / max(self._deck_all, 1)
        top.addWidget(bar, 1)
        col.addLayout(top)
        col.addStretch(1)
        head = label(word, 30, bold=True)
        col.addWidget(head)
        text = QLabel()
        text.setTextFormat(Qt.TextFormat.PlainText)
        text.setWordWrap(True)
        text.setAlignment(Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignLeading)
        text.setStyleSheet("font-size: 12pt; background: transparent; padding: 4px 24px;")
        area = scroll(text)
        area.hide()
        col.addWidget(area, 8)
        col.addStretch(1)
        show = Chunky(t("Göster"), "#e5487d", size=13)
        no, yes = Chunky(t("Bilmedim"), BAD, size=13), Chunky(t("Bildim"), GOOD, size=13)
        row = QHBoxLayout()
        for b in (no, yes):
            b.hide()
            row.addWidget(b)
        col.addWidget(show)
        col.addLayout(row)

        def turn() -> None:
            text.setText(self._article(word) or t("Bu kelime açık sözlüklerde yok."))
            show.hide()
            for x in (area, no, yes):
                x.show()
            self._card_turned = True

        def answer(known: bool) -> None:
            self.progress.grade("*", word, known)
            if self._deck_looked:
                self.progress.looked_up()
            self._deck.pop(0)
            self._deck_known += known
            self._card() if self._deck else self._cards_end()

        self._card_turned = False
        self._card_keys = (turn, answer)
        show.clicked.connect(turn)
        no.clicked.connect(lambda: answer(False))
        yes.clicked.connect(lambda: answer(True))
        self._page(w)
        self.setFocus()

    def _cards_stop(self) -> None:
        self._next_parts = []
        self._cards_end()

    def _cards_end(self) -> None:
        self._card_keys = None
        self.unit = None
        self._over()
        self._go_on()

    # ------------------------------------------------------------ a topic
    def _topic(self, i: int) -> None:
        u = self.unit = self.course.units[i]
        self.hue = HUES[i % len(HUES)]
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(self._topics))
        top.addWidget(picture_label(u.pic, 52))
        names = QVBoxLayout()
        names.setSpacing(0)
        names.addWidget(label(t(u.title), 19, bold=True, center=False))
        names.addWidget(label(t("{n} kelime", n=len(u.words)), 10.5, muted=True, center=False))
        top.addSpacing(8)
        top.addLayout(names, 1)
        col.addLayout(top)
        grid_box = QWidget()
        grid = QGridLayout(grid_box)
        for k, x in enumerate(u.words):
            cell = QWidget()
            cell.setCursor(Qt.CursorShape.PointingHandCursor)
            cell.setToolTip(t("Dinle"))
            c = QVBoxLayout(cell)
            c.setSpacing(1)
            c.addWidget(picture_label(x.pic, 60))
            c.addWidget(label(x.of(self.lang), 13, bold=True))
            if x.reading(self.lang):
                c.addWidget(label(x.reading(self.lang), 9.5, muted=True))
            c.addWidget(label(x.of(self.native), 10.5, muted=True))
            cell.mousePressEvent = lambda _e, x=x: self._say(self.lang, x.of(self.lang))
            grid.addWidget(cell, k // 4, k % 4)
        grid.setRowStretch(grid.rowCount(), 1)
        col.addWidget(scroll(grid_box), 1)
        stars = [self.progress.stars_of(self.lang, u.id, k) for k in range(crs.LESSONS)]
        now = stars.index(0) if 0 in stars else 2
        for k, name in enumerate((t("Ders {n}", n=1), t("Ders {n}", n=2), t("Hepsini tekrar et"))):
            b = Chunky(name, self.hue if k == now else None)
            b.stars = stars[k]
            b.clicked.connect(lambda _=False, k=k: self.play(k))
            col.addWidget(b)
            if k == now:
                QTimer.singleShot(0, b.setFocus)
        self._page(w)

    # ------------------------------------------------------------ a lesson
    def play(self, lesson: int, seed: int | None = None) -> None:
        self.lesson = lesson
        seed = random.randrange(1 << 30) if seed is None else seed
        self._start(crs.plan(self.unit, lesson, self.lang, seed, voice=self._can_hear(self.lang)), seed)

    def _review(self, words: list) -> None:
        """The due words of every topic, one question each."""
        seed = random.randrange(1 << 30)
        dice = crs.Dice(seed)
        steps = []
        for i, w in enumerate(words[:20]):
            unit = next(u for u in self.course.units if w in u.words)
            ask = ("picture", "word", "build")[i % 3]
            if ask == "build" and not crs.buildable(w.of(self.lang)):
                ask = "word"
            steps.append(crs.step(ask, w, unit, self.lang, dice))
        self.unit, self.lesson, self.hue = None, -1, "#0ea5b7"
        self._start(steps, seed)

    def _start(self, steps: list, seed: int) -> None:
        self._steps, self._dice = steps, crs.Dice(seed + 1)
        self._at, self._asked, self._right, self._missed = 0, 0, 0, set()
        self._lesson_page(self._stop)
        self._open()

    def _lesson_page(self, leave: Callable[[], None]) -> None:
        """The frame of a lesson or a round: the bar, the step, the answer's strip."""
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(leave))
        self._bar = Bar()
        self._bar.hue = QColor(self.hue)
        top.addWidget(self._bar, 1)
        col.addLayout(top)
        self._place = QVBoxLayout()
        col.addLayout(self._place, 1)
        self._strip = QLabel()
        self._strip.setMinimumHeight(52)
        self._strip.setWordWrap(True)
        self._strip.setTextFormat(Qt.TextFormat.PlainText)
        col.addWidget(self._strip)
        self._go = Chunky(t("Devam"), self.hue, size=13)
        self._go.clicked.connect(lambda: self._round_next() if self._round else self._next())
        col.addWidget(self._go)
        self._know = QToolButton()
        self._know.setText(t("Bunu zaten biliyorum"))
        self._know.setAutoRaise(True)
        self._know.clicked.connect(self._round_known)
        self._know.hide()
        col.addWidget(self._know, 0, Qt.AlignmentFlag.AlignHCenter)
        self._page(w)

    def _stop(self) -> None:
        """Out of an unfinished lesson: ten answers were a day all the same."""
        self._next_parts = []
        self._steps = []
        self._event, self.progress.event = self.progress.event or self._event, None
        self.progress.save()
        self._changed()
        self._go_on()

    def _leave(self) -> None:
        self._steps = []
        self._go_on()

    def _open(self) -> None:
        s = self._steps[self._at]
        self._clear_step(len(self._steps))
        self._go.setVisible(s.ask == "meet")
        w = QWidget()
        col = QVBoxLayout(w)
        col.setSpacing(8)
        titles = {"meet": "Yeni kelime", "picture": "Doğru resmi seç", "listen": "Duyduğunu seç",
                  "word": "Doğru kelimeyi seç", "build": "Harfleri sırayla diz",
                  "match": "Kelimeleri resimleriyle eşleştir"}
        head = label(t(titles[s.ask]), 14, bold=True, center=False)
        col.addWidget(head)
        col.addStretch(1)
        getattr(self, f"_{'choose' if s.ask in ('picture', 'listen') else s.ask}")(s, col)
        col.addStretch(2)
        self._place.addWidget(w)
        if s.ask in ("meet", "listen"):
            QTimer.singleShot(250, lambda: self._steps and self._steps[self._at] is s and self._hear(s.word))
        self.setFocus()

    def _clear_step(self, steps: int) -> None:
        self._answered = False
        self._buttons: list[Chunky] = []
        self._built: list[int] = []
        self._bar.part = self._at / steps
        self._bar.update()
        self._strip.setText("")
        self._strip.setStyleSheet("")
        while self._place.count():
            old = self._place.takeAt(0).widget()
            if old is not None:
                old.hide()
                old.deleteLater()

    def _hear(self, w: crs.Word) -> None:
        if self._can_hear(self.lang):
            self._say(self.lang, w.of(self.lang))

    def _speaker(self, w: crs.Word, size: int = 46) -> Chunky:
        b = Chunky("", self.hue)
        b.symbol = "sound"
        b.setFixedSize(size + 6, size + 6)
        b.setToolTip(t("Dinle"))
        b.clicked.connect(lambda: self._say(self.lang, w.of(self.lang)))
        return b

    def _word_row(self, w: crs.Word, size: float) -> QHBoxLayout:
        row = QHBoxLayout()
        row.addStretch(1)
        row.addWidget(self._speaker(w))
        row.addSpacing(8)
        names = QVBoxLayout()
        names.setSpacing(0)
        x = label(w.of(self.lang), size, bold=True, center=False)
        x.setWordWrap(False)
        names.addWidget(x)
        if w.reading(self.lang):
            names.addWidget(label(w.reading(self.lang), 11, muted=True, center=False))
        row.addLayout(names)
        row.addStretch(1)
        return row

    def _meet(self, s: crs.Step, col: QVBoxLayout) -> None:
        col.addWidget(picture_label(s.word.pic, 200))
        col.addLayout(self._word_row(s.word, 30))
        col.addWidget(label(s.word.of(self.native), 16))

    def _choose(self, s: crs.Step, col: QVBoxLayout) -> None:
        if s.ask == "listen":
            col.addWidget(self._speaker(s.word, 84), 0, Qt.AlignmentFlag.AlignHCenter)
        else:
            col.addLayout(self._word_row(s.word, 26))
        grid = QGridLayout()
        grid.setSpacing(10)
        for i, o in enumerate(s.options):
            b = Chunky("", pic=o.pic)
            b.setFixedSize(168, 140)
            b.clicked.connect(lambda _=False, i=i: self._pick(i))
            grid.addWidget(b, i // 2, i % 2)
            self._buttons.append(b)
        row = QHBoxLayout()
        row.addStretch(1)
        row.addLayout(grid)
        row.addStretch(1)
        col.addLayout(row)

    def _word(self, s: crs.Step, col: QVBoxLayout) -> None:
        col.addWidget(picture_label(s.word.pic, 120))
        col.addWidget(label(s.word.of(self.native), 15, bold=True))
        for i, o in enumerate(s.options):
            b = Chunky(o.of(self.lang), size=14)
            b.setMaximumWidth(460)
            b.clicked.connect(lambda _=False, i=i: self._pick(i))
            row = QHBoxLayout()
            row.addStretch(1)
            row.addWidget(b, 8)
            row.addStretch(1)
            col.addLayout(row)
            self._buttons.append(b)

    def _build(self, s: crs.Step, col: QVBoxLayout) -> None:
        col.addWidget(picture_label(s.word.pic, 120))
        col.addWidget(label(s.word.of(self.native), 15, bold=True))
        self._made = label("", 26, bold=True)
        self._made.setMinimumHeight(56)
        col.addWidget(self._made)
        row = QHBoxLayout()
        row.setSpacing(6)
        row.addStretch(1)
        for i, c in enumerate(s.letters):
            b = Chunky(c, size=17)
            b.setFixedSize(52, 56)
            b.clicked.connect(lambda _=False, i=i: self._letter(i))
            row.addWidget(b)
            self._buttons.append(b)
        row.addStretch(1)
        if self.lang in crs.RTL:
            row.setDirection(QHBoxLayout.Direction.RightToLeft)
        col.addLayout(row)

    def _letter(self, i: int) -> None:
        if self._answered:
            return
        self._built.remove(i) if i in self._built else self._built.append(i)
        s = self._steps[self._at]
        for k, b in enumerate(self._buttons):
            b.set_state(faded=k in self._built)
        made = "".join(s.letters[k] for k in self._built)
        self._made.setText(made)
        if len(self._built) == len(s.letters):
            self._answer(made == s.word.of(self.lang))

    def _match(self, s: crs.Step, col: QVBoxLayout) -> None:
        self._slots = self._dice.mixed(range(len(s.options)))
        self._left: int | None = None
        self._pairs_done: set[int] = set()
        self._slipped = False
        grid = QGridLayout()
        grid.setSpacing(8)
        self._words = []
        for i, o in enumerate(s.options):
            a = Chunky(o.of(self.lang), size=13.5)
            a.setMinimumWidth(230)
            a.setMinimumHeight(66)
            a.clicked.connect(lambda _=False, i=i: self._pair_left(i))
            b = Chunky("", pic=s.options[self._slots[i]].pic)
            b.setFixedSize(120, 66)
            b.clicked.connect(lambda _=False, i=i: self._pair_right(i))
            grid.addWidget(a, i, 0)
            grid.addWidget(b, i, 1)
            self._words.append(a)
            self._buttons.append(b)
        row = QHBoxLayout()
        row.addStretch(1)
        row.addLayout(grid)
        row.addStretch(1)
        col.addLayout(row)

    def _pair_left(self, i: int) -> None:
        if i in self._pairs_done or self._answered:
            return
        self._left = i
        for k, b in enumerate(self._words):
            if k not in self._pairs_done:
                b.set_state(QColor(self.hue) if k == i else None)
        self._hear(self._steps[self._at].options[i])

    def _pair_right(self, slot: int) -> None:
        i, left = self._slots[slot], self._left
        if left is None or i in self._pairs_done or self._answered:
            return
        s = self._steps[self._at]
        b = self._buttons[slot]
        if i != left:
            self._slipped = True
            w = s.options[left]
            if w.id not in self._missed:
                self._missed.add(w.id)
                self.progress.grade(self.lang, w.of(self.lang), False)
            b.set_state(BAD)
            QTimer.singleShot(450, lambda: i not in self._pairs_done and b.isVisible() and b.set_state())
            return
        self._pairs_done.add(i)
        self._left = None
        b.set_state(GOOD, faded=True)
        self._words[i].set_state(GOOD, faded=True)
        if len(self._pairs_done) == len(s.options):
            self._asked += 1
            self._right += not self._slipped
            self._show_answer(True, "")

    def _pick(self, i: int) -> None:
        if self._answered or i >= len(self._buttons):
            return
        s = self._steps[self._at]
        ok = s.options[i].id == s.word.id
        for k, (b, o) in enumerate(zip(self._buttons, s.options, strict=True)):
            right = o.id == s.word.id
            b.set_state(GOOD if right else BAD if k == i else None, faded=not right and k != i)
        self._answer(ok)

    def _answer(self, ok: bool) -> None:
        s = self._steps[self._at]
        if not s.again:
            self._asked += 1
            self._right += ok
        self.progress.grade(self.lang, s.word.of(self.lang), ok)
        if not ok:
            self._missed.add(s.word.id)
            unit = next(u for u in self.course.units if s.word in u.words)
            self._steps.append(crs.step(s.ask, s.word, unit, self.lang, self._dice, again=True))
        if s.ask != "listen":
            self._hear(s.word)
        self._show_answer(ok, f"{s.word.of(self.lang)}  =  {s.word.of(self.native)}")

    def _show_answer(self, ok: bool, text: str, nearly: bool = False) -> None:
        self._answered = True
        color = GOOD if ok else BAD
        first = (t("Harika!"), t("Çok iyi!"), t("Mükemmel!"))[self._at % 3] if ok and not nearly else t("Doğrusu")
        self._strip.setText(first + (f"\n{text}" if text else ""))
        back = mix(self.palette().color(QPalette.ColorRole.Window), color, 0.22).name()
        self._strip.setStyleSheet(f"background: {back}; border-radius: 12px; padding: 8px 14px; font-weight: 600; font-size: 12.5pt;")
        self._go.hue = color
        self._go.setVisible(True)
        self._bar.part = (self._at + 1) / len(self._round or self._steps)
        self._bar.update()

    def _next(self) -> None:
        if not self._steps:
            return
        self._go.hue = QColor(self.hue)
        self._at += 1
        if self._at < len(self._steps):
            self._open()
        else:
            self._end()

    # ------------------------------------------------------------ the end
    def _end(self) -> None:
        stars = crs.stars_for(self._right, self._asked)
        words = [s.word for s in self._steps]
        if self.unit is not None:
            self.progress.finish(self.lang, self.unit.id, self.lesson, stars)
            words = self.unit.lesson(self.lesson)
        self._over(lesson=self.unit is not None)
        self._steps = []
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        col.addStretch(2)
        col.addWidget(Stars(stars), 0, Qt.AlignmentFlag.AlignHCenter)
        col.addWidget(label(t("Dersi bitirdin!"), 24, bold=True))
        col.addWidget(label(t("{r} / {n} doğru", r=self._right, n=self._asked), 13, muted=True))
        col.addSpacing(10)
        grid = QGridLayout()
        unique = list({x.id: x for x in words}.values())[:20]
        for k, x in enumerate(unique):
            b = Chunky(x.of(self.lang), pic=x.pic, size=11.5)
            b.setMinimumWidth(160)
            if x.id in self._missed:
                b.set_state(BAD)
            b.clicked.connect(lambda _=False, x=x: self._say(self.lang, x.of(self.lang)))
            grid.addWidget(b, k // 4, k % 4)
        col.addLayout(grid)
        col.addStretch(3)
        go = Chunky(t("Devam"), self.hue, size=13)
        go.clicked.connect(self._leave)
        self._go = go
        col.addWidget(go)
        self._page(w)
        go.setFocus()

    # ------------------------------------------------------------ keys
    def keyPressEvent(self, e) -> None:  # noqa: N802
        key, text = e.key(), e.text()
        if self._words_key(key, text):
            return
        if key == Qt.Key.Key_Escape:
            if self._card_keys:
                self._cards_stop()
            elif self._steps:
                self._stop()
            elif self._row_open or self.unit is not None:
                self._topics()
            else:
                self.close()
            return
        if self._card_keys:
            turn, answer = self._card_keys
            if not self._card_turned:
                if key in (Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space):
                    turn()
            elif text in ("1", "2"):
                answer(text == "2")
            elif key in (Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space):
                answer(True)
            return
        if not self._steps:
            super().keyPressEvent(e)
            return
        s = self._steps[self._at]
        if key in (Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space) and self._go.isVisible():
            self._next()
        elif s.ask in ("picture", "listen", "word") and text in ("1", "2", "3", "4"):
            self._pick(int(text) - 1)
        elif s.ask == "build" and not self._answered:
            if key == Qt.Key.Key_Backspace and self._built:
                self._letter(self._built[-1])
            elif text:
                i = next((k for k, c in enumerate(s.letters) if k not in self._built and crs.same(c, text)), None)
                if i is not None:
                    self._letter(i)

    def closeEvent(self, e) -> None:  # noqa: N802
        self.progress.event = self._event = None
        self.progress.save()
        self._changed()
        super().closeEvent(e)

    def changeEvent(self, e) -> None:  # noqa: N802
        if e.type() == QEvent.Type.PaletteChange:
            self.update()
        super().changeEvent(e)
