"""Windows of 0.4.4: the words of a dictionary, a problem report, and the
first run ("which languages?"). The work is in ``core.report``,
``center.model.starter`` and ``core.query_manager``; the Rust edition has the
same windows (``dictz-rs/src/gui/app/more.rs``).
"""
from __future__ import annotations

from datetime import date
from pathlib import Path

from PySide6.QtCore import QSize, QStringListModel, Qt, QTimer, QUrl, Signal
from PySide6.QtGui import QDesktopServices, QGuiApplication, QIcon
from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFileDialog,
    QGridLayout,
    QHBoxLayout,
    QHeaderView,
    QInputDialog,
    QLabel,
    QLineEdit,
    QListView,
    QListWidget,
    QListWidgetItem,
    QMenu,
    QPlainTextEdit,
    QPushButton,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..core import course, i18n, matching, report, stats
from ..core.i18n import t
from . import dicticons

FLAGS = Path(__file__).resolve().parent.parent / "resources" / "flags"
ROLE = Qt.ItemDataRole.UserRole


def wrapped(text: str, name: str = "") -> QLabel:
    w = QLabel(text)
    w.setWordWrap(True)
    if name:
        w.setObjectName(name)
    return w


def filter_words(words: list[str], pattern: str) -> list[str]:
    """``word`` = contains, ``*`` ``?`` = wildcard, ``/x/`` = regular expression."""
    pat = pattern.strip()
    rx = matching.regex_of(pat)
    if rx is not None:
        return matching.regex_matches(rx, words, len(words))
    low = pat.lower()
    if matching.has_wildcard(pat):
        return [w for w in words if matching.wildcard_match(low, w.lower())]
    return [w for w in words if low in w.lower()] if low else words


# ================================================================ the words of a dictionary

class HeadwordsWindow(QDialog):
    """Every headword of one dictionary (or of all that are on)."""

    word_chosen = Signal(str, str)

    def __init__(self, qm, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm = qm
        self.setWindowTitle(t("Kelime listesi"))
        self.resize(440, 620)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(14, 14, 14, 12)
        lay.setSpacing(8)
        self.dicts = QComboBox()
        self.dicts.setIconSize(QSize(16, 16))
        self.dicts.activated.connect(lambda _i: self._load())
        lay.addWidget(self.dicts)
        self.box = QLineEdit()
        self.box.setPlaceholderText(t("Süz: kelime, app*, /^un.*ly$/"))
        self.box.setClearButtonEnabled(True)
        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.timeout.connect(self._filter)
        self.box.textChanged.connect(lambda _t: self._timer.start(180))
        lay.addWidget(self.box)
        self.model = QStringListModel(self)
        self.list = QListView()
        self.list.setModel(self.model)
        self.list.setUniformItemSizes(True)
        self.list.setEditTriggers(QListView.EditTrigger.NoEditTriggers)
        self.list.activated.connect(self._choose)
        self.list.clicked.connect(self._choose)
        lay.addWidget(self.list, 1)
        foot = QHBoxLayout()
        self.count = QLabel("")
        self.count.setObjectName("hint")
        save = QPushButton(t("Dışa aktar…"))
        save.clicked.connect(self._export)
        foot.addWidget(self.count, 1)
        foot.addWidget(save)
        lay.addLayout(foot)
        self.words: list[str] = []

    def open_with(self, name: str = "") -> None:
        self.dicts.clear()
        self.dicts.addItem(t("Tüm sözlükler"), "")
        for n, _d in self.qm.enabled_snapshot():
            self.dicts.addItem(dicticons.qicon(n), self.qm.title(n), n)
        if name and self.dicts.findData(name) < 0:  # switched off: its words can be read too
            self.dicts.addItem(dicticons.qicon(name), self.qm.title(name), name)
        self.dicts.setCurrentIndex(max(0, self.dicts.findData(name)))
        self._load()
        self.show()
        self.raise_()
        self.activateWindow()

    def _load(self) -> None:
        name = self.dicts.currentData()
        QGuiApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            d = self.qm.dictionaries.get(name) if name else None
            self.words = self.qm.all_headwords() if not name else list(d.headwords()) if d is not None else []
        finally:
            QGuiApplication.restoreOverrideCursor()
        self._filter()

    def _filter(self) -> None:
        some = filter_words(self.words, self.box.text())
        self.model.setStringList(some)
        self.count.setText(t("{n} kelime", n=f"{len(some):,}"))

    def _choose(self, index) -> None:
        self.word_chosen.emit(index.data(), self.dicts.currentData() or "")

    def _export(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, t("Dışa aktar…"), "dictz-words.txt", "Text (*.txt)")
        if path:
            Path(path).write_text("".join(w + "\n" for w in self.model.stringList()), encoding="utf-8")


# ================================================================ problem report

class ReportDialog(QDialog):
    def __init__(self, rows: list[dict], problems: list, language: str, parent: QWidget | None = None):
        super().__init__(parent)
        self.setWindowTitle(t("Sorun bildir"))
        self.resize(560, 520)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 16, 16, 14)
        lay.setSpacing(8)
        lay.addWidget(wrapped(t("Ne oldu? Ne olmasını bekliyordun?")))
        self.what = QPlainTextEdit()
        lay.addWidget(self.what, 2)
        lay.addWidget(wrapped(t("Bu bilgiler de eklenir. Aradığın kelimeler, dosya yolları ve sözlük adları içinde yok."), "hint"))
        edition, system, extra = report.here()
        self.info = QPlainTextEdit(report.build(edition, system, language, rows, problems, extra))
        lay.addWidget(self.info, 1)
        row = QHBoxLayout()
        row.addStretch(1)
        copy = QPushButton(t("Kopyala"))
        copy.clicked.connect(lambda: QGuiApplication.clipboard().setText(self.text()))
        go = QPushButton(t("GitHub'da aç"))
        go.setDefault(True)
        go.clicked.connect(self._open)
        row.addWidget(copy)
        row.addWidget(go)
        lay.addLayout(row)

    def text(self) -> str:
        return f"{self.what.toPlainText().strip()}\n\n---\n{self.info.toPlainText()}"

    def _open(self) -> None:
        first = self.what.toPlainText().strip().split("\n")[0][:80]
        QDesktopServices.openUrl(QUrl.fromEncoded(report.issue_url(first, self.text()).encode()))
        self.accept()


# ================================================================ first run

class TourDialog(QDialog):
    """Which languages? → the dictionaries for them, ticked → installed."""

    def __init__(self, center, parent: QWidget | None = None):
        super().__init__(parent)
        self.center = center
        self.setWindowTitle(t("dictz'e hoş geldin"))
        self.resize(640, 560)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(22, 20, 22, 18)
        self.pages = QStackedWidget()
        lay.addWidget(self.pages)
        self.pages.addWidget(self._languages())
        self.pages.addWidget(self._choose())
        self._waiting = False
        center.bridge.refresh_done.connect(self._read)

    @staticmethod
    def _title(text: str) -> QLabel:
        w = wrapped(text)
        w.setStyleSheet("font-size: 17pt; font-weight: 700; background: transparent;")
        return w

    def _languages(self) -> QWidget:
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(10)
        col.addWidget(self._title(t("Hangi dillerde kelime arayacaksın?")))
        grid = QGridLayout()
        grid.setHorizontalSpacing(8)
        grid.setVerticalSpacing(6)
        own = i18n.current()
        self.chips: dict[str, QPushButton] = {}
        langs = [x for x in course.load().langs if x[0] != own]
        for i, (code, name) in enumerate(langs):
            b = QPushButton(QIcon(str(FLAGS / f"{code}.png")), name)
            b.setObjectName("chip")
            b.setIconSize(QSize(22, 16))
            b.setCheckable(True)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            b.toggled.connect(lambda _on: self.next.setEnabled(any(c.isChecked() for c in self.chips.values())))
            self.chips[code] = b
            grid.addWidget(b, i // 4, i % 4)
        col.addLayout(grid)
        row = QHBoxLayout()
        row.addWidget(QLabel(t("Açıklamalar hangi dilde olsun?")))
        self.own = QComboBox()
        self.own.setIconSize(QSize(22, 16))
        for code, name in course.load().langs:
            self.own.addItem(QIcon(str(FLAGS / f"{code}.png")), name, code)
        self.own.setCurrentIndex(max(0, self.own.findData(own)))
        row.addWidget(self.own)
        row.addStretch(1)
        col.addSpacing(6)
        col.addLayout(row)
        col.addStretch(1)
        foot = QHBoxLayout()
        later = QPushButton(t("Daha sonra"))
        later.clicked.connect(self.reject)
        self.next = QPushButton(t("Sözlükleri göster"))
        self.next.setDefault(True)
        self.next.setEnabled(False)
        self.next.clicked.connect(self._ask)
        foot.addWidget(later)
        foot.addStretch(1)
        foot.addWidget(self.next)
        col.addLayout(foot)
        return w

    def _choose(self) -> QWidget:
        w = QWidget()
        col = QVBoxLayout(w)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(10)
        col.addWidget(self._title(t("Bunlarla başla")))
        self.note = wrapped("", "hint")
        col.addWidget(self.note)
        self.list = QListWidget()
        self.list.itemChanged.connect(lambda _it: self._sum())
        col.addWidget(self.list, 1)
        foot = QHBoxLayout()
        back = QPushButton(t("Geri"))
        back.clicked.connect(lambda: self.pages.setCurrentIndex(0))
        self.go = QPushButton(t("Kur"))
        self.go.clicked.connect(self._install)
        foot.addWidget(back)
        foot.addStretch(1)
        foot.addWidget(self.go)
        col.addLayout(foot)
        return w

    def _ask(self) -> None:
        self.pages.setCurrentIndex(1)
        self.list.clear()
        self.go.setEnabled(False)
        if self.center.catalog.entries():
            self._fill()
            return
        self.note.setText(t("Sözlük listesi okunuyor…"))
        self._waiting = True
        self.center.refresh(None, force=True)
        if not self.center._refreshing:  # center.online is off
            self._read()

    def _read(self) -> None:
        if self._waiting:
            self._waiting = False
            self._fill()

    def _fill(self) -> None:
        from ..center.model import human_size, pair_text, starter

        langs = [c for c, b in self.chips.items() if b.isChecked()]
        have = self.center.installer.installed()
        some = [e for e in starter(self.center.catalog.entries(), langs, self.own.currentData()) if e["id"] not in have]
        self.list.blockSignals(True)
        for e in some:
            it = QListWidgetItem(f"{e['name']}\n{pair_text(e)}  ·  {human_size(e['size'])}  ·  {e['license'] or '?'}")
            it.setFlags(it.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            it.setCheckState(Qt.CheckState.Checked)
            it.setData(ROLE, e)
            self.list.addItem(it)
        self.list.blockSignals(False)
        if not some:
            self.note.setText(t("Bu diller için liste okunamadı ya da sözlük bulunamadı. Sözlükler → Katalog'da daha fazlası var."))
        self._sum()

    def _chosen(self) -> list[dict]:
        return [self.list.item(i).data(ROLE) for i in range(self.list.count())
                if self.list.item(i).checkState() == Qt.CheckState.Checked]

    def _sum(self) -> None:
        from ..center.model import human_size

        some = self._chosen()
        self.go.setEnabled(bool(some))
        if self.list.count():
            self.note.setText(t("{n} sözlük, {size}. İnternetsiz çalışır; istediğin zaman kaldırabilirsin.",
                                n=len(some), size=human_size(sum(e["size"] for e in some))))

    def _install(self) -> None:
        for e in self._chosen():
            self.center.queue.add(e)
        self.accept()


# ================================================================ the main window's part

class StatsWindow(QDialog):
    """What the dictionaries hold and the room they take (``core.stats``)."""

    def __init__(self, qm, parent: QWidget | None = None):
        super().__init__(parent)
        self.qm = qm
        self.setWindowTitle(t("İstatistikler…").rstrip("…"))
        self.resize(820, 560)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 14, 16, 12)
        lay.setSpacing(8)
        self.head = QLabel()
        self.head.setTextFormat(Qt.TextFormat.RichText)
        self.lines = wrapped("", "hint")
        lay.addWidget(self.head)
        lay.addWidget(self.lines)
        cols = [t("Ad"), t("Biçim"), t("Diller"), t("Kelime"), t("Dosyaları"), t("dictz verisi")]
        self.table = QTableWidget(0, len(cols))
        self.table.setHorizontalHeaderLabels(cols)
        self.table.verticalHeader().hide()
        self.table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QTableWidget.SelectionBehavior.SelectRows)
        self.table.setAlternatingRowColors(True)
        self.table.setShowGrid(False)
        hh = self.table.horizontalHeader()
        hh.setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        lay.addWidget(self.table, 1)
        foot = QHBoxLayout()
        compact = QPushButton(t("Boş yerleri diske geri ver"))
        compact.setToolTip(t("Silinen sözlüklerden kalan boş yeri dictz'in veritabanlarından çıkarır; hiçbir şey silinmez."))
        compact.setAutoDefault(False)
        compact.clicked.connect(self._compact)
        self.status = QLabel("")
        self.status.setObjectName("hint")
        foot.addWidget(compact)
        foot.addWidget(self.status, 1)
        lay.addLayout(foot)
        self.load()

    def load(self) -> None:
        store = self.qm.index_store
        st = stats.build(self.qm.data_dir, store) if store is not None else {"dictionaries": [], "databases": 0}
        rows = sorted(st["dictionaries"], key=lambda d: (-d["words"], d["name"]))
        disk = sum(d["files"] + d["data"] for d in rows) + st["databases"]
        self.head.setText("&nbsp;&nbsp;&nbsp;&nbsp;".join(
            f'<span style="font-size:22px;font-weight:600">{n}</span>&nbsp; {what}' for n, what in (
                (len(rows), t("sözlük")), (f"{sum(d['words'] for d in rows):,}", t("kelime")),
                (stats.human(disk), t("diskte")))))
        self.lines.setText("\n".join("   ·   ".join(f"{k or '—'} {n}" for k, n, _w in stats.totals(st, key)[:8])
                                     for key in ("format", "pair")))
        self.table.setSortingEnabled(False)
        self.table.setRowCount(len(rows))
        right = Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter
        for i, d in enumerate(rows):
            for c, (text, key) in enumerate(((self.qm.title(d["name"]), None), (d["format"], None), (d["pair"], None),
                                             (f"{d['words']:,}", d["words"]), (stats.human(d["files"]), d["files"]),
                                             (stats.human(d["data"]), d["data"]))):
                it = _Cell(text, key)
                if key is not None:
                    it.setTextAlignment(right)
                if not d["on"]:
                    it.setForeground(self.palette().placeholderText())
                self.table.setItem(i, c, it)
            self.table.item(i, 0).setIcon(dicticons.qicon(d["name"]))
        self.table.setSortingEnabled(True)
        self.table.horizontalHeader().setSortIndicator(3, Qt.SortOrder.DescendingOrder)

    def _compact(self) -> None:
        QGuiApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            freed, _busy = stats.compact(self.qm.data_dir)
        finally:
            QGuiApplication.restoreOverrideCursor()
        self.status.setText(t("{size} boşaltıldı", size=stats.human(freed)))
        self.load()


class _Cell(QTableWidgetItem):
    """Sorted by a number, not by its text."""

    def __init__(self, text: str, key: int | None):
        super().__init__(text)
        self.key = key

    def __lt__(self, other) -> bool:
        a, b = self.key, getattr(other, "key", None)
        return a < b if a is not None and b is not None else self.text().lower() < other.text().lower()


class MoreMixin:
    """Menus and slots for ``MainWindow``."""

    def _headwords(self, name: str = "") -> None:
        w = getattr(self, "_words_window", None)
        if w is None:
            w = self._words_window = HeadwordsWindow(self.query_manager, self)
            w.word_chosen.connect(lambda word, d: self._open_found(word, d) if d else self._open_word(word))
        w.open_with(name if isinstance(name, str) else "")

    def _stats(self) -> None:
        StatsWindow(self.query_manager, self).exec()

    def _report_dialog(self) -> None:
        from ..core import repair

        store = self.query_manager.index_store
        rows = store.list_dictionaries() if store is not None else []
        problems = [repair.Problem("part", p.package, p.use) for p in repair.missing_parts()]
        ReportDialog(rows, problems, i18n.current(), self).exec()

    def _tour(self) -> None:
        center = self._ensure_center()
        if center is None:
            return
        self.prefs.set("state.toured", True, save=True)
        if TourDialog(center, self).exec() == QDialog.DialogCode.Accepted:
            from .dictionary_center import TAB_DOWNLOADS

            self.open_center(TAB_DOWNLOADS)

    def _first_run(self) -> None:
        """No dictionary at the very first start: ask for the languages."""
        if not self.prefs["state.toured"] and not self.query_manager.loaded_names() and self.isVisible():
            self._tour()

    # ------------------------------------------------------------ a word found where it is not searched
    def _not_found_extra(self, word: str) -> list[tuple[str, str, bool]]:
        qm = self.query_manager
        return [(n, qm.title(n), qm.is_enabled(n)) for n in qm.hidden_in(word)[:12]]

    def _use_hidden(self, name: str) -> None:
        """Search in this dictionary too: switch it on, else leave the group or the filter."""
        qm = self.query_manager
        if not qm.is_enabled(name):
            self._set_dictionary_enabled(name, True)
        if not qm.passes_filter(name):
            self._set_pair_filter("", "", False)
        if not qm.in_group(name):
            self._set_group("")
        self._rerun_current()

    # ------------------------------------------------------------ the word of the day
    def _word_of_day(self) -> tuple[str, str, str] | None:
        """(word, the first lines of its article, dictionary) — kept for the day."""
        today = date.today().toordinal()
        names = tuple(n for n, _d in self.query_manager.enabled_snapshot())
        if getattr(self, "_day", (None,))[0] != (today, names):
            from ..core.htmltext import to_text, without_files

            e = self.query_manager.word_of_day(today) if self._loading_done and names else None
            text = " ".join(without_files(to_text(e.definition)).split()) if e else ""
            if text.lower().startswith(e.headword.lower() if e else "\0"):
                text = text[len(e.headword):].lstrip(" .,:;—-")
            cut = text[:160].rsplit(" ", 1)[0] + "…" if len(text) > 160 else text
            self._day = ((today, names), (e.headword, cut, self.query_manager.title(e.dictionary_id)) if e else None)
        return self._day[1]

    # ------------------------------------------------------------ folders of the favourites
    def _favorite_menu(self, word: str, at) -> None:
        h = self.history
        menu = QMenu(self)
        menu.addAction(t("Aç")).triggered.connect(lambda: self._open_word(word))
        sub = menu.addMenu(t("Klasöre taşı"))
        now = h.folder_of(word)
        for name in ["", *[f for f, _n in h.folders()]]:
            a = sub.addAction((name or t("Klasörsüz")).replace("&", "&&"))
            a.setCheckable(True)
            a.setChecked(name == now)
            a.triggered.connect(lambda _c=False, name=name: self._move_favorite(word, name))
        sub.addSeparator()
        sub.addAction(t("Yeni klasör…")).triggered.connect(lambda: self._new_folder(word))
        menu.addAction(t("Listeden kaldır")).triggered.connect(lambda: self._remove_favorite(word))
        menu.exec(at)

    def _move_favorite(self, word: str, folder: str) -> None:
        self.history.set_folder(word, folder)
        self._refresh_favorites_pane()

    def _new_folder(self, word: str) -> None:
        name, ok = QInputDialog.getText(self, t("Yeni klasör…").rstrip("…"), t("Klasörün adı"))
        if ok and name.strip():
            self._move_favorite(word, name)

    def _rename_folder(self, folder: str) -> None:
        name, ok = QInputDialog.getText(self, t("Klasörü yeniden adlandır"),
                                        t("Klasörün adı (boş = klasör silinir, kelimeler kalır)"), text=folder)
        if ok:
            self.history.rename_folder(folder, name)
            self.sidebar.favorite_folder = " ".join(name.split())
            self._refresh_favorites_pane()

