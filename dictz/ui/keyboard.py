"""An on-screen keyboard for the search box (0.4.3): letters the computer's
own keyboard does not have (Ottoman Turkish, Arabic, Persian, Russian, Greek,
kana, accented letters, IPA …). The layouts are in
``resources/keyboards.json``; the Rust edition has the same window
(``dictz-rs/src/gui/app/keyboard.rs``).
"""
from __future__ import annotations

import json
from functools import lru_cache
from pathlib import Path

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QComboBox, QHBoxLayout, QLineEdit, QPushButton, QVBoxLayout, QWidget

from ..core.i18n import current, t


@lru_cache(maxsize=1)
def layouts() -> list[dict]:
    f = Path(__file__).resolve().parent.parent / "resources" / "keyboards.json"
    return json.loads(f.read_text(encoding="utf-8"))


def first_layout(interface: str) -> str:
    """The layout shown first: a Turkish reader has every letter but the Ottoman ones."""
    if interface == "tr":
        return "ota"
    return interface if any(x["id"] == interface for x in layouts()) else "ar"


class Keyboard(QWidget):
    def __init__(self, box: QLineEdit, parent: QWidget | None = None):
        super().__init__(parent, Qt.WindowType.Tool)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
        self.setWindowTitle(t("Ekran klavyesi"))
        self.box = box
        col = QVBoxLayout(self)
        col.setContentsMargins(10, 10, 10, 10)
        self.choice = QComboBox()
        for x in layouts():
            self.choice.addItem(x["name"], x["id"])
        self.choice.setCurrentIndex(max(self.choice.findData(first_layout(current())), 0))
        self.choice.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.choice.currentIndexChanged.connect(self._fill)
        col.addWidget(self.choice, 0, Qt.AlignmentFlag.AlignLeft)
        self._keys: QWidget | None = None
        self._fill()

    def _key(self, text: str, press, wide: int = 40) -> QPushButton:
        b = QPushButton(text)
        b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        b.setFixedHeight(38)
        b.setMinimumWidth(wide)
        b.setStyleSheet("font-size: 15pt; padding: 0;")
        b.setAutoRepeat(True)
        b.clicked.connect(press)
        return b

    def _fill(self) -> None:
        if self._keys is not None:
            self._keys.deleteLater()
        layout = layouts()[self.choice.currentIndex()]
        self._keys = keys = QWidget()
        keys.setLayoutDirection(Qt.LayoutDirection.RightToLeft if layout["rtl"] else Qt.LayoutDirection.LeftToRight)
        col = QVBoxLayout(keys)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(5)
        for letters in layout["rows"]:
            row = QHBoxLayout()
            row.setSpacing(5)
            row.addStretch(1)
            for c in letters:
                # a mark of its own is shown on a circle, the joiner by name
                shown = "◌" + c if c in "\u0303\u064b\u064c\u064d\u064e\u064f\u0650\u0651\u0652" else c
                row.addWidget(self._key("ZWNJ" if c == "\u200c" else shown, lambda _=False, c=c: self.type(c),
                                        64 if c == "\u200c" else 40))
            row.addStretch(1)
            col.addLayout(row)
        last = QHBoxLayout()
        last.setSpacing(5)
        last.addWidget(self._key(" ", lambda: self.type(" "), 200), 1)
        last.addWidget(self._key("⌫", self.box.backspace, 56))
        last.addWidget(self._key("⏎", self.box.returnPressed.emit, 56))
        col.addLayout(last)
        self.layout().addWidget(keys)
        self.adjustSize()

    def type(self, text: str) -> None:
        self.box.insert(text)  # tells the box's listeners like typing does
