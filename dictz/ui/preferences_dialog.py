"""Preferences — every setting of ``dictz.storage.settings.SCHEMA``, grouped in
pages, searchable, with per-setting and per-page reset, plus Dictionary
folders, Shortcuts and Advanced pages."""
from __future__ import annotations

import contextlib
import json
from pathlib import Path

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor, QFont, QKeySequence
from PySide6.QtWidgets import (
    QCheckBox,
    QColorDialog,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QDoubleSpinBox,
    QFileDialog,
    QFontComboBox,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QSpinBox,
    QSplitter,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from ..core.i18n import t
from ..storage.settings import SCHEMA, SECTIONS, Preferences, Setting

FONT_KEYS = {"appearance.ui_font_family", "article.font_family", "article.font_arabic", "article.font_cjk",
             "article.font_cyrillic", "article.font_indic", "article.font_hebrew"}


class _ColorButton(QPushButton):
    changed = Signal()

    def __init__(self, value: str):
        super().__init__()
        self.value = value
        self.setFixedWidth(110)
        self.clicked.connect(self._pick)
        self._paint()

    def _paint(self) -> None:
        if not self.value:  # the theme's colour
            self.setText(t("Temanın rengi"))
            self.setStyleSheet("border-radius:6px; padding:4px;")
            return
        c = QColor(self.value)
        fg = "#000" if c.lightness() > 140 else "#fff"
        self.setText(self.value)
        self.setStyleSheet(f"background:{self.value}; color:{fg}; border-radius:6px; padding:4px;")

    def _pick(self) -> None:
        c = QColorDialog.getColor(QColor(self.value), self, t("Renk seçin"))
        if c.isValid():
            self.value = c.name()
            self._paint()
            self.changed.emit()

    def set_value(self, v: str) -> None:
        self.value = v
        self._paint()


# settings without their own row (``dictionaries.flat_folders`` is the
# "subfolders" box of the folder list)
HIDDEN_KEYS = {"dictionaries.flat_folders", "hotkeys.app_shortcuts", "voice.voices"}
# list settings that are folders (the others are edited as text, one item a line)
FOLDER_LISTS = {"morphology.folders", "sources.sound_dirs"}
# examples shown in the empty text lists
LIST_EXAMPLES = {
    "sources.wikipedia": "en\ntr\nVikisözlük | https://tr.wiktionary.org/w",
    "sources.websites": "Google | https://www.google.com/search?q=%GDWORD%",
    "sources.dict_servers": "dict://dict.org",
    "sources.programs": "Espeak | espeak -q %GDWORD%",
    "sources.lingualibre": "eng\ntur",
    "sources.forvo_langs": "en\ntr",
    "morphology.transliteration": "ru\nel",
    "morphology.disabled": "en_GB",
}


class _LineList(QWidget):
    """A list setting as text, one item a line (0.3.6: sources)."""

    changed = Signal()

    def __init__(self, items: list[str]):
        super().__init__()
        from PySide6.QtWidgets import QPlainTextEdit

        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.edit = QPlainTextEdit("\n".join(items))
        self.edit.setFixedHeight(76)
        self.edit.textChanged.connect(self.changed.emit)
        lay.addWidget(self.edit)

    def value(self) -> list[str]:
        return [x.strip() for x in self.edit.toPlainText().splitlines() if x.strip()]

    def set_value(self, items: list[str]) -> None:
        self.edit.blockSignals(True)
        self.edit.setPlainText("\n".join(items))
        self.edit.blockSignals(False)


class _FolderList(QWidget):
    changed = Signal()

    def __init__(self, folders: list[str]):
        super().__init__()
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.list = QListWidget()
        self.list.setMinimumHeight(110)
        for f in folders:
            self.list.addItem(f)
        lay.addWidget(self.list)
        row = QHBoxLayout()
        add = QPushButton(t("Klasör ekle…"))
        rm = QPushButton(t("Kaldır"))
        add.clicked.connect(self._add)
        rm.clicked.connect(self._remove)
        row.addWidget(add)
        row.addWidget(rm)
        row.addStretch(1)
        lay.addLayout(row)

    def _add(self) -> None:
        d = QFileDialog.getExistingDirectory(self, t("Sözlük klasörü seçin"))
        if d and not self.list.findItems(d, Qt.MatchFlag.MatchExactly):
            self.list.addItem(d)
            self.changed.emit()

    def _remove(self) -> None:
        for it in self.list.selectedItems():
            self.list.takeItem(self.list.row(it))
        self.changed.emit()

    def value(self) -> list[str]:
        return [self.list.item(i).text() for i in range(self.list.count())]

    def set_value(self, folders: list[str]) -> None:
        self.list.clear()
        for f in folders:
            self.list.addItem(f)


# pages shown in the Dictionaries window (Sözlükler → Ayarlar) instead
PAGES_IN_DICTIONARIES_WINDOW = ("dictionaries", "center")


class _SettingsEditing:
    """The editors of settings rows, shared by the Preferences dialog and the
    Dictionaries window's settings tab. Needs ``self.draft`` and
    ``self.editors``; ``_set`` may be overridden (the window saves at once)."""

    draft: Preferences
    editors: dict[str, tuple[QWidget, QWidget]]

    def _build_form(self, settings: list[Setting], skip: tuple[str, ...] = ()) -> tuple[QFormLayout, list[str]]:
        form = QFormLayout()
        form.setLabelAlignment(Qt.AlignmentFlag.AlignLeft)
        form.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.ExpandingFieldsGrow)
        keys = []
        for s in settings:
            if s.key in HIDDEN_KEYS or s.key in skip:
                continue  # edited together with another setting / elsewhere
            editor = self._editor_for(s)
            row = QWidget()
            rl = QHBoxLayout(row)
            rl.setContentsMargins(0, 0, 0, 0)
            rl.addWidget(editor, 1)
            reset = QToolButton()
            reset.setText("↺")
            reset.setToolTip(t("Varsayılan:") + f" {self._fmt_default(s)}")
            reset.clicked.connect(lambda _=False, key=s.key: self._reset_key(key))
            rl.addWidget(reset)
            label = QLabel(t(s.label))
            tip = t(s.help) + ("\n" if s.help else "") + t("Anahtar:") + f" {s.key}   (dictz config set {s.key} …)"
            label.setToolTip(tip)
            editor.setToolTip(tip)
            if s.kind == "bool":
                label = QLabel("")
            form.addRow(label, row)
            if s.key == "audio.player":
                form.addRow("", self._player_install(editor))
            if s.help and (s.kind != "list" or s.key != "dictionaries.folders"):
                hint = QLabel(t(s.help))
                hint.setObjectName("hint")
                hint.setWordWrap(True)
                form.addRow("", hint)
            self.editors[s.key] = (editor, row)
            keys.append(s.key)
        return form, keys

    def _player_install(self, combo: QComboBox) -> QWidget:
        """Install buttons for the players that are not installed; after an
        install the "(kurulu değil)" marks are read again."""
        from ..core import audio
        from .audio_player import internal_available
        from .player_install import PlayerInstall

        w = PlayerInstall(internal_available(), str(self.draft["audio.command"]))

        def relabel() -> None:
            missing = {p for p, ok in audio.available().items() if not ok}
            for i in range(combo.count()):
                val = combo.itemData(i)
                combo.setItemText(i, t(audio.label(val)) + (f"  ({t('kurulu değil')})" if val in missing else ""))

        w.installed.connect(relabel)
        return w

    def _fmt_default(self, s: Setting) -> str:
        if s.kind == "bool":
            return t("açık") if s.default else t("kapalı")
        if s.kind == "choice":
            return t(dict(s.choices).get(s.default, s.default))
        if s.kind == "list":
            return t("boş")
        return str(s.default) if s.default != "" else t("boş")

    def _editor_for(self, s: Setting) -> QWidget:
        v = self.draft[s.key]
        if s.kind == "bool":
            w = QCheckBox(t(s.label))
            w.setChecked(bool(v))
            w.toggled.connect(lambda val, k=s.key: self._set(k, val))
        elif s.kind == "int":
            w = QSpinBox()
            w.setRange(int(s.min if s.min is not None else -10**9), int(s.max if s.max is not None else 10**9))
            w.setValue(int(v))
            if s.help and len(s.help) < 30:
                w.setSuffix(f"  {t(s.help)}")
            w.valueChanged.connect(lambda val, k=s.key: self._set(k, val))
        elif s.kind == "float":
            w = QDoubleSpinBox()
            w.setDecimals(2)
            w.setSingleStep(0.1 if (s.max or 0) <= 10 else 1.0)
            w.setRange(float(s.min if s.min is not None else -1e9), float(s.max if s.max is not None else 1e9))
            w.setValue(float(v))
            if s.help and len(s.help) < 30:
                w.setSuffix(f"  {t(s.help)}")
            w.valueChanged.connect(lambda val, k=s.key: self._set(k, val))
        elif s.kind == "choice":
            w = QComboBox()
            missing: set[str] = set()
            if s.key == "audio.player":
                from ..core import audio

                missing = {p for p, ok in audio.available().items() if not ok}
            for val, label in s.choices:
                w.addItem(t(label) + (f"  ({t('kurulu değil')})" if val in missing else ""), val)
            w.setCurrentIndex(max(0, w.findData(v)))
            w.currentIndexChanged.connect(lambda _i, k=s.key, c=w: self._set(k, c.currentData()))
        elif s.kind == "color":
            w = _ColorButton(v)
            w.changed.connect(lambda k=s.key, b=w: self._set(k, b.value))
        elif s.key == "dictionaries.folders":
            from ..core.query_manager import folder_sources, set_folder_sources
            from .folder_sources import FolderSources

            w = FolderSources(folder_sources(self.draft), bool(self.draft["dictionaries.recursive"]))
            w.changed.connect(lambda f=w: set_folder_sources(self.draft, f.value()))
            w.rescan_requested.connect(lambda f=w: (set_folder_sources(self.draft, f.value()),
                                                    self.action_requested.emit("rescan")))
        elif s.kind == "list" and s.key not in FOLDER_LISTS and not s.key.endswith("folders"):
            w = _LineList(list(v))
            w.edit.setPlaceholderText(LIST_EXAMPLES.get(s.key, ""))
            w.changed.connect(lambda k=s.key, f=w: self._set(k, f.value()))
        elif s.kind == "list":
            w = _FolderList(list(v))
            w.changed.connect(lambda k=s.key, f=w: self._set(k, f.value()))
        elif s.key in FONT_KEYS:
            w = QWidget()
            hl = QHBoxLayout(w)
            hl.setContentsMargins(0, 0, 0, 0)
            box = QFontComboBox()
            box.setEditable(True)
            box.setCurrentFont(QFont(v) if v else QFont())
            if not v:
                box.setEditText("")
            box.lineEdit().setPlaceholderText(t("Sistem yazı tipi"))
            box.currentTextChanged.connect(lambda t, k=s.key: self._set(k, t.strip()))
            hl.addWidget(box, 1)
            w.box = box  # type: ignore[attr-defined]
        else:
            w = QLineEdit(str(v))
            w.textChanged.connect(lambda t, k=s.key: self._set(k, t))
        return w

    def _set(self, key: str, value) -> None:
        with contextlib.suppress(KeyError, ValueError):
            self.draft.set(key, value)

    def _load_editor(self, key: str) -> None:
        editor, _ = self.editors[key]
        v = self.draft[key]
        editor.blockSignals(True)
        if isinstance(editor, QCheckBox):
            editor.setChecked(bool(v))
        elif isinstance(editor, (QSpinBox, QDoubleSpinBox)):
            editor.setValue(v)
        elif isinstance(editor, QComboBox):
            editor.setCurrentIndex(max(0, editor.findData(v)))
        elif isinstance(editor, _ColorButton):
            editor.set_value(v)
        elif isinstance(editor, (_FolderList, _LineList)):
            editor.set_value(list(v))
        elif key == "dictionaries.folders":
            from ..core.query_manager import folder_sources

            editor.set_value(folder_sources(self.draft))
        elif hasattr(editor, "box"):
            editor.box.blockSignals(True)
            editor.box.setEditText(v)
            editor.box.blockSignals(False)
        elif isinstance(editor, QLineEdit):
            editor.setText(str(v))
        editor.blockSignals(False)

    def _reset_key(self, key: str) -> None:
        self.draft.reset(key)
        if key not in self.editors:
            if key == "voice.voices" and hasattr(self, "_voice_rows"):
                self._voice_refresh()
            if key == "hotkeys.app_shortcuts" and hasattr(self, "_sc_edits"):
                from ..core import shortcuts as sc

                self._sc_keys = sc.effective([])
                for ident, ed in self._sc_edits.items():
                    ed.blockSignals(True)
                    ed.setKeySequence(QKeySequence(self._sc_keys[ident]))
                    ed.blockSignals(False)
                self._sc_check()
            return
        if key == "dictionaries.folders":
            self.draft.reset("dictionaries.flat_folders")
        self._load_editor(key)


class PreferencesDialog(_SettingsEditing, QDialog):
    preferences_changed = Signal(object)
    action_requested = Signal(str)  # reindex | clear_history | clear_favorites | check_updates | open_data

    def __init__(self, prefs: Preferences, parent: QWidget | None = None):
        super().__init__(parent)
        self.setWindowTitle(t("Tercihler"))
        self.resize(900, 640)
        self.prefs = prefs
        self.draft = prefs.copy()
        self.editors: dict[str, tuple[QWidget, QWidget]] = {}  # key -> (editor, row widget)
        self.page_keys: list[list[str]] = []

        root = QVBoxLayout(self)
        top = QHBoxLayout()
        self.search = QLineEdit()
        self.search.setPlaceholderText(t("Ayar ara…  (ör. yazı tipi, bulanık, ses)"))
        self.search.setClearButtonEnabled(True)
        self.search.textChanged.connect(self._filter)
        top.addWidget(self.search)
        root.addLayout(top)

        split = QSplitter()
        self.nav = QListWidget()
        self.nav.setFixedWidth(200)
        self.stack = QStackedWidget()
        split.addWidget(self.nav)
        split.addWidget(self.stack)
        split.setStretchFactor(1, 1)
        root.addWidget(split, 1)

        for sec_id, title in SECTIONS:
            if sec_id in PAGES_IN_DICTIONARIES_WINDOW or sec_id == "hotkeys":
                continue  # edited in Sözlükler → Ayarlar / on the Kısayollar page
            settings = [s for s in SCHEMA if s.key.split(".")[0] == sec_id]
            if sec_id == "voice":
                self._add_voice_page(title, settings)
                continue
            self._add_page(title, settings)
        self._add_shortcuts_page()
        self._add_advanced_page()
        self.nav.currentRowChanged.connect(self.stack.setCurrentIndex)
        self.nav.setCurrentRow(0)

        bottom = QHBoxLayout()
        reset_page = QPushButton(t("Bu sayfayı varsayılana döndür"))
        reset_page.clicked.connect(self._reset_page)
        reset_all = QPushButton(t("Tümünü varsayılana döndür"))
        reset_all.clicked.connect(self._reset_all)
        bottom.addWidget(reset_page)
        bottom.addWidget(reset_all)
        bottom.addStretch(1)
        self.buttons = QDialogButtonBox(
            QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Apply
            | QDialogButtonBox.StandardButton.Cancel)
        self.buttons.button(QDialogButtonBox.StandardButton.Ok).setText(t("Tamam"))
        self.buttons.button(QDialogButtonBox.StandardButton.Apply).setText(t("Uygula"))
        self.buttons.button(QDialogButtonBox.StandardButton.Cancel).setText(t("İptal"))
        self.buttons.accepted.connect(self._ok)
        self.buttons.rejected.connect(self.reject)
        self.buttons.button(QDialogButtonBox.StandardButton.Apply).clicked.connect(self._apply)
        bottom.addWidget(self.buttons)
        root.addLayout(bottom)

    # ------------------------------------------------------------ pages
    # ------------------------------------------------------------ pages
    def _page_container(self, title: str) -> tuple[QWidget, QVBoxLayout]:
        page = QWidget()
        lay = QVBoxLayout(page)
        lab = QLabel(t(title))
        lab.setObjectName("section_title")
        lay.addWidget(lab)
        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        inner = QWidget()
        inner_lay = QVBoxLayout(inner)
        inner_lay.setContentsMargins(0, 6, 8, 6)
        scroll.setWidget(inner)
        lay.addWidget(scroll, 1)
        return page, inner_lay

    def _add_page(self, title: str, settings: list[Setting]) -> None:
        page, lay = self._page_container(title)
        form, keys = self._build_form(settings)
        if settings and settings[0].key.startswith("sources."):
            lay.addWidget(self._sources_tools())
        lay.addLayout(form)
        lay.addStretch(1)
        self.page_keys.append(keys)
        self.stack.addWidget(page)
        QListWidgetItem(t(title), self.nav)

    def _sources_tools(self) -> QWidget:
        """Above the online sources (0.4.5): Wikipedia and Wiktionary with one
        click, and "do they all answer?"."""
        from ..core.i18n import current
        from ..services import sources as src
        from .threads import SafeThread

        w = QWidget()
        lay = QVBoxLayout(w)
        lay.setContentsMargins(0, 0, 0, 8)
        row = QHBoxLayout()
        add = QPushButton(t("Wikipedia ve Vikisözlük'ü ekle"))
        add.setToolTip(t("Arayüzün dili ve İngilizce için"))
        word = QLineEdit("water")
        word.setMaximumWidth(140)
        test = QPushButton(t("Kaynakları dene"))
        for x in (add, word, test):
            row.addWidget(x)
        row.addStretch(1)
        lay.addLayout(row)
        said = QLabel("")
        said.setWordWrap(True)
        said.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        lay.addWidget(said)

        def add_wikis() -> None:
            self._set("sources.wikipedia", src.with_wikis(self.draft["sources.wikipedia"], [current(), "en"]))
            self._load_editor("sources.wikipedia")

        def ask() -> None:
            all_, q, timeout = src.configured(self.draft), word.text().strip() or "water", float(self.draft["sources.timeout"])
            if not all_:
                said.setText(t("Henüz çevrimiçi kaynak yok."))
                return

            class Ask(SafeThread):
                answered = Signal(str)

                def run(self) -> None:
                    from concurrent.futures import ThreadPoolExecutor

                    with ThreadPoolExecutor(8) as pool:
                        got = list(pool.map(lambda s: bool(src.fetch(s, q, timeout)), all_))
                    self.answered.emit("\n".join(
                        f"✓ {s.name}" if ok else f"✗ {s.name} — {t('yanıt yok')}" for s, ok in zip(all_, got, strict=True)))

            said.setText(t("Okunuyor…"))
            self._asking = Ask()
            self._asking.answered.connect(said.setText)
            self._asking.start()

        add.clicked.connect(add_wikis)
        test.clicked.connect(ask)
        return w

    def _reset_page(self) -> None:
        i = self.stack.currentIndex()
        if i < len(self.page_keys):
            for k in self.page_keys[i]:
                self._reset_key(k)

    def _reset_all(self) -> None:
        if QMessageBox.question(self, t("Tercihler"), t("Tüm ayarlar varsayılana dönsün mü?")) \
                == QMessageBox.StandardButton.Yes:
            for keys in self.page_keys:
                for k in keys:
                    self._reset_key(k)

    def _filter(self, text: str) -> None:
        q = text.strip().lower()
        first_visible = None
        for page_index, keys in enumerate(self.page_keys):
            any_visible = False
            for k in keys:
                if k not in self.editors:
                    continue
                editor, row = self.editors[k]
                setting = next(s for s in SCHEMA if s.key == k)
                hay = f"{setting.label} {setting.help} {t(setting.label)} {t(setting.help)} {k}".lower()
                visible = not q or q in hay
                row.setVisible(visible)
                form = row.parentWidget().layout() if row.parentWidget() else None
                if isinstance(form, QFormLayout):
                    form.setRowVisible(row, visible)
                any_visible |= visible
            item = self.nav.item(page_index)
            item.setHidden(bool(q) and not any_visible)
            if any_visible and first_visible is None:
                first_visible = page_index
        if q and first_visible is not None:
            self.nav.setCurrentRow(first_visible)

    # ------------------------------------------------------------ read aloud (0.3.8)
    def _add_voice_page(self, title: str, settings: list[Setting]) -> None:
        """The voice.* settings, then every language with its voice: choose,
        download or remove, and ▶ to hear it."""
        from ..core import voices

        page, lay = self._page_container(title)
        form, keys = self._build_form(settings)
        lay.addLayout(form)
        reader = self.parent()._reader() if hasattr(self.parent(), "_reader") else None
        self._voice_reader = reader
        head = QLabel(t("Diller ve sesler"))
        head.setObjectName("section_title")
        lay.addWidget(head)
        if not voices.available():
            warn = QLabel(t("Yapay zekâ sesi için sherpa-onnx gerekli: pip install sherpa-onnx"))
            warn.setObjectName("hint")
            warn.setWordWrap(True)
            lay.addWidget(warn)
        self._voice_info = QLabel("")
        self._voice_info.setObjectName("hint")
        self._voice_info.setWordWrap(True)
        lay.addWidget(self._voice_info)
        # the languages of the user's dictionaries first, then the others by name
        mine: list[str] = []
        qm = getattr(self.parent(), "query_manager", None)
        if qm is not None:
            for name in list(getattr(qm, "dictionaries", {})):
                with contextlib.suppress(Exception):
                    lang = voices.lang_code((qm.langs(name) or ("", ""))[0])
                    if lang and lang not in mine:
                        mine.append(lang)
        others = sorted((x for x in voices.languages() if x not in mine), key=voices.language_name)
        langs = sorted(mine, key=voices.language_name) + others
        table = QTableWidget(len(langs), 4)
        table.setHorizontalHeaderLabels([t("Dil"), t("Ses"), t("Durum"), ""])
        table.verticalHeader().setVisible(False)
        table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
        table.setSelectionMode(QTableWidget.SelectionMode.NoSelection)
        self._voice_rows: dict[str, tuple[QComboBox, QLabel, QToolButton, QToolButton]] = {}
        for i, lang in enumerate(langs):
            item = QTableWidgetItem(voices.language_name(lang) + (f"   ·  {lang}"))
            if lang in mine:
                f = item.font()
                f.setBold(True)
                item.setFont(f)
                item.setToolTip(t("Sözlüklerinizden birinin dili"))
            table.setItem(i, 0, item)
            combo = QComboBox()
            for key in voices.voices_for(lang):
                combo.addItem(t("Bilgisayarın kendi sesi") if voices.is_system(key) else voices.describe(key), key)
            combo.addItem(t("Okuma (kapalı)"), "off")
            combo.currentIndexChanged.connect(lambda _i, lg=lang: self._voice_chosen(lg))
            table.setCellWidget(i, 1, combo)
            status = QLabel("")
            status.setContentsMargins(6, 0, 6, 0)
            table.setCellWidget(i, 2, status)
            btns = QWidget()
            bl = QHBoxLayout(btns)
            bl.setContentsMargins(2, 0, 2, 0)
            get = QToolButton()
            get.clicked.connect(lambda _=False, lg=lang: self._voice_get(lg))
            play = QToolButton()
            play.setText("▶")
            play.setToolTip(t("Dinle"))
            play.clicked.connect(lambda _=False, lg=lang: self._voice_try(lg))
            bl.addWidget(get)
            bl.addWidget(play)
            table.setCellWidget(i, 3, btns)
            self._voice_rows[lang] = (combo, status, get, play)
        from PySide6.QtWidgets import QHeaderView

        hh = table.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
        hh.setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(2, QHeaderView.ResizeMode.ResizeToContents)
        hh.setSectionResizeMode(3, QHeaderView.ResizeMode.ResizeToContents)
        table.resizeRowsToContents()
        table.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        table.setFixedHeight(table.verticalHeader().length() + hh.height() + 4)
        lay.addWidget(table)
        credit = QLabel(t("Sesler: Piper (OHF-Voice/piper1-gpl), sherpa-onnx ile; her sesin lisansı klasöründeki "
                          "MODEL_CARD dosyasında."))
        credit.setObjectName("hint")
        credit.setWordWrap(True)
        lay.addWidget(credit)
        folder_btn = QPushButton(t("Ses klasörünü aç"))
        folder_btn.clicked.connect(lambda: self.action_requested.emit("open_voices"))
        lay.addWidget(folder_btn, 0, Qt.AlignmentFlag.AlignLeft)
        lay.addStretch(1)
        if reader is not None:
            reader.progress.connect(self._voice_progress)
            reader.downloaded.connect(self._voice_downloaded)
            reader.failed.connect(self._voice_failed)
            self.finished.connect(self._voice_disconnect)
        self.page_keys.append(keys + ["voice.voices"])
        self.stack.addWidget(page)
        QListWidgetItem(t(title), self.nav)
        self._voice_refresh()

    def _voice_refresh(self) -> None:
        from ..core import voices

        where = voices.folder(self.draft)
        for lang, (combo, status, get, play) in self._voice_rows.items():
            key = voices.chosen(self.draft["voice.voices"], lang)
            combo.blockSignals(True)
            combo.setCurrentIndex(max(0, combo.findData(key)))
            combo.blockSignals(False)
            off = key == "off"
            have = not off and voices.installed(key, where)
            busy = self._voice_reader is not None and not off and self._voice_reader.downloading(key)
            if off or (voices.is_system(key) and have):
                status.setText("—")
            elif busy:
                status.setText(t("İndiriliyor…"))
            elif have:
                status.setText("✓ " + t("İndirildi"))
            elif voices.is_system(key):
                status.setText(t("Bu bilgisayarda yok"))
            else:
                status.setText(voices.megabytes(voices.catalog()["voices"][key]["bytes"]))
            status.setStyleSheet("color: #2e9d5b; font-weight: 600" if have else "")
            get.setText(t("Sil") if have else t("İndir"))
            get.setEnabled(not off and not voices.is_system(key) and not busy and self._voice_reader is not None)
            play.setEnabled(not off and not busy and self._voice_reader is not None and voices.available())
        n = voices.installed_voices(where)
        self._voice_info.setText(
            t("{n} ses indirildi · {size} · {folder}", n=len(n), size=voices.megabytes(voices.size_on_disk(where)),
              folder=str(where)) if n else t("Henüz ses indirilmedi. Bir dilin ▶ düğmesi sesini indirip okur."))

    def _voice_downloaded(self, _key: str) -> None:
        self._voice_refresh()

    def _voice_failed(self, message: str) -> None:
        self._voice_info.setText(message)
        self._voice_refresh()

    def _voice_disconnect(self, *_a) -> None:
        r = self._voice_reader
        if r is not None:
            for sig, slot in ((r.progress, self._voice_progress), (r.downloaded, self._voice_downloaded),
                              (r.failed, self._voice_failed)):
                with contextlib.suppress(RuntimeError, TypeError):
                    sig.disconnect(slot)
            self._voice_reader = None

    def _voice_chosen(self, lang: str) -> None:
        from ..core import voices

        combo = self._voice_rows[lang][0]
        self.draft.set("voice.voices", voices.set_choice(self.draft["voice.voices"], lang, combo.currentData()))
        self._voice_refresh()

    def _voice_get(self, lang: str) -> None:
        from ..core import voices

        key = voices.chosen(self.draft["voice.voices"], lang)
        where = voices.folder(self.draft)
        if voices.installed(key, where):
            voices.remove(key, where)
        elif self._voice_reader is not None:
            self._voice_reader.download(key)
        self._voice_refresh()

    def _voice_try(self, lang: str) -> None:
        from ..core import voices

        if self._voice_reader is not None:
            key = voices.chosen(self.draft["voice.voices"], lang)
            self._voice_reader.say(lang, voices.sample(lang), self, key=key)
            self._voice_refresh()

    def _voice_progress(self, key: str, done: int, total: int) -> None:
        for combo, status, _g, _p in self._voice_rows.values():
            if combo.currentData() == key:
                status.setText(t("Hazırlanıyor…") if total and done >= total else f"{done * 100 // max(1, total)}%")

    def _add_shortcuts_page(self) -> None:
        """Global hotkeys and Ctrl+C+C on top, then every shortcut of the
        window, each changeable (0.3.6): click a box and press the keys."""
        from PySide6.QtWidgets import QKeySequenceEdit

        from ..core import shortcuts as sc

        page, lay = self._page_container(t("Kısayollar"))
        sub = QLabel(t("Genel kısayollar"))
        sub.setObjectName("section_title")
        lay.addWidget(sub)
        form, keys = self._build_form([s for s in SCHEMA if s.key.split(".")[0] == "hotkeys"])
        lay.addLayout(form)
        sub2 = QLabel(t("Pencere kısayolları"))
        sub2.setObjectName("section_title")
        lay.addWidget(sub2)
        hint = QLabel(t("Kısayola tıklayıp yeni tuşlara basın (Esc vazgeçer); ↺ varsayılana döndürür, ✕ kapatır."))
        hint.setObjectName("hint")
        hint.setWordWrap(True)
        lay.addWidget(hint)
        self._sc_keys = sc.effective(self.draft["hotkeys.app_shortcuts"])
        self._sc_edits: dict[str, QKeySequenceEdit] = {}
        table = QTableWidget(len(sc.ACTIONS), 3)
        table.setHorizontalHeaderLabels([t("İşlem"), t("Kısayol"), ""])
        table.verticalHeader().setVisible(False)
        table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
        table.setSelectionMode(QTableWidget.SelectionMode.NoSelection)
        for i, (ident, default, desc) in enumerate(sc.ACTIONS):
            item = QTableWidgetItem(t(desc))
            item.setToolTip(t("Varsayılan:") + f" {default}")
            table.setItem(i, 0, item)
            ed = QKeySequenceEdit(QKeySequence(self._sc_keys[ident]))
            ed.setMaximumSequenceLength(1) if hasattr(ed, "setMaximumSequenceLength") else None
            ed.keySequenceChanged.connect(lambda seq, k=ident: self._sc_changed(k, seq.toString()))
            table.setCellWidget(i, 1, ed)
            self._sc_edits[ident] = ed
            btns = QWidget()
            bl = QHBoxLayout(btns)
            bl.setContentsMargins(0, 0, 0, 0)
            r = QToolButton()
            r.setText("↺")
            r.setToolTip(t("Varsayılan:") + f" {default}")
            r.clicked.connect(lambda _=False, k=ident, d=default: self._sc_set_edit(k, d))
            x = QToolButton()
            x.setText("✕")
            x.setToolTip(t("Kapat"))
            x.clicked.connect(lambda _=False, k=ident: self._sc_set_edit(k, ""))
            bl.addWidget(r)
            bl.addWidget(x)
            table.setCellWidget(i, 2, btns)
        from PySide6.QtWidgets import QHeaderView

        hh = table.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        hh.setSectionResizeMode(1, QHeaderView.ResizeMode.Fixed)
        hh.setSectionResizeMode(2, QHeaderView.ResizeMode.ResizeToContents)
        table.setColumnWidth(1, 210)
        table.resizeRowsToContents()
        # the whole table on the page: one scroll bar (the page's), not two
        table.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        table.setFixedHeight(table.verticalHeader().length() + hh.height() + 4)
        lay.addWidget(table)
        self._sc_warn = QLabel("")
        self._sc_warn.setObjectName("hint")
        self._sc_warn.setWordWrap(True)
        lay.addWidget(self._sc_warn)
        fixed = QLabel("  ·  ".join(f"<b>{k}</b> {t(d)}" for k, d in sc.FIXED))
        fixed.setWordWrap(True)
        lay.addWidget(fixed)
        lay.addStretch(1)
        self.page_keys.append(keys + ["hotkeys.app_shortcuts"])
        self.stack.addWidget(page)
        QListWidgetItem(t("Kısayollar"), self.nav)
        self._sc_check()

    def _sc_set_edit(self, ident: str, keys: str) -> None:
        self._sc_edits[ident].setKeySequence(QKeySequence(keys))
        self._sc_changed(ident, keys)

    def _sc_changed(self, ident: str, keys: str) -> None:
        from ..core import shortcuts as sc

        self._sc_keys[ident] = keys
        self.draft.set("hotkeys.app_shortcuts", sc.to_lines(self._sc_keys))
        self._sc_check()

    def _sc_check(self) -> None:
        from ..core import shortcuts as sc

        clash = sc.conflicts(self._sc_keys)
        names = {i: d for i, _k, d in sc.ACTIONS}
        self._sc_warn.setText("" if not clash else t("Aynı kısayol birden çok işlemde:") + " " + "; ".join(
            f"{k}: " + ", ".join(t(names[i]) for i in ids) for k, ids in clash.items()))

    def _add_advanced_page(self) -> None:
        from ..app import user_data_dir

        page, lay = self._page_container(t("Gelişmiş"))
        info = QLabel(t("Veri klasörü:") + f" <b>{user_data_dir()}</b><br>"
                      + t("Sözlük listesi, indeks, geçmiş, favoriler ve bu ayarlar burada tutulur; "
                          "Python ve Rust sürümleri aynı klasörü kullanır."))
        info.setWordWrap(True)
        info.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        lay.addWidget(info)
        grid = QVBoxLayout()
        for label, action in [
            (t("Veri klasörünü aç"), "open_data"),
            (t("Tüm sözlüklerin indeksini yeniden oluştur"), "reindex"),
            (t("Güncellemeleri şimdi denetle"), "check_updates"),
            (t("Geçmişi temizle"), "clear_history"),
            (t("Favorileri temizle"), "clear_favorites"),
        ]:
            b = QPushButton(label)
            b.clicked.connect(lambda _=False, a=action: self.action_requested.emit(a))
            grid.addWidget(b)
        row = QHBoxLayout()
        exp = QPushButton(t("Ayarları dışa aktar…"))
        imp = QPushButton(t("Ayarları içe aktar…"))
        exp.clicked.connect(self._export)
        imp.clicked.connect(self._import)
        row.addWidget(exp)
        row.addWidget(imp)
        row.addStretch(1)
        grid.addLayout(row)
        lay.addLayout(grid)
        cli = QLabel(t("Komut satırından:") + " <code>dictz config list</code> · <code>dictz config set KEY VALUE</code> "
                     "· <code>dictz help</code>")
        cli.setObjectName("hint")
        lay.addWidget(cli)
        lay.addStretch(1)
        self.page_keys.append([])
        self.stack.addWidget(page)
        QListWidgetItem(t("Gelişmiş"), self.nav)

    def _export(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, t("Ayarları dışa aktar"), "dictz-settings.json", t("JSON (*.json)"))
        if path:
            Path(path).write_text(json.dumps(self.draft.export(), ensure_ascii=False, indent=2) + "\n",
                                  encoding="utf-8")

    def _import(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, t("Ayarları içe aktar"), "", t("JSON (*.json)"))
        if not path:
            return
        try:
            errors = self.draft.import_dict(json.loads(Path(path).read_text(encoding="utf-8")))
        except (OSError, ValueError) as exc:
            QMessageBox.warning(self, t("İçe aktarma"), str(exc))
            return
        for keys in self.page_keys:
            for k in keys:
                self._load_editor(k)
        if errors:
            QMessageBox.information(self, t("İçe aktarma"), "\n".join(errors[:20]))

    # ------------------------------------------------------------ apply
    def _apply(self) -> None:
        self.prefs.values.update({k: v for k, v in self.draft.values.items() if not k.startswith("state.")})
        self.prefs.save()
        self.preferences_changed.emit(self.prefs)

    def _ok(self) -> None:
        self._apply()
        self.accept()


class SettingsForm(_SettingsEditing, QWidget):
    """Settings of some pages as one form that saves at once — the
    Dictionaries window's "Ayarlar" tab (dictionaries.* and center.*)."""

    changed = Signal()
    action_requested = Signal(str)

    def __init__(self, prefs: Preferences, sections: tuple[str, ...], skip: tuple[str, ...] = (),
                 parent: QWidget | None = None):
        super().__init__(parent)
        self.prefs = prefs
        self.draft = prefs  # edited in place, saved at every change
        self.editors = {}
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        inner = QWidget()
        inner_lay = QVBoxLayout(inner)
        inner_lay.setContentsMargins(4, 6, 10, 6)
        self.keys: list[str] = []
        for sec_id, title in SECTIONS:
            if sec_id not in sections:
                continue
            lab = QLabel(t(title))
            lab.setObjectName("section_title")
            inner_lay.addWidget(lab)
            form, keys = self._build_form([s for s in SCHEMA if s.key.split(".")[0] == sec_id], skip)
            inner_lay.addLayout(form)
            self.keys += keys
        inner_lay.addStretch(1)
        scroll.setWidget(inner)
        lay.addWidget(scroll, 1)
        row = QHBoxLayout()
        reset = QPushButton(t("Bu sayfayı varsayılana döndür"))
        reset.clicked.connect(self._reset_all)
        row.addWidget(reset)
        row.addStretch(1)
        lay.addLayout(row)

    def _set(self, key: str, value) -> None:
        with contextlib.suppress(KeyError, ValueError):
            self.prefs.set(key, value, save=True)
            self.changed.emit()

    def _reset_key(self, key: str) -> None:
        super()._reset_key(key)
        self.prefs.save()
        self.changed.emit()

    def _reset_all(self) -> None:
        for k in self.keys:
            self._reset_key(k)

    def reload(self) -> None:
        """Show the values again (changed elsewhere, e.g. an import)."""
        for k in self.keys:
            self._load_editor(k)
