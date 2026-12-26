"""Article viewer: QtWebEngine when available, QTextBrowser otherwise."""
from __future__ import annotations

import html
import os
import re
import sys
from collections.abc import Callable
from pathlib import Path
from urllib.parse import quote

from PySide6.QtCore import Qt, QUrl, Signal
from PySide6.QtWidgets import QTextBrowser, QVBoxLayout, QWidget

from ..core import htmltext, prettytext
from ..core.i18n import percent, t
from ..parsers.base import DictionaryEntry
from ..storage.settings import Preferences
from . import dicticons, icons, plainview, themes

#: Why the web viewer is not used ("" when it is); shown in Yardım → Hakkında / the log.
WEBENGINE_ERROR = ""
try:
    if os.environ.get("DICTZ_NO_WEBENGINE"):
        raise ImportError("DICTZ_NO_WEBENGINE is set")
    from PySide6.QtWebEngineCore import QWebEnginePage
    from PySide6.QtWebEngineWidgets import QWebEngineView
    HAS_WEBENGINE = True
except ImportError as exc:
    QWebEngineView = None  # type: ignore
    QWebEnginePage = None  # type: ignore
    HAS_WEBENGINE = False
    WEBENGINE_ERROR = str(exc) or exc.__class__.__name__
    import logging

    logging.getLogger("dictz").warning("QtWebEngine unavailable, plain article viewer used: %s", WEBENGINE_ERROR)


def webengine_install_command() -> str:
    """The pip command that adds the missing web viewer to *this* Python.

    Since Qt 6.12 QtWebEngine is a wheel of its own (PySide6-WebEngine); the
    version has to match PySide6 exactly."""
    try:
        import PySide6

        ver = PySide6.__version__
    except Exception:  # noqa: BLE001
        ver = "6.12.0"
    return f'"{sys.executable}" -m pip install "PySide6-WebEngine=={ver}.*"'


def webengine_note() -> str:
    """HTML paragraph for Yardım → Hakkında: empty when the web viewer works."""
    if HAS_WEBENGINE or os.environ.get("DICTZ_NO_WEBENGINE") or getattr(sys, "frozen", False):
        return ""
    text = (t("Web görünümü yok, sade görünüm kullanılıyor:") + f" {html.escape(WEBENGINE_ERROR)}<br>"
            + t("Açmak için terminalde:") + f"<br><code>{html.escape(webengine_install_command())}</code>")
    try:
        import PySide6

        if not os.access(Path(PySide6.__file__).parent, os.W_OK):
            text += "<br>" + t("PySide6 bütün kullanıcılar için kurulu: komutu yönetici olarak çalıştırın "
                               "(--user ile kurulursa PySide6 bozulur).")
    except Exception:  # noqa: BLE001
        pass
    return f"<p>{text}</p>"


if HAS_WEBENGINE:
    class _LinkPage(QWebEnginePage):  # type: ignore[misc, valid-type]
        """Hands clicked links to the window instead of navigating away."""

        def __init__(self, on_link, parent=None):
            super().__init__(parent)
            self._on_link = on_link

        def acceptNavigationRequest(self, url, nav_type, is_main_frame):  # noqa: N802
            if nav_type == QWebEnginePage.NavigationType.NavigationTypeLinkClicked:
                self._on_link(url.toString())
                return False
            return super().acceptNavigationRequest(url, nav_type, is_main_frame)


def group_by_dictionary(entries: list[DictionaryEntry]) -> list[tuple[str, list[DictionaryEntry]]]:
    groups: list[tuple[str, list[DictionaryEntry]]] = []
    for e in entries:
        if not groups or groups[-1][0] != e.dictionary_id:
            groups.append((e.dictionary_id, []))
        groups[-1][1].append(e)
    return groups


#: (loading, number of dictionaries ready) for the welcome page; set by the
#: main window.
welcome_state: Callable[[], tuple[bool, int]] | None = None
#: word → the dictionaries that have it but are not searched (0.4.4): name, title, on
not_found_extra: Callable[[str], list[tuple[str, str, bool]]] | None = None
#: the word of the day: word, its first lines, dictionary
word_of_day: Callable[[], tuple[str, str, str] | None] | None = None
#: a headword's meaning in one line, for the words of a searched sentence
meaning_of: Callable[[str], str] | None = None
#: (dictionary, file) → a file of the dictionary: its own style sheet (0.4.4)
resource: Callable[[str, str], bytes | None] | None = None


class DefinitionView(QWidget):
    link_activated = Signal(str)
    find_result = Signal(int, int)  # active match, total
    # right click (0.3.4): where (global) and the selected text
    context_requested = Signal(object, str)
    # a word double-clicked in the article (0.3.6)
    word_double_clicked = Signal(str)

    def __init__(self, prefs: Preferences, parent: QWidget | None = None):
        super().__init__(parent)
        self.prefs = prefs
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        self.word = ""
        self.group = ""
        self.entries: list[DictionaryEntry] = []
        self.suggestions: list[tuple[str, float]] = []
        self._body = ""
        self._zoom = 1.0
        self._redraws = 0
        if HAS_WEBENGINE:
            self._view = QWebEngineView(self)
            self._view.setPage(_LinkPage(self.link_activated.emit, self._view))
            self._view.page().renderProcessTerminated.connect(self._drawing_ended)
            layout.addWidget(self._view)
            self._html_mode = "web"
        else:
            tb = QTextBrowser(self)
            tb.setOpenLinks(False)
            tb.anchorClicked.connect(lambda url: self.link_activated.emit(url.toString()))
            self._view = tb
            layout.addWidget(tb)
            self._html_mode = "text"
        self.set_zoom(float(prefs["article.zoom"]))
        self._view.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self._view.customContextMenuRequested.connect(
            lambda pos: self.context_requested.emit(self._view.mapToGlobal(pos), self.selected_text()))
        self._dbl_watched: set[int] = set()
        self._watch_double_clicks()

    def _watch_double_clicks(self) -> None:
        """Double clicks reach the widget that draws the page (QTextBrowser's
        viewport, QWebEngineView's render widget, made after the first page)."""
        targets = [self._view.viewport()] if self._html_mode == "text" else [self._view.focusProxy()]  # type: ignore[attr-defined]
        for w in targets:
            if w is not None and id(w) not in self._dbl_watched:
                self._dbl_watched.add(id(w))
                w.installEventFilter(self)

    def eventFilter(self, obj, event):  # noqa: N802
        from PySide6.QtCore import QEvent, QTimer

        if event.type() == QEvent.Type.MouseButtonDblClick:
            # the browser selects the word first; read it a moment later
            QTimer.singleShot(60, self, self._emit_double_click)
        return super().eventFilter(obj, event)

    def _emit_double_click(self) -> None:
        from ..core.scantext import clean_scan_text

        word = clean_scan_text(self.selected_text(), 80)
        if word:
            self.word_double_clicked.emit(word)

    def selected_text(self) -> str:
        """The text selected in the article ("" = none)."""
        if self._html_mode == "web":
            return self._view.selectedText().strip()  # type: ignore[attr-defined]
        return self._view.textCursor().selectedText().replace("\u2029", "\n").strip()  # type: ignore[attr-defined]

    def copy_selection(self) -> None:
        if self._html_mode == "web":
            self._view.triggerPageAction(self._view.page().WebAction.Copy)  # type: ignore[attr-defined]
        else:
            self._view.copy()  # type: ignore[attr-defined]

    # ------------------------------------------------------------ settings
    def set_zoom(self, factor: float) -> None:
        factor = max(0.5, min(3.0, factor))
        if self._html_mode == "web":
            self._view.setZoomFactor(factor)  # type: ignore[attr-defined]
        else:
            self._zoom = factor
            self.refresh_style()

    def refresh_style(self) -> None:
        """Re-render with the current preferences."""
        if self._body:
            self.set_html(self._body)

    # ------------------------------------------------------------ content
    def show_welcome(self) -> None:
        """The empty page: dictz, then what to do now — wait while the
        dictionaries load, start typing when they are ready, or add some (the
        same three texts as the Rust edition; before 0.2.5 it always said
        "add a dictionary" and the shortcut line was not translated)."""
        self.word, self.entries, self.suggestions = "", [], []
        loading, count = welcome_state() if welcome_state is not None else (False, 0)
        if loading and count == 0:
            what = t("Sözlükler yükleniyor…")
        elif count:
            what = t("{n} sözlük hazır. Aramak için yazmaya başlayın.", n=count)
        else:
            what = t("Başlamak için Dosya → Sözlük Ekle (Ctrl+O) veya Klasör Ekle ile StarDict (.ifo), DSL (.dsl) ya da Babylon (.bgl) sözlüğü ekleyin; dosyaları pencereye sürükleyip bırakabilirsiniz.")  # noqa: E501
        more = ""
        if not loading and not count:
            more = (f'<p style="margin-top: 26px;"><a class="big" href="dictz-action:tour:0">'
                    f'{html.escape(t("Dillerimi seç, sözlükleri kur…"))}</a></p>')
        day = word_of_day() if word_of_day is not None and count and not loading else None
        if day is not None:
            more = (f'<div class="day"><p class="muted">{html.escape(t("Günün kelimesi"))}</p>'
                    f'<p><a class="big" href="bword://{quote(day[0])}">{html.escape(day[0])}</a></p>'
                    f'<p>{html.escape(day[1])}</p><p class="muted">{html.escape(day[2])}</p></div>')
        keys = t("Ctrl+F ara · Ctrl+T yeni sekme · Ctrl+R rastgele · Ctrl+D favori · F1 kısayollar")
        body = f"""
        <div style="text-align:center; padding: 80px 24px;">
            <h1 style="font-size: 2.2em; margin: 0;">dictz</h1>
            <p class="muted" style="margin: 6px 0 26px 0;">{html.escape(t("çok formatlı çevrimdışı sözlük"))}</p>
            <p class="muted">{html.escape(what)}</p>
            {more}
            <p class="muted" style="font-size: .85em; margin-top: 36px;">{html.escape(keys)}</p>
        </div>"""
        self.set_html(body)

    def show_not_found(self, query: str, suggestions: list[tuple[str, float]] | None = None) -> None:
        self.word, self.entries, self.suggestions = query, [], list(suggestions or [])
        did_you_mean = ""
        if suggestions:
            items = "".join(
                f'<li><a href="bword://{quote(w)}">{html.escape(w)}</a>'
                + (f' <span class="score">{percent(score)}</span>' if score else self._meaning(w)) + "</li>"
                for w, score in suggestions
            )
            # score 0 = the words of a searched phrase (0.4.3), not a guess
            head = t("Bunu mu demek istediniz?") if suggestions[0][1] else t("İfadedeki kelimeler")
            did_you_mean = f'<h3>{html.escape(head)}</h3><ul class="did-you-mean">{items}</ul>'
        hidden = ""
        if extra := not_found_extra(query) if not_found_extra is not None and query else []:
            items = "".join(f'<li><a href="dictz-action:use:{i}">{html.escape(title)}</a> <span class="muted">'
                            f'{html.escape(t("grup ya da dil süzgeci dışında") if on else t("kapalı"))}</span></li>'
                            for i, (_n, title, on) in enumerate(extra))
            hidden = f'<h3>{html.escape(t("Aranmayan sözlüklerinde var"))}</h3><ul class="did-you-mean">{items}</ul>'
        body = f"""
        <div class="page">
            <h2>{html.escape(t("Sonuç yok"))}</h2>
            <p class="muted">{t("“{word}” için hiçbir sözlükte eşleşme bulunamadı.", word=html.escape(query))}</p>
            {did_you_mean}
            {hidden}
            <p><a href="dictz-action:articles:0">{html.escape(t("Makalelerin içinde ara…"))}</a></p>
            <p><a href="dictz-action:more:0">{html.escape(t("Daha çok sözlük bul…"))}</a></p>
        </div>"""
        self.set_html(body)

    @staticmethod
    def _meaning(word: str) -> str:
        text = meaning_of(word) if meaning_of is not None else ""
        return f' <span class="muted">{html.escape(text)}</span>' if text else ""

    def show_entries(self, word: str, entries: list[DictionaryEntry]) -> None:
        if not entries:
            self.show_not_found(word)
            return
        self.word, self.entries, self.suggestions = word, list(entries), []
        p = self.prefs
        all_open = not p["article.collapsed"]
        head_cls = "" if p["article.show_dict_headers"] else " nohead"
        if not p["article.show_dict_headers"]:
            all_open = True
        dark = bool(themes.current(p)["dark"])
        if self._html_mode == "text":
            self.set_html(self._plain_entries(entries, dark))
            return
        parts: list[str] = []
        for i, (dict_name, items) in enumerate(group_by_dictionary(entries)):
            lk = dicticons.look(dict_name)
            v = lk.view
            is_open = " open" if all_open and (not v.get("closed") or head_cls) else ""
            cls = head_cls + (" noimg" if v.get("no_images") else "") + (" rtl" if v.get("rtl") else "")
            own = (f"font-size:{v['scale']}%;" if v.get("scale") else "")
            if v.get("font"):
                own += f"font-family:{html.escape(themes._css_name(v['font']))};"
            note = f'<div class="dnote">{html.escape(v["note"])}</div>' if v.get("note") else ""
            tint = themes._mix(lk.color, "#1b1f26" if dark else "#ffffff", 0.80 if dark else 0.88)
            ink = themes._mix(lk.color, "#ffffff", 0.40) if dark else lk.color
            count = f'<span class="count">{t("{n} madde", n=len(items))}</span>' if len(items) > 1 else ""
            langs = (f'<span class="chip lang">{html.escape(lk.langs[0])} → {html.escape(lk.langs[1])}</span>'
                     if lk.langs else "")
            fmt = f'<span class="chip fmt">{html.escape(lk.fmt)}</span>' if lk.fmt else ""
            parts.append(
                f'<details class="dict{cls}" id="dict-{i}" style="--dc:{lk.color};--dt:{tint};--dk:{ink}"{is_open}>'
                f'<summary title="{html.escape(lk.tooltip())}">'
                f'{dicticons.badge_html(dict_name)}<span class="dname">{html.escape(lk.title)}</span>'
                f'{langs}{fmt}{count}'
                f'<span class="actions"><a href="dictz-action:copy:{i}" title="{t("Makaleyi kopyala")}">⧉</a>'
                f'<a href="dictz-action:only:{i}" title="{t("Yalnızca bu sözlükte ara")}">◎</a></span>'
                f'<span class="chev">▾</span></summary><div class="dbody" style="{own}">{note}'
            )
            for e in items:
                parts.append(self._article(e, dark, say=self._say_lang(lk.langs, e.headword, v.get("voice", ""))))
            parts.append("</div></details>")
        self.set_html("\n".join(parts))

    def _say_lang(self, pair, word: str, own: str = "") -> str:
        """The language the 🔊 beside the headword reads in ("" = no speaker, 0.3.8)."""
        p = self.prefs
        if not (p["voice.enabled"] and p["voice.speaker"]):
            return ""
        from ..core import voices

        if not voices.available():
            return ""
        lang = voices.lang_for(own, pair, word)
        return lang if lang and voices.chosen(p["voice.voices"], lang) != "off" else ""

    @staticmethod
    def _article(e: DictionaryEntry, dark: bool, plain: bool = False, say: str = "") -> str:
        definition = plainview.readable_colors(e.definition, dark)
        if not plain:
            read = resource
            definition = plainview.own_css(
                definition, lambda name: read(e.dictionary_id, name) if read is not None else None, dark)
        if htmltext.looks_like_html(definition):
            body = f'<div class="definition">{definition}</div>'
        else:
            # plain text gets its parts marked and coloured (0.3.1)
            body = f'<div class="definition dz-plain">{prettytext.pretty_text(definition)}</div>'
        speaker = ""
        if say:
            from ..core import voices
            from ..core.media import SPEAKER_SVG

            tip = html.escape(f"{t('Sesli oku')} — {voices.language_name(say)}")
            speaker = (f'<a class="dz-audio dz-say" href="dictz-say:{say}/{quote(e.headword, safe="")}" '
                       f'title="{tip}">{SPEAKER_SVG}</a>')
        return f'<div class="article"><div class="headword">{html.escape(e.headword)}{speaker}</div>{body}</div>'

    def _plain_entries(self, entries: list[DictionaryEntry], dark: bool) -> str:
        """The articles as HTML that ``QTextBrowser`` can draw (see ``plainview``)."""
        p = self.prefs
        art = themes.current(p)["article"]
        width = max(200, self._view.viewport().width() - 60)  # type: ignore[attr-defined]
        max_w = min(width, int(p["article.max_width"]) or width)
        max_h = int(p["article.image_height"])  # 0 = the picture's own size
        speaker = plainview.png_uri(icons._render("sound", art["muted"], 32) or icons.app_icon().pixmap(32))
        sep = f'<hr style="border: none; height: 1px; background-color: {art["border"]}">'
        parts: list[str] = []
        for i, (dict_name, items) in enumerate(group_by_dictionary(entries)):
            lk = dicticons.look(dict_name)
            if p["article.show_dict_headers"]:
                parts.append(plainview.header(
                    i, lk.title, plainview.png_uri(dicticons.pixmap(dict_name, 16, 2.0)), lk.color,
                    themes._mix(lk.color, art["strip"], 0.86), art["fg"], art["muted"],
                    f"{lk.langs[0]} → {lk.langs[1]}" if lk.langs else "",
                    t("{n} madde", n=len(items)) if len(items) > 1 else "",
                    t("Makaleyi kopyala"), t("Yalnızca bu sözlükte ara")))
            else:
                parts.append(f'<a name="dict-{i}"></a>')
            v = lk.view
            own = f"font-family: '{v['font'].replace(chr(39), '')}';" if v.get("font") else ""
            if v.get("scale"):
                own += f"font-size: {round(int(p['article.font_size']) * v['scale'] / 100)}px;"
            parts.append(f'<div {"dir=rtl " if v.get("rtl") else ""}'
                         f'style="margin: 2px 12px 8px 14px; line-height: 135%; {html.escape(own)}">')
            if v.get("note"):
                parts.append(f'<p style="color: {art["muted"]}"><i>{html.escape(v["note"])}</i></p>')
            for j, e in enumerate(items):
                if j:
                    parts.append(sep)
                body = self._article(e, dark, plain=True, say=self._say_lang(lk.langs, e.headword, v.get("voice", "")))
                if v.get("no_images"):
                    body = re.sub(r"(?i)<img\b[^>]*>", "", body)
                parts.append(plainview.plain_body(body, speaker, max_w, max_h))
            parts.append("</div>")
        return "\n".join(parts)

    def print_to(self, printer, done: Callable[[bool], None] | None = None) -> None:
        """Print the page as it is shown (Dosya → Makaleyi yazdır…)."""
        if HAS_WEBENGINE and not isinstance(self._view, QTextBrowser):
            view = self._view
            if done is not None:
                view.printFinished.connect(done, Qt.ConnectionType.SingleShotConnection)  # type: ignore[attr-defined]
            view.print(printer)  # type: ignore[attr-defined]
        else:
            self._view.document().print_(printer)  # type: ignore[attr-defined]
            if done is not None:
                done(True)

    def set_html(self, body_html: str) -> None:
        self._body = body_html
        css = self._web_css() if self._html_mode == "web" else self._plain_css()
        full = (f"<!doctype html><html><head><meta charset='utf-8'><style>{css}</style></head>"
                f"<body><main>{body_html}</main></body></html>")
        if self._html_mode == "web":
            from PySide6.QtCore import QTimer

            self._load_page(full)
            QTimer.singleShot(300, self, self._watch_double_clicks)
        else:
            self._view.setHtml(full)  # type: ignore[attr-defined]

    #: Qt hands ``setHtml`` to the browser as an address of at most 2 MB (every
    #: letter outside ASCII counts six to nine there); a longer page stays empty.
    MAX_INLINE = 1_900_000

    def _load_page(self, full: str) -> None:
        if len(quote(full, safe="")) < self.MAX_INLINE or self.prefs.path is None:
            self._view.setHtml(full, QUrl("dictz://article/"))  # type: ignore[attr-defined]
            return
        page = self.prefs.path.parent / "cache" / f"page-{id(self):x}.html"
        try:
            page.parent.mkdir(parents=True, exist_ok=True)
            page.write_text(full, encoding="utf-8")
        except OSError:
            self._view.setHtml(full, QUrl("dictz://article/"))  # type: ignore[attr-defined]
            return
        self._page_file = page
        self._view.load(QUrl.fromLocalFile(str(page)))  # type: ignore[attr-defined]

    def _drawing_ended(self, status, _code: int) -> None:
        """The browser process that draws the article went away (memory, a
        graphics driver): draw it again, a few times at most."""
        from PySide6.QtCore import QTimer

        if status == QWebEnginePage.RenderProcessTerminationStatus.NormalTerminationStatus:
            return
        self._redraws += 1
        if self._redraws <= 3 and self._body:
            QTimer.singleShot(400 * self._redraws, self, lambda: self.set_html(self._body))

    def _web_css(self) -> str:
        """The article style, then the reader's own (``article.css``)."""
        own = themes.user_css(self.prefs.path.parent) if self.prefs.path is not None else ""
        return themes.definition_css(self.prefs) + own.replace("</", "<\\/")

    def _plain_css(self) -> str:
        p = self.prefs
        th = themes.current(p)
        art = th["article"]
        accent = themes.accent_of(p)
        if th["dark"]:
            head_fg, link = themes._mix(accent, "#ffffff", 0.55), themes._mix(accent, "#ffffff", 0.35)
        else:
            head_fg, link = themes._mix(accent, "#000000", 0.35), accent
        fam = p["article.font_family"] or p["appearance.ui_font_family"]
        return plainview.css(art["bg"], art["fg"], art["muted"], link, head_fg,
                             f'"{fam}", ' if fam else "", round(int(p["article.font_size"]) * self._zoom))

    # ------------------------------------------------------------ actions
    def scroll_to_dictionary(self, index: int) -> None:
        if self._html_mode == "web":
            self._view.page().runJavaScript(  # type: ignore[attr-defined]
                f"var d=document.getElementById('dict-{index}'); if(d){{d.open=true; d.scrollIntoView({{behavior:'smooth'}});}}")
        else:
            self._view.scrollToAnchor(f"dict-{index}")  # type: ignore[attr-defined]

    def set_all_open(self, opened: bool) -> None:
        if self._html_mode == "web":
            self._view.page().runJavaScript(  # type: ignore[attr-defined]
                f"document.querySelectorAll('details.dict').forEach(d=>d.open={'true' if opened else 'false'});")

    def find(self, text: str, backward: bool = False, case: bool = False) -> None:
        if self._html_mode == "web":
            flags = QWebEnginePage.FindFlag(0)
            if backward:
                flags |= QWebEnginePage.FindFlag.FindBackward
            if case:
                flags |= QWebEnginePage.FindFlag.FindCaseSensitively

            def done(result) -> None:
                try:
                    self.find_result.emit(result.activeMatch(), result.numberOfMatches())
                except AttributeError:
                    self.find_result.emit(0, 0)

            self._view.findText(text, flags, done)  # type: ignore[attr-defined]
        else:
            from PySide6.QtGui import QTextDocument

            flags = QTextDocument.FindFlag(0)
            if backward:
                flags |= QTextDocument.FindFlag.FindBackward
            if case:
                flags |= QTextDocument.FindFlag.FindCaseSensitively
            ok = self._view.find(text, flags)  # type: ignore[attr-defined]
            self.find_result.emit(1 if ok else 0, 1 if ok else 0)

    def article_text(self, group_index: int | None = None) -> str:
        """Plain text of all articles, or of one dictionary group."""
        from ..core.htmltext import to_text

        groups = group_by_dictionary(self.entries)
        if group_index is not None:
            groups = groups[group_index:group_index + 1]
        out = []
        for name, items in groups:
            out.append(f"== {name} ==")
            for e in items:
                out.append(e.headword)
                out.extend(f"  {ln}" if ln else "" for ln in to_text(e.definition).split("\n"))
                out.append("")
        return "\n".join(out).rstrip() + "\n"

    def article_html(self) -> str:
        css = self._web_css()
        return (f"<!doctype html><html><head><meta charset='utf-8'><title>{html.escape(self.word)} — dictz</title>"
                f"<style>{css}</style></head><body><main>{self._body}</main></body></html>")
