"""The days in a row on the screen (0.4.6): what the page "Serim", the card
with today's tasks and the celebration of a day are painted with.

The flame grows with the row (``pics/flame1`` … ``flame5``, dictz's own
drawings), whole days are golden in the calendar, a month brings a medal, the
awards go up in steps. The rules are in ``core.streak``; the Rust edition
(``gui/app/today.rs``) and the phone paint the same things.
"""
from __future__ import annotations

from collections.abc import Callable
from datetime import date

from PySide6.QtCore import QPointF, QRectF, QSize, Qt, QVariantAnimation
from PySide6.QtGui import QColor, QFont, QFontMetrics, QPainter, QPalette, QPen
from PySide6.QtWidgets import QAbstractButton, QSizePolicy, QWidget

from ..core import streak as rules
from ..core.i18n import t
from .learn_draw import (
    COVER,
    FIRE,
    GOLD,
    GOOD,
    draw_picture,
    draw_shield,
    draw_tick,
    mix,
    round_pen,
)

# the block behind the flame and its letters: dark enough to be read on
FACES = ("#5f6772", "#b95508", "#cf3f14", "#2a62e0", "#7a3be0", "#ffc233")
FLAME_NAMES = ("Alev", "Kıvılcım", "Alev", "Mavi alev", "Mor alev", "Altın alev")
MONTHS = "Ocak|Şubat|Mart|Nisan|Mayıs|Haziran|Temmuz|Ağustos|Eylül|Ekim|Kasım|Aralık"
EMBLEMS = ("2744", "2764", "1f338", "1f327", "1f333", "2600", "1f349", "1f30a", "1f4d6", "1f347", "2602", "1f381")
MEDALS = (QColor("#c98247"), QColor("#a9b4c2"), GOLD)
AWARDS = {  # picture, name
    "row": ("flame2", "En uzun seri"),
    "days": ("1f305", "Çalışılan gün"),
    "words": ("1f4d6", "Öğrenilen kelime"),
    "looked": ("lens", "Aradığından öğrenilen"),
    "answers": ("270d", "Cevaplanan kelime"),
    "whole": ("2b50", "Tam gün"),
}
BROWN = QColor("#4f2f00")


def face(level: int) -> QColor:
    return QColor(FACES[level])


def ink_on(level: int) -> QColor:
    return BROWN if level == 5 else QColor("white")


def month_name(m: int) -> str:
    names = t(MONTHS).split("|")
    return names[m - 1] if len(names) == 12 else str(m)


class Paint:
    """What the widgets below paint with: colours of the theme, texts that fit."""

    def begin(self) -> QPainter:
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        self.bg, self.ink = pal.color(QPalette.ColorRole.Window), pal.color(QPalette.ColorRole.WindowText)
        self.card = pal.color(QPalette.ColorRole.Base)
        self.rtl = self.layoutDirection() == Qt.LayoutDirection.RightToLeft
        return p

    def shade(self, part: float) -> QColor:
        return mix(self.bg, self.ink, part)

    def flip(self, r: QRectF) -> QRectF:
        """The place of a box, from the right in Arabic, Persian and Urdu."""
        return QRectF(self.width() - r.right(), r.y(), r.width(), r.height()) if self.rtl else r

    def text(self, p: QPainter, r: QRectF, s: str, size: float, color: QColor, bold: bool = False,
             center: bool = False, end: bool = False) -> None:
        """One line, made smaller until it fits."""
        f = QFont(self.font())
        f.setBold(bold)
        while size > 7:
            f.setPointSizeF(size)
            if QFontMetrics(f).horizontalAdvance(s) <= r.width():
                break
            size -= 0.5
        p.setFont(f)
        p.setPen(color)
        side = Qt.AlignmentFlag.AlignRight if end != self.rtl else Qt.AlignmentFlag.AlignLeft
        p.drawText(self.flip(r), (Qt.AlignmentFlag.AlignHCenter if center else side | Qt.AlignmentFlag.AlignAbsolute)
                   | Qt.AlignmentFlag.AlignVCenter, s)

    def block(self, p: QPainter, r: QRectF, color: QColor, edge: QColor, radius: float = 16, depth: float = 4) -> None:
        """The raised box of the lessons."""
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(edge)
        p.drawRoundedRect(r, radius, radius)
        p.setBrush(color)
        p.drawRoundedRect(r.adjusted(0, 0, 0, -depth), radius, radius)

    def paper(self, p: QPainter, r: QRectF) -> None:
        self.block(p, r, self.shade(0.16), self.shade(0.16), 16, 0)
        p.setBrush(self.card)
        p.drawRoundedRect(r.adjusted(1.5, 1.5, -1.5, -4), 14.5, 14.5)

    def bar(self, p: QPainter, r: QRectF, part: float, color: QColor, back: QColor) -> None:
        r = self.flip(r)
        h = r.height() / 2
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(back)
        p.drawRoundedRect(r, h, h)
        if part > 0:
            w = max(r.width() * min(part, 1), r.height())
            p.setBrush(color)
            p.drawRoundedRect(QRectF(r.right() - w if self.rtl else r.x(), r.y(), w, r.height()), h, h)


class Painted(Paint, QWidget):
    pass


class Hero(Painted):
    """How long the row is, its flame, and the road to the next mark."""

    def __init__(self, row: rules.Streak, today: int):
        super().__init__()
        self.row, self.today = row, today
        self.setFixedHeight(178)
        self.setMinimumWidth(440)
        n = row.now(today)
        self.setAccessibleName(t("{n} günlük seri", n=n) if n else t("Serine bugün başla"))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        n = self.row.now(self.today)
        level = rules.flame(n)
        color, ink = face(level), ink_on(level)
        r = QRectF(self.rect())
        self.block(p, r, color, color.darker(135), 20, 5)
        glow = mix(color, QColor("white"), 0.16)
        spot = self.flip(QRectF(18, 14, 118, 118))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(glow)
        p.drawEllipse(spot)
        draw_picture(p, f"flame{level}", spot.adjusted(14, 10, -14, -14))
        self.text(p, QRectF(8, 137, 138, 26), t(FLAME_NAMES[level]) if n else "", 11, ink, True, center=True)
        w = r.width()
        big = QFont(self.font())
        big.setBold(True)
        big.setPointSizeF(40)
        wide = QFontMetrics(big).horizontalAdvance(str(n)) + 10
        self.text(p, QRectF(160, 14, wide, 62), str(n), 40, ink, True)
        self.text(p, QRectF(160 + wide, 32, w - 180 - wide, 34), t("gün üst üste"), 15, ink, True)
        # the road: five marks, the row between two of them
        last, nxt = self.row.goal(self.today)
        marks = rules.BADGES
        i = marks.index(nxt) if nxt else len(marks)
        first = max(0, min(i - 2, len(marks) - 5))
        shown = marks[first:first + 5]
        x0, x1, y = 178.0, w - 34, 100.0
        step = (x1 - x0) / 4
        dim = mix(color, QColor("black"), 0.3)
        def at(k: float) -> float:
            x = x0 + step * k
            return w - x if self.rtl else x

        here = i - first - 1 + (n - last) / (nxt - last) if nxt else 4.0
        p.setPen(round_pen(dim, 9))
        p.drawLine(QPointF(at(0 if first == 0 else -0.2), y), QPointF(at(4), y))
        if n:
            p.setPen(round_pen(ink if level == 5 else QColor("#ffd873"), 9))
            begin = -0.2 if first else 0.0
            p.drawLine(QPointF(at(begin), y), QPointF(at(max(here, begin)), y))
        for k, mark in enumerate(shown):
            on = self.row.now(self.today) >= mark
            c = QPointF(at(k), y)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QColor("white") if on else dim)
            p.drawEllipse(c, 17, 17)
            box = QRectF(at(k) - 17, y - 17, 34, 34)
            self.text(p, self.flip(box), str(mark), 11 if mark < 100 else 9.5,
                      BROWN if on else mix(dim, QColor("white"), 0.86), True, center=True)
        text = t("Sıradaki hedef: {n} gün", n=nxt) if nxt else t("Altın alev")
        self.text(p, QRectF(160, 132, w - 250, 26), text, 11.5, ink)
        if nxt:
            self.text(p, QRectF(w - 94, 132, 76, 26), f"{n} / {nxt}", 11.5, ink, True, end=True)


class Rescue(Painted):
    """A row that broke a few days ago can come back today."""

    def __init__(self, days: int, answers: int):
        super().__init__()
        self.days, self.answers = days, answers
        self.setFixedHeight(74)
        self.setAccessibleName(t("{n} günlük serini geri al", n=days))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        blue = QColor("#1f6fbf")
        r = QRectF(self.rect())
        self.block(p, r, blue, blue.darker(135), 16, 4)
        spot = self.flip(QRectF(14, 12, 46, 46))
        draw_shield(p, spot.center(), 21, QColor("white"))
        draw_picture(p, "flame2", spot.adjusted(11, 9, -11, -13))
        w = r.width()
        self.text(p, QRectF(74, 8, w - 90, 26), t("{n} günlük serini geri al", n=self.days), 13, QColor("white"), True)
        self.text(p, QRectF(74, 34, w * 0.42, 24), t("Bugün {n} kelime cevapla", n=rules.BACK), 10.5, QColor("white"))
        x = 74 + w * 0.42 + 10
        self.bar(p, QRectF(x, 40, w - x - 86, 11), self.answers / rules.BACK, QColor("#ffd873"), blue.darker(140))
        self.text(p, QRectF(w - 78, 34, 62, 24), f"{min(self.answers, rules.BACK)} / {rules.BACK}", 10.5,
                  QColor("white"), True, end=True)


class Month(Painted):
    """A month: the days done in a run, whole days golden, and its medal."""

    CELL, TOP = 40, 74

    def __init__(self, row: rules.Streak, today: int):
        super().__init__()
        self.row, self.today = row, today
        d = date.fromordinal(today)
        self.year, self.month = d.year, d.month
        self.setMinimumWidth(320)
        self.setFixedHeight(self.TOP + 6 * self.CELL + 74)
        self.setMouseTracking(True)
        self.setAccessibleName(t("Ayın madalyası"))

    def move(self, by: int) -> None:
        """Another month; the days kept are the last 400."""
        n = self.year * 12 + self.month - 1 + by
        now = date.fromordinal(self.today)
        now = now.year * 12 + now.month - 1
        if now - 12 <= n <= now:
            self.year, self.month = n // 12, n % 12 + 1
            self.update()

    def _side(self, x: float) -> int:
        """-1 / 1 over an arrow of the title, else 0."""
        k = -1 if x < 52 else 1 if x > self.width() - 52 else 0
        return -k if self.rtl else k

    def mousePressEvent(self, e) -> None:  # noqa: N802
        if e.position().y() < 46:
            self.move(self._side(e.position().x()))

    def mouseMoveEvent(self, e) -> None:  # noqa: N802
        over = e.position().y() < 46 and self._side(e.position().x())
        self.setCursor(Qt.CursorShape.PointingHandCursor if over else Qt.CursorShape.ArrowCursor)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        w = float(self.width())
        self.paper(p, QRectF(self.rect()))
        self.text(p, QRectF(54, 10, w - 108, 32), f"{month_name(self.month)} {self.year}", 14, self.ink, True, center=True)
        now = date.fromordinal(self.today)
        for k in (-1, 1):
            back = self.year * 12 + self.month
            open_ = back < now.year * 12 + now.month if k > 0 else back > now.year * 12 + now.month - 12
            x = (w - 30 if k > 0 else 30.0)
            x = w - x if self.rtl else x
            d = -k if self.rtl else k
            p.setPen(round_pen(self.ink if open_ else self.shade(0.25), 2.6))
            p.drawPolyline([QPointF(x - 3.5 * d, 20), QPointF(x + 3.5 * d, 27), QPointF(x - 3.5 * d, 34)])
        left, cell = (w - 7 * self.CELL) / 2, float(self.CELL)
        names = t("Pt|Sa|Ça|Pe|Cu|Ct|Pa").split("|")
        for i, s in enumerate(names[:7]):
            self.text(p, QRectF(left + i * cell + 1, 48, cell - 2, 20), s, 9, self.shade(0.62), center=True)
        one = date(self.year, self.month, 1).toordinal()
        first = one - (one - 1) % 7
        end = (date(self.year + self.month // 12, self.month % 12 + 1, 1)).toordinal()
        whole = set(self.row.whole)

        def x_of(n: int) -> float:
            x = left + ((n - first) % 7 + 0.5) * cell
            return w - x if self.rtl else x

        def y_of(n: int) -> float:
            return self.TOP + ((n - first) // 7 + 0.5) * cell

        day = {n: self.row.day(n, self.today) for n in range(one, end)}
        # the days of a row hold hands
        p.setPen(round_pen(mix(self.bg, FIRE, 0.26), 30))
        for n in range(one, end - 1):
            if day[n] and day[n + 1] and (n - first) % 7 != 6:
                p.drawLine(QPointF(x_of(n), y_of(n)), QPointF(x_of(n + 1), y_of(n + 1)))
        for n in range(one, end):
            at, k = QPointF(x_of(n), y_of(n)), day[n]
            gold = rules.iso(n) in whole
            p.setPen(Qt.PenStyle.NoPen)
            if k:
                p.setBrush(GOLD if gold else FIRE.darker(118) if k > 0 else mix(self.bg, COVER, 0.3))
                p.drawEllipse(at, 15, 15)
            box = self.flip(QRectF(at.x() - 15, at.y() - 15, 30, 30))
            if k < 0:
                draw_shield(p, at, 9.5, COVER)
            else:
                c = BROWN if gold else QColor("white") if k else self.shade(0.3 if n > self.today else 0.72)
                self.text(p, box, str(n - one + 1), 10, c, bool(k) or n == self.today, center=True)
            if n == self.today:
                p.setPen(round_pen(FIRE, 2.2))
                p.setBrush(Qt.BrushStyle.NoBrush)
                p.drawEllipse(at, 17.5, 17.5)
        done, _whole, medal = self.row.month(self.year, self.month)
        y = self.TOP + 6 * cell + 6
        self.text(p, QRectF(18, y, w - 110, 22), t("Ayın madalyası"), 10.5, self.ink, True)
        goal = rules.MONTH[min(medal, 2)]
        self.text(p, QRectF(w - 90, y, 72, 22), f"{done} / {goal}", 10.5, self.shade(0.7), True, end=True)
        x0, x1, y = 18.0, w - 30, y + 38
        self.bar(p, QRectF(x0, y - 5, x1 - x0, 10), done / rules.MONTH[2], MEDALS[max(medal - 1, 0)], self.shade(0.13))
        for i, m in enumerate(rules.MONTH):
            x = x0 + (x1 - x0) * m / rules.MONTH[2]
            c = QPointF(w - x if self.rtl else x, y)
            p.setPen(QPen(self.card, 2.5))
            p.setBrush(MEDALS[i] if medal > i else self.shade(0.22))
            p.drawEllipse(c, 13, 13)
            box = self.flip(QRectF(c.x() - 12, c.y() - 12, 24, 24))
            self.text(p, box, str(m), 9, BROWN if medal > i else self.shade(0.7), True, center=True)


class Week(Painted):
    """This week's answers day by day, last week's behind them."""

    def __init__(self, row: rules.Streak, today: int):
        super().__init__()
        self.now, self.before, self.today = row.week(today), row.week(today, 1), today
        self.setMinimumWidth(300)
        self.setFixedHeight(196)
        self.setAccessibleName(f"{t('Bu hafta')}: {t('{n} kelime', n=sum(self.now))}")

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        w = float(self.width())
        self.paper(p, QRectF(self.rect()))
        self.text(p, QRectF(18, 10, w / 2 - 20, 28), t("Bu hafta"), 13, self.ink, True)
        self.text(p, QRectF(w / 2, 10, w / 2 - 18, 28), t("{n} kelime", n=sum(self.now)), 13, FIRE.darker(110) if
                  self.bg.lightness() > 128 else FIRE, True, end=True)
        self.text(p, QRectF(18, 34, w - 36, 20), f"{t('Geçen hafta')}: {t('{n} kelime', n=sum(self.before))}", 10,
                  self.shade(0.66))
        top = max([*self.now, *self.before, 10])
        col, y0, h = (w - 36) / 7, 166.0, 94.0
        names = t("Pt|Sa|Ça|Pe|Cu|Ct|Pa").split("|")
        for i in range(7):
            x = 18 + col * (i + 0.5)
            p.setPen(Qt.PenStyle.NoPen)
            for n, color, half in ((self.before[i], self.shade(0.13), 13.0), (self.now[i], FIRE, 8.5)):
                tall = max(h * n / top, 5) if n else 3
                p.setBrush(color if n else self.shade(0.13))
                p.drawRoundedRect(self.flip(QRectF(x - half, y0 - tall, 2 * half, tall)), min(5, tall / 2), min(5, tall / 2))
            now = i == (self.today - 1) % 7
            self.text(p, QRectF(x - col / 2 + 1, 168, col - 2, 20), names[i], 9, self.ink if now else self.shade(0.62),
                      now, center=True)


class SaverCard(Painted):
    """The savers kept and when the next one comes."""

    def __init__(self, row: rules.Streak, today: int):
        super().__init__()
        self.left, self.wait = row.left(today), row.to_saver(today)
        self.setMinimumWidth(300)
        self.setFixedHeight(84)
        self.setAccessibleName(f"{t('Seri koruması')}: {self.left}")

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        w = float(self.width())
        self.paper(p, QRectF(self.rect()))
        for i in range(rules.MOST):
            at = self.flip(QRectF(16 + i * 40, 20, 38, 38)).center()
            draw_shield(p, at, 18, COVER if i < self.left else self.shade(0.16))
            if i < self.left:
                draw_tick(p, at, 14)
        self.text(p, QRectF(106, 14, w - 122, 24), t("Seri koruması"), 12.5, self.ink, True)
        if self.wait:
            self.text(p, QRectF(106, 38, w - 122, 18), t("Yeni korumaya {n} gün", n=self.wait), 10, self.shade(0.66))
            self.bar(p, QRectF(106, 60, w - 124, 8), 1 - self.wait / rules.EVERY, COVER, self.shade(0.13))
        else:
            self.text(p, QRectF(106, 40, w - 122, 20), f"{self.left} / {rules.MOST}", 10.5, self.shade(0.66), True)


class Award(Painted):
    """One award: its picture, how far it is, the steps already reached."""

    def __init__(self, name: str, value: int):
        super().__init__()
        self.pic, title = AWARDS[name]
        self.title, self.value = t(title), value
        self.step, self.last, self.next = rules.steps(name, value)
        self.all = len(rules.AWARDS[name])
        self.setMinimumWidth(200)
        self.setFixedHeight(84)
        self.setAccessibleName(f"{self.title}: {value}" + (f" / {self.next}" if self.next else ""))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        w = float(self.width())
        self.paper(p, QRectF(self.rect()))
        spot = self.flip(QRectF(12, 14, 52, 52))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(mix(self.bg, GOLD, 0.34) if self.step else self.shade(0.1))
        p.drawEllipse(spot)
        if not self.step:
            p.setOpacity(0.4)
        draw_picture(p, self.pic, spot.adjusted(9, 9, -9, -9))
        p.setOpacity(1)
        if self.step:  # the step reached
            c = self.flip(QRectF(48, 48, 22, 22))
            p.setPen(QPen(self.card, 2))
            p.setBrush(GOLD)
            p.drawEllipse(c)
            self.text(p, self.flip(c), str(self.step), 8.5, BROWN, True, center=True)
        self.text(p, QRectF(76, 10, w - 88, 24), self.title, 10.5, self.ink, True)
        many = f"{self.value} / {self.next}" if self.next else f"{self.value}"
        self.text(p, QRectF(76, 32, w - 88, 20), many, 10, self.shade(0.68), True)
        part = (self.value - self.last) / (self.next - self.last) if self.next else 1
        self.bar(p, QRectF(76, 58, w - 92, 8), part, GOLD if self.next else GOOD, self.shade(0.13))


class Shelf(Painted):
    """The medals of the last twelve months."""

    def __init__(self, row: rules.Streak, today: int):
        super().__init__()
        d = date.fromordinal(today)
        self.months = []
        for i in range(11, -1, -1):
            n = d.year * 12 + d.month - 1 - i
            self.months.append((n % 12 + 1, *row.month(n // 12, n % 12 + 1)))
        self.setMinimumWidth(440)
        self.setFixedHeight(196)
        self.setAccessibleName(t("Madalyalarım"))

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        w = float(self.width())
        self.paper(p, QRectF(self.rect()))
        col = (w - 24) / 6
        for i, (m, done, _whole, medal) in enumerate(self.months):
            x, y = 12 + col * (i % 6), 8 + 90 * (i // 6)
            box = self.flip(QRectF(x + col / 2 - 25, y + 4, 50, 50))
            ring = MEDALS[medal - 1] if medal else self.shade(0.14)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(ring)
            p.drawEllipse(box)
            p.setBrush(mix(self.bg, ring, 0.3) if medal else mix(self.bg, self.ink, 0.07))
            p.drawEllipse(box.adjusted(5, 5, -5, -5))
            p.setOpacity(1 if medal else 0.28)
            draw_picture(p, EMBLEMS[m - 1], box.adjusted(12, 12, -12, -12))
            p.setOpacity(1)
            self.text(p, QRectF(x + 2, y + 55, col - 4, 17), month_name(m), 9, self.ink if done else self.shade(0.6), center=True)
            self.text(p, QRectF(x + 2, y + 70, col - 4, 15), t("{n} gün", n=done) if done else "", 8.5, self.shade(0.66), center=True)


class BigFlame(Painted):
    """The flame of a day just done: it grows in, the number counts up."""

    def __init__(self, streak: int, before: int, size: int = 150):
        super().__init__()
        self.streak, self.before, self.part = streak, before, 1.0
        self.setFixedSize(size * 2, size)
        self.anim = a = QVariantAnimation(self)
        a.setStartValue(0.0)
        a.setEndValue(1.0)
        a.setDuration(850)
        a.valueChanged.connect(self._at)

    def _at(self, v: float) -> None:
        self.part = v
        self.update()

    def play(self) -> None:
        self.anim.start()

    def paintEvent(self, _e) -> None:  # noqa: N802
        p = self.begin()
        v = self.part
        # out over its size and back
        size = 1 + 2.2 * (v - 1) ** 3 + 1.2 * (v - 1) ** 2 if v < 1 else 1.0
        level = rules.flame(self.streak if v > 0.45 else self.before)
        h = float(self.height())
        side = max(h * 0.94 * size, 1)
        mid = QPointF(self.width() / 2, h / 2)
        glow = mix(self.bg, face(max(level, 1)), 0.16)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(glow)
        p.drawEllipse(mid, h * 0.5 * size, h * 0.5 * size)
        draw_picture(p, f"flame{max(level, 1)}", QRectF(mid.x() - side * 0.42, mid.y() - side * 0.44, side * 0.84, side * 0.84))


class Tasks(Paint, QAbstractButton):
    """The day's tasks as a bar of parts with a present at its end: all of
    them done make a whole day."""

    def __init__(self, tasks: list[tuple[str, int, int]], whole: bool, names: dict[str, str], then: Callable[[], None]):
        super().__init__()
        self.tasks, self.whole, self.names = tasks, whole, names
        self.setFixedHeight(44)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setToolTip(t("Tam gün: günün bütün görevleri"))
        self.setAccessibleName(", ".join(f"{t(names[n])} {k}/{of}" for n, k, of in tasks))
        self.clicked.connect(then)

    def sizeHint(self) -> QSize:  # noqa: N802
        return QSize(400, 44)

    def paintEvent(self, _e) -> None:  # noqa: N802
        p, w = self.begin(), float(self.width())
        end = w - 46
        col = end / max(len(self.tasks), 1)
        for i, (name, k, of) in enumerate(self.tasks):
            x = i * col
            full = k >= of
            text = f"{t(self.names[name])}  {k}/{of}"
            self.text(p, QRectF(x + 2, 2, col - 12, 22), text, 10, self.shade(0.66) if full else self.ink)
            self.bar(p, QRectF(x + 2, 28, col - 10, 9), k / of, GOOD if full else FIRE,
                        mix(self.bg, FIRE, 0.22))
        box = self.flip(QRectF(w - 38, 4, 36, 36))
        p.setOpacity(1 if self.whole else 0.5)
        draw_picture(p, "2b50" if self.whole else "1f381", box)
        p.setOpacity(1)
