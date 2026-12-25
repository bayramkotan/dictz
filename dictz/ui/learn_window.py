"""Öğren (0.4.3): the picture course as a window.

Three pages in one window: the topics (a picture button each, with a ring of
its three lessons), a topic (its words — a click reads them — and its
lessons) and a lesson, one thing at a time: a new word, which picture, which
word, listening, letters to put in order, pairs. An answer raises a green or
a red strip; a missed word comes again at the end. Keys: 1 … 4 choose, letters
spell, Enter goes on, Esc goes back. The course and the progress are in
``core.course``; the phone and the Rust edition (``gui/app/learn.rs``) play
the same lessons.
"""
from __future__ import annotations

import math
import random
from collections.abc import Callable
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
    QPixmap,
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
from ..core.i18n import current, t
from .icons import icon

HUES = ("#3b6cf6", "#8b5cf6", "#0ea5b7", "#16a34a", "#eb8a00", "#e5487d", "#ef6a3a")
GOLD, GOOD, BAD = QColor("#ffc233"), QColor("#2e9e6b"), QColor("#d64545")
FLAGS = Path(__file__).resolve().parent.parent / "resources" / "flags"


def mix(a: QColor, b: QColor, part: float) -> QColor:
    return QColor(*(round(x + (y - x) * part) for x, y in
                    zip(a.getRgb()[:3], b.getRgb()[:3], strict=True)))


def round_pen(color: QColor, width: float) -> QPen:
    return QPen(color, width, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin)


@lru_cache(maxsize=256)
def picture(pic: str) -> QPixmap:
    return QPixmap(str(crs.picture(pic)))


def draw_picture(p: QPainter, pic: str, box: QRectF) -> None:
    p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
    pm = picture(pic)
    ratio = p.device().devicePixelRatioF()
    small = pm.scaled(QSize(round(box.width() * ratio), round(box.height() * ratio)),
                      Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation)
    p.drawPixmap(box, small, QRectF(small.rect()))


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


def draw_star(p: QPainter, at: QPointF, r: float, color: QColor) -> None:
    path = QPainterPath()
    for i in range(10):
        a = -math.pi / 2 + i * math.pi / 5
        q = r if i % 2 == 0 else r * 0.5
        point = QPointF(at.x() + math.cos(a) * q, at.y() + math.sin(a) * q)
        path.moveTo(point) if i == 0 else path.lineTo(point)
    path.closeSubpath()
    p.setPen(round_pen(color, r * 0.28))
    p.setBrush(color)
    p.drawPath(path)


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


class LearnWindow(QDialog):
    """``say(lang, word) -> bool`` reads a word aloud (False = it will not)."""

    def __init__(self, data_dir: Path | None, say: Callable[[str, str], bool] | None = None,
                 can_hear: Callable[[str], bool] | None = None, parent: QWidget | None = None,
                 words: Callable[[], list[str]] | None = None, article: Callable[[str], str] | None = None):
        super().__init__(parent)
        self._favorites = words or list
        self._article = article or (lambda _w: "")
        self.setWindowTitle(t("Resimli dersler"))
        self.setWindowFlag(Qt.WindowType.WindowMaximizeButtonHint)
        self.resize(780, 700)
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

    # ------------------------------------------------------------ helpers
    @property
    def lang(self) -> str:
        return self.progress.lang

    @property
    def native(self) -> str:
        return crs.explained_in(self.course, self.lang, current())

    def _page(self, w: QWidget) -> None:
        """Show ``w`` instead of the page now open."""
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
        self.unit, self._steps = None, []
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 0)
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
        top.addStretch(1)
        p = self.progress
        for text, tip in ((f"🔥 {p.streak_now()}", t("gün üst üste")), (f"★ {p.learnt(self.lang)}", t("öğrenildi")),
                          (f"{p.today} / {p.goal}", t("Günlük hedef"))):
            x = label(text, 12.5, bold=True)
            x.setToolTip(tip)
            top.addWidget(x)
            top.addSpacing(10)
        col.addLayout(top)
        due = p.due(self.course, self.lang)
        if due:
            b = Chunky(t("Tekrar zamanı") + " · " + t("{n} kelime seni bekliyor", n=len(due)), "#0ea5b7", size=11.5)
            b.clicked.connect(lambda: self._review(due))
            col.addWidget(b)
        mine = p.due_words("*", self._favorites())
        if mine:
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

    def _set_lang(self, lang: str) -> None:
        self.progress.lang = lang
        self.progress.save()
        self._topics()

    # ------------------------------------------------------------ cards from the favourites (0.4.4)
    def _cards(self, words: list[str]) -> None:
        """A favourite, its article behind "Göster", known or not: the boxes of
        the course decide when it comes again."""
        self._deck, self._deck_all, self._deck_known = list(words), len(words), 0
        self._card()

    def _card(self) -> None:
        word = self._deck[0]
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(self._cards_end))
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

    def _cards_end(self) -> None:
        self._card_keys = None
        self.progress.save()
        self._topics()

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
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(18, 14, 18, 18)
        top = QHBoxLayout()
        top.addWidget(self._back(self._leave))
        self._bar = Bar()
        self._bar.hue = QColor(self.hue)
        top.addWidget(self._bar, 1)
        col.addLayout(top)
        self._place = QVBoxLayout()
        col.addLayout(self._place, 1)
        self._strip = QLabel()
        self._strip.setMinimumHeight(52)
        self._strip.setTextFormat(Qt.TextFormat.PlainText)
        col.addWidget(self._strip)
        self._go = Chunky(t("Devam"), self.hue, size=13)
        self._go.clicked.connect(self._next)
        col.addWidget(self._go)
        self._page(w)
        self._open()

    def _leave(self) -> None:
        self.progress.save()
        self._steps = []
        if self.unit is None:
            self._topics()
        else:
            self._topic(self.course.units.index(self.unit))

    def _open(self) -> None:
        s = self._steps[self._at]
        self._answered = False
        self._buttons: list[Chunky] = []
        self._built: list[int] = []
        self._bar.part = self._at / len(self._steps)
        self._bar.update()
        self._strip.setText("")
        self._strip.setStyleSheet("")
        self._go.setVisible(s.ask == "meet")
        while self._place.count():
            old = self._place.takeAt(0).widget()
            if old is not None:
                old.hide()
                old.deleteLater()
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

    def _show_answer(self, ok: bool, text: str) -> None:
        self._answered = True
        color = GOOD if ok else BAD
        first = (t("Harika!"), t("Çok iyi!"), t("Mükemmel!"))[self._at % 3] if ok else t("Doğrusu")
        self._strip.setText(first + (f"\n{text}" if text else ""))
        back = mix(self.palette().color(QPalette.ColorRole.Window), color, 0.22).name()
        self._strip.setStyleSheet(f"background: {back}; border-radius: 12px; padding: 8px 14px; font-weight: 600; font-size: 12.5pt;")
        self._go.hue = color
        self._go.setVisible(True)
        self._bar.part = (self._at + 1) / len(self._steps)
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
        self.progress.save()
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
        if key == Qt.Key.Key_Escape:
            if self._card_keys:
                self._cards_end()
            elif self._steps:
                self._leave()
            elif self.unit is not None:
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
        self.progress.save()
        super().closeEvent(e)

    def changeEvent(self, e) -> None:  # noqa: N802
        if e.type() == QEvent.Type.PaletteChange:
            self.update()
        super().changeEvent(e)
