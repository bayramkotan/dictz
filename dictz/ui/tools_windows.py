"""Windows of the 0.4.3 tools: search inside the articles, dictionary groups,
convert / merge, make your own dictionary, find and fix problems.

The work itself is in ``storage.fulltext``, ``core.groups``, ``core.convert``
and ``core.repair`` (the command line uses the same). The Rust edition has the
same windows (``dictz-rs/src/gui/tools.rs``).
"""
from __future__ import annotations

import html
import re
from collections.abc import Callable
from pathlib import Path

from PySide6.QtCore import QRectF, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFont, QGuiApplication, QTextDocument
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QInputDialog,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMenu,
    QMessageBox,
    QProgressBar,
    QPushButton,
    QSplitter,
    QStyle,
    QStyledItemDelegate,
    QStyleOptionViewItem,
    QTableWidget,
    QTableWidgetItem,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from ..core import convert, dictident, repair
from ..core.htmltext import to_text, without_files
from ..core.i18n import t
from ..storage import fulltext
from . import dicticons, themes
from .icons import icon
from .threads import SafeThread

ROLE_WORD = Qt.ItemDataRole.UserRole
ROLE_HTML = Qt.ItemDataRole.UserRole + 1


def _plain(text: str) -> str:
    """A menu text as a window title."""
    return text.rstrip("…")


class Task(SafeThread):
    """Run ``fn(task)`` in a thread; ``ended(result, error)`` on the window's thread."""

    step = Signal(str, int, int)
    line = Signal(str)
    ended = Signal(object, str)

    def __init__(self, fn: Callable[[Task], object], parent: QWidget | None = None):
        super().__init__(parent)
        self._fn = fn
        self.stopped = False

    def run(self) -> None:
        try:
            self.ended.emit(self._fn(self), "")
        except fulltext.Cancelled:
            self.ended.emit(None, "")
        except Exception as e:  # noqa: BLE001 — shown in the window
            self.ended.emit(None, str(e) or type(e).__name__)


# ================================================================ search inside the articles

class _HitDelegate(QStyledItemDelegate):
    """A hit: the headword, under it the text with the found words marked."""

    def __init__(self, prefs, parent=None):
        super().__init__(parent)
        self._prefs = prefs

    def _doc(self, option, index) -> QTextDocument:
        d = QTextDocument()
        d.setDocumentMargin(0)
        d.setDefaultFont(option.font)
        d.setTextWidth(max(120, option.rect.width() - 24))
        d.setHtml(index.data(ROLE_HTML))
        return d

    def paint(self, painter, option, index) -> None:
        if not index.data(ROLE_HTML):
            super().paint(painter, option, index)
            return
        opt = QStyleOptionViewItem(option)
        self.initStyleOption(opt, index)
        opt.text = ""
        # hover, not the solid selection colour: the marked words stay readable
        on = bool(opt.state & QStyle.StateFlag.State_Selected)
        opt.state &= ~QStyle.StateFlag.State_Selected
        if on:
            painter.fillRect(opt.rect, QColor(themes.palette(self._prefs)["hover"]))
        opt.widget.style().drawControl(QStyle.ControlElement.CE_ItemViewItem, opt, painter, opt.widget)
        d = self._doc(option, index)
        painter.save()
        painter.translate(option.rect.left() + 12, option.rect.top() + 7)
        d.drawContents(painter, QRectF(0, 0, d.textWidth(), d.size().height()))
        painter.restore()

    def sizeHint(self, option, index) -> QSize:  # noqa: N802
        if not index.data(ROLE_HTML):
            return QSize(100, 34)
        view = self.parent()
        opt = QStyleOptionViewItem(option)
        opt.rect.setWidth(view.viewport().width())
        return QSize(100, int(self._doc(opt, index).size().height()) + 14)


class ArticleSearchWindow(QDialog):
    """Words inside the articles of the dictionaries that are on."""

    word_chosen = Signal(str, str)  # headword, dictionary

    def __init__(self, qm, prefs, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm, self.prefs = qm, prefs
        self._task: Task | None = None
        self._again = False
        self.setWindowTitle(_plain(t("Makalelerin içinde ara…")))
        self.resize(620, 640)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(14, 14, 14, 12)
        lay.setSpacing(10)
        row = QHBoxLayout()
        self.box = QLineEdit()
        self.box.setObjectName("search_box")
        self.box.setPlaceholderText(t("Kelimeler, \"tam ifade\", baş*, -istenmeyen"))
        self.box.setClearButtonEnabled(True)
        self.box.returnPressed.connect(self.search)
        self.mode = QComboBox()
        for key, label in (("all", t("Bütün kelimeler")), ("any", t("Herhangi bir kelime")),
                           ("phrase", t("Tam ifade")), ("near", t("Yakın kelimeler")), ("regex", t("Düzenli ifade (regex)"))):
            self.mode.addItem(label, key)
        self.mode.activated.connect(lambda _i: self.search())
        go = QPushButton(t("Ara"))
        go.setDefault(True)
        go.clicked.connect(self.search)
        row.addWidget(self.box, 1)
        row.addWidget(self.mode)
        row.addWidget(go)
        lay.addLayout(row)
        self.list = QListWidget()
        self.list.setObjectName("hits")
        self.list.setVerticalScrollMode(QAbstractItemView.ScrollMode.ScrollPerPixel)
        self.list.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.list.setItemDelegate(_HitDelegate(prefs, self.list))
        self.list.itemClicked.connect(self._choose)
        self.list.itemActivated.connect(self._choose)
        lay.addWidget(self.list, 1)
        foot = QHBoxLayout()
        self.status = QLabel("")
        self.status.setObjectName("hint")
        self.bar = QProgressBar()
        self.bar.setTextVisible(False)
        self.bar.setFixedSize(160, 6)
        self.bar.hide()
        self.stop = QPushButton(t("Durdur"))
        self.stop.clicked.connect(self._stop)
        self.stop.hide()
        foot.addWidget(self.status, 1)
        foot.addWidget(self.bar)
        foot.addWidget(self.stop)
        lay.addLayout(foot)

    def open_with(self, text: str) -> None:
        self.show()
        self.raise_()
        self.activateWindow()
        self.box.setFocus()
        if text.strip():
            self.box.setText(text.strip())
            self.search()
        self.box.selectAll()

    def _stop(self) -> None:
        if self._task is not None:
            self._task.stopped = True

    def search(self) -> None:
        text = self.box.text().strip()
        mode = self.mode.currentData()
        if not fulltext.match_query(text, mode):
            return
        if self._task is not None:  # a newer question: stop the old one first
            self._again = True
            self._stop()
            return
        rows = [(self.qm.dict_id(n), n) for n, _d in self.qm.enabled_snapshot()]
        data = self.qm.data_dir
        if data is None:
            return
        self.status.setText(t("Çalışıyor…"))
        task = Task(lambda k: fulltext.search(data, rows, text, mode, 50, k.step.emit, lambda: k.stopped), self)
        task.step.connect(self._on_step)
        task.ended.connect(self._on_ended)
        self._task = task
        task.start()

    def _on_step(self, name: str, done: int, total: int) -> None:
        self.bar.setRange(0, max(1, total))
        self.bar.setValue(done)
        self.bar.show()
        self.stop.show()
        self.status.setText(t("Arama dizini hazırlanıyor: {name}", name=self.qm.title(name)))

    def _on_ended(self, hits, error: str) -> None:
        self._task = None
        self.bar.hide()
        self.stop.hide()
        if self._again:
            self._again = False
            self.search()
            return
        if hits is None:
            self.status.setText(error)
            return
        self._fill(hits)

    def _fill(self, hits: list) -> None:
        th = themes.palette(self.prefs)
        mark = f'<b style="color:{th["accent"]}">'
        self.list.clear()
        last = None
        for h in hits:
            if h.dictionary != last:
                last = h.dictionary
                head = QListWidgetItem(dicticons.qicon(h.dictionary), self.qm.title(h.dictionary))
                font = QFont(self.list.font())
                font.setWeight(QFont.Weight.DemiBold)
                head.setFont(font)
                head.setFlags(Qt.ItemFlag.ItemIsEnabled)
                self.list.addItem(head)
            body = html.escape(h.snippet).replace(fulltext.OPEN, mark).replace(fulltext.CLOSE, "</b>")
            it = QListWidgetItem()
            it.setData(ROLE_WORD, (h.headword, h.dictionary))
            it.setData(ROLE_HTML, f'<div style="font-size:large;color:{th["text"]}"><b>{html.escape(h.headword)}</b></div>'
                                  f'<div style="color:{th["muted"]}">{body}</div>')
            it.setData(Qt.ItemDataRole.AccessibleTextRole, h.headword)
            self.list.addItem(it)
        self.list.scrollToTop()
        self.status.setText(t("{n} madde", n=len(hits)) if hits else t("Hiçbir makalede bulunamadı."))

    def resizeEvent(self, e) -> None:  # noqa: N802 — the texts wrap again
        super().resizeEvent(e)
        self.list.doItemsLayout()

    def _choose(self, item: QListWidgetItem) -> None:
        got = item.data(ROLE_WORD)
        if got:
            self.word_chosen.emit(got[0], got[1])

    def reject(self) -> None:
        self._stop()
        super().reject()


# ================================================================ groups

class GroupButton(QToolButton):
    """The active group, left of the dictionary icons; its menu switches it."""

    changed = Signal(str)
    edit_requested = Signal()

    def __init__(self, groups, parent: QWidget | None = None, edit: bool = True):
        super().__init__(parent)
        self.groups, self._edit = groups, edit
        self.setObjectName("group_button")
        self.setAutoRaise(True)
        self.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        self.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
        self.setToolTip(t("Sözlük grubu: yalnızca bu gruptaki sözlükler aranır"))
        self._menu = QMenu(self)
        self._menu.aboutToShow.connect(self._fill)
        self.setMenu(self._menu)
        self.refresh()

    def refresh(self) -> None:
        name = self.groups.active
        a = getattr(self, "action", None)
        if a is not None:
            a.setVisible(bool(self.groups.items))  # no groups made: nothing to choose
        self.setText(self.fontMetrics().elidedText(name or t("Tüm sözlükler"), Qt.TextElideMode.ElideRight, 150))
        self.setStyleSheet("QToolButton#group_button { font-weight: 600; }" if name else "")

    def _fill(self) -> None:
        self._menu.clear()
        self.groups.reload()  # the command line may have changed them
        for name in ["", *self.groups.names()]:
            label = (name or t("Tüm sözlükler")).replace("&", "&&")
            if name:
                label += f"  ({len(self.groups.ids(name))})"
            a = self._menu.addAction(label)
            a.setCheckable(True)
            a.setChecked(name == self.groups.active)
            a.triggered.connect(lambda _c=False, n=name: self.changed.emit(n))
        if self._edit:
            self._menu.addSeparator()
            self._menu.addAction(t("Grupları düzenle…")).triggered.connect(self.edit_requested)


class GroupsDialog(QDialog):
    """Groups on the left, the dictionaries of the chosen one ticked on the right."""

    def __init__(self, groups, qm, parent: QWidget | None = None):
        super().__init__(parent)
        self.groups, self.qm = groups, qm
        self.setWindowTitle(t("Sözlük grupları"))
        self.resize(640, 460)
        lay = QVBoxLayout(self)
        split = QSplitter()
        left = QWidget()
        ll = QVBoxLayout(left)
        ll.setContentsMargins(0, 0, 0, 0)
        self.names = QListWidget()
        self.names.currentRowChanged.connect(lambda _r: self._show_group())
        ll.addWidget(self.names, 1)
        row = QHBoxLayout()
        self.new_b = QPushButton(t("Yeni grup"))
        self.new_b.clicked.connect(self._new)
        self.rename_b = QPushButton(t("Yeniden adlandır…"))
        self.rename_b.clicked.connect(self._rename)
        self.del_b = QPushButton(t("Sil"))
        self.del_b.clicked.connect(self._delete)
        for b in (self.new_b, self.rename_b, self.del_b):
            row.addWidget(b)
        ll.addLayout(row)
        self.dicts = QListWidget()
        self.dicts.setIconSize(QSize(18, 18))
        self.dicts.itemChanged.connect(self._ticked)
        split.addWidget(left)
        split.addWidget(self.dicts)
        split.setSizes([270, 370])
        lay.addWidget(split, 1)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Close)
        bb.button(QDialogButtonBox.StandardButton.Close).setText(t("Kapat"))
        bb.rejected.connect(self.accept)
        lay.addWidget(bb)
        self._fill(groups.active)

    def _fill(self, select: str = "") -> None:
        self.names.blockSignals(True)
        self.names.clear()
        self.names.addItems(self.groups.names())
        self.names.blockSignals(False)
        i = self.groups.names().index(select) if select in self.groups.names() else 0
        self.names.setCurrentRow(i if self.groups.items else -1)
        self._show_group()

    def _name(self) -> str:
        it = self.names.currentItem()
        return it.text() if it is not None else ""

    def _show_group(self) -> None:
        name = self._name()
        ids = set(self.groups.ids(name))
        for b in (self.rename_b, self.del_b):
            b.setEnabled(bool(name))
        self.dicts.setEnabled(bool(name))
        self.dicts.blockSignals(True)
        self.dicts.clear()
        for n in self.qm.loaded_names():
            it = QListWidgetItem(dicticons.qicon(n), self.qm.title(n), self.dicts)
            it.setData(ROLE_WORD, self.qm.dict_id(n))
            it.setFlags(Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsUserCheckable)
            it.setCheckState(Qt.CheckState.Checked if it.data(ROLE_WORD) in ids else Qt.CheckState.Unchecked)
        self.dicts.blockSignals(False)

    def _ticked(self, item: QListWidgetItem) -> None:
        change = self.groups.add if item.checkState() == Qt.CheckState.Checked else self.groups.drop
        change(self._name(), [item.data(ROLE_WORD)])

    def _ask(self, title: str, text: str = "") -> str:
        name, ok = QInputDialog.getText(self, _plain(title), t("Grup adı"), text=text)
        return name.strip() if ok else ""

    def _new(self) -> None:
        name = self._ask(t("Yeni grup"))
        if name:
            if self.groups.get(name) is None:
                self.groups.set(name, [])
            self._fill(name)

    def _rename(self) -> None:
        old = self._name()
        new = self._ask(t("Yeniden adlandır…"), old)
        if new and self.groups.rename(old, new):
            self._fill(new)

    def _delete(self) -> None:
        self.groups.delete(self._name())
        self._fill()


# ================================================================ convert, merge

_FORMAT_NAMES = {"stardict": "StarDict (.ifo)", "dsl": "Lingvo DSL (.dsl)", "tsv": "TSV (.tsv)", "csv": "CSV (.csv)",
                 "json": "JSON (.json)", "html": "HTML (.html)", "txt": "TXT (.txt)"}


def file_name(name: str) -> str:
    """A dictionary's name as a file name on every system."""
    s = re.sub(r'[\\/:*?"<>|\x00-\x1f]+', " ", name)
    return " ".join(s.split()).strip(". ")[:80] or "dictz"


class ConvertDialog(QDialog):
    """One dictionary → another format; several → one."""

    added = Signal(str, object)  # path, Book

    def __init__(self, qm, names: list[str] | None = None, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm = qm
        self._task: Task | None = None
        self.setWindowTitle(_plain(t("Dönüştür veya birleştir…")))
        self.resize(560, 560)
        lay = QVBoxLayout(self)
        lay.setSpacing(10)
        self.dicts = QListWidget()
        self.dicts.setIconSize(QSize(18, 18))
        for n in qm.loaded_names():
            self._item(qm.title(n), n, bool(names and n in names), dicticons.qicon(n))
        self.dicts.itemChanged.connect(lambda _i: self._changed())
        lay.addWidget(self.dicts, 1)
        lists = QPushButton(icon("open"), t("Kelime listesi aç…"))
        lists.setToolTip(".tsv  .csv  .json  .txt")
        lists.clicked.connect(self._open_list)
        lay.addWidget(lists, 0, Qt.AlignmentFlag.AlignLeft)
        form = QFormLayout()
        self.fmt = QComboBox()
        for f in convert.FORMATS:
            self.fmt.addItem(_FORMAT_NAMES[f], f)
        self.fmt.currentIndexChanged.connect(lambda _i: self._changed())
        self.name = QLineEdit()
        form.addRow(t("Biçim"), self.fmt)
        form.addRow(t("Ad"), self.name)
        lay.addLayout(form)
        self.reverse = QCheckBox(t("Ters çevir (anlamlar başlık kelimesi olur)"))
        self.media = QCheckBox(t("Resim ve sesleri de kopyala"))
        self.media.setChecked(True)
        self.add = QCheckBox(t("Bitince sözlüklerime ekle"))
        for w in (self.reverse, self.media, self.add):
            lay.addWidget(w)
        foot = QHBoxLayout()
        self.status = QLabel("")
        self.status.setObjectName("hint")
        self.status.setWordWrap(True)
        self.go = QPushButton(t("Dönüştür"))
        self.go.setDefault(True)
        self.go.clicked.connect(self._convert)
        close = QPushButton(t("Kapat"))
        close.clicked.connect(self.reject)
        foot.addWidget(self.status, 1)
        foot.addWidget(self.go)
        foot.addWidget(close)
        lay.addLayout(foot)
        self._changed()

    def _item(self, text: str, data: str, on: bool, ic=None) -> QListWidgetItem:
        it = QListWidgetItem(text)
        if ic is not None:
            it.setIcon(ic)
        it.setData(ROLE_WORD, data)
        it.setFlags(Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsUserCheckable)
        it.setCheckState(Qt.CheckState.Checked if on else Qt.CheckState.Unchecked)
        self.dicts.addItem(it)
        return it

    def _chosen(self) -> list[QListWidgetItem]:
        items = [self.dicts.item(i) for i in range(self.dicts.count())]
        return [i for i in items if i.checkState() == Qt.CheckState.Checked]

    def _changed(self) -> None:
        chosen = self._chosen()
        fmt = self.fmt.currentData()
        self.go.setEnabled(bool(chosen) and self._task is None)
        self.media.setEnabled(fmt in ("stardict", "dsl", "html"))
        self.add.setEnabled(fmt in ("stardict", "dsl"))
        self.name.setPlaceholderText(" + ".join(i.text() for i in chosen))
        self.status.setText("" if chosen else t("En az bir sözlük seçin."))

    def _open_list(self) -> None:
        files, _ = QFileDialog.getOpenFileNames(self, _plain(t("Kelime listesi aç…")), "",
                                                "TSV, CSV, JSON, TXT (*.tsv *.csv *.json *.txt)")
        for f in files:
            self._item(Path(f).name, f, True, icon("open"))
        if files:
            self.dicts.scrollToBottom()
            self._changed()

    def _convert(self) -> None:
        fmt = self.fmt.currentData()
        chosen = self._chosen()
        name = self.name.text().strip() or " + ".join(i.text() for i in chosen)
        ext = convert._EXT.get(fmt, f".{fmt}")
        target, _ = QFileDialog.getSaveFileName(self, self.windowTitle(), str(Path.home() / (file_name(name) + ext)),
                                                f"{_FORMAT_NAMES[fmt]} (*{ext})")
        if not target:
            return
        dicts = self.qm.dictionaries
        sources = [(i.data(ROLE_WORD), dicts.get(i.data(ROLE_WORD))) for i in chosen]
        media = {n: self.qm.media(n) for n, d in sources if d is not None}
        rev, with_media = self.reverse.isChecked(), self.media.isChecked()

        def work(_task: Task):
            books = []
            for key, d in sources:
                if d is not None:
                    m = media.get(key)
                    books.append(convert.from_dictionary(d, m.read if m is not None else None))
                else:
                    p = Path(key)
                    books.append(convert.read_list(p.read_bytes().decode("utf-8", "replace"), p.suffix[1:].lower(),
                                                   p.stem))
            book = convert.merge(books, name)
            if rev:
                book = convert.reverse(book, name)
            path, _n = convert.write(book, target, fmt, with_media)
            return path, book

        self.status.setText(t("Çalışıyor…"))
        self._task = Task(work, self)
        self._task.ended.connect(self._done)
        self.go.setEnabled(False)
        self._task.start()

    def _done(self, result, error: str) -> None:
        self._task = None
        self._changed()
        if result is None:
            self.status.setText(t("Olmadı:") + " " + error)
            return
        path, book = result
        self.status.setText(t("Yazıldı: {path} — {n} madde", path=str(path), n=len(book.entries)))
        if self.add.isEnabled() and self.add.isChecked():
            self.added.emit(str(path), book)

    def reject(self) -> None:
        if self._task is None:
            super().reject()


# ================================================================ your own dictionary

class OwnDictionaryDialog(QDialog):
    """A table of words and meanings, kept as ``my-dictionaries/<name>.tsv`` in
    the data folder and written as a StarDict next to it."""

    saved = Signal(str, object)  # path of the .ifo, Book

    def __init__(self, data_dir: Path, parent: QWidget | None = None):
        super().__init__(parent)
        self.folder = Path(data_dir) / "my-dictionaries"
        self.setWindowTitle(_plain(t("Kendi sözlüğünü yap…")))
        self.resize(680, 560)
        lay = QVBoxLayout(self)
        lay.setSpacing(10)
        hint = QLabel(t("Kelimeyi ve anlamını yazın; kaydedince sözlüklerinize eklenir."))
        hint.setObjectName("hint")
        hint.setWordWrap(True)
        lay.addWidget(hint)
        top = QHBoxLayout()
        self.name = QComboBox()
        self.name.setEditable(True)
        self.name.addItems(sorted((p.stem for p in self.folder.glob("*.tsv")), key=str.lower))
        self.name.setCurrentText("")
        self.name.lineEdit().setPlaceholderText(t("Sözlük"))
        self.name.activated.connect(lambda _i: self._load())
        self.src, self.dst = QComboBox(), QComboBox()
        for c in (self.src, self.dst):
            c.addItem("—", "")
            for code in sorted(dictident._LANGS):  # noqa: SLF001 — the codes the badges know
                c.addItem(code, code)
        top.addWidget(QLabel(t("Ad")))
        top.addWidget(self.name, 1)
        top.addWidget(QLabel(t("Kimden")))
        top.addWidget(self.src)
        top.addWidget(QLabel(t("Kime")))
        top.addWidget(self.dst)
        lay.addLayout(top)
        self.table = QTableWidget(0, 2)
        self.table.setHorizontalHeaderLabels([t("Kelime"), t("Anlam")])
        self.table.verticalHeader().hide()
        self.table.verticalHeader().setDefaultSectionSize(30)
        self.table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        self.table.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        self.table.setColumnWidth(0, 220)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.itemChanged.connect(lambda _i: self._keep_empty_row())
        lay.addWidget(self.table, 1)
        foot = QHBoxLayout()
        paste = QPushButton(icon("copy"), t("Panodan yapıştır"))
        paste.clicked.connect(self._paste)
        media = QPushButton(icon("image"), t("Resim ya da ses ekle…"))
        media.setToolTip(t("Seçili kelimenin anlamına eklenir"))
        media.clicked.connect(self._media)
        remove = QPushButton(icon("remove"), t("Sil"))
        remove.clicked.connect(self._remove)
        self.status = QLabel("")
        self.status.setObjectName("hint")
        self.save_b = QPushButton(t("Kaydet"))
        self.save_b.setAutoDefault(False)
        self.save_b.clicked.connect(self._save)
        close = QPushButton(t("Kapat"))
        close.setAutoDefault(False)
        close.clicked.connect(self.reject)
        for w in (paste, media, remove):
            w.setAutoDefault(False)
            foot.addWidget(w)
        foot.addWidget(self.status, 1)
        foot.addWidget(self.save_b)
        foot.addWidget(close)
        lay.addLayout(foot)
        self._keep_empty_row()

    def add_row(self, word: str, meaning: str) -> None:
        r = self.table.rowCount()
        self.table.blockSignals(True)
        self.table.insertRow(r)
        self.table.setItem(r, 0, QTableWidgetItem(word))
        self.table.setItem(r, 1, QTableWidgetItem(meaning))
        self.table.blockSignals(False)

    def rows(self) -> list[tuple[str, str]]:
        out = []
        for r in range(self.table.rowCount()):
            a, b = self.table.item(r, 0), self.table.item(r, 1)
            out.append((a.text().strip() if a else "", b.text().strip() if b else ""))
        return out

    def _keep_empty_row(self) -> None:
        rows = self.rows()
        if not rows or any(rows[-1]):
            self.add_row("", "")

    def _drop_empty_end(self) -> None:
        while self.table.rowCount() and not any(self.rows()[-1]):
            self.table.removeRow(self.table.rowCount() - 1)

    def _paste(self) -> None:
        text = QGuiApplication.clipboard().text()
        ext = "tsv" if "\t" in text else "csv"
        book = convert.read_list(text, ext, "")
        self._drop_empty_end()
        for w, d in convert._heads(book):
            self.add_row(w, d)
        self._keep_empty_row()
        self.table.scrollToBottom()

    def _media(self) -> None:
        r = self.table.currentRow()
        if r < 0:
            r = max(0, self.table.rowCount() - 2)
        kinds = " ".join(f"*.{e}" for e in convert.MEDIA_EXTS)
        path, _ = QFileDialog.getOpenFileName(self, _plain(t("Resim ya da ses ekle…")), "", f"{t('Resim ya da ses')} ({kinds})")
        if path:
            self.add_media(r, path)

    def add_media(self, row: int, path: str) -> None:
        try:
            tag = convert.take_media(path, self.folder)
        except OSError as e:
            self.status.setText(t("Kaydedilemedi") + f": {e}")
            return
        it = self.table.item(row, 1)
        text = it.text().rstrip() if it else ""
        self.table.setItem(row, 1, QTableWidgetItem(f"{text}<br>{tag}" if text else tag))

    def _remove(self) -> None:
        for r in sorted({i.row() for i in self.table.selectedIndexes()}, reverse=True):
            self.table.removeRow(r)
        self._keep_empty_row()

    def _load(self) -> None:
        p = self.folder / f"{self.name.currentText()}.tsv"
        if not p.is_file():
            return
        book = convert.read_list(p.read_text(encoding="utf-8"), "tsv", p.stem)
        self.table.setRowCount(0)
        for w, d in convert._heads(book):
            self.add_row(w, d)
        for c, code in ((self.src, book.source), (self.dst, book.target)):
            c.setCurrentIndex(max(0, c.findData(code.upper())))
        self._keep_empty_row()

    def _save(self) -> None:
        name = file_name(self.name.currentText()) if self.name.currentText().strip() else ""
        text = "".join(f"{convert._escape_tsv(w)}\t{convert._escape_tsv(d)}\n" for w, d in self.rows() if w and d)
        book = convert.read_list(text, "tsv", name)
        if not name:
            self.name.setFocus()
            return
        if not book.entries:
            return
        book.source, book.target = self.src.currentData(), self.dst.currentData()
        try:
            convert.write(book, self.folder / f"{name}.tsv", "tsv")
            path, _n = convert.write(book, self.folder / f"{name}.ifo", "stardict")
        except OSError as e:
            self.status.setText(t("Kaydedilemedi") + f": {e}")
            return
        self.status.setText(t("Yazıldı: {path} — {n} madde", path=name, n=len(book.entries)))
        self.saved.emit(str(path), book)


# ================================================================ problems

def problem_text(kind: str) -> str:
    return {"part": t("Eksik parça"), "moved": t("Dosyanın yeri değişmiş"), "missing": t("Dosya bulunamadı"),
            "damaged": t("Dizin bozulmuş"), "leftover": t("Kaldırılan sözlükten kalan dosya"),
            "database": t("Veritabanı bozulmuş"), "duplicate": t("Aynı sözlük iki kez")}.get(kind, kind)


class RepairDialog(QDialog):
    """Everything that is broken, and one button that puts it right."""

    data_fixed = Signal(list)  # names of dictionaries to open again
    restart_requested = Signal()
    switched = Signal()  # a dictionary was switched off

    def __init__(self, qm, prefs, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm, self.prefs = qm, prefs
        self.problems: list = []
        self._task: Task | None = None
        self.setWindowTitle(_plain(t("Sorunları bul ve onar…")))
        self.resize(640, 420)
        lay = QVBoxLayout(self)
        lay.setSpacing(10)
        self.list = QListWidget()
        self.list.setWordWrap(True)
        self.list.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        lay.addWidget(self.list, 1)
        self.log = QLabel("")
        self.log.setObjectName("hint")
        self.log.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.log.setWordWrap(True)
        lay.addWidget(self.log)
        foot = QHBoxLayout()
        again = QPushButton(icon("refresh"), t("Yenile"))
        again.clicked.connect(self.check)
        self.fix_b = QPushButton(t("Hepsini onar"))
        self.fix_b.setDefault(True)
        self.fix_b.clicked.connect(self.fix)
        close = QPushButton(t("Kapat"))
        close.clicked.connect(self.reject)
        foot.addWidget(again)
        foot.addStretch(1)
        foot.addWidget(self.fix_b)
        foot.addWidget(close)
        lay.addLayout(foot)
        self.check()

    def _run(self, fn, ended) -> None:
        if self._task is not None:
            return
        self.fix_b.setEnabled(False)
        self._task = Task(fn, self)
        self._task.line.connect(lambda ln: self.log.setText(ln[-300:]))

        def done(result, error: str) -> None:
            self._task = None
            ended(result, error)

        self._task.ended.connect(done)
        self._task.start()

    def check(self) -> None:
        self.log.setText(t("Çalışıyor…"))
        data = self.qm.data_dir
        rows = self.qm.index_store.list_dictionaries(enabled_only=False) if self.qm.index_store else []
        folders = [f for f in self.prefs["dictionaries.folders"] if str(f).strip()]

        def work(_t):
            parts = [repair.Problem("part", p.package.split(">")[0], p.use, "install", p.module)
                     for p in repair.missing_parts()]
            return parts + (repair.check_data(data, rows, folders) if data is not None else [])

        self._run(work, self._show)

    def _show(self, problems, error: str) -> None:
        self.problems = problems or []
        self.list.clear()
        self.log.setText(error)
        for p in self.problems:
            it = QListWidgetItem(icon("info"), f"{problem_text(p.kind)}: {p.name}\n{p.detail}")
            if p.kind == "part":
                it.setToolTip(p.detail)
            self.list.addItem(it)
        if not self.problems and not error:
            self.list.addItem(QListWidgetItem(icon("star-filled"), t("Sorun bulunamadı.")))
        self.fix_b.setEnabled(any(p.fix for p in self.problems))

    def fix(self) -> None:
        parts = [p for p in repair.PARTS if any(x.kind == "part" and x.target == p.module for x in self.problems)]
        names, done = [], 0
        for p in [p for p in self.problems if p.kind != "part" and p.fix]:
            if p.kind == "damaged" and p.name in self.qm.dictionaries:
                self.qm.dictionaries[p.name].close()  # Windows: an open store cannot be deleted
            if p.kind == "duplicate":
                self.qm.set_enabled(p.name, False)
                self.switched.emit()
                done += 1
                continue
            if repair.fix_data(p, self.qm.index_store):
                done += 1
                if p.kind in ("moved", "damaged"):
                    names.append(p.name)
        if names:
            self.data_fixed.emit(names)
        if not parts:
            self.log.setText(t("Onarıldı: {n}", n=done))
            QTimer.singleShot(400, self.check)
            return
        cmd = repair.install_command(parts)
        if cmd is None:  # an AppImage / portable copy: only a new download has them
            self.log.setText(t("Terminalde çalıştırın:") + " dictz update")
            return
        if cmd[0] == "sudo":
            self.log.setText(t("Terminalde çalıştırın:") + " " + " ".join(cmd))
            return
        self._run(lambda k: repair.install_parts(parts, k.line.emit), self._parts_done)

    def _parts_done(self, ok, error: str) -> None:
        if not ok:
            self.log.setText(t("Olmadı:") + " " + (error or self.log.text()))
            self.fix_b.setEnabled(True)
            return
        self.check()
        if QMessageBox.question(
                self, self.windowTitle(), t("Değişikliklerin uygulanması için dictz yeniden başlatılsın mı?"),
        ) == QMessageBox.StandardButton.Yes:
            self.restart_requested.emit()

    def reject(self) -> None:
        if self._task is None:
            super().reject()


class RepairStrip(QFrame):
    """A slim line above the articles when a part is missing: what, and Onar."""

    fix_requested = Signal()

    def __init__(self, names: str, parent: QWidget | None = None):
        super().__init__(parent)
        self.setObjectName("find_bar")
        row = QHBoxLayout(self)
        row.setContentsMargins(12, 6, 8, 6)
        row.addWidget(QLabel(t("Bazı parçalar eksik: {names}", names=names)), 1)
        fix = QPushButton(t("Onar"))
        fix.clicked.connect(self.fix_requested)
        row.addWidget(fix)
        close = QToolButton()
        close.setText("✕")
        close.setToolTip(t("Kapat"))
        close.clicked.connect(self.hide)
        row.addWidget(close)


class NoticeStrip(QFrame):
    """A slim line above the articles with a message and its buttons (0.4.4)."""

    def __init__(self, text: str, parent: QWidget | None = None):
        super().__init__(parent)
        self.setObjectName("find_bar")
        self._row = QHBoxLayout(self)
        self._row.setContentsMargins(12, 6, 8, 6)
        self.label = QLabel(text)
        self.label.setWordWrap(True)
        self._row.addWidget(self.label, 1)
        close = QToolButton()
        close.setText("✕")
        close.setToolTip(t("Kapat"))
        close.clicked.connect(self.hide)
        self._row.addWidget(close)

    def add(self, text: str, slot: Callable[[], object]) -> QPushButton:
        b = QPushButton(text)
        b.clicked.connect(lambda: slot())
        self._row.insertWidget(self._row.count() - 1, b)
        return b


# ================================================================ the main window's part

class ToolsMixin:
    """Menus and slots of the tools for ``MainWindow``."""

    def _init_groups(self) -> None:
        from ..core.groups import Groups

        self.groups = Groups(self.query_manager.data_dir)
        self.query_manager.set_group(self.groups.ids(self.groups.active) if self.groups.active else None)

    def _set_group(self, name: str) -> None:
        self.groups.set_active(name)
        self._groups_changed()

    def _group_key(self, i: int) -> None:
        """Alt+0 … Alt+9."""
        names = ["", *self.groups.names()]
        if i < len(names):
            self._set_group(names[i])
            self.statusBar().showMessage(names[i] or t("Tüm sözlükler"), 2500)

    def _popup_group(self, name: str) -> None:
        self._set_group(name)
        if self.scan_popup is not None and self.scan_popup.word:
            self.popup_lookup(self.scan_popup.word)

    def _groups_changed(self) -> None:
        self._use_group()
        self._rerun_current()

    def _use_group(self) -> None:
        g = self.groups
        self.query_manager.set_group(g.ids(g.active) if g.active else None)
        self.tabs.group_now = g.active
        self.group_button.refresh()
        self._refresh_dictionary_bar()

    def _tab_group(self, _index: int = 0) -> None:
        """Another tab: the group it was searched in is the active one again."""
        v = self.tabs.current_view()
        g = self.groups
        if v is not None and v.word and v.group != g.active and (not v.group or g.get(v.group) is not None):
            g.set_active(v.group)
            self._use_group()

    def _edit_groups(self) -> None:
        GroupsDialog(self.groups, self.query_manager, self).exec()
        self._groups_changed()

    def _article_search(self, text: str | None = None) -> None:
        w = getattr(self, "_article_window", None)
        if w is None:
            w = self._article_window = ArticleSearchWindow(self.query_manager, self.prefs, self)
            w.word_chosen.connect(lambda word, d: self._open_found(word, d))
        w.open_with(text if text is not None else self.search_box.text())

    def _open_found(self, word: str, dictionary: str) -> None:
        self._open_word(word)
        self._jump_to_dictionary(dictionary)

    def _convert_dialog(self, names: list[str] | None = None) -> None:
        if not isinstance(names, list):
            names = None
        dlg = ConvertDialog(self.query_manager, names, self)
        dlg.added.connect(self._add_made)
        dlg.exec()

    def _own_dictionary(self) -> None:
        if self.query_manager.data_dir is None:
            return
        dlg = OwnDictionaryDialog(self.query_manager.data_dir, self)
        dlg.saved.connect(self._add_made)
        dlg.exec()

    def _add_made(self, path: str, book) -> None:
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            convert.add_to(self.query_manager, book, path)
        except Exception as e:  # noqa: BLE001 — shown to the user
            QMessageBox.warning(self, "dictz", t("Yüklenemedi") + f": {e}")
        finally:
            QApplication.restoreOverrideCursor()
        dicticons.clear_cache()
        self._refresh_dictionaries()
        self._refresh_dictionary_bar()
        self._rerun_current()

    def _card_text(self, word: str) -> str:
        """The back of a favourite's card: your note, then the articles as text."""
        note = self.history.get_note(word)
        entries = self._search_with_fallback(word)[0][:4]
        parts = [f"{self.query_manager.title(e.dictionary_id)}\n{without_files(to_text(e.definition)).strip()}" for e in entries]
        return "\n\n".join([note] * bool(note) + parts)[:6000]

    def _study_words(self, words: list[str]) -> list[list[dict]]:
        """Every article of words to be taught; nothing goes to the history."""
        from ..core.convert import as_html

        qm = self.query_manager
        return [[{"title": qm.title(e.dictionary_id), "headword": e.headword, "html": as_html(e.definition),
                  "pair": qm.langs(e.dictionary_id)} for e in qm.search(w, max_articles=12)] for w in words]

    def _study_lookup(self, word: str) -> None:
        self._open_word(word)
        self.raise_()
        self.activateWindow()

    def _serim(self) -> None:
        """The flame in the toolbar: the page of the days in a row."""
        self._learn()
        self._learn_window.show_row()

    def _learn(self) -> None:
        """Words and the picture course (``ui/learn_window.py``)."""
        from ..core import voices
        from .learn_window import LearnWindow

        w = getattr(self, "_learn_window", None)
        if w is None:
            def can_hear(lang: str) -> bool:
                if not (self.prefs["voice.enabled"] and voices.available()):
                    return False
                key = voices.chosen(self.prefs["voice.voices"], lang)
                return bool(key) and key != "off" and voices.installed(key, voices.folder(self.prefs))

            w = self._learn_window = LearnWindow(
                self.query_manager.data_dir, lambda lang, word: self._reader().say(lang, word, self._learn_window),
                can_hear, self, words=lambda: self.history.favorites(100_000), article=self._card_text,
                looked=lambda: self.history.history_items(300), changed=self._refresh_streak,
                study_words=self._study_words, lookup=self._study_lookup)
        w.today_again()
        w.show()
        w.raise_()
        w.activateWindow()

    def _refresh_streak(self) -> None:
        """The flame in the toolbar: the days in a row, grey until today counts."""
        from datetime import date

        from ..core.course import Progress
        from ..core.streak import flame
        from .learn_window import streak_icon

        w = getattr(self, "_learn_window", None)
        p = w.progress if w is not None else Progress(self.query_manager.data_dir)
        today = date.today().toordinal()
        n, done = p.row.now(today), p.row.done(today)
        self.streak_button.setText(str(n))
        self.streak_button.setIcon(streak_icon(done, flame(n)))
        self.streak_button.setToolTip((t("{n} günlük seri", n=n) if n else t("Serine bugün başla")) + "\n"
                                      + (t("Bugün tamam!") if done else t("Bugünün dersi")))

    def _repair_dialog(self) -> None:
        dlg = RepairDialog(self.query_manager, self.prefs, self)
        dlg.data_fixed.connect(self._reopen_fixed)
        dlg.switched.connect(lambda: (self._refresh_dictionaries(), self._rerun_current()))

        def restart() -> None:
            self._restart_requested = True
            dlg.accept()
            self.quit_app()

        dlg.restart_requested.connect(restart)
        dlg.exec()

    def _reopen_fixed(self, names: list[str]) -> None:
        store = self.query_manager.index_store
        work = [(n, r["path"], bool(r["enabled"])) for n in names if (r := store.get_dictionary(n)) is not None]
        self._queue_work(rebuild=work)
        self.groups.reload()
        self._groups_changed()
