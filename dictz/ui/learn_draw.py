"""Small drawings of the lessons and the days in a row: pictures of the course,
a tick, a star, a shield, and the colours they share."""
from __future__ import annotations

import math
from functools import lru_cache

from PySide6.QtCore import QPointF, QRectF, QSize, Qt
from PySide6.QtGui import QColor, QPainter, QPainterPath, QPen, QPixmap

from ..core import course as crs

FIRE, COVER = QColor("#ff7a3d"), QColor("#3f9be8")
GOLD, GOOD, BAD = QColor("#ffc233"), QColor("#2e9e6b"), QColor("#d64545")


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


def draw_tick(p: QPainter, at: QPointF, r: float) -> None:
    p.setPen(round_pen(QColor("white"), r * 0.3))
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawPolyline([at + QPointF(-r * 0.45, r * 0.02), at + QPointF(-r * 0.12, r * 0.36), at + QPointF(r * 0.48, -r * 0.34)])


def draw_shield(p: QPainter, at: QPointF, r: float, color: QColor) -> None:
    path = QPainterPath(at + QPointF(0, -r))
    path.quadTo(at + QPointF(r * 0.45, -r * 0.62), at + QPointF(r * 0.86, -r * 0.62))
    path.cubicTo(at + QPointF(r * 0.9, r * 0.25), at + QPointF(r * 0.45, r * 0.8), at + QPointF(0, r))
    path.cubicTo(at + QPointF(-r * 0.45, r * 0.8), at + QPointF(-r * 0.9, r * 0.25), at + QPointF(-r * 0.86, -r * 0.62))
    path.quadTo(at + QPointF(-r * 0.45, -r * 0.62), at + QPointF(0, -r))
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(color)
    p.drawPath(path)
