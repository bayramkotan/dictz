"""0.4.4: folders of the favourites, cards, the DICT service, the report, the
first-run window, words found where they are not searched."""
from __future__ import annotations

import socket
import sqlite3
import threading
from pathlib import Path

import pytest

from dictz.center import install
from dictz.core import chinese, course, dictserve, report, serve
from dictz.core.query_manager import QueryManager
from dictz.storage.history import HistoryStore
from dictz.storage.indexer import IndexStore

ROOT = Path(__file__).resolve().parent.parent
PARITY = ROOT / "tests" / "data" / "parity"


@pytest.fixture
def qm(tmp_path):
    index = IndexStore(tmp_path / "dictz_index.db")
    index.open()
    q = QueryManager(index)
    for f in ("sample.dsl", "sample.bgl", "stardict/sample.ifo"):
        q.add_dictionary(PARITY / f)
    yield q
    q.close_all()
    index.close()


def test_same_chinese_table() -> None:
    assert chinese.FILE.read_bytes() == (ROOT / "dictz-rs/src/chinese.txt").read_bytes()


def test_folders_of_an_old_database(tmp_path: Path) -> None:
    db = tmp_path / "h.db"
    con = sqlite3.connect(db)
    con.execute("CREATE TABLE favorites (id INTEGER PRIMARY KEY AUTOINCREMENT, word TEXT NOT NULL UNIQUE, "
                "note TEXT DEFAULT '', added_at REAL NOT NULL)")
    con.execute("INSERT INTO favorites (word, added_at) VALUES ('eski', 1)")
    con.commit()
    con.close()
    h = HistoryStore(db)
    assert h.folder_of("eski") == "" and h.folders() == []
    h.add_favorite("yeni")
    h.set_folder("yeni", "  Okul   işi ")
    assert h.folders() == [("Okul işi", 1)] and h.favorites_in("Okul işi") == ["yeni"]
    h.rename_folder("Okul işi", "")
    assert h.folders() == [] and h.favorites() == ["yeni", "eski"]
    h.import_favorites([{"word": "yeni", "folder": "A"}, {"word": "b", "folder": "A"}])
    assert h.folders() == [("A", 2)]
    h.close()


def test_due_words() -> None:
    p = course.Progress(None)
    p.grade("*", "eski", False, now=1000.0)
    p.grade("*", "bilinen", True, now=1000.0)
    assert p.due_words("*", ["yeni", "bilinen", "eski"], now=1200.0) == ["eski", "yeni"]


def test_dict_service(qm, tmp_path: Path) -> None:
    srv = dictserve.make_server(serve.Service(qm, tmp_path), "127.0.0.1", 0)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    try:
        with socket.create_connection(srv.server_address, timeout=10) as s:
            f = s.makefile("rwb")
            assert f.readline().startswith(b"220 dictz")
            f.write(b"DEFINE * apple\r\nQUIT\r\n")
            f.flush()
            text = f.read().decode()
        assert text.startswith("150 2 definitions retrieved\r\n151 ") and text.endswith("250 ok\r\n221 bye\r\n")
        from dictz.services.sources import parse_dict_response

        assert len(parse_dict_response("220 x\r\n" + text)) == 2  # dictz reads its own answers
    finally:
        srv.shutdown()
        srv.server_close()


def test_not_searched_but_there(qm) -> None:
    first = qm.loaded_names()[0]
    assert qm.hidden_in("apple") == []
    qm.set_enabled(first, False)
    assert qm.hidden_in("apple") == [first]
    assert qm.word_of_day(5) == qm.word_of_day(5)


def test_report_names_nothing(qm) -> None:
    rows = qm.index_store.list_dictionaries()
    text = report.build(*report.here()[:2], "tr", rows, [])
    assert "dictionaries: 3, on: 3" in text
    assert not any(r["name"] in text or r["path"] in text for r in rows)
    assert " " not in report.issue_url("a b", text)


def test_room_on_the_disk(tmp_path: Path) -> None:
    assert install.space_needed([{"name": "a.zip", "size": 10}, {"name": "b.dsl", "size": 5}]) == 45
    install.check_space(tmp_path, 1)
    with pytest.raises(install.InstallError, match="not enough room"):
        install.check_space(tmp_path, 1 << 62)


def test_windows(qm, tmp_path: Path, monkeypatch) -> None:
    """The main window's new menus: no window may raise."""
    pytest.importorskip("PySide6.QtWidgets")
    from dictz.ui import definition_view

    # the plain viewer: a browser engine may hang on a machine without a
    # screen, and this test is about the windows (the self-test opens it)
    monkeypatch.setattr(definition_view, "HAS_WEBENGINE", False)
    from PySide6.QtWidgets import QApplication

    from dictz.storage.settings import Preferences
    from dictz.ui import more_windows as mw
    from dictz.ui.learn_window import LearnWindow
    from dictz.ui.main_window import MainWindow

    app = QApplication.instance() or QApplication([])
    h = HistoryStore(tmp_path / "h.db")
    for w in ("apple", "go"):
        h.add_favorite(w)
    h.set_folder("go", "Okul")
    prefs = Preferences.load(tmp_path / "settings.json")
    prefs.set("center.online", False)
    win = MainWindow(qm, h, prefs)
    win._loading_done = True
    win._refresh_favorites_pane()
    pane = win.sidebar.favorites_pane.list
    assert pane.count() == 2 and win.sidebar.folder_box.count() == 2
    win.sidebar._folder_picked(1)
    assert [pane.item(i).text() for i in range(pane.count())] == ["go"]
    first = qm.loaded_names()[0]
    qm.set_enabled(first, False)
    assert [x[0] for x in win._not_found_extra("apple")] == [first]
    win._use_hidden(first)
    assert qm.is_enabled(first)
    win._headwords(first)
    win._words_window.box.setText("/^app/")
    win._words_window._filter()
    assert win._words_window.model.stringList() == ["apple", "apples"]
    assert win._word_of_day() is not None
    mw.ReportDialog(qm.index_store.list_dictionaries(), [], "tr", win).text()
    tour = mw.TourDialog(win._ensure_center(), win)
    tour.chips["de" if "de" in tour.chips else "en"].setChecked(True)
    tour._ask()
    assert tour.list.count() == 0 and tour.note.text()
    lw = LearnWindow(tmp_path, words=lambda: h.favorites(9), article=win._card_text)
    lw._cards(["apple", "go"])
    lw._card_keys[0]()
    lw._card_keys[1](True)
    lw._card_keys[0]()
    lw._card_keys[1](False)
    assert lw.progress.cards["*|apple"]["b"] == 1 and lw.progress.cards["*|go"]["b"] == 0
    win._group_key(0)
    win._really_quit = True
    win.close()
    app.processEvents()
    h.close()


def test_setup_keeps_what_was_set_by_hand(qm, tmp_path: Path) -> None:
    from dictz.center import transfer

    first = qm.loaded_names()[0]
    qm.set_title(first, "Benim adım")
    qm.set_view(first, {"closed": True, "note": "okul"})
    h = HistoryStore(tmp_path / "dictz_history.db")
    h.add_favorite("elma")
    h.set_folder("elma", "Okul")
    h.close()
    z = tmp_path / "setup.zip"
    transfer.export_setup(z, tmp_path, transfer.PARTS)
    other = tmp_path / "other"
    transfer.import_setup(z, other)
    index = IndexStore(other / "dictz_index.db")
    index.open()
    q = QueryManager(index)
    q.restore_from_index()
    assert q.title(first) == "Benim adım" and q.view(first) == {"closed": True, "note": "okul"}
    q.close_all()
    index.close()
    h = HistoryStore(other / "dictz_history.db")
    assert h.folder_of("elma") == "Okul"
    h.close()


def test_a_dictionarys_own_style_sheet():
    pytest.importorskip("PySide6.QtWidgets")
    from dictz.ui import plainview

    files = {"o.css": b"\xef\xbb\xbf@import url(x.css);/* c */body{background:#fff}.ex{color:#000}.p{background:url(a.png)}",
             "a.png": b"PNG", "bad.css": b"</style><script>"}
    body = '<link rel="stylesheet" type="text/css" href="o.css"/><span class="ex">x</span>'
    light = plainview.own_css(body, files.get, False)
    assert light == ("<style>@scope {body{background:#fff}.ex{color:#000}"
                     ".p{background:url(data:image/png;base64,UE5H)}}</style>" '<span class="ex">x</span>')
    dark = plainview.own_css(body, files.get, True)
    assert "background" not in dark and ".ex{color:#8c8c8c}" in dark
    assert "</style><script" not in plainview.own_css("<link href=bad.css>", files.get, False)
    assert plainview.own_css('<link href="none.css">a', files.get, False) == "a"


def test_speed_limit() -> None:
    from dictz.center.net import pause

    assert pause(1 << 20, 1.0, 0) == 0  # no limit
    assert pause(1 << 20, 1.0, 512) == 1.0  # 1 MB in a second at 512 KB/s: a second too soon
    assert pause(1 << 20, 9.0, 512) == 0


def test_zipped_sound_pack(tmp_path: Path) -> None:
    import zipfile

    from dictz.services.sources import SoundFolders

    (tmp_path / "pack").mkdir()
    (tmp_path / "pack" / "go.wav").write_bytes(b"GO")
    with zipfile.ZipFile(tmp_path / "pack" / "en.zip", "w") as z:
        z.writestr("a/House.mp3", b"HOUSE")
        z.writestr("a/read.txt", b"no")
        z.writestr("go.ogg", b"OGG")
    (tmp_path / "pack" / "broken.zip").write_bytes(b"PK no zip")
    f = SoundFolders([str(tmp_path / "pack")])
    assert len(f) == 3
    body = f.lookup("house")
    assert "en/House.mp3" in body
    assert f.read("0.mp3") == b"HOUSE"
    f.lookup("go")
    assert {f.read("1.ogg"), f.read("2.wav")} == {b"OGG", b"GO"}
    assert f.read("9.mp3") is None
    assert len(SoundFolders([str(tmp_path / "pack" / "en.zip")])) == 2  # the zip itself as a "folder"


def test_stats_and_compact(qm) -> None:
    from dictz.core import stats

    st = stats.build(qm.data_dir, qm.index_store)
    by = {d["name"]: d for d in st["dictionaries"]}
    d = by["dictz parity sample"]
    assert (d["format"], d["pair"], d["words"], d["on"]) == ("dsl", "EN → TR", 7, True)
    assert d["files"] > (PARITY / "sample.dsl").stat().st_size  # with its media zip
    assert d["data"] > 0 and st["databases"] > 0
    assert sum(n for _k, n, _w in stats.totals(st, "format")) == len(by) == 3
    assert [stats.human(x) for x in (0, 5, 640 << 10, 1536 << 10, 23 << 20, 3 << 30)] == [
        "0 KB", "1 KB", "640 KB", "1.5 MB", "23 MB", "3.0 GB"]
    freed, _busy = stats.compact(qm.data_dir)
    assert freed >= 0 and qm.search("apple", exact=True)  # still all there


def test_media_in_own_dictionary(tmp_path: Path) -> None:
    from dictz.core import convert

    pic = tmp_path / "Elma ağacı!.PNG"
    pic.write_bytes(b"one")
    own = tmp_path / "my"
    assert convert.take_media(pic, own) == '<img src="Elma_ağacı.png">'
    assert convert.take_media(pic, own) == '<img src="Elma_ağacı.png">'  # the same picture once
    pic.write_bytes(b"two")
    assert convert.take_media(pic, own) == '<img src="Elma_ağacı_2.png">'
    snd = tmp_path / "???.mp3" if not __import__("sys").platform.startswith("win") else tmp_path / "!!!.mp3"
    snd.write_bytes(b"s")
    assert convert.take_media(snd, own) == '<a href="sound://file.mp3">🔊</a>'


def test_catalog_kind() -> None:
    from dictz.center.model import matches, normalize

    e = normalize({"name": "X", "id": "x", "source_lang": "en", "target_lang": ["en"], "url": "http://x/a.zip"}, "s")
    assert matches(e, kind="") and matches(e, kind="monolingual") and not matches(e, kind="bilingual")


def test_voice_of_one_dictionary_and_system_voice(tmp_path: Path, monkeypatch) -> None:
    from dictz.core import sysvoice, voices

    assert voices.lang_for("", ("EN", "TR"), "house") == "en"
    assert voices.lang_for("de", ("EN", "TR"), "house") == "de"
    assert voices.lang_for("off", ("EN", "TR"), "house") == ""
    assert voices.chosen([], "he") == "off" and voices.chosen(["he = system-he"], "he") == "system-he"
    assert voices.voices_for("tr")[-1] == "system-tr"
    monkeypatch.setattr(sysvoice, "program", lambda: None)
    assert not voices.installed("system-tr", tmp_path)
    with pytest.raises(voices.VoiceError, match="espeak-ng"):
        voices.speak_file("system-tr", tmp_path, "kalem", 1.0, tmp_path)
