"""The From / To filter of the dictionary bar and the "Languages and kind"
dialog (0.3.3, Dictionary Center A).

The button left of the dictionary icons says which pair is searched
("Tüm diller", "EN → TR", "EN ⇄ TR"). Its panel has From and To lists (each
language with how many dictionaries it has), swap, "both directions", the
pair matrix (rows = from, columns = to; a click picks that pair) and
"show all". Only the dictionaries of the chosen pair are searched and shown
in the bar until it is cleared.
"""
from __future__ import annotations

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFontComboBox,
    QFormLayout,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QMenu,
    QPushButton,
    QSpinBox,
    QToolButton,
    QVBoxLayout,
    QWidget,
    QWidgetAction,
)

from ..core import dictident
from ..core.i18n import t

# the matrix shows the languages with the most dictionaries (the lists show all)
MATRIX_MAX = 10


def kind_names() -> dict[str, str]:
    return {"bilingual": t("İki dilli"), "monolingual": t("Tek dilli"), "thesaurus": t("Eş anlamlılar"),
            "encyclopedia": t("Ansiklopedi"), "unknown": t("Bilinmiyor")}


def filter_label(f: str, to: str, both: bool) -> str:
    if not f and not to:
        return t("Tüm diller")
    arrow = " ⇄ " if both else " → "
    return f"{f or '*'}{arrow}{to or '*'}"


class PairButton(QToolButton):
    """The button with its panel; ``changed(from, to, both)`` on every choice."""

    changed = Signal(str, str, bool)

    def __init__(self, qm, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm = qm
        self.setObjectName("pair_button")
        self.setAutoRaise(True)
        self.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        self.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
        self._menu = QMenu(self)
        self._menu.aboutToShow.connect(self._fill)
        self.setMenu(self._menu)
        self.refresh()

    def refresh(self) -> None:
        f, to, both = self.qm.pair_filter
        self.setText(filter_label(f, to, both))
        on = bool(f or to)
        self.setProperty("active", on)
        self.setStyleSheet("QToolButton#pair_button { font-weight: 600; }" if on else "")
        self.setToolTip(t("Dil çifti: yalnızca bu yöndeki sözlükler aranır ve gösterilir")
                        + ("\n" + t("Şu an: {p}", p=filter_label(f, to, both)) if on else ""))

    def _set(self, f: str, to: str, both: bool) -> None:
        self.changed.emit(f, to, both)
        self.refresh()

    def _fill(self) -> None:
        self._menu.clear()
        panel = QWidget(self._menu)
        lay = QVBoxLayout(panel)
        lay.setContentsMargins(12, 10, 12, 10)
        lay.setSpacing(8)
        counts = self.qm.pair_counts()
        srcs: dict[str, int] = {}
        dsts: dict[str, int] = {}
        for (a, b), n in counts.items():
            srcs[a] = srcs.get(a, 0) + n
            dsts[b] = dsts.get(b, 0) + n
        f, to, both = self.qm.pair_filter

        row = QHBoxLayout()
        cf, ct = QComboBox(), QComboBox()
        for combo, seen, cur in ((cf, srcs, f), (ct, dsts, to)):
            combo.addItem(t("Tümü"), "")
            for code in sorted((c for c in seen if c != "?"), key=lambda c: (-seen[c], c)):
                combo.addItem(f"{code} · {seen[code]}", code)
            i = combo.findData(cur)
            combo.setCurrentIndex(max(0, i))
        swap = QToolButton()
        swap.setText("⇄")
        swap.setToolTip(t("Yönü çevir"))
        row.addWidget(QLabel(t("Kimden")))
        row.addWidget(cf, 1)
        row.addWidget(swap)
        row.addWidget(QLabel(t("Kime")))
        row.addWidget(ct, 1)
        lay.addLayout(row)
        both_box = QCheckBox(t("İki yön (ters yöndekiler de)"))
        both_box.setChecked(both)
        lay.addWidget(both_box)

        def apply() -> None:
            self._set(cf.currentData() or "", ct.currentData() or "", both_box.isChecked())

        cf.activated.connect(lambda _i: apply())
        ct.activated.connect(lambda _i: apply())
        both_box.toggled.connect(lambda _c: apply())

        def do_swap() -> None:
            a, b = cf.currentData() or "", ct.currentData() or ""
            cf.setCurrentIndex(max(0, cf.findData(b)))
            ct.setCurrentIndex(max(0, ct.findData(a)))
            apply()

        swap.clicked.connect(do_swap)

        # the pair matrix: a click picks that pair
        top_s = sorted((c for c in srcs if c != "?"), key=lambda c: (-srcs[c], c))[:MATRIX_MAX]
        top_d = sorted((c for c in dsts if c != "?"), key=lambda c: (-dsts[c], c))[:MATRIX_MAX]
        if top_s and top_d:
            head = QLabel(t("Dil çiftleri (satır: kimden, sütun: kime)"))
            head.setObjectName("hint")
            lay.addWidget(head)
            grid = QGridLayout()
            grid.setSpacing(2)
            for j, b in enumerate(top_d):
                lab = QLabel(b)
                lab.setAlignment(Qt.AlignmentFlag.AlignCenter)
                grid.addWidget(lab, 0, j + 1)
            for i, a in enumerate(top_s):
                grid.addWidget(QLabel(a), i + 1, 0)
                for j, b in enumerate(top_d):
                    n = counts.get((a, b), 0)
                    if not n:
                        dot = QLabel("·")
                        dot.setAlignment(Qt.AlignmentFlag.AlignCenter)
                        dot.setEnabled(False)
                        grid.addWidget(dot, i + 1, j + 1)
                        continue
                    btn = QPushButton(str(n))
                    btn.setFlat(a != f or b != to)
                    btn.setFixedSize(34, 24)
                    btn.setToolTip(f"{a} → {b}: " + t("{n} sözlük", n=n))
                    btn.clicked.connect(lambda _c=False, a=a, b=b: (self._set(a, b, both_box.isChecked()),
                                                                   self._menu.close()))
                    grid.addWidget(btn, i + 1, j + 1)
            lay.addLayout(grid)
        unknown = counts.get(("?", "?"), 0)
        if unknown:
            note = QLabel(t("{n} sözlüğün dili bilinmiyor — sağ tık → Sözlük ayarları…", n=unknown))
            note.setObjectName("hint")
            note.setWordWrap(True)
            lay.addWidget(note)
        clear = QPushButton(t("Tüm dilleri göster"))
        clear.setEnabled(bool(f or to))
        clear.clicked.connect(lambda: (self._set("", "", False), self._menu.close()))
        lay.addWidget(clear)
        wa = QWidgetAction(self._menu)
        wa.setDefaultWidget(panel)
        self._menu.addAction(wa)


class LangsDialog(QDialog):
    """What is set for one dictionary: languages and kind ("Otomatik" = found
    from the file and its name again), how its articles look, a note."""

    def __init__(self, qm, name: str, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm, self.name = qm, name
        self.setWindowTitle(t("Sözlük ayarları"))
        ff, ft, fk = qm.langs_fixed(name)
        found = qm.langs(name)
        lay = QVBoxLayout(self)
        title = QLabel(f"<b>{qm.title(name)}</b>")
        title.setTextFormat(Qt.TextFormat.RichText)
        lay.addWidget(title)
        form = QFormLayout()
        codes = sorted(dictident._LANGS)  # noqa: SLF001 — the codes the badges know
        self.cf, self.ct = QComboBox(), QComboBox()
        for c, cur in ((self.cf, ff or (found[0] if found else "")), (self.ct, ft or (found[1] if found else ""))):
            c.setEditable(True)
            c.addItem("")
            c.addItems(codes)
            c.setCurrentText(cur)
        self.ck = QComboBox()
        self.ck.addItem(t("Otomatik ({k})", k=kind_names()[qm.kind(name)] if not fk else "…"), "")
        for k, label in kind_names().items():
            self.ck.addItem(label, k)
        self.ck.setCurrentIndex(max(0, self.ck.findData(fk)))
        form.addRow(t("Kimden"), self.cf)
        form.addRow(t("Kime"), self.ct)
        form.addRow(t("Tür"), self.ck)
        lay.addLayout(form)
        hint = QLabel(t("Dil kodu: en, tr, de, ar … Boş bırakılırsa dosyadan ve adından bulunur."))
        hint.setObjectName("hint")
        hint.setWordWrap(True)
        lay.addWidget(hint)
        v = qm.view(name)
        form = QFormLayout()
        self.flags = {}
        for key, label in (("closed", t("Makalesi kapalı açılsın")), ("no_images", t("Resimlerini gizle")),
                           ("rtl", t("Sağdan sola yazılsın")), ("no_fulltext", t("Makalelerin içinde aramaya katma"))):
            box = QCheckBox(label)
            box.setChecked(bool(v.get(key)))
            self.flags[key] = box
            form.addRow("", box)
        self.scale = QSpinBox()
        self.scale.setRange(50, 300)
        self.scale.setSingleStep(10)
        self.scale.setSuffix(" %")
        self.scale.setValue(int(v.get("scale", 100)))
        form.addRow(t("Yazı büyüklüğü"), self.scale)
        self.font_box = QFontComboBox()
        self.font_box.setEditable(True)
        self.font_box.setEditText(v.get("font", ""))
        self.font_box.lineEdit().setPlaceholderText(t("Makale yazı tipi"))
        form.addRow(t("Yazı tipi"), self.font_box)
        self.note = QLineEdit(v.get("note", ""))
        self.note.setPlaceholderText(t("Makalenin üstünde görünür"))
        form.addRow(t("Notun"), self.note)
        from ..core import voices

        self.voice = QComboBox()
        self.voice.addItem(t("Otomatik"), "")
        self.voice.addItem(t("Okunmasın"), "off")
        for code in voices.languages():
            self.voice.addItem(voices.language_name(code), code)
        self.voice.setCurrentIndex(max(0, self.voice.findData(v.get("voice", ""))))
        form.addRow(t("Seslendirme dili"), self.voice)
        lay.addLayout(form)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        auto = bb.addButton(t("Otomatik"), QDialogButtonBox.ButtonRole.ResetRole)
        auto.clicked.connect(self._auto)
        bb.accepted.connect(self._save)
        bb.rejected.connect(self.reject)
        lay.addWidget(bb)

    def _auto(self) -> None:
        self.qm.set_langs(self.name, "", "", "")
        self.qm.set_view(self.name, {})
        self.accept()

    def _save(self) -> None:
        f, to = self.cf.currentText().strip(), self.ct.currentText().strip()
        if bool(f) != bool(to):
            f = to = ""  # one language alone says nothing: found again
        found = self.qm.langs(self.name)
        if found and (dictident.dict_langs("", "", "", f, to) == found) and not self.qm.langs_fixed(self.name)[0]:
            f = to = ""  # the same as found: nothing to keep by hand
        self.qm.set_langs(self.name, f, to, self.ck.currentData() or "")
        self.qm.set_view(self.name, {**{k: b.isChecked() for k, b in self.flags.items()}, "scale": self.scale.value(),
                                     "font": self.font_box.currentText(), "note": self.note.text(),
                                     "voice": self.voice.currentData() or ""})
        self.accept()
