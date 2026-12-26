"""The 0.3.6 additions of the main window, kept apart from ``main_window.py``:
morphology and transliteration in the look-ups, the extra sources (sound
folders, Wikipedia, DICT, Lingua Libre, Forvo, websites, programs),
double click and Ctrl+C+C look-ups, changeable shortcuts, Anki, and the
export / import of the history and the favourites.
"""
from __future__ import annotations

from pathlib import Path

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtGui import QKeySequence, QShortcut
from PySide6.QtWidgets import QApplication, QFileDialog, QMessageBox

from ..core import chinese, translit
from ..core import shortcuts as _sc
from ..core.htmltext import article_sounds, to_text
from ..core.i18n import t
from ..core.morph import Morphology
from ..parsers.base import DictionaryEntry
from ..services import sources as _src
from ..storage import exchange
from .threads import SafeThread


class _OnlineWorker(SafeThread):
    """Asks the network / program sources for one word, one after another;
    each answer is sent as soon as it is there."""

    found = Signal(str, str, object)  # source name, word, [(dictionary, headword, article)]

    def __init__(self, word: str, srcs: list, timeout: float, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self.word, self.srcs, self.timeout = word, srcs, timeout

    def run(self) -> None:
        from concurrent.futures import ThreadPoolExecutor, as_completed

        with ThreadPoolExecutor(max_workers=4) as ex:
            futs = {ex.submit(_src.fetch, s, self.word, self.timeout): s for s in self.srcs}
            for f in as_completed(futs):
                try:
                    got = f.result()
                except Exception:  # noqa: BLE001 — one bad source never stops the others
                    got = []
                self.found.emit(futs[f].name, self.word, got)


class _AnkiWorker(SafeThread):
    done = Signal(str, object)  # word, error or None

    def __init__(self, prefs, front: str, back: str, sound: tuple[str, bytes] | None = None,
                 parent: QObject | None = None) -> None:
        super().__init__(parent)
        self.prefs, self.front, self.back, self.sound = prefs, front, back, sound

    def run(self) -> None:
        from ..services.anki import add_note

        self.done.emit(self.front, add_note(self.prefs, self.front, self.back, self.sound))


class ExtrasMixin:
    """Mixed into ``MainWindow``."""

    # ------------------------------------------------------------ set-up
    def _init_extras(self) -> None:
        self._morph: Morphology | None = None
        self._morph_conf: tuple | None = None
        self._translit: list[str] = []
        self._sound_folders: _src.SoundFolders | None = None
        self._sound_conf: tuple | None = None
        self._online_cache: dict[tuple[str, str], list] = {}
        self._online_workers: list[_OnlineWorker] = []
        self._anki_workers: list[_AnkiWorker] = []
        self._online_timer = QTimer(self)
        self._online_timer.setSingleShot(True)
        self._online_timer.timeout.connect(self._fetch_online)
        self._sc_actions: dict[str, object] = {}
        self._sc_new_tab: QShortcut | None = None
        self.scanner.double_copied.connect(self._on_double_copy)
        self.tabs.word_double_clicked.connect(self._on_double_click)

    def _apply_extras_prefs(self) -> None:
        p = self.prefs
        conf = (bool(p["morphology.enabled"]), bool(p["morphology.builtin"]), tuple(p["morphology.folders"]),
                tuple(p["morphology.disabled"]))
        if conf != self._morph_conf:
            self._morph_conf = conf
            self._morph = Morphology(list(conf[2]), conf[1], list(conf[3])) if conf[0] else None
        self._translit = [c.strip() for c in p["morphology.transliteration"] if c.strip()]
        sconf = tuple(p["sources.sound_dirs"])
        if sconf != self._sound_conf:
            self._sound_conf = sconf
            self._sound_folders = _src.SoundFolders(list(sconf)) if sconf else None
            if self._sound_folders is not None:
                self.query_manager.set_media(_src.SoundFolders.NAME, self._sound_folders)
        self._bind_shortcuts()

    # ------------------------------------------------------------ morphology
    def _alt_forms(self, word: str) -> list[str]:
        out = chinese.alternatives(word)  # 漢語 ↔ 汉语
        if self._translit:
            out += translit.alternatives(word, self._translit)
        if self._morph is not None:
            out += self._morph.forms(word)
        return [w for w in dict.fromkeys(out) if w != word]

    def _morph_entries(self, word: str, dictionaries: list[str] | None, limit: int,
                       have: list[DictionaryEntry] | None = None) -> list[DictionaryEntry]:
        """Articles of the base forms of ``word`` (kalemler → kalem), the
        forms a dictionary has, in the order they were found."""
        out: list[DictionaryEntry] = []
        seen = {(e.dictionary_id, e.headword) for e in (have or [])}
        for form in self._alt_forms(word):
            if len(out) >= limit:
                break
            for e in self.query_manager.search(form, exact=True, dictionaries=dictionaries,
                                               max_articles=limit - len(out)):
                if (e.dictionary_id, e.headword) not in seen:
                    seen.add((e.dictionary_id, e.headword))
                    out.append(e)
        return out

    def _sound_entries(self, word: str, forms: bool = True) -> list[DictionaryEntry]:
        if self._sound_folders is None:
            return []
        # the word's own file, else one of its base forms' (apples → apple.ogg)
        for w in [word] + (self._alt_forms(word) if forms else []):
            body = self._sound_folders.lookup(w)
            if body:
                return [DictionaryEntry(w, body, _src.SoundFolders.NAME)]
        return []

    # ------------------------------------------------------------ online sources
    def _schedule_online(self, word: str) -> None:
        p = self.prefs
        if not word or not p["sources.online"] or not _src.configured(p):
            return
        self._online_word = word
        self._online_timer.start(650)  # not on every letter typed

    def _fetch_online(self) -> None:
        word = getattr(self, "_online_word", "")
        if not word or self.tabs.current_word() != word:
            return
        srcs = []
        for s in _src.configured(self.prefs):
            hit = self._online_cache.get((s.name, word))
            if hit is None:
                srcs.append(s)
            elif hit:
                self._on_online(s.name, word, hit)
        if not srcs:
            return
        w = _OnlineWorker(word, srcs, float(self.prefs["sources.timeout"]), self)
        w.found.connect(self._on_online)
        w.finished.connect(lambda w=w: self._online_workers.remove(w) if w in self._online_workers else None)
        self._online_workers.append(w)
        w.start()
        self.statusBar().showMessage(t("Çevrimiçi kaynaklar soruluyor…"), 2500)

    def _on_online(self, source: str, word: str, got: list) -> None:
        from ..core.media import rewrite_media_html

        self._online_cache[(source, word)] = list(got)
        if len(self._online_cache) > 400:
            for k in list(self._online_cache)[:100]:
                del self._online_cache[k]
        if not got:
            return
        entries = [DictionaryEntry(hw, body, name) for name, hw, body in got]
        remote = _src.RemoteSounds()
        for e in entries:
            if self.query_manager.media(e.dictionary_id) is None:
                self.query_manager.set_media(e.dictionary_id, remote)
        shown = [DictionaryEntry(e.headword, rewrite_media_html(e.definition, e.dictionary_id, None),
                                 e.dictionary_id) for e in entries]
        views = self.tabs.append_to(word, shown)
        for v in views:
            v.dz_sounds = list(getattr(v, "dz_sounds", []) or []) + [
                (e.dictionary_id, n, lb) for e in entries for n, lb in article_sounds(e.definition)]
        if self.tabs.current_view() in views:
            self._update_sound_button()
            self._refresh_found_in(list(self.tabs.current_view().entries))

    # ------------------------------------------------------------ double click / Ctrl+C+C
    def _on_double_click(self, word: str) -> None:
        how = self.prefs["article.double_click"]
        if how == "off":
            return
        if how == "popup":
            self.popup_lookup(word)
        else:
            self._open_word(word, new_tab=how == "new_tab")

    def _on_double_copy(self, word: str) -> None:
        if self.prefs["hotkeys.ctrl_c_c_target"] == "main":
            self.show_main()
            self._open_word(word)
        else:
            self.popup_lookup(word)

    # ------------------------------------------------------------ shortcuts
    def _bind_shortcuts(self) -> None:
        """The menu actions get the keys of Tercihler → Kısayollar (0.3.6)."""
        from PySide6.QtGui import QAction

        def norm(k: str) -> str:
            return QKeySequence(k).toString().lower()

        if not self._sc_actions:
            by_keys = {norm(k): i for i, k, _d in _sc.ACTIONS}
            for a in self.findChildren(QAction):
                k = a.shortcut().toString().lower()
                if k and k in by_keys and by_keys[k] not in self._sc_actions:
                    self._sc_actions[by_keys[k]] = a
        keys = _sc.effective(self.prefs["hotkeys.app_shortcuts"])
        for ident, a in self._sc_actions.items():
            a.setShortcut(QKeySequence(keys.get(ident, "")))
        if self._sc_new_tab is None:
            self._sc_new_tab = QShortcut(QKeySequence(), self.search_box)
            self._sc_new_tab.activated.connect(self._run_search_new_tab)
        self._sc_new_tab.setKey(QKeySequence(keys.get("search_new_tab", "")))

    # ------------------------------------------------------------ Anki
    def _send_to_anki(self, front: str | None = None, back: str | None = None) -> None:
        from ..services.anki import note_back

        p = self.prefs
        word = (front or self.tabs.current_word() or self.search_box.text()).strip()
        if not word:
            self.statusBar().showMessage(t("Anki'ye gönderilecek kelime yok."), 3000)
            return
        if not p["anki.enabled"]:
            p.set("anki.enabled", True, save=True)
            self.statusBar().showMessage(t("Anki'ye gönderme açıldı (Tercihler → Anki)."), 4000)
        if back is None:
            v = self.tabs.current_view()
            back = v.article_text() if v is not None and v.word == word else ""
        w = _AnkiWorker(p, word, note_back(back), self._anki_sound(word) if p["anki.sound"] else None, self)
        w.done.connect(self._anki_done)
        w.finished.connect(lambda w=w: self._anki_workers.remove(w) if w in self._anki_workers else None)
        self._anki_workers.append(w)
        w.start()

    def _anki_sound(self, word: str) -> tuple[str, bytes] | None:
        """The first sound the dictionaries on this computer have for ``word``."""
        for e in self.query_manager.search(word, exact=True, max_articles=20):
            media = self.query_manager.media(e.dictionary_id)
            for name, _label in article_sounds(e.definition) if media is not None else []:
                if "://" not in name and (data := media.read(name)):
                    return name, data
        return None

    def _anki_done(self, word: str, error) -> None:
        if error is None:
            self.statusBar().showMessage(t("Anki'ye eklendi: {w}", w=word), 4000)
        else:
            self.statusBar().showMessage(t("Anki'ye eklenemedi: {e}", e=str(error)), 10000)

    # ------------------------------------------------------------ export / import
    def _file_filter(self) -> str:
        return ";;".join(f"{t(name)} (*.{ext})" for ext, name in exchange.FORMATS)

    def _definition_of(self, word: str) -> str:
        entries = self.query_manager.search(word, exact=True, max_articles=3)
        return "\n\n".join(to_text(e.definition) for e in entries)[:4000]

    def _export_items(self, kind: str) -> None:
        title = t("Favorileri dışa aktar") if kind == "favorites" else t("Geçmişi dışa aktar")
        default = "dictz-favoriler.html" if kind == "favorites" else "dictz-gecmis.html"
        path, chosen = QFileDialog.getSaveFileName(self, title, default, self._file_filter())
        if not path:
            return
        fmt = exchange.format_of(path)
        if "." not in Path(path).name and chosen:
            fmt = chosen.rsplit("*.", 1)[-1].rstrip(")")
            path += "." + fmt
        records = self.history.favorite_items() if kind == "favorites" else self.history.history_items()
        if fmt in ("tsv", "html") and (kind == "favorites" or len(records) <= 2000):
            QApplication.setOverrideCursor(self.cursor())
            try:
                for r in records:
                    r["definition"] = self._definition_of(r["word"])
            finally:
                QApplication.restoreOverrideCursor()
        try:
            Path(path).write_text(exchange.export(kind, records, fmt), encoding="utf-8")
        except OSError as exc:
            QMessageBox.warning(self, title, str(exc))
            return
        self.statusBar().showMessage(t("{n} kelime kaydedildi: {path}", n=len(records), path=path), 5000)

    def _import_items(self, kind: str) -> None:
        title = t("Favorileri içe aktar") if kind == "favorites" else t("Geçmişi içe aktar")
        path, _ = QFileDialog.getOpenFileName(self, title, "", self._file_filter() + ";;* (*)")
        if not path:
            return
        try:
            text = Path(path).read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            QMessageBox.warning(self, title, str(exc))
            return
        records = exchange.parse(text, exchange.format_of(path))
        n = self.history.import_favorites(records) if kind == "favorites" else self.history.import_history(records)
        self._refresh_favorites_pane()
        self._refresh_history_pane()
        self._update_favorite_button(self.tabs.current_word())
        self.statusBar().showMessage(t("{n} kelime eklendi ({m} okundu)", n=n, m=len(records)), 5000)
