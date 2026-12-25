"""Scan popup: a small always-on-top window that shows the articles of the
word copied / selected in another application — made like GoldenDict's.

No window frame: one thin strip on top (back / forward, the word, which can
be edited, sound, dictionary bar, open in the main window, pin, close), the
dictionary bar of the dictionaries that answered (``scan.dictionary_bar``),
then the articles edge to edge. Drag the strip to move the window, the
corner to resize it. Pinned, it stays when the pointer leaves. The Rust
edition draws the same window (``popup_viewport`` in ``gui/app.rs``).
"""
from __future__ import annotations

import time

from PySide6.QtCore import QPoint, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QCursor, QGuiApplication, QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QSizeGrip,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from ..core.i18n import t
from ..storage.settings import Preferences
from .definition_view import DefinitionView, group_by_dictionary
from .dictbar import DictionaryStrip
from .icons import icon


def has_sound(html: str) -> bool:
    """The article has a sound to play (what ``MainWindow._auto_play`` finds)."""
    return "<object" in html or 'href="sound://' in html


class _Strip(QWidget):
    """The top strip; dragging it moves the frameless window."""

    def __init__(self, popup: ScanPopup):
        super().__init__(popup)
        self.popup = popup
        self.setObjectName("popup_bar")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._drag: QPoint | None = None

    def mousePressEvent(self, e):  # noqa: N802
        if e.button() == Qt.MouseButton.LeftButton:
            handle = self.window().windowHandle()
            if handle is not None and handle.startSystemMove():
                return  # the window system moves it (also on Wayland)
            self._drag = e.globalPosition().toPoint() - self.window().frameGeometry().topLeft()
        super().mousePressEvent(e)

    def mouseMoveEvent(self, e):  # noqa: N802
        if self._drag is not None and e.buttons() & Qt.MouseButton.LeftButton:
            self.window().move(e.globalPosition().toPoint() - self._drag)
        super().mouseMoveEvent(e)

    def mouseReleaseEvent(self, e):  # noqa: N802
        self._drag = None
        super().mouseReleaseEvent(e)


class ScanPopup(QWidget):
    """Shows a word; the main window does the lookups (``lookup_requested``)."""

    lookup_requested = Signal(str)
    open_in_main = Signal(str)
    link_activated = Signal(str)
    group_chosen = Signal(str)
    play_requested = Signal()  # the first sound of the articles shown

    def __init__(self, prefs: Preferences, parent: QWidget | None = None, groups=None) -> None:
        super().__init__(parent, Qt.WindowType.Tool | Qt.WindowType.FramelessWindowHint)
        self.prefs = prefs
        self.setWindowTitle(t("dictz — tarama"))
        self.setObjectName("scan_popup")
        self.word = ""
        self._history: list[str] = []
        self._pos = -1
        self._going = False  # back / forward: do not add to the history

        frame = QFrame(self)
        frame.setObjectName("popup_frame")
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.addWidget(frame)

        strip = _Strip(self)
        bar = QHBoxLayout(strip)
        bar.setContentsMargins(3, 2, 3, 2)
        bar.setSpacing(0)
        self.back = self._button("back", t("Geri"), lambda: self._go(-1))
        self.fwd = self._button("forward", t("İleri"), lambda: self._go(1))
        self.word_box = QLineEdit(strip)
        self.word_box.setObjectName("popup_word")
        self.word_box.setPlaceholderText(t("Kelime…"))
        self.word_box.returnPressed.connect(lambda: self.lookup_requested.emit(self.word_box.text().strip()))
        self.sound = self._button("sound", t("Sesi çal"), self.play_requested.emit)
        self.dicts_btn = self._button("dict", t("Sözlük çubuğu"), self._toggle_dictbar, checkable=True)
        self.open_main = self._button("main-window", t("Ana pencerede aç"),
                                      lambda: self.open_in_main.emit(self.word))
        self.pin = self._button("pin", t("Sabitle (fare çıkınca kapanmaz)"), None, checkable=True)
        self.close_btn = self._button("close", t("Kapat (Esc)"), self.hide)
        bar.addWidget(self.back)
        bar.addWidget(self.fwd)
        bar.addSpacing(2)
        bar.addWidget(self.word_box, 1)
        bar.addSpacing(2)
        for b in (self.sound, self.dicts_btn, self.open_main, self.pin, self.close_btn):
            bar.addWidget(b)

        self.dict_strip = DictionaryStrip(frame)
        self.dict_strip.setObjectName("popup_dicts")
        self.dict_strip.setAcceptDrops(False)
        self.dict_strip.jump_requested.connect(self._jump)
        self.group_btn = None
        if groups is not None:  # the active group (0.4.4), as in the main window
            from .tools_windows import GroupButton

            self.group_btn = GroupButton(groups, frame, edit=False)
            self.group_btn.changed.connect(self.group_chosen)
        self.info = QLabel(frame)
        self.info.setObjectName("hint")
        dict_row = QWidget(frame)
        dict_row.setObjectName("popup_dict_row")
        dict_row.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        dl = QHBoxLayout(dict_row)
        dl.setContentsMargins(4, 0, 6, 0)
        dl.setSpacing(4)
        if self.group_btn is not None:
            dl.addWidget(self.group_btn)
        dl.addWidget(self.dict_strip, 1)
        dl.addWidget(self.info)
        self.dict_row = dict_row

        self.view = DefinitionView(prefs, frame)
        self.view.link_activated.connect(self.link_activated)

        lay = QVBoxLayout(frame)
        lay.setContentsMargins(1, 1, 1, 1)
        lay.setSpacing(0)
        lay.addWidget(strip)
        lay.addWidget(dict_row)
        lay.addWidget(self.view, 1)
        self.grip = QSizeGrip(frame)
        self.grip.setFixedSize(14, 14)
        self.grip.setToolTip(t("Boyutlandır"))

        self._hide_timer = QTimer(self)
        self._hide_timer.setSingleShot(True)
        self._hide_timer.timeout.connect(self._auto_hide)
        self._shown_at = 0.0
        QShortcut(QKeySequence(Qt.Key.Key_Escape), self, activated=self.hide)
        QShortcut(QKeySequence("Alt+Left"), self, activated=lambda: self._go(-1))
        QShortcut(QKeySequence("Alt+Right"), self, activated=lambda: self._go(1))
        self.apply_prefs()
        self._update_nav()

    def _button(self, name: str, tip: str, fn, checkable: bool = False) -> QToolButton:
        b = QToolButton(self)
        b.setObjectName("popup_btn")
        b.setAutoRaise(True)
        b.setIcon(icon(name))
        b.setIconSize(QSize(16, 16))
        b.setToolTip(tip)
        b.setCheckable(checkable)
        if fn is not None:
            b.clicked.connect(lambda *_a: fn())
        return b

    def apply_prefs(self) -> None:
        flags = Qt.WindowType.Tool | Qt.WindowType.FramelessWindowHint
        if self.prefs["scan.always_on_top"]:
            flags |= Qt.WindowType.WindowStaysOnTopHint
        visible = self.isVisible()
        if self.windowFlags() != flags:
            self.setWindowFlags(flags)
            if visible:
                self.show()
        self.resize(QSize(int(self.prefs["scan.width"]), int(self.prefs["scan.height"])))
        self.dicts_btn.blockSignals(True)
        self.dicts_btn.setChecked(bool(self.prefs["scan.dictionary_bar"]))
        self.dicts_btn.blockSignals(False)
        self.dict_row.setVisible(bool(self.prefs["scan.dictionary_bar"]))
        for name, b in (("back", self.back), ("forward", self.fwd), ("sound", self.sound),
                        ("dict", self.dicts_btn), ("main-window", self.open_main), ("pin", self.pin),
                        ("close", self.close_btn)):
            b.setIcon(icon(name))
        self.view.set_zoom(float(self.prefs["article.zoom"]))
        self.view.refresh_style()

    def resizeEvent(self, e):  # noqa: N802
        self.grip.move(self.width() - self.grip.width() - 1, self.height() - self.grip.height() - 1)
        self.grip.raise_()
        super().resizeEvent(e)

    # ------------------------------------------------------------ showing
    def show_result(self, word: str, entries, fuzzy, near_cursor: bool) -> None:
        self.word = word
        if self.group_btn is not None:
            self.group_btn.refresh()
            self.group_btn.setVisible(bool(self.group_btn.groups.items))
        self.word_box.setText(word)
        if not self._going and word and (self._pos < 0 or self._history[self._pos] != word):
            del self._history[self._pos + 1:]
            self._history.append(word)
            self._history = self._history[-50:]
            self._pos = len(self._history) - 1
        self._going = False
        self._update_nav()
        groups = group_by_dictionary(entries) if entries else []
        self.dict_strip.set_dictionaries([(name, True) for name, _ in groups], compact=True)
        self.info.setText(t("{n} madde · {m} sözlük", n=len(entries), m=len(groups)) if entries else "")
        self.sound.setEnabled(any(has_sound(e.definition) for e in entries))
        if entries:
            self.view.show_entries(word, entries)
        else:
            self.view.show_not_found(word, fuzzy)
        if not self.isVisible():
            if near_cursor:
                self._move_near_cursor()
            self.show()
        self.raise_()
        self._shown_at = time.monotonic()
        self._hide_timer.stop()

    def _jump(self, name: str) -> None:
        names = [n for n, _ in group_by_dictionary(self.view.entries)]
        if name in names:
            self.view.scroll_to_dictionary(names.index(name))

    def _toggle_dictbar(self) -> None:
        on = self.dicts_btn.isChecked()
        self.prefs.set("scan.dictionary_bar", on, save=True)
        self.dict_row.setVisible(on)

    def _go(self, step: int) -> None:
        i = self._pos + step
        if 0 <= i < len(self._history):
            self._pos = i
            self._going = True
            self._update_nav()
            self.lookup_requested.emit(self._history[i])

    def _update_nav(self) -> None:
        self.back.setEnabled(self._pos > 0)
        self.fwd.setEnabled(0 <= self._pos < len(self._history) - 1)

    def _move_near_cursor(self) -> None:
        pos = QCursor.pos()
        screen = QGuiApplication.screenAt(pos) or QGuiApplication.primaryScreen()
        geo = screen.availableGeometry()
        w, h = self.width(), self.height()
        x = pos.x() + 16
        y = pos.y() + 20
        if x + w > geo.right():
            x = max(geo.left(), pos.x() - w - 16)
        if y + h > geo.bottom():
            y = max(geo.top(), pos.y() - h - 20)
        self.move(QPoint(x, y))

    # ------------------------------------------------------------ auto-hide
    def enterEvent(self, event):  # noqa: N802
        self._hide_timer.stop()
        super().enterEvent(event)

    def leaveEvent(self, event):  # noqa: N802
        if self.prefs["scan.auto_hide"] and not self.pin.isChecked() and not self.word_box.hasFocus():
            self._hide_timer.start(int(self.prefs["scan.hide_delay_ms"]))
        super().leaveEvent(event)

    def _auto_hide(self) -> None:
        if self.pin.isChecked() or self.underMouse():
            return
        self.hide()

    def hideEvent(self, event):  # noqa: N802
        size = self.size()
        if (size.width(), size.height()) != (int(self.prefs["scan.width"]), int(self.prefs["scan.height"])):
            self.prefs.set("scan.width", size.width())
            self.prefs.set("scan.height", size.height())
        super().hideEvent(event)
