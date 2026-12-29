"""dictz main window (Python edition).

Same layout, menus and shortcuts as the Rust edition's egui window.
"""
from __future__ import annotations

import contextlib
import os
import sys
import time
from pathlib import Path

from PySide6.QtCore import QSettings, QSize, Qt, QTimer, QUrl, Signal
from PySide6.QtGui import (
    QAction,
    QActionGroup,
    QDesktopServices,
    QFont,
    QIcon,
    QKeySequence,
    QShortcut,
)
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QCheckBox,
    QDockWidget,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMainWindow,
    QMenu,
    QMessageBox,
    QProgressBar,
    QPushButton,
    QSizePolicy,
    QSystemTrayIcon,
    QToolBar,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from .. import __version__
from ..core import crash, i18n
from ..core import instance as _instance
from ..core.hotkeys import HotkeyListener, wayland_session
from ..core.htmltext import article_sounds
from ..core.i18n import t
from ..core.media import media_kind, parse_audio_url, rewrite_media_html
from ..core.query_manager import (
    QueryManager,
    Suggestion,
    add_folder_source,
    is_dictionary_file,
    scan_folder,
    scan_sources,
)
from ..parsers.base import DictionaryEntry
from ..storage.history import HistoryStore
from ..storage.settings import Preferences
from . import dicticons, icons, themes
from .definition_tabs import DefinitionTabs
from .definition_view import group_by_dictionary, webengine_note
from .dictbar import DictionaryStrip
from .dictionary_manager import file_filter, info_html
from .extras import ExtrasMixin
from .icons import app_icon, icon
from .more_windows import MoreMixin
from .pairfilter import LangsDialog, PairButton
from .preferences_dialog import PreferencesDialog
from .scan_popup import ScanPopup
from .scanner import ClipboardScanner
from .sidebar import Sidebar
from .threads import SafeThread
from .tools_windows import GroupButton, NoticeStrip, RepairStrip, ToolsMixin


class DictionaryLoader(SafeThread):
    """Runs a :class:`~dictz.core.loading.LoadJob` (worker processes read the
    files, several at once); the window's thread only attaches the results."""

    loaded = Signal(object, str, bool, str)  # Dictionary, path, enabled, replaced name
    failed = Signal(str, str)
    progress = Signal(object)  # LoadState

    def __init__(self, job, parent=None):
        super().__init__(parent)
        self.job = job
        job.on_loaded = lambda d, path, enabled, replaced: self.loaded.emit(d, path, enabled, replaced)
        job.on_failed = lambda path, err: self.failed.emit(path, err)
        job.on_progress = lambda state: self.progress.emit(state)

    def run(self) -> None:
        self.job.run()


class LoadProgress(QWidget):
    """The status bar's progress: "Loading dictionaries (3/12): a.dsl, b.bgl",
    a bar with the share done (the running dictionaries' parts counted), and a
    stop button."""

    stop_requested = Signal()

    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(6)
        self.label = QLabel("")
        self.label.setMinimumWidth(120)
        self.label.setMaximumWidth(520)
        self.bar = QProgressBar()
        self.bar.setRange(0, 1000)
        self.bar.setFixedWidth(220)
        self.bar.setFixedHeight(14)
        self.bar.setTextVisible(True)
        self.bar.setFormat("%p%")
        self.stop = QToolButton()
        self.stop.setObjectName("load_stop")
        self.stop.setIcon(icon("close"))
        self.stop.setIconSize(QSize(12, 12))
        self.stop.setAutoRaise(True)
        self.stop.setToolTip(t("Durdur"))
        self.stop.clicked.connect(self.stop_requested)
        lay.addWidget(self.label, 1)
        lay.addWidget(self.bar)
        lay.addWidget(self.stop)
        self.hide()

    def show_state(self, st) -> None:
        if st.phase == "scan" and not st.total:
            self.bar.setRange(0, 0)  # busy: the folders are being listed
            text = t("Klasörler taranıyor…")
        else:
            self.bar.setRange(0, 1000)
            self.bar.setValue(int(st.fraction * 1000))
            text = t("Sözlükler yükleniyor ({i}/{n}): {name}", i=st.done, n=st.total, name=st.names or "…")
        if st.cancelling:
            text = t("Durduruluyor…") + " " + text
        self.stop.setEnabled(not st.cancelling)
        fm = self.label.fontMetrics()
        self.label.setText(fm.elidedText(text, Qt.TextElideMode.ElideRight, self.label.maximumWidth()))
        tip = "\n".join(f"{n} — " + (f"{int(f * 100)}%" if f else t("okunuyor")) for n, f in st.running)
        self.label.setToolTip(text + ("\n\n" + tip if tip else ""))
        self.show()


class UpdateChecker(SafeThread):
    result = Signal(str, str)  # latest, error

    def run(self) -> None:
        try:
            from ..core.updater import latest_version

            self.result.emit(latest_version(), "")
        except Exception as exc:  # noqa: BLE001
            self.result.emit("", str(exc))


class MainWindow(ExtrasMixin, ToolsMixin, MoreMixin, QMainWindow):
    hotkey_pressed = Signal(str)
    remote_request = Signal(dict)
    no_questions = False  # the session ends: close without asking
    _went_wrong = Signal(str)  # an error in some thread (0.4.4)
    _suggest_result = Signal(str, str, object)  # kind, query, result (from the suggestion thread)

    def __init__(self, query_manager: QueryManager, history_store: HistoryStore, preferences: Preferences,
                 startup_files: list[Path] | None = None):
        super().__init__()
        self.query_manager = query_manager
        dicticons.set_query_manager(query_manager)
        self.history = history_store
        self.prefs = preferences
        self.startup_files = list(startup_files or [])
        self.setWindowTitle("dictz")
        self.resize(1280, 820)
        self.setAcceptDrops(True)

        self._nav_history: list[str] = []
        self._nav_cursor = -1
        self._applying_nav = False
        self._loader: DictionaryLoader | None = None
        self._update_checker: UpdateChecker | None = None
        self._load_errors: list[str] = []
        self._loaded_count = 0
        self._loading_done = False
        self._pending_popup: str | None = None
        self._really_quit = False
        self._tray_hint_shown = False
        self.scan_popup: ScanPopup | None = None
        self.tray: QSystemTrayIcon | None = None
        self._hotkeys: HotkeyListener | None = None
        self._hotkey_conf: tuple | None = None
        self._server: _instance.Server | None = None
        self._restart_requested = False
        self._scan_on = bool(self.prefs["scan.enabled"])
        self.setWindowIcon(app_icon())

        self._iconed: list[tuple[QAction, str]] = []
        self._build_center()
        self._build_sidebar()  # holds the search box and word list (like GoldenDict's search pane)
        self._build_toolbar()
        self._build_found_in()
        self._build_statusbar()
        self._build_menus()
        self._build_shortcuts()
        self.scanner = ClipboardScanner(self.prefs, self)
        self.scanner.word_found.connect(self.popup_lookup)
        self._init_extras()
        self.hotkey_pressed.connect(self._on_hotkey)
        self.remote_request.connect(self._on_remote)

        self._search_timer = QTimer(self)
        self._search_timer.setSingleShot(True)
        self._search_timer.timeout.connect(self._run_search)
        # suggestions and "did you mean" are worked out on their own thread
        from ..core.suggest import SuggestWorker

        qm = self.query_manager
        self._suggester = SuggestWorker(qm.index_store.db_path if qm.index_store is not None else None,
                                        self._suggest_result.emit, qm.candidates)
        self._suggest_result.connect(self._on_suggest_result)
        self._suggester.start()
        self._warm_timer = QTimer(self)
        self._warm_timer.setSingleShot(True)
        self._warm_timer.timeout.connect(
            lambda: self._suggester.submit("warm", "", self.query_manager.enabled_snapshot()))

        qs = QSettings()
        if self.prefs["general.remember_window"]:
            with contextlib.suppress(Exception):
                if qs.value("window/geometry") is not None:
                    self.restoreGeometry(qs.value("window/geometry"))
                if qs.value("window/state") is not None:
                    self.restoreState(qs.value("window/state"))

        self.apply_prefs()
        self.tabs.new_tab()
        if self.prefs["general.restore_last_search"] and self.prefs["state.last_search"]:
            self.search_box.setText(self.prefs["state.last_search"])
            self._search_timer.stop()
        self.search_box.setFocus()
        if int(self.prefs["history.max_entries"]):
            self.history.purge(int(self.prefs["history.max_entries"]))
        if self.prefs["general.check_updates_on_start"]:
            QTimer.singleShot(3000, lambda: self._check_updates(silent=True))
        if webengine_note():  # pip install without PySide6-WebEngine: offer to add it (0.4.3)
            self.repair_strip = RepairStrip("PySide6-WebEngine", self)
            self.repair_strip.fix_requested.connect(self._repair_dialog)
            self.centralWidget().layout().insertWidget(0, self.repair_strip)
        self._init_crash_guard()

    # ================================================================ staying up (0.4.4)
    def _init_crash_guard(self) -> None:
        self._went_wrong.connect(lambda text: self.statusBar().showMessage(
            t("Bir şey ters gitti, dictz çalışmaya devam ediyor:") + " " + text, 8000))
        self._saved_state: tuple | None = None
        self._autosave = QTimer(self)
        self._autosave.timeout.connect(self._save_state_quietly)
        self._autosave.start(20_000)
        g = crash.current
        if g is None:
            return
        g.on_error = self._went_wrong.emit
        QTimer.singleShot(int(crash.SETTLED * 1000), g.settled)
        if not g.crashed:
            return
        text = t("dictz geçen sefer kendiliğinden kapandı. Sekmelerin geri açılıyor.")
        why = {"gpu": t("Ekran kartı hızlandırması bu yüzden kapatıldı."),
               "web": t("Bu yüzden sade makale görünümü kullanılıyor."),
               "voice": t("Bu yüzden yapay zekâ sesi kapatıldı.")}.get(g.switched_off, "")
        strip = NoticeStrip(f"{text} {why}".strip(), self)
        strip.add(t("Sorun bildir…"), self._report_dialog)
        if g.off:
            strip.add(t("Yeniden dene"), lambda: (g.try_again(), strip.hide(), self.statusBar().showMessage(
                t("dictz yeniden başlatılınca geçerli olur"), 6000)))
        self.centralWidget().layout().insertWidget(0, strip)

    def _state_now(self) -> tuple:
        return (self.search_box.text(), tuple(self.tabs.open_words()), max(0, self.tabs.currentIndex()))

    def _save_state(self) -> None:
        last, words, tab = self._state_now()
        self.prefs.set("state.last_search", last)
        self.prefs.set("state.open_tabs", list(words))
        self.prefs.set("state.current_tab", tab)

    def _save_state_quietly(self) -> None:
        """Every 20 seconds, when something changed: a crash loses no tabs."""
        if not getattr(self, "_loading_done", False):
            return  # the tabs of the last time are not open yet
        now = self._state_now()
        if now != self._saved_state:
            self._saved_state = now
            self._save_state()
            with contextlib.suppress(OSError):
                self.prefs.save()

    # ================================================================ build
    def _build_center(self) -> None:
        central = QWidget()
        self.setCentralWidget(central)
        layout = QVBoxLayout(central)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(0)
        from . import definition_view

        definition_view.welcome_state = lambda: (not self._loading_done,
                                                 len(self.query_manager.loaded_names()))
        definition_view.not_found_extra = self._not_found_extra
        definition_view.word_of_day = self._word_of_day
        definition_view.meaning_of = lambda word: self.query_manager.meaning(word)[0]
        definition_view.resource = self._resource
        self.tabs = DefinitionTabs(self.prefs)
        self.tabs.link_activated.connect(self._on_definition_link)
        self.tabs.context_requested.connect(self._article_menu)
        self.tabs.current_word_changed.connect(self._on_current_tab_word_changed)
        self.tabs.currentChanged.connect(self._tab_group)
        self.tabs.find_result.connect(self._on_find_result)
        layout.addWidget(self.tabs, 1)
        # find bar
        self.find_bar = QWidget()
        self.find_bar.setObjectName("find_bar")
        fl = QHBoxLayout(self.find_bar)
        fl.setContentsMargins(8, 4, 8, 4)
        fl.addWidget(QLabel(t("Sayfada bul:")))
        self.find_box = QLineEdit()
        self.find_box.setPlaceholderText(t("metin…"))
        self.find_box.textChanged.connect(lambda t: self._find(False))
        self.find_box.returnPressed.connect(lambda: self._find(False))
        fl.addWidget(self.find_box, 1)
        prev_b = QPushButton("◀")
        next_b = QPushButton("▶")
        prev_b.clicked.connect(lambda: self._find(True))
        next_b.clicked.connect(lambda: self._find(False))
        fl.addWidget(prev_b)
        fl.addWidget(next_b)
        self.find_case = QCheckBox(t("Büyük/küçük harf"))
        self.find_case.toggled.connect(lambda _: self._find(False))
        fl.addWidget(self.find_case)
        self.find_count = QLabel("")
        fl.addWidget(self.find_count)
        close_b = QToolButton()
        close_b.setText("✕")
        close_b.clicked.connect(self._close_find)
        fl.addWidget(close_b)
        self.find_bar.hide()
        layout.addWidget(self.find_bar)

    def _act(self, text: str, slot, shortcut: str | None = None, icon_name: str | None = None,
             checkable: bool = False, tip: str | None = None) -> QAction:
        a = QAction(icon(icon_name), text, self) if icon_name else QAction(text, self)
        if icon_name and hasattr(self, "_iconed"):
            self._iconed.append((a, icon_name))
        if shortcut:
            a.setShortcut(QKeySequence(shortcut))
        a.setCheckable(checkable)
        if tip:
            a.setToolTip(tip)
        a.triggered.connect(slot)
        self.addAction(a)
        return a

    def _build_toolbar(self) -> None:
        # One compact row like GoldenDict: navigation · the dictionary bar (icons
        # only) · tools on the right. The search box lives in the left pane.
        tb = QToolBar(t("Araç çubuğu"))
        tb.setMovable(False)
        tb.setObjectName("main_toolbar")
        tb.setIconSize(QSize(18, 18))
        tb.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonIconOnly)
        self.addToolBar(tb)
        self.toolbar = tb
        self.back_action = self._act(t("Geri"), self._nav_back, "Alt+Left", "back", tip=t("Geri (Alt+←)"))
        self.fwd_action = self._act(t("İleri"), self._nav_forward, "Alt+Right", "forward", tip=t("İleri (Alt+→)"))
        tb.addAction(self.back_action)
        tb.addAction(self.fwd_action)
        tb.addSeparator()
        # the From / To filter (0.3.3): only one pair's dictionaries searched
        p = self.prefs
        self.query_manager.set_pair_filter(str(p["state.pair_from"] or ""), str(p["state.pair_to"] or ""),
                                           bool(p["state.pair_both"]))
        self.pair_button = PairButton(self.query_manager, self)
        self.pair_button.changed.connect(self._set_pair_filter)
        tb.addWidget(self.pair_button)
        self._init_groups()  # 0.4.3
        self.group_button = GroupButton(self.groups, self)
        self.group_button.changed.connect(self._set_group)
        self.group_button.edit_requested.connect(self._edit_groups)
        self.group_button.action = tb.addWidget(self.group_button)
        self.group_button.refresh()
        # the dictionary bar: one icon per dictionary (click = go to its
        # article, Ctrl+click = on / off, right click = menu, drag = order)
        self.dict_strip = DictionaryStrip()
        self.dict_strip.jump_requested.connect(self._jump_to_dictionary)
        self.dict_strip.solo_requested.connect(self._solo_dictionary)
        self.dict_strip.toggle_requested.connect(
            lambda n: self._set_dictionary_enabled(n, not self.query_manager.is_enabled(n)))
        self.dict_strip.menu_requested.connect(self._dictionary_menu)
        self.dict_strip.moved.connect(self._move_dictionary_before)
        self.dict_strip.enable_all_requested.connect(lambda: self._enable_all(True))
        self.dictionary_bar = tb.addWidget(self.dict_strip)
        spacer = QWidget()
        spacer.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        tb.addWidget(spacer)
        self.learn_action = self._act(t("Resimli dersler"), self._learn, "Ctrl+Shift+E", "learn",
                                      tip=t("Resimli dersler") + " (Ctrl+Shift+E)")
        self.random_action = self._act(t("Rastgele"), self._random_word, "Ctrl+R", "random", tip=t("Rastgele kelime (Ctrl+R)"))
        tb.addAction(self.learn_action)
        # the days in a row beside it (0.4.5): a click opens today's lesson
        self.streak_button = QToolButton(self)
        self.streak_button.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self.streak_button.setAutoRaise(True)
        self.streak_button.clicked.connect(lambda: self._learn())
        tb.addWidget(self.streak_button)
        self._refresh_streak()
        self._streak_timer = QTimer(self)  # midnight passes while dictz is open
        self._streak_timer.timeout.connect(self._refresh_streak)
        self._streak_timer.start(10 * 60_000)
        tb.addAction(self.random_action)
        # like GoldenDict's "Pronounce word", but every sound of the page (0.3.2):
        # each press plays the next one (first, second, … and round again); the
        # arrow lists them by dictionary with what each one says (BrE, AmE, an
        # example …), and the tooltip / status bar tell which one plays
        self._sounds: list[tuple[str, str, str]] = []  # (dictionary, file, label)
        self._sound_pos = -1
        self.sound_action = self._act(t("Sesi çal"), self._play_next_sound, "Alt+S", "sound",
                                      tip=t("Sesi çal") + " (Alt+S)")
        self.sound_action.setEnabled(False)
        self.sound_menu = QMenu(self)
        self.sound_menu.aboutToShow.connect(self._fill_sound_menu)
        self.sound_button = QToolButton(self)
        self.sound_button.setDefaultAction(self.sound_action)
        self.sound_button.setMenu(self.sound_menu)
        self.sound_button.setPopupMode(QToolButton.ToolButtonPopupMode.MenuButtonPopup)
        self.sound_button.setAutoRaise(True)
        tb.addWidget(self.sound_button)
        self.favorite_action = self._act(t("Favori"), self._toggle_favorite_current, "Ctrl+D", "star", checkable=True,
                                         tip=t("Favori (Ctrl+D)"))
        tb.addAction(self.favorite_action)
        tb.addSeparator()
        self.zoom_out_action = self._act(t("Küçült"), self._zoom_out, "Ctrl+-", "zoom-out", tip=t("Küçült (Ctrl+-)"))
        self.zoom_reset_action = self._act(t("Normal boyut"), self._zoom_reset, "Ctrl+0", "zoom-reset",
                                           tip=t("Normal boyut (Ctrl+0)"))
        self.zoom_in_action = self._act(t("Büyüt"), self._zoom_in, "Ctrl+=", "zoom-in", tip=t("Büyüt (Ctrl+=)"))
        tb.addAction(self.zoom_out_action)
        tb.addAction(self.zoom_reset_action)
        tb.addAction(self.zoom_in_action)
        self._build_theme_menu()
        self.theme_action = self._act(t("Tema"), lambda: None, None, "theme", tip=t("Tema"))
        self.theme_action.setMenu(self.theme_menu)
        tb.addAction(self.theme_action)

        tbtn = tb.widgetForAction(self.theme_action)
        if isinstance(tbtn, QToolButton):
            tbtn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        tb.addSeparator()
        self.scan_action = self._act(t("Tarama"), self.set_scan, None, "scan", checkable=True,
                                     tip=t("Tarama penceresi: başka uygulamada kopyalanan / seçilen kelimeyi çevirir"))
        tb.addAction(self.scan_action)
        self.center_action = self._act(t("Sözlükler"), lambda: self.open_center(0), None, "center",
                                       tip=t("Sözlükler: listem, klasörler, sözlük indir, kaynaklar, içe / dışa aktar, "
                                             "ayarlar (Ctrl+M)"))
        tb.addAction(self.center_action)
        self.prefs_action = self._act(t("Tercihler"), self._open_preferences, "Ctrl+,", "settings",
                                      tip=t("Tercihler (Ctrl+,)"))
        tb.addAction(self.prefs_action)
        self._build_language_button(tb)

    def _restyle_icons(self) -> None:
        """Draw every toolbar icon again in the theme's colour."""
        icons.set_color(themes.icon_color(self.prefs))
        for a, name in self._iconed:
            a.setIcon(icons.icon(name))
        if getattr(self, "favorite_action", None) is not None:
            self.favorite_action.setIcon(icons.icon("star-filled" if self.favorite_action.isChecked() else "star"))
        self.sidebar.restyle_icons()

    def _refresh_dictionary_bar(self) -> None:
        qm = self.query_manager
        self.dict_strip.set_dictionaries([(n, qm.is_enabled(n)) for n in qm.loaded_names()
                                          if qm.passes_filter(n) and qm.in_group(n)],
                                         t("Bu dil çiftinde sözlük yok") if any(qm.pair_filter[:2])
                                         else t("Bu grupta sözlük yok") if qm.group_ids is not None
                                         else t("Sözlük yok — Ctrl+O ile ekleyin"))
        if getattr(self, "pair_button", None) is not None:
            self.pair_button.refresh()

    def _set_pair_filter(self, lang_from: str, lang_to: str, both: bool) -> None:
        """The From / To filter changed: search and show only that pair."""
        self.query_manager.set_pair_filter(lang_from, lang_to, both)
        self.prefs.set("state.pair_from", lang_from)
        self.prefs.set("state.pair_to", lang_to)
        self.prefs.set("state.pair_both", bool(both))
        self._refresh_dictionary_bar()
        self._rerun_current()

    def _edit_langs(self, name: str) -> None:
        """Right click → Sözlük ayarları…: a dictionary's languages and kind by hand."""
        if LangsDialog(self.query_manager, name, self).exec():
            dicticons.clear_cache()
            self._refresh_dictionaries()
            self._refresh_dictionary_bar()
            for v in self.tabs.views():  # article headers show the new pair
                if v.entries:
                    v.show_entries(v.word, v.entries)

    def _build_sidebar(self) -> None:
        self.sidebar = Sidebar(self)
        self.search_box = self.sidebar.search_pane.box
        self.search_box.setPlaceholderText(t("Bir kelime ara…   (Ctrl+F)"))
        self.search_box.textChanged.connect(self._on_search_text_changed)
        self.search_box.returnPressed.connect(self._run_search_explicit)
        self.sidebar.search_requested.connect(self._run_search_explicit)
        self.search_box.installEventFilter(self)
        self.suggestions = self.sidebar.search_pane.list
        self.suggestions.itemActivated.connect(self._on_suggestion_activated)
        self.suggestions.itemClicked.connect(self._on_suggestion_activated)
        self.sidebar.setObjectName("sidebar_dock")
        self.sidebar.word_selected.connect(self._open_word)
        self.sidebar.dictionary_toggled.connect(self._set_dictionary_enabled)
        self.sidebar.dictionary_activated.connect(self._show_dictionary_info)
        self.sidebar.manage_dictionaries_requested.connect(lambda: self.open_center(0))
        self.sidebar.dictionaries_reordered.connect(self._reorder_dictionaries)
        self.sidebar.dictionary_menu_requested.connect(self._dictionary_menu)
        self.sidebar.clear_history_requested.connect(self._clear_history)
        self.sidebar.history_remove_requested.connect(self._remove_history_word)
        self.sidebar.favorite_remove_requested.connect(self._remove_favorite)
        self.sidebar.favorite_menu_requested.connect(self._favorite_menu)
        self.sidebar.favorite_folder_chosen.connect(lambda _f: self._refresh_favorites_pane())
        self.sidebar.folder_rename_requested.connect(self._rename_folder)
        self.sidebar.export_favorites_requested.connect(lambda: self._export_items("favorites"))
        self.addDockWidget(Qt.DockWidgetArea.LeftDockWidgetArea, self.sidebar)
        self.sidebar.setMinimumWidth(170)
        self.resizeDocks([self.sidebar], [230], Qt.Orientation.Horizontal)

    def _build_found_in(self) -> None:
        dock = QDockWidget(t("Bulunduğu sözlükler"), self)
        dock.setObjectName("found_in_dock")
        self.found_list = QListWidget()
        self.found_list.setObjectName("compact_list")
        self.found_list.setIconSize(QSize(16, 16))
        self.found_list.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.found_list.setTextElideMode(Qt.TextElideMode.ElideRight)
        self.found_list.itemClicked.connect(self._on_found_in_clicked)
        # drag a dictionary up or down = change the order of all results
        self.found_list.setDragDropMode(QAbstractItemView.DragDropMode.InternalMove)
        self.found_list.setDefaultDropAction(Qt.DropAction.MoveAction)
        self.found_list.model().rowsMoved.connect(lambda *_a: QTimer.singleShot(0, self._found_in_reordered))
        self.found_list.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.found_list.customContextMenuRequested.connect(self._found_in_menu)
        dock.setWidget(self.found_list)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, dock)
        dock.setMinimumWidth(140)
        self.resizeDocks([dock], [200], Qt.Orientation.Horizontal)
        self.found_dock = dock

    def _build_statusbar(self) -> None:
        sb = self.statusBar()
        self.progress = LoadProgress()
        self.progress.stop_requested.connect(self._stop_loading)
        self.timing_label = QLabel("")
        self.dict_count_label = QLabel(t("0 sözlük"))
        self.zoom_label = QLabel("100%")
        sb.setSizeGripEnabled(False)
        sb.addWidget(self.timing_label)  # left: the last search
        sb.addPermanentWidget(self.progress)
        sb.addPermanentWidget(self.dict_count_label)  # right: the list and the zoom
        sb.addPermanentWidget(self.zoom_label)

    def _build_menus(self) -> None:
        mb = self.menuBar()
        m = mb.addMenu(t("&Dosya"))
        m.addAction(self._act(t("Makaleyi HTML olarak &kaydet…"), self._save_article, "Ctrl+S", "save"))
        m.addAction(self._act(t("Makaleyi yazdır…"), self._print_article, "Ctrl+P"))
        ex = m.addMenu(icon("upload"), t("Dışa / içe aktar"))
        ex.addAction(self._act(t("Favorileri dışa aktar…"), lambda: self._export_items("favorites")))
        ex.addAction(self._act(t("Favorileri içe aktar…"), lambda: self._import_items("favorites")))
        ex.addSeparator()
        ex.addAction(self._act(t("Geçmişi dışa aktar…"), lambda: self._export_items("history")))
        ex.addAction(self._act(t("Geçmişi içe aktar…"), lambda: self._import_items("history")))
        m.addSeparator()
        m.addAction(self._act(t("Masaüstü kısayolu oluştur"), self._create_shortcuts))
        m.addAction(self._act(t("Çı&kış"), self.quit_app, "Ctrl+Q"))

        e = mb.addMenu(t("&Düzen"))
        e.addAction(self._act(t("Kelimeyi kopyala"), self._copy_current_word, "Ctrl+Shift+C", "copy"))
        e.addAction(self._act(t("Makaleyi metin olarak kopyala"), self._copy_article, "Ctrl+Shift+A"))
        e.addAction(self._act(t("Anki'ye kart olarak gönder"), lambda: self._send_to_anki(), "Ctrl+Shift+N"))
        e.addSeparator()
        e.addAction(self._act(t("Arama kutusuna odaklan"), self._focus_search, "Ctrl+F"))
        e.addAction(self._act(t("Makalelerin içinde ara…"), lambda: self._article_search(), "Ctrl+Shift+S", "search"))
        e.addAction(self.learn_action)
        e.addAction(self._act(t("Ekran klavyesi"), self.sidebar.toggle_keyboard, "Ctrl+Shift+K", "keyboard"))
        e.addAction(self._act(t("Sayfada bul…"), self._open_find, "Ctrl+Shift+F"))
        e.addAction(self._act(t("Sonraki eşleşme"), lambda: self._find(False), "F3"))
        e.addAction(self._act(t("Önceki eşleşme"), lambda: self._find(True), "Shift+F3"))
        e.addSeparator()
        e.addAction(self.prefs_action)

        v = mb.addMenu(t("&Görünüm"))
        v.addAction(self._act(t("Yeni sekme"), lambda: self.tabs.new_tab(), "Ctrl+T", "new"))
        v.addAction(self._act(t("Sekmeyi kapat"), self.tabs.close_current_tab, "Ctrl+W", "close"))
        v.addAction(self._act(t("Tüm makaleleri aç"), lambda: self._all_open(True)))
        v.addAction(self._act(t("Tüm makaleleri kapat"), lambda: self._all_open(False)))
        v.addSeparator()
        self.view_toggles: dict[str, QAction] = {}
        for key, label, sc in [
            ("appearance.show_toolbar", t("Araç çubuğu"), None),
            ("appearance.show_dictionary_bar", t("Sözlük çubuğu"), None),
            ("appearance.show_sidebar", t("Yan panel"), "Ctrl+B"),
            ("appearance.show_found_in", t("Bulunduğu sözlükler"), None),
            ("appearance.show_statusbar", t("Durum çubuğu"), None),
        ]:
            a = self._act(label, lambda on, k=key: self._toggle_pref(k, on), sc, checkable=True)
            self.view_toggles[key] = a
            v.addAction(a)
        v.addSeparator()
        self.fullscreen_action = self._act(t("Tam ekran"), self._toggle_fullscreen, "F11", checkable=True)
        v.addAction(self.fullscreen_action)
        self.ontop_action = self._act(t("Her zaman üstte"), lambda on: self._toggle_pref("general.always_on_top", on),
                                      checkable=True)
        v.addAction(self.ontop_action)
        v.addAction(self.scan_action)
        v.addAction(self._act(t("Panodaki kelimeyi tarama penceresinde ara"), lambda: self.popup_lookup("")))
        v.addSeparator()
        v.addAction(self.zoom_in_action)
        v.addAction(self.zoom_out_action)
        v.addAction(self._act(t("Yakınlaştırmayı sıfırla"), self._zoom_reset, "Ctrl+0"))
        v.addAction(self._act(t("Kendi makale stilin (article.css)…"), self._open_user_css))
        v.addMenu(self.theme_menu)

        g = mb.addMenu(t("&Git"))
        g.addAction(self.back_action)
        g.addAction(self.fwd_action)
        g.addAction(self.random_action)
        g.addAction(self._act(t("Sonraki sekme"), lambda: self._cycle_tab(1), "Ctrl+Tab"))
        g.addAction(self._act(t("Önceki sekme"), lambda: self._cycle_tab(-1), "Ctrl+Shift+Tab"))

        # everything about dictionaries; the Dictionaries window (Ctrl+M) has the rest
        d = self.dict_menu = mb.addMenu(t("&Sözlükler"))
        from .dictionary_center import (
            TAB_CATALOG,
            TAB_FOLDERS,
            TAB_MINE,
            TAB_SETTINGS,
            TAB_SOURCES,
            TAB_TRANSFER,
        )

        d.addAction(self._act(t("&Sözlükler…"), lambda: self.open_center(TAB_MINE), "Ctrl+M", "dict"))
        d.addSeparator()
        d.addAction(self._act(t("Sözlük &Ekle…"), self._add_dictionary_dialog, "Ctrl+O", "open"))
        d.addAction(self._act(t("&Klasör Ekle…"), self._add_folder_dialog, "Ctrl+Shift+O", "folder"))
        d.addAction(self._act(t("Bağlantıdan sözlük ekle…"), self._add_from_link, "Ctrl+Shift+L", "link"))
        d.addAction(self._act(t("Sözlük klasörleri…"), lambda: self.open_center(TAB_FOLDERS)))
        d.addSeparator()
        d.addAction(self._act(t("Dillerimi seç, sözlükleri kur…"), self._tour))
        d.addAction(self._act(t("Sözlük indir (katalog)…"), lambda: self.open_center(TAB_CATALOG), "Ctrl+Shift+M",
                              "center"))
        d.addAction(self._act(t("Kaynaklar (sunucular)…"), lambda: self.open_center(TAB_SOURCES), None, "server"))
        d.addAction(self._act(t("Kurulumu dışa / içe aktar…"), lambda: self.open_center(TAB_TRANSFER), None, "upload"))
        d.addSeparator()
        d.addAction(self._act(t("Kelime listesi…"), lambda: self._headwords()))
        d.addAction(self._act(t("İstatistikler…"), self._stats))
        d.addAction(self._act(t("Grupları düzenle…"), self._edit_groups))
        d.addAction(self._act(t("Kendi sözlüğünü yap…"), self._own_dictionary, None, "new"))
        d.addAction(self._act(t("Dönüştür veya birleştir…"), lambda: self._convert_dialog()))
        d.addSeparator()
        d.addAction(self._act(t("Tümünü etkinleştir"), lambda: self._enable_all(True)))
        d.addAction(self._act(t("Tümünü devre dışı bırak"), lambda: self._enable_all(False)))
        d.addSeparator()
        d.addAction(self._act(t("Sözlük ayarları…"), lambda: self.open_center(TAB_SETTINGS), None, "settings"))

        h = mb.addMenu(t("&Yardım"))
        h.addAction(self._act(t("Kısayollar"), self._show_shortcuts, "F1", "help"))
        h.addAction(self._act(t("Komut satırı (CLI)"), self._show_cli_help))
        h.addAction(self._act(t("Sorunları bul ve onar…"), self._repair_dialog))
        h.addAction(self._act(t("Sorun bildir…"), self._report_dialog))
        h.addAction(self._act(t("Güncellemeleri denetle…"), lambda: self._check_updates(silent=False)))
        h.addAction(self._act(t("Veri klasörünü aç"), self._open_data_dir, None, "folder"))
        h.addSeparator()
        h.addAction(self._act(t("&Hakkında"), self._about))

    def _build_shortcuts(self) -> None:
        QShortcut(QKeySequence("Escape"), self.find_bar).activated.connect(self._close_find)
        for i in range(10):  # Alt+0 = every dictionary, Alt+1 … 9 = the groups in order (0.4.4)
            QShortcut(QKeySequence(f"Alt+{i}"), self).activated.connect(lambda i=i: self._group_key(i))

    def eventFilter(self, obj, event):  # noqa: N802
        from PySide6.QtCore import QEvent

        if obj is self.search_box and event.type() == QEvent.Type.FocusIn and self.prefs["search.select_all_on_focus"]:
            QTimer.singleShot(0, self.search_box.selectAll)
        if obj is self.search_box and event.type() == QEvent.Type.KeyPress and self.suggestions.count():
            if event.key() == Qt.Key.Key_Down:
                self.suggestions.setFocus()
                self.suggestions.setCurrentRow(0)
                return True
            if event.key() == Qt.Key.Key_Escape:
                self.suggestions.clearSelection()
                return True
        return super().eventFilter(obj, event)

    # ================================================================ loading
    def start_loading(self) -> None:
        """Open dictionaries from the list, scan the dictionary folders and add
        files given on the command line — all in the background (worker
        processes read new or changed files, several at once)."""
        qm = self.query_manager
        store = qm.index_store
        rows = [dict(r) for r in store.list_dictionaries(enabled_only=False)] if store else []
        scans = []
        if self.prefs["dictionaries.scan_on_startup"]:
            # every folder with its own "subfolders" box; unchanged folders come
            # from scan_cache.json (not listed again)
            prefs = self.prefs
            data = Path(store.db_path).parent if store else None
            scans.append(lambda: scan_sources(prefs, data))
        files = [f for f in self.startup_files if is_dictionary_file(f)]
        if store is None or (not rows and not scans and not files):
            self._loading_finished()
            return
        self._start_job(rows=rows, files=files, scans=scans, finished=self._loading_finished,
                        background=bool(self.prefs["general.load_in_background"]))

    def _start_job(self, *, rows=(), files=(), scans=(), rebuild=(), finished=None, background=True) -> None:
        from ..core.loading import LoadJob

        store = self.query_manager.index_store
        job = LoadJob(Path(store.db_path), rows=rows, files=files, scans=scans,
                      reindex_changed=bool(self.prefs["dictionaries.reindex_on_change"]),
                      workers=int(self.prefs["dictionaries.build_workers"]))
        job.add(rebuild=rebuild)
        self._loaded_count = 0
        self._load_errors = []
        self._loader = DictionaryLoader(job, self)
        self._loader.loaded.connect(self._on_dictionary_loaded)
        self._loader.failed.connect(self._on_load_failed)
        self._loader.progress.connect(self.progress.show_state)
        self._loader.finished.connect(finished or self._extra_loading_finished)
        if background:
            self._loader.start()
        else:
            self._loader.run()
            (finished or self._extra_loading_finished)()

    def _job_running(self) -> bool:
        return self._loader is not None and self._loader.isRunning()

    def _queue_work(self, files=(), scans=(), rebuild=()) -> None:
        """More work: the running job takes it, else a new job starts."""
        if self.query_manager.index_store is None:
            return
        if self._job_running() and self._loader.job.add(files=files, scans=scans, rebuild=rebuild):
            return
        self._start_job(files=files, scans=scans, rebuild=rebuild)

    def _stop_loading(self) -> None:
        if self._job_running():
            self._loader.job.cancel()

    def _on_load_failed(self, path: str, error: str) -> None:
        """A dictionary of the list could not be opened: it stays in the list
        (marked ⚠ in the sidebar and the dictionary manager), never dropped."""
        self._load_errors.append(f"{path}: {error}")
        store = self.query_manager.index_store
        row = store.registry.by_path(path) if store is not None else None
        if row is not None:
            self.query_manager.note_failed(row["name"], error)
        self._refresh_soon()

    def load_new_files(self, files: list[Path]) -> None:
        """Add dictionary files that are not in the list yet, in the background."""
        from ..storage.registry import norm_path

        store = self.query_manager.index_store
        known = {norm_path(r["path"]) for r in store.list_dictionaries(enabled_only=False)} if store else set()
        new = [f for f in files if norm_path(f) not in known]
        if not new:
            self.statusBar().showMessage(t("Yeni sözlük yok"), 4000)
            return
        self._queue_work(files=new)

    def _extra_loading_finished(self) -> None:
        self.progress.hide()
        self._refresh_dictionaries()
        if self._load_errors:
            self.statusBar().showMessage(t("{n} sözlük açılamadı:", n=len(self._load_errors)) + " "
                                         + "; ".join(self._load_errors), 12000)
        elif self._loaded_count:
            self.statusBar().showMessage(t("{n} sözlük eklendi", n=self._loaded_count), 4000)
        else:
            self.statusBar().showMessage(t("Yeni sözlük yok"), 4000)

    def rescan_folders(self, prefs=None) -> None:
        """Scan every dictionary folder now (in the background) and add the new files."""
        store = self.query_manager.index_store
        p = prefs or self.prefs
        data = Path(store.db_path).parent if store else None
        self._queue_work(scans=[lambda: scan_sources(p, data)])

    def rebuild_dictionaries(self, names: list[str]) -> None:
        """Read dictionaries' files again (new article store + headword index),
        in the background; each keeps its place and stays usable after."""
        qm = self.query_manager
        work = []
        for n in names:
            d = qm.dictionaries.get(n)
            if d is None:
                continue
            if hasattr(d, "suspend"):
                d.suspend()  # Windows: the store file must be closed to be replaced
            work.append((n, str(d.metadata.file_path), qm.is_enabled(n)))
        if work:
            self._queue_work(rebuild=work)

    def _on_dictionary_loaded(self, dictionary, path: str, enabled: bool, replaced: str = "") -> None:
        self.query_manager.attach(dictionary, path, enabled)
        self._loaded_count += 1
        self._refresh_soon()

    def _refresh_soon(self) -> None:
        """Many dictionaries arrive at once: rebuild the lists at most ~3× a second."""
        if not hasattr(self, "_refresh_timer"):
            self._refresh_timer = QTimer(self)
            self._refresh_timer.setSingleShot(True)
            self._refresh_timer.timeout.connect(self._refresh_dictionaries)
        if not self._refresh_timer.isActive():
            self._refresh_timer.start(300)

    def _loading_finished(self) -> None:
        # the order comes from dictionaries.json; nothing to write back here
        self.progress.hide()
        self._loading_done = True
        self._refresh_dictionaries()
        QTimer.singleShot(400, self._first_run)
        if not self.tabs.current_word():  # the welcome page: ready, and the word of the day
            QTimer.singleShot(0, lambda: self.tabs.current_word() or self.tabs.current_view().show_welcome())
        if self._pending_popup is not None:
            word, self._pending_popup = self._pending_popup, None
            QTimer.singleShot(0, lambda: self.popup_lookup(word))
        if self._load_errors:
            self.statusBar().showMessage(t("{n} sözlük açılamadı:", n=len(self._load_errors)) + " " + "; ".join(self._load_errors),
                                         12000)
        elif self._loaded_count:
            self.statusBar().showMessage(t("{n} sözlük yüklendi", n=self._loaded_count), 4000)
        else:
            self.statusBar().clearMessage()
        if self.prefs["general.restore_tabs"] and self.prefs["state.open_tabs"]:
            words = [w for w in self.prefs["state.open_tabs"] if isinstance(w, str) and w]
            if words:
                first = True
                for w in words:
                    entries = self._search_with_fallback(w)[0]
                    if first:
                        self.tabs.show_in_current(w, self._with_media(entries))
                        first = False
                    else:
                        self.tabs.show_in_new_tab(w, self._with_media(entries))
                    self._remember_sounds(entries)
                self.tabs.setCurrentIndex(min(int(self.prefs["state.current_tab"]), self.tabs.count() - 1))
                # the sound button, star and found-in of the restored page (0.3.3):
                # setCurrentIndex says nothing when the index does not change
                self._on_current_tab_word_changed(self.tabs.current_word())
                return
        if self.search_box.text().strip():
            self._run_search()

    # ================================================================ prefs
    def apply_prefs(self) -> None:
        p = self.prefs
        app = QApplication.instance()
        if app is not None:
            app.setStyleSheet(themes.qss(p))
            if p["appearance.ui_font_family"]:
                app.setFont(QFont(p["appearance.ui_font_family"], int(p["appearance.ui_font_size"])))
        self.tabs.apply_prefs()
        self._restyle_icons()
        self.toolbar.setVisible(p["appearance.show_toolbar"])
        self.dictionary_bar.setVisible(p["appearance.show_dictionary_bar"])
        self.sidebar.setVisible(p["appearance.show_sidebar"])
        self.found_dock.setVisible(p["appearance.show_found_in"])
        self.statusBar().setVisible(p["appearance.show_statusbar"])
        if getattr(self, "_volume", None) is not None and self._volume.value() != int(p["audio.volume"]):
            self._volume.blockSignals(True)
            self._volume.setValue(int(p["audio.volume"]))
            self._volume.blockSignals(False)
        area = Qt.DockWidgetArea.RightDockWidgetArea if p["appearance.sidebar_side"] == "right" \
            else Qt.DockWidgetArea.LeftDockWidgetArea
        if self.dockWidgetArea(self.sidebar) != area:
            self.addDockWidget(area, self.sidebar)
        for key, a in self.view_toggles.items():
            a.blockSignals(True)
            a.setChecked(bool(p[key]))
            a.blockSignals(False)
        self.ontop_action.blockSignals(True)
        self.ontop_action.setChecked(bool(p["general.always_on_top"]))
        self.ontop_action.blockSignals(False)
        on_top = bool(self.windowFlags() & Qt.WindowType.WindowStaysOnTopHint)
        if on_top != bool(p["general.always_on_top"]):
            visible = self.isVisible()
            self.setWindowFlag(Qt.WindowType.WindowStaysOnTopHint, bool(p["general.always_on_top"]))
            if visible:
                self.show()
        self.theme_actions.get(p["appearance.theme"], self.theme_actions["auto"]).setChecked(True)
        self._update_zoom_label()
        self._refresh_dictionaries()
        self._apply_scan_prefs()
        self._apply_extras_prefs()
        if p["general.autostart"] != getattr(self, "_autostart_synced", None):
            self._autostart_synced = p["general.autostart"]
            self._sync_autostart()

    def _toggle_pref(self, key: str, on: bool) -> None:
        self.prefs.set(key, on, save=True)
        self.apply_prefs()

    def _open_preferences(self) -> None:
        dlg = PreferencesDialog(self.prefs, self)
        before = (list(self.prefs["dictionaries.folders"]), list(self.prefs["dictionaries.flat_folders"]))
        scale_before = int(self.prefs["appearance.ui_scale"])
        dlg.preferences_changed.connect(lambda _p: self.apply_prefs())
        dlg.action_requested.connect(lambda a: self._on_prefs_action(a, dlg))
        dlg.exec()
        after = (list(self.prefs["dictionaries.folders"]), list(self.prefs["dictionaries.flat_folders"]))
        if after != before:
            self.rescan_folders()  # new folders: their dictionaries are added now
        if int(self.prefs["appearance.ui_scale"]) != scale_before and QMessageBox.question(
                self, t("Arayüz ölçeği"),
                t("Yeni arayüz ölçeği dictz yeniden başlayınca uygulanır. Şimdi yeniden başlatılsın mı?"),
        ) == QMessageBox.StandardButton.Yes:
            self._restart_requested = True  # Qt reads the scale only at start; tabs are restored
            self.quit_app()

    def _on_prefs_action(self, action: str, dlg=None) -> None:
        if action == "rescan":
            self.rescan_folders(dlg.draft if dlg is not None else None)
        elif action == "open_data":
            self._open_data_dir()
        elif action == "open_voices":
            from ..core import voices

            QDesktopServices.openUrl(QUrl.fromLocalFile(str(voices.folder(self.prefs))))
        elif action == "reindex":
            # every dictionary read again, in the background (progress in the status bar)
            self.rebuild_dictionaries(list(self.query_manager.dictionaries))
        elif action == "check_updates":
            self._check_updates(silent=False)
        elif action == "clear_history":
            self.history.clear_history()
            self._refresh_history_pane()
        elif action == "clear_favorites":
            self.history.clear_favorites()
            self._refresh_favorites_pane()

    # ================================================================ search
    def _on_search_text_changed(self, text: str) -> None:
        self._search_timer.start(int(self.prefs["search.debounce_ms"]))

    def _search_with_fallback(self, query: str, dictionaries: list[str] | None = None):
        from ..core import matching

        p = self.prefs
        limit = int(p["search.max_articles"])
        qm = self.query_manager
        rx = matching.regex_of(query)
        if rx is not None or matching.has_wildcard(query):
            # "/^un.*ly$/" (0.4.3), "app*", "c?t": the articles of every matching headword (the word list shows them too)
            entries = []
            for w in qm.regex_matches(rx, limit) if rx is not None else qm.wildcard_matches(query, limit):
                entries += qm.search(w, exact=True, dictionaries=dictionaries, max_articles=limit - len(entries))
                if len(entries) >= limit:
                    break
            return entries, []
        entries = self._case_filter(
            query, qm.search(query, exact=True, dictionaries=dictionaries, max_articles=limit))
        # kalemler → kalem, books → book, privet → привет (0.3.6)
        if not entries or p["morphology.always"]:
            entries += self._morph_entries(query, dictionaries, limit - len(entries), entries)
        if dictionaries is None:
            entries += self._sound_entries(query)
        if not entries and p["search.ignore_punctuation"]:
            # "ice-cream" → "ice cream", "icecream" (GoldenDict: ignore punctuation / whitespace)
            for w in qm.loose_matches(query):
                entries += qm.search(w, exact=True, dictionaries=dictionaries, max_articles=limit - len(entries))
                if len(entries) >= limit:
                    break
        if not entries and p["search.prefix_fallback"]:
            from ..core import fuzzy as _fz

            entries = _fz.closest_first(
                query, self.query_manager.search(query, exact=False, dictionaries=dictionaries, max_articles=limit),
                lambda e: e.headword)
            # "fuly" starts no real word: "did you mean fully" beats "fulyie"
            # (0.4.1; only when the candidate list is ready, never waits)
            if entries and p["search.fuzzy"]:
                near = qm.fuzzy(query, 1, float(p["search.fuzzy_cutoff"]), wait=False)
                if near and _fz.prefer_suggestion(query, [e.headword for e in entries], near[0][0]):
                    entries = []
        fuzzy = self._fuzzy(query) if not entries else []
        if not entries and " " in query:  # a phrase: its words, each a link (0.4.3)
            parts = qm.phrase_parts(query, self._alt_forms)
            fuzzy = [(w, 0.0) for w in parts] or fuzzy
        return entries, fuzzy

    def _case_filter(self, query: str, entries: list[DictionaryEntry]) -> list[DictionaryEntry]:
        """With search.ignore_case off, exact matches must match case too."""
        if self.prefs["search.ignore_case"]:
            return entries
        return [e for e in entries if e.headword == query]

    def _fuzzy(self, query: str) -> list[tuple[str, float]]:
        """"Did you mean" for ``query`` when the candidate list is ready;
        otherwise the suggestion thread works it out and the page is filled
        in when it answers (``_on_suggest_result``)."""
        p = self.prefs
        if not p["search.fuzzy"] or not query.strip():
            return []
        limit, cutoff = int(p["search.fuzzy_limit"]), float(p["search.fuzzy_cutoff"])
        got = self.query_manager.fuzzy(query, limit, cutoff, wait=False)
        if got is None:
            self._suggester.submit("fuzzy", query, self.query_manager.enabled_snapshot(),
                                   limit=limit, cutoff=cutoff)
            return []
        return got

    def _on_suggest_result(self, kind: str, query: str, result) -> None:
        if kind == "suggest":
            if self.search_box.text().strip() == query.strip():
                self._populate_suggestions(result)
        elif kind == "fuzzy" and result:
            # every page still showing "no result" for this word gets its "did you mean"
            for i in range(self.tabs.count()):
                v = self.tabs.widget(i)
                if getattr(v, "word", None) == query and not v.entries and not v.suggestions:
                    v.show_not_found(query, result)

    def _run_search(self) -> None:
        query = self.search_box.text().strip()
        p = self.prefs
        if len(query) < int(p["search.min_chars"]):
            self._show_recent_in_word_list()
            return
        fill = int(p["search.fuzzy_fill_below"]) if p["search.fuzzy"] else 0
        # the word list fills in when the suggestion thread answers (never blocks typing)
        self._suggester.submit(
            "suggest", query, self.query_manager.enabled_snapshot(), limit=int(p["search.suggestion_limit"]),
            fuzzy_fill_below=fill, fuzzy_limit=int(p["search.fuzzy_limit"]),
            fuzzy_cutoff=float(p["search.fuzzy_cutoff"]), ignore_punctuation=bool(p["search.ignore_punctuation"]))
        if not p["search.live"] or "*" in query or "?" in query or query.startswith("/"):
            return
        started = time.perf_counter()
        limit = int(p["search.max_articles"])
        entries = self._case_filter(query, self.query_manager.search(query, exact=True, max_articles=limit))
        # 0.3.7: no base forms while typing (dozens of look-ups in every
        # dictionary on each letter made typing slow); Enter / double click do it
        entries += self._sound_entries(query, forms=False)
        if entries:
            self._display_in_current(query, entries, None, started)
            self._push_nav(query)

    def _run_search_explicit(self) -> None:
        if self.prefs["search.enter_new_tab"]:
            self._run_search_new_tab()
            return
        query = self.search_box.text().strip()
        if not query:
            return
        started = time.perf_counter()
        entries, fuzzy = self._search_with_fallback(query)
        self._display_in_current(query, entries, fuzzy, started)
        self._push_nav(query)

    def _run_search_new_tab(self) -> None:
        query = self.search_box.text().strip()
        if not query:
            return
        started = time.perf_counter()
        entries, fuzzy = self._search_with_fallback(query)
        self.tabs.show_in_new_tab(query, self._with_media(entries), fuzzy)
        self._after_display(query, entries, started)
        self._push_nav(query)

    def _populate_suggestions(self, items: list[Suggestion]) -> None:
        self.suggestions.clear()
        for s in items:
            it = QListWidgetItem(f"≈ {s.word}" if s.fuzzy else s.word, self.suggestions)
            it.setData(Qt.ItemDataRole.UserRole, s.word)
            if s.fuzzy:
                font = it.font()
                font.setItalic(True)
                it.setFont(font)
                it.setToolTip(t("Benzer kelime (bulanık eşleşme)"))

    def _show_recent_in_word_list(self) -> None:
        """An empty search box: the word list shows the last searched words."""
        self.suggestions.clear()
        for w in self.history.recent(30):
            it = QListWidgetItem(icons.icon("history"), w, self.suggestions)
            it.setData(Qt.ItemDataRole.UserRole, w)

    def _on_suggestion_activated(self, item: QListWidgetItem) -> None:
        word = item.data(Qt.ItemDataRole.UserRole) or item.text()
        self.search_box.blockSignals(True)
        self.search_box.setText(word)
        self.search_box.blockSignals(False)
        self._open_word(word)

    def _resource(self, dictionary: str, name: str) -> bytes | None:
        """A file of the dictionary (its style sheet, 0.4.4)."""
        r = self.query_manager.media(dictionary)
        try:
            return r.read(name) if r is not None else None
        except OSError:
            return None

    def _with_media(self, entries: list[DictionaryEntry]) -> list[DictionaryEntry]:
        out = []
        show_images = self.prefs["article.show_images"]
        for e in entries:
            resolver = self.query_manager.media(e.dictionary_id) if show_images else None
            definition = rewrite_media_html(e.definition, e.dictionary_id, resolver)
            out.append(DictionaryEntry(e.headword, definition, e.dictionary_id, e.score))
        return out

    def _display_in_current(self, word: str, entries: list[DictionaryEntry],
                            fuzzy: list[tuple[str, float]] | None = None, started: float | None = None) -> None:
        if not entries and fuzzy is None:
            fuzzy = self._fuzzy(word) if word else []
        self.tabs.show_in_current(word, self._with_media(entries), fuzzy)
        self._after_display(word, entries, started)

    def _after_display(self, word: str, entries: list[DictionaryEntry], started: float | None) -> None:
        self._schedule_online(word)
        self._update_favorite_button(word)
        self._remember_sounds(entries)
        self._update_sound_button()
        self._refresh_found_in(entries)
        if started is not None:
            ms = (time.perf_counter() - started) * 1000
            n = len({e.dictionary_id for e in entries})
            self.timing_label.setText(t("{n} madde · {m} sözlük", n=len(entries), m=n) + f" · {ms:.0f} ms")
        if word and entries:
            if self.prefs["history.enabled"]:
                self.history.record(word)
                self._refresh_history_pane()
            self._auto_sound(entries)

    def _remember_sounds(self, entries: list[DictionaryEntry]) -> None:
        """The page's sounds, from the articles before their links were
        rewritten for the viewer; kept on the view, so every tab has its own."""
        v = self.tabs.current_view()
        if v is not None:
            v.dz_sounds = [(e.dictionary_id, name, label)
                           for e in entries for name, label in article_sounds(e.definition)]

    def _update_sound_button(self) -> None:
        v = self.tabs.current_view()
        self._sounds = list(getattr(v, "dz_sounds", []) or []) if v else []
        self._sound_pos = -1
        self.sound_action.setEnabled(bool(self._sounds) or bool(v and v.entries and self._voice_ready()))
        self._sound_tooltip()

    def _sound_text(self, i: int) -> str:
        d, _name, label = self._sounds[i]
        return f"{i + 1}/{len(self._sounds)} · {dicticons.title(d)} · {label}"

    def _sound_tooltip(self) -> None:
        if not self._sounds:
            tip = t("Sesi çal") + " (Alt+S)"
            if self.sound_action.isEnabled():
                tip += "\n" + t("Sözlükte ses yok: yapay zekâ sesiyle okunur")
        else:
            nxt = (self._sound_pos + 1) % len(self._sounds)
            tip = (t("Sesi çal") + " (Alt+S)\n" + t("Sıradaki: {s}", s=self._sound_text(nxt))
                   + "\n" + t("Ok: sayfadaki bütün sesler"))
        self.sound_action.setToolTip(tip)

    def _play_sound_at(self, i: int) -> None:
        if not self._sounds:
            v = self.tabs.current_view()
            if v is not None and v.entries and self._voice_ready():
                self._say_entry(v.entries[0])
            return
        self._sound_pos = i % len(self._sounds)
        d, name, _label = self._sounds[self._sound_pos]
        self._play_audio(d, name)
        self.statusBar().showMessage("🔊 " + self._sound_text(self._sound_pos), 5000)
        self._sound_tooltip()

    def _play_next_sound(self) -> None:
        self._play_sound_at(self._sound_pos + 1)

    def _fill_sound_menu(self) -> None:
        m = self.sound_menu
        m.clear()
        v = self.tabs.current_view()
        if v is not None and v.entries and self.prefs["voice.enabled"]:
            # the AI voice for the words of the page, one per dictionary (0.3.8)
            seen: set[str] = set()
            for e in v.entries:
                if e.headword in seen or len(seen) >= 6:
                    continue
                seen.add(e.headword)
                m.addAction(icon("sound"), t("Sesli oku: {word}", word=e.headword),
                            lambda e=e: self._say_entry(e))
            m.addSeparator()
        if not self._sounds:
            m.addAction(t("Bu sayfada ses yok")).setEnabled(False)
            return
        cur = self._sound_pos
        if cur >= 0:
            m.addAction(icon("sound"), t("Aynısını tekrar çal")
                        + f"  ({cur + 1}/{len(self._sounds)} · {self._sounds[cur][2]})",
                        lambda: self._play_sound_at(cur))
            m.addAction(t("Öncekini çal"), lambda: self._play_sound_at(cur - 1))
        m.addAction(t("Sonrakini çal") + " (Alt+S)", lambda: self._play_sound_at(cur + 1))
        m.addAction(t("İlk sesi çal"), lambda: self._play_sound_at(0))
        last_dict = None
        for i, (d, _name, label) in enumerate(self._sounds):
            if d != last_dict:
                # a heading per dictionary (addSection shows no text in most styles)
                m.addSeparator()
                head = m.addAction(dicticons.qicon(d), dicticons.title(d))
                f = head.font()
                f.setBold(True)
                head.setFont(f)
                head.setEnabled(False)
                last_dict = d
            a = m.addAction(f"{i + 1}. {label}", lambda i=i: self._play_sound_at(i))
            a.setCheckable(True)
            a.setChecked(i == cur)

    def _play_popup_sound(self) -> None:
        """The popup's sound button: the next sound of its page, like the toolbar's."""
        p = self.scan_popup
        sounds = getattr(p, "dz_sounds", []) if p else []
        if not sounds:
            view = p.view if p else None
            if view is not None and view.entries and self._voice_ready():
                self._say_entry(view.entries[0])
            return
        p.dz_sound_pos = (p.dz_sound_pos + 1) % len(sounds)
        d, name, label = sounds[p.dz_sound_pos]
        self._play_audio(d, name)
        p.sound.setToolTip(f"{t('Sesi çal')} — {p.dz_sound_pos + 1}/{len(sounds)} · {dicticons.title(d)} · {label}")

    def _auto_play(self, entries: list[DictionaryEntry]) -> bool:
        import re

        for e in entries:
            m = re.search(r'<object\b[^>]*\bdata="([^"]+)"', e.definition) or re.search(
                r'href="sound://([^"]+)"', e.definition)
            if m:
                self._play_audio(e.dictionary_id, m.group(1))
                return True
        return False

    def _auto_sound(self, entries: list[DictionaryEntry]) -> None:
        """The dictionary's first sound (``audio.auto_play``), else the AI voice (``voice.auto``, 0.3.8)."""
        if self.prefs["audio.auto_play"] and self._auto_play(entries):
            return
        if entries and self.prefs["voice.enabled"] and self.prefs["voice.auto"]:
            from ..core import voices

            if voices.available():
                self._say_entry(entries[0])

    def _open_word(self, word: str, dictionaries: list[str] | None = None, new_tab: bool = False) -> None:
        if not word:
            return
        self.search_box.blockSignals(True)
        self.search_box.setText(word)
        self.search_box.blockSignals(False)
        started = time.perf_counter()
        entries, fuzzy = self._search_with_fallback(word, dictionaries)
        if new_tab:
            self.tabs.show_in_new_tab(word, self._with_media(entries), fuzzy)
            self._after_display(word, entries, started)
        else:
            self._display_in_current(word, entries, fuzzy, started)
        self._push_nav(word)

    def _random_word(self) -> None:
        e = self.query_manager.random_entry()
        if e is None:
            self.statusBar().showMessage(t("Önce bir sözlük ekleyin."), 3000)
            return
        self._open_word(e.headword)

    # ================================================================ found-in
    def _refresh_found_in(self, entries: list[DictionaryEntry]) -> None:
        self.found_list.blockSignals(True)
        self.found_list.clear()
        self._found_names = []
        for i, (name, items) in enumerate(group_by_dictionary(entries)):
            shown = dicticons.title(name)
            it = QListWidgetItem(dicticons.qicon(name), f"{shown}  ({len(items)})" if len(items) > 1 else shown)
            it.setData(Qt.ItemDataRole.UserRole, i)
            it.setData(Qt.ItemDataRole.UserRole + 1, name)
            it.setToolTip(dicticons.look(name).tooltip() + "\n\n"
                          + t("Tıkla: makaleye git · Sürükle: sırayı değiştir · Sağ tık: menü"))
            self.found_list.addItem(it)
            self._found_names.append(name)
        self.found_list.blockSignals(False)

    def _on_found_in_clicked(self, item: QListWidgetItem) -> None:
        v = self.tabs.current_view()
        if v is not None:
            v.scroll_to_dictionary(int(item.data(Qt.ItemDataRole.UserRole)))

    # ================================================================ nav
    def _push_nav(self, word: str) -> None:
        if self._applying_nav or not word:
            return
        if self._nav_cursor >= 0 and self._nav_history[self._nav_cursor] == word:
            return
        self._nav_history = self._nav_history[: self._nav_cursor + 1]
        self._nav_history.append(word)
        self._nav_cursor = len(self._nav_history) - 1
        self._update_nav_buttons()

    def _nav_back(self) -> None:
        if self._nav_cursor <= 0:
            return
        self._nav_cursor -= 1
        self._apply_nav(self._nav_history[self._nav_cursor])

    def _nav_forward(self) -> None:
        if self._nav_cursor + 1 >= len(self._nav_history):
            return
        self._nav_cursor += 1
        self._apply_nav(self._nav_history[self._nav_cursor])

    def _apply_nav(self, word: str) -> None:
        self._applying_nav = True
        try:
            self._open_word(word)
        finally:
            self._applying_nav = False
            self._update_nav_buttons()

    def _update_nav_buttons(self) -> None:
        self.back_action.setEnabled(self._nav_cursor > 0)
        self.fwd_action.setEnabled(self._nav_cursor + 1 < len(self._nav_history))

    def _cycle_tab(self, delta: int) -> None:
        n = self.tabs.count()
        if n:
            self.tabs.setCurrentIndex((self.tabs.currentIndex() + delta) % n)

    def _on_current_tab_word_changed(self, word: str) -> None:
        self._update_favorite_button(word)
        self._update_sound_button()
        v = self.tabs.current_view()
        self._refresh_found_in(v.entries if v else [])

    def _article_menu(self, where, selected: str) -> None:
        """Right click in an article (0.3.4): look the selection up (here or in
        a new tab), add it to the favourites, copy it, look it up on the web;
        the page's word, sound and zoom without a selection."""
        from urllib.parse import quote

        sel = " ".join(selected.split())
        short = sel if len(sel) <= 30 else sel[:30] + "…"
        m = QMenu(self)
        v = self.tabs.current_view()
        if sel:
            m.addAction(icon("search"), t("Ara: {w}", w=short), lambda: self._open_word(sel))
            m.addAction(icon("new"), t("Yeni sekmede ara"), lambda: self._open_word(sel, new_tab=True))
            fav = self.history.is_favorite(sel)
            m.addAction(icon("star-filled" if fav else "star"),
                        t("Favorilerden çıkar") if fav else t("Favorilere ekle"),
                        lambda: self._toggle_favorite_word(sel))
            m.addAction(icon("copy"), t("Kopyala"), lambda: v.copy_selection() if v else None)
            m.addAction(icon("upload"), t("Anki'ye gönder"),
                        lambda: self._send_to_anki(self.tabs.current_word() or sel, sel))
            m.addSeparator()
            web = m.addMenu(icon("link"), t("Web'de ara"))
            for label, url in (("Google", "https://www.google.com/search?q={q}"),
                               ("Wikipedia", "https://en.wikipedia.org/wiki/Special:Search?search={q}"),
                               ("Wiktionary", "https://en.wiktionary.org/wiki/Special:Search?search={q}"),
                               ("Google Translate", "https://translate.google.com/?sl=auto&text={q}")):
                web.addAction(label, lambda u=url: QDesktopServices.openUrl(QUrl(u.format(q=quote(sel)))))
        else:
            word = self.tabs.current_word()
            if word:
                fav = self.history.is_favorite(word)
                m.addAction(icon("star-filled" if fav else "star"),
                            (t("Favorilerden çıkar") if fav else t("Favorilere ekle")) + f": {word}",
                            lambda: self._toggle_favorite_word(word))
            if word:
                m.addAction(icon("upload"), t("Anki'ye kart olarak gönder"), lambda: self._send_to_anki(word))
            if self._sounds:
                m.addAction(icon("sound"), t("Sesi çal") + " (Alt+S)", self._play_next_sound)
            m.addSeparator()
            m.addAction(icon("zoom-in"), t("Büyüt"), self._zoom_in)
            m.addAction(icon("zoom-out"), t("Küçült"), self._zoom_out)
        m.exec(where)

    def _toggle_favorite_word(self, word: str) -> None:
        now_fav = self.history.toggle_favorite(word)
        self.statusBar().showMessage((t("Favorilere eklendi") if now_fav else t("Favorilerden çıkarıldı")) + f": {word}",
                                     2500)
        self._update_favorite_button(self.tabs.current_word())
        self._refresh_favorites_pane()

    # ================================================================ favorites / history
    def _toggle_favorite_current(self) -> None:
        word = self.tabs.current_word() or self.search_box.text().strip()
        if not word:
            self.favorite_action.setChecked(False)
            return
        now_fav = self.history.toggle_favorite(word)
        self.favorite_action.setChecked(now_fav)
        self.statusBar().showMessage((t("Favorilere eklendi") if now_fav else t("Favorilerden çıkarıldı")) + f": {word}", 2500)
        self._refresh_favorites_pane()

    def _update_favorite_button(self, word: str) -> None:
        on = bool(word) and self.history.is_favorite(word)
        self.favorite_action.setChecked(on)
        self.favorite_action.setIcon(icons.icon("star-filled" if on else "star"))

    def _refresh_favorites_pane(self) -> None:
        limit = int(self.prefs["history.favorites_limit"])
        folder = self.sidebar.set_favorite_folders(self.history.folders())
        self.sidebar.set_favorites(self.history.favorites_in(folder, limit) if folder else self.history.favorites(limit))

    def _refresh_history_pane(self) -> None:
        self.sidebar.set_history(self.history.recent(int(self.prefs["history.limit"])))

    def _remove_history_word(self, word: str) -> None:
        self.history.remove_history(word)
        self._refresh_history_pane()

    def _remove_favorite(self, word: str) -> None:
        self.history.remove_favorite(word)
        self._refresh_favorites_pane()
        self._update_favorite_button(self.tabs.current_word())

    def _clear_history(self) -> None:
        if QMessageBox.question(self, t("Geçmişi temizle"), t("Tüm arama geçmişini silmek istediğinizden emin misiniz?")) \
                == QMessageBox.StandardButton.Yes:
            self.history.clear_history()
            self._refresh_history_pane()

    # ================================================================ dictionaries
    def _refresh_dictionaries(self) -> None:
        qm = self.query_manager
        # an empty page says "loading" / "N ready" / "add one" (0.2.5)
        for v in self.tabs.views():
            if not v.word and not v.suggestions and not v.entries:
                v.show_welcome()
        # every dictionary of the list; one that could not be opened is shown with ⚠
        self.sidebar.set_dictionaries([(r["name"], r["enabled"], r["word_count"], r["error"])
                                       for r in qm.list_rows()])
        self._refresh_dictionary_bar()
        c = getattr(self, "_center", None)
        if c is not None:
            c.refresh_dictionaries()
        if hasattr(self, "_warm_timer"):
            self._warm_timer.start(1500)  # build the fuzzy candidate list in the background
        self._refresh_favorites_pane()
        self._refresh_history_pane()
        self._refresh_status()

    def _refresh_status(self) -> None:
        qm = self.query_manager
        enabled = [n for n in qm.loaded_names() if qm.is_enabled(n)]
        total = sum(qm.dictionaries[n].metadata.word_count for n in enabled)
        self.dict_count_label.setText(t("{n} sözlük · {w} kelime", n=len(enabled), w=f"{total:,}") if enabled else t("0 sözlük yüklü"))

    def _set_dictionary_enabled(self, name: str, enabled: bool) -> None:
        if self.query_manager.is_enabled(name) == enabled:
            return
        self.query_manager.set_enabled(name, enabled)
        self._refresh_dictionaries()
        self._rerun_current()  # the change shows at once

    def _enable_all(self, on: bool) -> None:
        for n in self.query_manager.loaded_names():
            self.query_manager.set_enabled(n, on)
        self._refresh_dictionaries()
        self._rerun_current()

    def _solo_dictionary(self, name: str) -> None:
        for n in self.query_manager.loaded_names():
            self.query_manager.set_enabled(n, n == name)
        self._refresh_dictionaries()
        self._rerun_current()
        self.statusBar().showMessage(t("Yalnızca “{name}” etkin — Sözlükler → Tümünü etkinleştir ile geri alın", name=name), 5000)

    def _rerun_current(self) -> None:
        """Show the current word again (the dictionaries or their order changed)."""
        word = self.tabs.current_word()
        if word:
            self._open_word(word)

    def _jump_to_dictionary(self, name: str) -> None:
        qm = self.query_manager
        if not qm.is_enabled(name):
            self.statusBar().showMessage(t("“{name}” kapalı — açmak için Ctrl+tık", name=name), 5000)
            return
        names = getattr(self, "_found_names", [])
        v = self.tabs.current_view()
        if name in names and v is not None:
            v.scroll_to_dictionary(names.index(name))
        else:
            self.statusBar().showMessage(t("“{name}” bu kelimede sonuç vermedi", name=name), 5000)

    def _move_dictionary_before(self, name: str, target) -> None:
        self.query_manager.move_before(name, target)
        self._refresh_dictionaries()
        self._rerun_current()

    def _reorder_dictionaries(self, names: list[str]) -> None:
        self.query_manager.set_order(names)
        self._refresh_dictionaries()
        self._rerun_current()

    def _found_in_reordered(self) -> None:
        shown = [self.found_list.item(i).data(Qt.ItemDataRole.UserRole + 1) for i in range(self.found_list.count())]
        old = list(getattr(self, "_found_names", []))
        if shown == old or len(shown) != len(old):
            return
        # the one that moved: without it both lists are the same
        moved = next((n for n in shown if [x for x in shown if x != n] == [x for x in old if x != n]), None)
        if moved is None:
            return
        i = shown.index(moved)
        nxt = shown[i + 1] if i + 1 < len(shown) else None
        # put it before the next shown one, or right after the previous shown one
        if nxt is not None:
            self.query_manager.move_before(moved, nxt)
        else:
            order = [n for n in self.query_manager.loaded_names() if n != moved]
            prev = shown[i - 1]
            j = order.index(prev) + 1
            self.query_manager.move_before(moved, order[j] if j < len(order) else None)
        self._refresh_dictionaries()
        self._rerun_current()

    def _found_in_menu(self, pos) -> None:
        it = self.found_list.itemAt(pos)
        if it is not None:
            self._dictionary_menu(it.data(Qt.ItemDataRole.UserRole + 1), self.found_list.viewport().mapToGlobal(pos))

    def _dictionary_menu(self, name: str, global_pos) -> None:
        """Right click on a dictionary (dictionary bar, found-in panel, side list)."""
        from .dictionary_center import TAB_MINE

        qm = self.query_manager
        menu = QMenu(self)
        on = qm.is_enabled(name)
        toggle = menu.addAction(t("Etkin"))
        toggle.setCheckable(True)
        toggle.setChecked(on)
        toggle.triggered.connect(lambda checked: self._set_dictionary_enabled(name, checked))
        menu.addAction(t("Makalesine git"), lambda: self._jump_to_dictionary(name))
        menu.addAction(t("Yalnızca bunu etkinleştir"), lambda: self._solo_dictionary(name))
        menu.addAction(t("Tümünü etkinleştir"), lambda: self._enable_all(True))
        menu.addSeparator()
        menu.addAction(t("Yeniden adlandır…"), lambda: self._rename_dictionary(name))
        menu.addAction(t("Sözlük ayarları") + "…", lambda: self._edit_langs(name))
        menu.addAction(t("Kelime listesi…"), lambda: self._headwords(name))
        menu.addAction(icon("help"), t("Bilgi"), lambda: self._show_dictionary_info(name))
        menu.addAction(icon("refresh"), t("Yeniden indeksle"), lambda: self.rebuild_dictionaries([name]))
        menu.addSeparator()

        def _show(remove: bool = False) -> None:
            c = self.open_center(TAB_MINE)
            if c is None:
                return
            c.select_dictionary(name)
            if remove:
                c._mine_remove()

        menu.addAction(icon("dict"), t("Sözlüklerimde göster"), _show)
        menu.addAction(icon("remove"), t("Kaldır…"), lambda: _show(True))
        menu.exec(global_pos)

    def _rename_dictionary(self, name: str) -> None:
        """GoldenDict's "Edit dictionary name": only the name shown changes
        (the file and its id stay); empty = the dictionary's own name."""
        from PySide6.QtWidgets import QInputDialog

        text, ok = QInputDialog.getText(
            self, t("Yeniden adlandır…"), t("Gösterilecek ad (boş = sözlüğün kendi adı):"),
            text=self.query_manager.title(name))
        if not ok:
            return
        self.query_manager.set_title(name, text)
        self._refresh_dictionaries()
        for v in self.tabs.views():  # article headers show the new name
            if v.entries:
                v.show_entries(v.word, v.entries)
        cur = self.tabs.current_view()
        self._refresh_found_in(cur.entries if cur else [])

    def _show_dictionary_info(self, name: str) -> None:
        if name in self.query_manager.dictionaries:
            QMessageBox.information(self, name, info_html(self.query_manager, name))

    def add_paths(self, paths: list[Path]) -> None:
        """Add dictionary files (and folders' dictionaries) — in the background."""
        files, scans = [], []
        rec = bool(self.prefs["dictionaries.recursive"])
        for p in paths:
            p = Path(p).expanduser().absolute()
            if p.is_dir():
                scans.append(lambda folder=p: scan_folder(folder, rec))
            else:
                files.append(p)
        if self.query_manager.index_store is None:  # no data folder: read here (rare)
            for f in files:
                try:
                    self.query_manager.add_dictionary(f)
                except Exception as e:  # noqa: BLE001
                    QMessageBox.critical(self, t("Yüklenemedi"), f"<b>{f}</b><br><br>{type(e).__name__}: {e}")
            self._refresh_dictionaries()
            return
        if files:
            self.load_new_files(files)
        if scans:
            self._queue_work(scans=scans)

    def _add_dictionary_dialog(self) -> None:
        paths, _ = QFileDialog.getOpenFileNames(self, t("Sözlük dosyası seçin"), "", file_filter())
        if paths:
            self.add_paths([Path(p) for p in paths])

    def _add_folder_dialog(self) -> None:
        d = QFileDialog.getExistingDirectory(self, t("Sözlük klasörü seçin"))
        if d:
            self.add_folder(Path(d))

    def add_folder(self, folder: Path) -> None:
        """Keep ``folder`` in the dictionary folders (Preferences → Dictionaries;
        scanned at every start) and add its dictionaries now."""
        if add_folder_source(self.prefs, folder):
            self.prefs.save()
        c = getattr(self, "_center", None)
        if c is not None:
            c.refresh_folders()
        rec = dict(self._folder_sources()).get(str(Path(folder).expanduser().absolute()),
                                               bool(self.prefs["dictionaries.recursive"]))
        # listed in the background too: a big folder tree must not stop the window
        self._queue_work(scans=[lambda: scan_folder(folder, rec)])

    def _folder_sources(self) -> list[tuple[str, bool]]:
        from ..core.query_manager import folder_sources

        return folder_sources(self.prefs)

    def _ensure_center(self):
        """The Dictionaries window (one, kept while dictz runs), not shown."""
        from .dictionary_center import DictionaryCenter

        store = self.query_manager.index_store
        if store is None:
            return None
        c = getattr(self, "_center", None)
        if c is None:
            c = DictionaryCenter(Path(store.db_path).parent, self.prefs, self, query_manager=self.query_manager)
            c.install_files.connect(lambda files: self.load_new_files([Path(f) for f in files]))
            c.add_paths_requested.connect(self.add_paths)
            c.add_folder_requested.connect(lambda folder: self.add_folder(Path(folder)))
            c.rescan_requested.connect(lambda: self.rescan_folders())
            c.rebuild_requested.connect(self.rebuild_dictionaries)
            c.dictionaries_changed.connect(lambda: (self._refresh_dictionaries(), self._rerun_current()))
            c.prefs_changed.connect(self.apply_prefs)
            c.removed_files.connect(self._remove_dictionary_files)
            c.before_replace.connect(self._remove_all_dictionaries)
            c.imported.connect(self._after_import)
            self._center = c
        return c

    def open_center(self, tab: int = 0):
        c = self._ensure_center()
        if c is None:
            return None
        c.tabs.setCurrentIndex(tab)
        c.show()
        c.raise_()
        c.activateWindow()
        return c

    def _add_from_link(self) -> None:
        from .dictionary_center import TAB_DOWNLOADS

        c = self.open_center(TAB_DOWNLOADS)
        if c is not None:
            c.add_from_link()

    def _remove_dictionary_files(self, files: list[str]) -> None:
        from ..storage.registry import norm_path

        want = {norm_path(f) for f in files}
        qm = self.query_manager
        for row in qm.list_rows():
            if norm_path(row["path"]) in want:
                qm.remove_dictionary(row["name"])
        self._refresh_dictionaries()

    def _remove_all_dictionaries(self) -> None:
        qm = self.query_manager
        for row in list(qm.list_rows()):
            qm.remove_dictionary(row["name"])
        self._refresh_dictionaries()

    def _after_import(self, res: dict) -> None:
        """Open what an imported setup added (in the background)."""
        store = self.query_manager.index_store
        if store is None:
            return
        loaded = set(self.query_manager.dictionaries)
        rows = [dict(r) for r in store.list_dictionaries(enabled_only=False) if r["name"] not in loaded]
        if rows:
            if self._job_running():
                self._loader.job.add(files=[Path(r["path"]) for r in rows])
            else:
                self._start_job(rows=rows)
        if res.get("settings") and self.prefs.path is not None:
            fresh = type(self.prefs).load(self.prefs.path)
            self.prefs.values = fresh.values  # the same object: others hold it
            self.apply_prefs()
        self._refresh_dictionaries()

    def dragEnterEvent(self, event):  # noqa: N802
        if event.mimeData().hasUrls():
            event.acceptProposedAction()

    def dropEvent(self, event):  # noqa: N802
        paths: list[Path] = []
        for url in event.mimeData().urls():
            p = Path(url.toLocalFile())
            if p.is_dir():
                self.add_folder(p)  # a dropped folder is kept like "Add folder…"
            elif is_dictionary_file(p):
                paths.append(p)
        if paths:
            self.add_paths(paths)

    # ================================================================ view
    def _zoom(self, value: float) -> None:
        self.prefs.set("article.zoom", round(value, 2), save=True)
        self.tabs.set_zoom(float(self.prefs["article.zoom"]))
        self._update_zoom_label()

    def _zoom_in(self) -> None:
        self._zoom(float(self.prefs["article.zoom"]) + 0.1)

    def _zoom_out(self) -> None:
        self._zoom(float(self.prefs["article.zoom"]) - 0.1)

    def _open_user_css(self) -> None:
        """The reader's own style sheet for the articles, in the data folder."""
        path = Path(self.prefs.path).parent / "article.css"
        if not path.exists():
            path.write_text("/* dictz: kendi makale stilin. Kaydettikten sonra yeni bir kelime aç.\n"
                            "   Your own article style: save, then look a word up.\n\n"
                            ".headword { color: #b91c1c; }\n"
                            ".definition { letter-spacing: .1px; }\n"
                            ".dz-ex, span.ex { font-style: italic; }\n*/\n", encoding="utf-8")
        QDesktopServices.openUrl(QUrl.fromLocalFile(str(path)))

    def _zoom_reset(self) -> None:
        self._zoom(1.0)

    def _update_zoom_label(self) -> None:
        self.zoom_label.setText(f"{round(float(self.prefs['article.zoom']) * 100)}%")

    def _build_theme_menu(self) -> None:
        """Every theme (``dictz/resources/themes.json``): auto, the light ones,
        the dark ones — in the View menu and under the toolbar's theme button."""
        from ..core.themes import all_themes

        self.theme_menu = QMenu(t("Tema"), self)
        self.theme_group = QActionGroup(self)
        self.theme_actions = {}
        last_dark = None
        for val, label, dark in [("auto", t("Otomatik"), None)] + [
                (th["id"], t(th["name"]), th["dark"]) for th in sorted(all_themes(), key=lambda x: x["dark"])]:
            if dark is not None and dark != last_dark:
                self.theme_menu.addSeparator()
                last_dark = dark
            a = QAction(label, self, checkable=True)
            a.triggered.connect(lambda _=False, v=val: self._set_theme(v))
            self.theme_group.addAction(a)
            self.theme_menu.addAction(a)
            self.theme_actions[val] = a

    def _set_theme(self, theme: str) -> None:
        self.prefs.set("appearance.theme", theme, save=True)
        self.apply_prefs()
        a = self.theme_actions.get(theme)
        label = a.text() if a is not None else theme
        self.statusBar().showMessage(f"{t('Tema')}: {label}", 2500)

    def _toggle_fullscreen(self, on: bool) -> None:
        self.showFullScreen() if on else self.showNormal()

    def _all_open(self, opened: bool) -> None:
        v = self.tabs.current_view()
        if v:
            v.set_all_open(opened)

    def _focus_search(self) -> None:
        self.sidebar.show_search()
        self.search_box.setFocus()
        self.search_box.selectAll()

    def _open_find(self) -> None:
        self.find_bar.show()
        self.find_box.setFocus()
        self.find_box.selectAll()

    def _close_find(self) -> None:
        self.find_box.clear()
        v = self.tabs.current_view()
        if v:
            v.find("")
        self.find_bar.hide()

    def _find(self, backward: bool) -> None:
        if not self.find_bar.isVisible():
            self._open_find()
        v = self.tabs.current_view()
        if v:
            v.find(self.find_box.text(), backward, self.find_case.isChecked())

    def _on_find_result(self, active: int, total: int) -> None:
        if not self.find_box.text():
            self.find_count.setText("")
        else:
            self.find_count.setText(f"{active}/{total}" if total else t("bulunamadı"))

    # ================================================================ article actions
    def _copy_current_word(self) -> None:
        word = self.tabs.current_word()
        if word:
            QApplication.clipboard().setText(word)
            self.statusBar().showMessage(t("Kopyalandı: {word}", word=word), 2000)

    def _copy_article(self, group: int | None = None) -> None:
        v = self.tabs.current_view()
        if v and v.entries:
            QApplication.clipboard().setText(v.article_text(group if isinstance(group, int) else None))
            self.statusBar().showMessage(t("Makale kopyalandı"), 2000)

    def _print_article(self) -> None:
        """GoldenDict's File → Print: the current article as it is shown."""
        v = self.tabs.current_view()
        if not v or not v.entries:
            return
        from PySide6.QtPrintSupport import QPrintDialog, QPrinter

        printer = QPrinter(QPrinter.PrinterMode.HighResolution)
        printer.setDocName(v.word)
        dlg = QPrintDialog(printer, self)
        dlg.setWindowTitle(t("Makaleyi yazdır…"))
        if dlg.exec() != QPrintDialog.DialogCode.Accepted:
            return
        self._printer = printer  # kept alive until the web view has printed
        v.print_to(printer, lambda ok: self.statusBar().showMessage(
            t("Yazdırıldı") if ok else t("Yazdırılamadı"), 3000))

    def _save_article(self) -> None:
        v = self.tabs.current_view()
        if not v or not v.entries:
            return
        path, _ = QFileDialog.getSaveFileName(self, t("Makaleyi kaydet"), f"{v.word}.html",
                                              t("HTML (*.html);;Metin (*.txt)"))
        if not path:
            return
        text = v.article_text() if path.lower().endswith(".txt") else v.article_html()
        Path(path).write_text(text, encoding="utf-8")
        self.statusBar().showMessage(f"Kaydedildi: {path}", 4000)

    def _on_definition_link(self, url: str) -> None:
        from urllib.parse import unquote

        if url.startswith(("dict:", "bword:", "entry:")):  # entry:// = MDict's cross-reference (0.3.5)
            self._open_word(unquote(url.split(":", 1)[1].lstrip("/")))
            return
        if url.startswith("dictz-action:"):
            _, action, idx = url.split(":", 2)
            v = self.tabs.current_view()
            if v is None:
                return
            groups = group_by_dictionary(v.entries)
            i = int(idx)
            if action == "articles":
                self._article_search(v.word)
                return
            if action == "tour":
                self._tour()
                return
            if action == "more":
                self.open_center(2)
                return
            if action == "use":
                hidden = self._not_found_extra(v.word)
                if i < len(hidden):
                    self._use_hidden(hidden[i][0])
                return
            if action == "copy":
                self._copy_article(i)
            elif action == "only" and i < len(groups):
                self._open_word(v.word, [groups[i][0]], new_tab=True)
            return
        if url.startswith("dictz-say:"):
            self._say_url(url)
            return
        audio = parse_audio_url(url)
        if audio is not None:
            self._play_audio(*audio)
            # the toolbar button goes on from the sound clicked in the article
            for i, (d, name, _lb) in enumerate(self._sounds):
                if (d, name) == audio:
                    self._sound_pos = i
                    self._sound_tooltip()
                    break
            return
        if url.startswith(("http://", "https://", "mailto:")):
            QDesktopServices.openUrl(QUrl(url))
            return
        if url.startswith("sound://") or media_kind(url) == "audio":
            v = self.tabs.current_view()
            if v and v.entries:
                self._play_audio(v.entries[0].dictionary_id, url.removeprefix("sound://"))

    def _play_audio(self, dictionary: str, name: str) -> None:
        import hashlib

        resolver = self.query_manager.media(dictionary)
        data = resolver.read(name) if resolver else None
        if data is None:
            self.statusBar().showMessage(t("Ses dosyası bulunamadı: {name}", name=name), 4000)
            return
        from ..app import user_data_dir

        cache = user_data_dir() / "media-cache"
        cache.mkdir(parents=True, exist_ok=True)
        suffix = Path(name).suffix.lower() or ".wav"
        target = cache / (hashlib.sha1(f"{dictionary}/{name}".encode()).hexdigest()[:16] + suffix)
        if not target.exists():
            target.write_bytes(data)
        self._play_file(target, name)

    def _play_file(self, target: Path, name: str) -> None:
        self.statusBar().showMessage(t("Çalınıyor: {name}", name=name), 3000)
        p = self.prefs
        self._audio().play(target, p["audio.player"], int(p["audio.volume"]), float(p["audio.speed"]),
                           p["audio.command"])
        self._sound_bar.show()

    # ------------------------------------------------------------ read aloud (0.3.8)
    def _reader(self):
        """The AI voice (``ui/voice.py``), made on first use."""
        if getattr(self, "_voice_reader", None) is None:
            from ..app import user_data_dir
            from .voice import Reader

            r = Reader(self.prefs, user_data_dir() / "media-cache", self)
            r.ready.connect(lambda wav, text: self._play_file(wav, "🔊 " + text))
            r.failed.connect(lambda m: self.statusBar().showMessage(m, 6000))
            r.progress.connect(self._voice_progress)
            r.downloaded.connect(lambda key: self.statusBar().showMessage(
                t("Ses indirildi: {voice}", voice=key), 4000))
            self._voice_reader = r
        return self._voice_reader

    def _voice_progress(self, key: str, done: int, total: int) -> None:
        if total and done >= total:
            self.statusBar().showMessage(t("Ses hazırlanıyor: {voice}", voice=key))
        elif total:
            self.statusBar().showMessage(t("Ses indiriliyor: {voice}", voice=key) + f" · {done * 100 // total}%")

    def _voice_ready(self) -> bool:
        """Can a page with no sound of its own be read with the AI voice?"""
        if not (self.prefs["voice.enabled"] and self.prefs["voice.no_sound"]):
            return False
        from ..core import voices

        return voices.available()

    def _say_entry(self, e: DictionaryEntry) -> bool:
        from ..core import voices

        own = self.query_manager.view(e.dictionary_id).get("voice", "")
        lang = voices.lang_for(own, self.query_manager.langs(e.dictionary_id), e.headword)
        if not lang and own == "off":
            return False  # this dictionary is not read aloud (its settings)
        if not lang:
            self.statusBar().showMessage(t("Bu sözlüğün dili bilinmiyor; Sözlükler → Diller'den seçilebilir."), 5000)
            return False
        return self._reader().say(lang, e.headword, self)

    def _say_url(self, url: str) -> None:
        from urllib.parse import unquote

        lang, _, word = url.removeprefix("dictz-say:").partition("/")
        if lang and word:
            self._reader().say(lang, unquote(word), self)

    def _audio(self):
        """The sound player and its small bar in the status bar (replay, stop)."""
        if getattr(self, "_player", None) is None:
            from PySide6.QtWidgets import QHBoxLayout, QToolButton

            from .audio_player import AudioPlayer

            self._player = AudioPlayer(self)
            self._player.message.connect(lambda m: self.statusBar().showMessage(m, 5000))
            bar = QWidget(self)
            lay = QHBoxLayout(bar)
            lay.setContentsMargins(0, 0, 0, 0)
            lay.setSpacing(0)
            for ic, tip, fn in (("sound", t("Son sesi yeniden çal"), self._player.replay),
                                ("stop", t("Durdur"), self._player.stop)):
                b = QToolButton(bar)
                b.setAutoRaise(True)
                b.setIcon(icon(ic))
                b.setToolTip(tip)
                b.clicked.connect(fn)
                lay.addWidget(b)
            lay.addWidget(self._volume_slider(bar))
            bar.hide()
            self.statusBar().addPermanentWidget(bar)
            self._sound_bar = bar
        return self._player

    def _volume_slider(self, parent: QWidget) -> QWidget:
        """Volume 0–200 % next to replay / stop; it is ``audio.volume``."""
        from PySide6.QtWidgets import QSlider

        from ..core.audio import MAX_VOLUME

        s = QSlider(Qt.Orientation.Horizontal, parent)
        s.setRange(0, MAX_VOLUME)
        s.setSingleStep(5)
        s.setPageStep(20)
        s.setFixedWidth(96)
        s.setValue(int(self.prefs["audio.volume"]))

        def tip(v: int) -> None:
            s.setToolTip(t("Ses düzeyi: %{n}", n=v))

        def moved(v: int) -> None:
            tip(v)
            self.prefs.set("audio.volume", v)
            if getattr(self, "_player", None) is not None:
                self._player.set_volume(v)

        tip(s.value())
        s.valueChanged.connect(moved)
        s.sliderReleased.connect(self.prefs.save)
        s.wheelEvent = lambda e: (QSlider.wheelEvent(s, e), self.prefs.save())  # type: ignore[method-assign]
        self._volume = s
        return s

    # ================================================================ help
    def _show_shortcuts(self) -> None:
        from ..core.shortcuts import rows

        SHORTCUTS = rows(self.prefs["hotkeys.app_shortcuts"])  # noqa: N806

        rows = "".join(f"<tr><td><b>{k}</b></td><td>{t(v)}</td></tr>" for k, v in SHORTCUTS)
        QMessageBox.information(self, t("Kısayollar"), f"<table cellpadding=3>{rows}</table>")

    def _show_cli_help(self) -> None:
        """A resizable window that scrolls (the list is taller than a screen),
        with a filter box; click a command to copy it."""
        from html import escape

        from PySide6.QtWidgets import (
            QDialog,
            QDialogButtonBox,
            QLineEdit,
            QTextBrowser,
            QVBoxLayout,
        )

        from ..cli import COMMANDS

        dlg = QDialog(self)
        dlg.setWindowTitle(t("Komut satırı"))
        lay = QVBoxLayout(dlg)
        intro = QLabel(t("dictz komut satırından da tam olarak kullanılabilir (Rust sürümünde aynı komutlar):"))
        intro.setWordWrap(True)
        box = QLineEdit(dlg)
        box.setPlaceholderText(t("Komut ara…"))
        box.setClearButtonEnabled(True)
        view = QTextBrowser(dlg)
        view.setOpenLinks(False)
        view.document().setDefaultStyleSheet("a { text-decoration: none; }")

        def fill(q: str = "") -> None:
            q = q.strip().lower()
            rows = "".join(
                f'<tr><td><a href="copy:{escape(c)}"><code>dictz {escape(c)}</code></a></td>'
                f"<td>{escape(d)}</td></tr>"
                for c, d in COMMANDS if not q or q in c.lower() or q in d.lower())
            view.setHtml(f"<table cellpadding=3>{rows}</table>")

        def copy(url) -> None:
            cmd = "dictz " + url.toString().removeprefix("copy:")
            QApplication.clipboard().setText(cmd)
            self.statusBar().showMessage(t("Kopyalandı: {word}", word=cmd), 3000)

        view.anchorClicked.connect(copy)
        box.textChanged.connect(fill)
        fill()
        more = QLabel(t("Ayrıntı: dictz help, dictz <komut> --help"))
        more.setObjectName("hint")
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Close, dlg)
        buttons.rejected.connect(dlg.reject)
        for w in (intro, box, view, more, buttons):
            lay.addWidget(w)
        screen = (self.screen() or QApplication.primaryScreen()).availableGeometry()
        dlg.resize(min(720, int(screen.width() * 0.9)), min(560, int(screen.height() * 0.8)))
        dlg.exec()

    def _open_data_dir(self) -> None:
        from ..app import user_data_dir

        QDesktopServices.openUrl(QUrl.fromLocalFile(str(user_data_dir())))

    def _create_shortcuts(self) -> None:
        from ..app import user_data_dir
        from ..core.desktop import create_shortcuts

        try:
            paths = create_shortcuts(user_data_dir())
        except (OSError, RuntimeError) as exc:
            QMessageBox.warning(self, t("Kısayol"), t("Kısayol oluşturulamadı:") + f"\n{exc}")
            return
        if paths:
            QMessageBox.information(self, t("Kısayol"), t("Oluşturuldu:") + "\n" + "\n".join(str(p) for p in paths))
        else:
            QMessageBox.warning(self, t("Kısayol"), t("Masaüstü veya menü klasörü bulunamadı."))

    def _check_updates(self, silent: bool) -> None:
        if self._update_checker is not None and self._update_checker.isRunning():
            return
        self._update_checker = UpdateChecker(self)
        self._update_checker.result.connect(lambda latest, err: self._on_update_result(latest, err, silent))
        self._update_checker.start()
        if not silent:
            self.statusBar().showMessage(t("Güncellemeler denetleniyor…"), 3000)

    def _on_update_result(self, latest: str, error: str, silent: bool) -> None:
        from ..core.updater import detect_install, parse_version

        if error:
            if not silent:
                QMessageBox.warning(self, t("Güncelleme"), t("Denetlenemedi:") + f"\n{error}")
            return
        if parse_version(latest) <= parse_version(__version__):
            if not silent:
                QMessageBox.information(self, t("Güncelleme"), t("dictz {v} güncel.", v=__version__))
            return
        inst = detect_install()
        cmd = "dictz update"
        msg = (t("Yeni sürüm var: {latest} (kurulu: {v}).", latest=f"<b>{latest}</b>", v=__version__) + "<br><br>"
               + t("Kurulum:") + f" {inst.detail}<br>" + t("Güncellemek için terminalde:") + f"<br><code>{cmd}</code>")
        if silent:
            self.statusBar().showMessage(t("Yeni sürüm: dictz {latest} — terminalde `dictz update`", latest=latest), 15000)
        else:
            QMessageBox.information(self, t("Güncelleme"), msg)

    def _about(self) -> None:
        QMessageBox.about(
            self, t("dictz hakkında"),
            f"<h3>dictz {__version__}</h3><p>" + t("Çok formatlı çevrimdışı sözlük — Python sürümü.") + "</p>"
            + "<p>" + t("Rust sürümü aynı özelliklere sahiptir:") + " <code>cargo install dictz</code></p>"
            + webengine_note()
            + "<p>© 2026 Bayram Kotan · GPL-3.0+</p>"
            '<p><a href="https://github.com/bayramkotan/dictz">github.com/bayramkotan/dictz</a></p>')

    # ================================================================ close
    def closeEvent(self, event):  # noqa: N802
        if (not self._really_quit and self.prefs["general.close_to_tray"]
                and self.tray is not None and self.tray.isVisible()):
            self.hide()
            event.ignore()
            if not self._tray_hint_shown:
                self._tray_hint_shown = True
                self.tray.showMessage("dictz", t("dictz tepside çalışmaya devam ediyor."),
                                      QSystemTrayIcon.MessageIcon.Information, 3000)
            return
        if self.prefs["general.confirm_quit"] and not self.no_questions and QMessageBox.question(
                self, t("Çıkış"), t("dictz kapatılsın mı?")) != QMessageBox.StandardButton.Yes:
            event.ignore()
            return
        if getattr(self, "_voice_reader", None) is not None:
            self._voice_reader.stop()
        if self._job_running():
            self._loader.job.stop()  # worker processes too; half-written stores are removed
            self._loader.wait(5000)
        qs = QSettings()
        qs.setValue("window/geometry", self.saveGeometry())
        qs.setValue("window/state", self.saveState())
        self._autosave.stop()
        if self._loading_done:  # else the tabs of the last time are not open yet: keep them
            self._save_state()
        if self.prefs["history.clear_on_exit"]:
            self.history.clear_history()
        with contextlib.suppress(OSError):
            self.prefs.save()
        self.stop_services()
        super().closeEvent(event)
        if self._restart_requested:
            _restart_detached()
        app = QApplication.instance()
        if app is not None:
            QTimer.singleShot(0, app.quit)

    # ================================================================ scan popup, tray, hotkeys
    autostarted = False  # started at log-in (``--autostart``)

    def starts_hidden(self) -> bool:
        """``general.start_in_tray`` or a log-in start (only when a tray icon can be shown)."""
        hidden = bool(self.prefs["general.start_in_tray"]) or self.autostarted
        return hidden and self.tray is not None and self.tray.isVisible()

    def _sync_autostart(self) -> None:
        """Make the system's log-in start match ``general.autostart``."""
        from ..core import autostart

        store = self.query_manager.index_store
        err = autostart.sync(bool(self.prefs["general.autostart"]),
                             Path(store.db_path).parent if store is not None else None)
        if err:
            self.statusBar().showMessage(t("Otomatik başlatma ayarlanamadı:") + f" {err}", 8000)

    def start_services(self, data_dir: Path) -> None:
        """Instance server (for `dictz show/popup/watch` and single instance)."""
        self._server = _instance.Server(data_dir, self._remote_handler, "python", __version__)
        if not self._server.start():
            self._server = None

    def stop_services(self) -> None:
        if getattr(self, "_suggester", None) is not None:
            self._suggester.stop()
        if self._hotkeys is not None:
            self._hotkeys.stop()
            self._hotkeys = None
        if self._server is not None:
            self._server.stop()
            self._server = None
        if self.tray is not None:
            self.tray.hide()
        if self.scan_popup is not None:
            self.scan_popup.close()

    def set_ui_language(self, code: str) -> None:
        """Save the interface language and restart dictz in it (tabs are restored)."""
        if code == self.prefs["general.language"]:
            return
        self.prefs.set("general.language", code, save=True)
        if i18n.resolve(code) == i18n.current():
            return
        self._restart_requested = True
        self.quit_app()

    def _build_language_button(self, tb: QToolBar) -> None:
        btn = QToolButton()
        btn.setObjectName("language_button")
        btn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        cur = i18n.current()
        btn.setIcon(QIcon(str(i18n.flag_path(cur))))
        btn.setIconSize(QSize(24, 18))
        btn.setText(cur.upper())
        btn.setToolTip(t("Arayüz dili") + f": {i18n.native_name(cur)}")
        menu = QMenu(btn)
        group = QActionGroup(menu)
        setting = self.prefs["general.language"]
        auto = menu.addAction(t("Otomatik (sistem)") + f" — {i18n.native_name(i18n.system_language())}")
        auto.setCheckable(True)
        auto.setChecked(setting == "auto")
        auto.triggered.connect(lambda: self.set_ui_language("auto"))
        group.addAction(auto)
        menu.addSeparator()
        for code, native, english, _rtl in i18n.LANGUAGES:
            a = menu.addAction(QIcon(str(i18n.flag_path(code))), f"{native}   ({english})")
            a.setCheckable(True)
            a.setChecked(setting == code)
            a.triggered.connect(lambda _c=False, c=code: self.set_ui_language(c))
            group.addAction(a)
        btn.setMenu(menu)
        tb.addWidget(btn)
        self.language_button = btn

    def quit_app(self) -> None:
        self._really_quit = True
        if not self.isVisible():
            self.show()
        self.close()

    def _apply_scan_prefs(self) -> None:
        p = self.prefs
        self._scan_on = bool(p["scan.enabled"])
        self.scanner.set_enabled(self._scan_on)
        self.scan_action.blockSignals(True)
        self.scan_action.setChecked(self._scan_on)
        self.scan_action.blockSignals(False)
        # tray: from the start, however dictz was started (always there when it
        # starts with the system)
        want_tray = bool(p["general.tray_icon"] or p["general.autostart"])
        if want_tray and QSystemTrayIcon.isSystemTrayAvailable():
            if self.tray is None:
                self._build_tray()
            self.tray.show()
        elif want_tray:
            # at log-in the panel's tray often comes up after dictz: try again
            # every 2 s for a minute
            tries = getattr(self, "_tray_tries", 0)
            if tries < 30:
                self._tray_tries = tries + 1
                QTimer.singleShot(2000, self._apply_scan_prefs)
            elif tries == 30:
                self._tray_tries = tries + 1
                self.statusBar().showMessage(
                    t("Sistem tepsisi bulunamadı.") + " " + t("GNOME'da tepsi için AppIndicator uzantısı gerekir."),
                    15000)
        elif self.tray is not None:
            self.tray.hide()
        if self.tray is not None:
            self._tray_scan.blockSignals(True)
            self._tray_scan.setChecked(self._scan_on)
            self._tray_scan.blockSignals(False)
            self._tray_autostart.blockSignals(True)
            self._tray_autostart.setChecked(bool(p["general.autostart"]))
            self._tray_autostart.blockSignals(False)
        app = QApplication.instance()
        if app is not None:
            app.setQuitOnLastWindowClosed(not (self.tray is not None and self.tray.isVisible()))
        # hotkeys
        conf = (bool(p["hotkeys.enabled"]), p["hotkeys.show_main"], p["hotkeys.toggle_scan"],
                p["hotkeys.lookup_clipboard"], p["hotkeys.read_selection"])
        if conf != self._hotkey_conf:
            self._hotkey_conf = conf
            if self._hotkeys is not None:
                self._hotkeys.stop()
                self._hotkeys = None
            if conf[0]:
                self._hotkeys = HotkeyListener(
                    {"show_main": conf[1], "toggle_scan": conf[2], "lookup_clipboard": conf[3],
                     "read_selection": conf[4]},
                    self.hotkey_pressed.emit)
                self._hotkeys.start()
                if self._hotkeys.errors:
                    msg = t("Genel kısayollar:") + " " + "; ".join(self._hotkeys.errors)
                    if wayland_session():
                        msg += " — " + t("masaüstü ayarlarından `dictz show` / `dictz popup` komutuna kısayol atayın.")
                    self.statusBar().showMessage(msg, 10000)
        if self.scan_popup is not None:
            self.scan_popup.apply_prefs()

    def _build_tray(self) -> None:
        self.tray = QSystemTrayIcon(app_icon(), self)
        self.tray.setToolTip(f"dictz {__version__}")
        menu = QMenu(self)
        menu.addAction(t("Göster / gizle"), self.toggle_main)
        self._tray_scan = menu.addAction(t("Tarama"))
        self._tray_scan.setCheckable(True)
        self._tray_scan.toggled.connect(self.set_scan)
        menu.addAction(t("Panodaki kelimeyi ara"), lambda: self.popup_lookup(""))
        menu.addSeparator()
        self._tray_autostart = menu.addAction(t("Sistem açılınca başlat"))
        self._tray_autostart.setCheckable(True)
        self._tray_autostart.setChecked(bool(self.prefs["general.autostart"]))
        self._tray_autostart.toggled.connect(self._set_autostart_from_tray)
        menu.addAction(t("Tercihler…"), lambda: (self.show_main(), self._open_preferences()))
        menu.addAction(t("Çıkış"), self.quit_app)
        self.tray.setContextMenu(menu)
        self.tray.activated.connect(self._on_tray_activated)

    def _set_autostart_from_tray(self, on: bool) -> None:
        if bool(self.prefs["general.autostart"]) != bool(on):
            self.prefs.set("general.autostart", bool(on), save=True)
            self._sync_autostart()
            self._apply_scan_prefs()

    def _on_tray_activated(self, reason) -> None:
        if reason in (QSystemTrayIcon.ActivationReason.Trigger, QSystemTrayIcon.ActivationReason.DoubleClick):
            self.toggle_main()

    def set_scan(self, on: bool) -> None:
        on = bool(on)
        self._scan_on = on
        if bool(self.prefs["scan.enabled"]) != on:
            self.prefs.set("scan.enabled", on, save=True)
        self._apply_scan_prefs()
        self.statusBar().showMessage(t("Tarama açık") if on else t("Tarama kapalı"), 3000)

    def show_main(self) -> None:
        if self.isMinimized():
            self.showNormal()
        else:
            self.show()
        self.raise_()
        self.activateWindow()

    def toggle_main(self) -> None:
        if self.isVisible() and not self.isMinimized():
            if self.tray is not None and self.tray.isVisible():
                self.hide()
            else:
                self.showMinimized()
        else:
            self.show_main()

    def _ensure_popup(self) -> ScanPopup:
        if self.scan_popup is None:
            self.scan_popup = ScanPopup(self.prefs, groups=self.groups)
            self.scan_popup.group_chosen.connect(self._popup_group)
            self.scan_popup.lookup_requested.connect(self.popup_lookup)
            self.scan_popup.open_in_main.connect(self._open_in_main)
            self.scan_popup.link_activated.connect(self._on_popup_link)
            self.scan_popup.play_requested.connect(self._play_popup_sound)
        return self.scan_popup

    def popup_lookup(self, word: str | None = "") -> None:
        """Show ``word`` (empty = the clipboard text) in the scan popup."""
        word = (word or "").strip()
        if not word:
            word = self.scanner.clipboard_word() or ""
            if not word:
                self.statusBar().showMessage(t("Panoda aranacak kelime yok."), 3000)
                return
        if not self._loading_done:
            self._pending_popup = word
            return
        entries, fuzzy = self._search_with_fallback(word)
        popup = self._ensure_popup()
        popup.show_result(word, self._with_media(entries), fuzzy, bool(self.prefs["scan.near_cursor"]))
        # the sounds come from the articles as the dictionary wrote them (the
        # popup shows them rewritten for the viewer, where they were not found)
        popup.dz_sounds = [(e.dictionary_id, n, lb) for e in entries for n, lb in article_sounds(e.definition)]
        popup.dz_sound_pos = -1
        popup.sound.setEnabled(bool(popup.dz_sounds) or bool(entries and self._voice_ready()))
        if entries:
            if self.prefs["history.enabled"] and self.prefs["scan.record_history"]:
                self.history.record(word)
                self._refresh_history_pane()
            self._auto_sound(entries)

    def _open_in_main(self, word: str) -> None:
        if self.scan_popup is not None:
            self.scan_popup.hide()
        self.show_main()
        if word:
            self._open_word(word)

    def _on_popup_link(self, url: str) -> None:
        from urllib.parse import unquote

        if url.startswith(("dict:", "bword:")):
            self.popup_lookup(unquote(url.split(":", 1)[1].lstrip("/")))
            return
        if url.startswith("dictz-action:"):
            _, action, idx = url.split(":", 2)
            view = self.scan_popup.view if self.scan_popup else None
            if view is None:
                return
            if action in ("articles", "more", "tour"):
                self._open_in_main("")
                {"articles": lambda: self._article_search(view.word), "more": lambda: self.open_center(2),
                 "tour": self._tour}[action]()
                return
            groups = group_by_dictionary(view.entries)
            i = int(idx)
            if action == "use":
                hidden = self._not_found_extra(view.word)
                if i < len(hidden):
                    self._use_hidden(hidden[i][0])
                    self.popup_lookup(view.word)
                return
            if i >= len(groups):
                return
            if action == "copy":
                from ..core.htmltext import to_text

                self.scanner.ignore_for(1.0)
                QApplication.clipboard().setText(
                    "\n\n".join(f"{e.headword}\n{to_text(e.definition)}" for e in groups[i][1]))
            elif action == "only":
                self._open_in_main("")
                self._open_word(view.word, [groups[i][0]], new_tab=True)
            return
        if url.startswith("dictz-say:"):
            self._say_url(url)
            return
        audio = parse_audio_url(url)
        if audio is not None:
            self._play_audio(*audio)
            return
        if url.startswith(("http://", "https://", "mailto:")):
            QDesktopServices.openUrl(QUrl(url))
            return
        view = self.scan_popup.view if self.scan_popup else None
        if (url.startswith("sound://") or media_kind(url) == "audio") and view and view.entries:
            self._play_audio(view.entries[0].dictionary_id, url.removeprefix("sound://"))

    def _on_hotkey(self, name: str) -> None:
        if name == "show_main":
            self.toggle_main()
        elif name == "toggle_scan":
            self.set_scan(not self._scan_on)
        elif name == "lookup_clipboard":
            self.popup_lookup("")
        elif name == "read_selection":
            self.read_selection()

    def read_selection(self) -> None:
        """Read the text selected in any program aloud (0.4.5); where the
        selection cannot be seen (Windows, macOS): the copied text."""
        from PySide6.QtGui import QClipboard, QGuiApplication

        from ..core import voices
        from ..core.i18n import current

        cb = QGuiApplication.clipboard()
        text = (cb.text(QClipboard.Mode.Selection) if cb.supportsSelection() else "") or cb.text()
        if not text.strip():
            self.statusBar().showMessage(t("Okunacak metin yok: önce seçin ya da kopyalayın."), 4000)
            return
        qm = self.query_manager

        def langs_of(word: str) -> list[str]:
            return [pair[0] for d in qm.found_in(word) if (pair := qm.langs(d))]

        lang = voices.text_lang(text, langs_of, current())
        self._reader().say(lang or "en", text, self, limit=3000)

    # ---------------------------------------------------- `dictz show / popup / watch`
    def _remote_handler(self, req: dict) -> dict:
        """Runs in the instance-server thread; the work is done on the GUI thread."""
        cmd = req.get("cmd")
        if cmd == "ping":
            return {"ok": True, "edition": "python", "version": __version__}
        if cmd == "scan":
            state = req.get("state", "status")
            if state not in ("on", "off", "toggle", "status"):
                return {"ok": False, "error": f"unknown state: {state}"}
            new = {"on": True, "off": False, "toggle": not self._scan_on}.get(state, self._scan_on)
            if state != "status":
                self._scan_on = new
                self.remote_request.emit({"cmd": "scan", "on": new})
            return {"ok": True, "scan": new}
        if cmd in ("show", "hide", "toggle", "lookup", "popup", "open", "quit"):
            self.remote_request.emit(dict(req))
            return {"ok": True}
        return {"ok": False, "error": f"unknown command: {cmd}"}

    def _on_remote(self, req: dict) -> None:
        cmd = req.get("cmd")
        if cmd == "show":
            self.show_main()
        elif cmd == "hide":
            self.hide()
        elif cmd == "toggle":
            self.toggle_main()
        elif cmd == "lookup":
            self.show_main()
            self._open_word(str(req.get("word", "")).strip())
        elif cmd == "popup":
            self.popup_lookup(str(req.get("word", "")))
        elif cmd == "scan":
            self.set_scan(bool(req.get("on")))
        elif cmd == "open":
            files = [Path(f) for f in req.get("files", []) if isinstance(f, str)]
            self.show_main()
            if files:
                self.add_paths(files)
        elif cmd == "quit":
            self.quit_app()


def _restart_detached() -> None:
    """Start dictz again with the same arguments (after a language or scale change)."""
    from PySide6.QtCore import QProcess

    if os.environ.pop("DICTZ_QT_SCALE", None):
        os.environ.pop("QT_SCALE_FACTOR", None)  # ours: the new dictz reads the scale again
    if os.environ.pop("DICTZ_SAFE", None):
        os.environ.pop("DICTZ_NO_WEBENGINE", None)  # the new dictz decides again
    if getattr(sys, "frozen", False):
        program, args = sys.executable, sys.argv[1:]
    else:
        program = sys.executable
        if sys.platform == "win32":
            pyw = Path(sys.executable).with_name("pythonw.exe")
            program = str(pyw) if pyw.exists() else program
        args = ["-m", "dictz", *sys.argv[1:]]
    if os.environ.get("APPIMAGE"):
        program, args = os.environ["APPIMAGE"], sys.argv[1:]
    QProcess.startDetached(program, args)
