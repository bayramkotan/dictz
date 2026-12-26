"""Staying up (0.4.4): crashes remembered, damaged databases, closing while threads run."""
from __future__ import annotations

import json
import os
import sqlite3
import subprocess
import sys
from pathlib import Path

import pytest

from dictz.core import crash
from dictz.storage.history import HistoryStore
from dictz.storage.indexer import IndexStore

ROOT = Path(__file__).resolve().parents[1]
TABLE = json.loads((ROOT / "tests" / "data" / "crash.json").read_text(encoding="utf-8"))


@pytest.mark.parametrize("row", TABLE)
def test_what_the_last_session_says(row: dict) -> None:
    crashed, new, off = crash.decide(row["prev"], row["native"], "0.4.4")
    assert (crashed, new, sorted(off)) == (row["crashed"], row["new"], row["off"])


def _end_of_another_process(d: Path) -> None:
    """The session file as a process that is gone left it."""
    f = d / crash.FOLDER / "session-python.json"
    v = json.loads(f.read_text(encoding="utf-8"))
    p = subprocess.Popen([sys.executable, "-c", ""])
    p.wait()
    f.write_text(json.dumps({**v, "pid": p.pid}), encoding="utf-8")


def test_a_part_that_crashed_is_left_out(tmp_path: Path) -> None:
    g = crash.Guard(tmp_path).start()
    assert not g.crashed
    g.settled()
    g.close()
    g = crash.Guard(tmp_path).start()
    assert not g.crashed
    g.settled()
    g._doing = "voice"  # the program ends here
    g._write()
    _end_of_another_process(tmp_path)
    g = crash.Guard(tmp_path).start()
    assert g.crashed and g.switched_off == "voice" and g.is_off("voice")
    g.close()
    g = crash.Guard(tmp_path).start()
    assert not g.crashed and g.is_off("voice")  # still, until …
    g.try_again()
    g.close()
    assert not crash.Guard(tmp_path).start().is_off("voice")


def test_another_running_dictz_is_no_crash(tmp_path: Path) -> None:
    crash.Guard(tmp_path).start()
    f = tmp_path / crash.FOLDER / "session-python.json"
    other = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
    try:
        f.write_text(json.dumps({"pid": other.pid, "state": "starting", "clean": False}), encoding="utf-8")
        g = crash.Guard(tmp_path).start()
        assert not g.crashed
        g.close()
        assert json.loads(f.read_text(encoding="utf-8"))["pid"] == other.pid  # its file is left alone
    finally:
        other.kill()
        other.wait()


def test_errors_are_kept_without_what_was_typed(tmp_path: Path) -> None:
    g = crash.Guard(tmp_path).start()
    said: list[str] = []
    g.on_error = said.append
    try:
        crash.Guard.log(None, "x")  # type: ignore[arg-type]
    except AttributeError:
        g._hook(*sys.exc_info())
    (tmp_path / crash.FOLDER / "last-rust.txt").write_text("signal 11\nmore", encoding="utf-8")
    out = g.summary()
    assert any(x.startswith("error: AttributeError crash.py:") for x in out), out
    assert "error: rust: signal 11" in out
    assert "NoneType" not in "".join(out)  # the message stays on this computer
    assert said and said[0].startswith("AttributeError")


@pytest.mark.parametrize("body", [b"no database at all " * 300, b"null", b'{"a": ['])
def test_damaged_databases_open_again(tmp_path: Path, body: bytes) -> None:
    for name in ("i.db", "h.db"):
        (tmp_path / name).write_bytes(body)
    ix, hs = IndexStore(tmp_path / "i.db"), HistoryStore(tmp_path / "h.db")
    ix.open()
    hs.open()
    assert ix.list_dictionaries() == []
    hs.record("house")
    assert hs.recent(5) == ["house"]
    assert (tmp_path / "i.db.broken").is_file() and (tmp_path / "h.db.broken").is_file()
    ix.close()
    hs.close()


def test_favourites_are_saved_from_a_damaged_history(tmp_path: Path) -> None:
    db = tmp_path / "h.db"
    hs = HistoryStore(db)
    hs.open()
    hs.add_favorite("çay")
    with hs._cursor() as cur:
        cur.executemany("INSERT INTO history (word, looked_up) VALUES (?, ?)",
                        [(f"word{i}", float(i)) for i in range(4000)])
    hs.close()
    b = bytearray(db.read_bytes())
    b[len(b) // 2:len(b) // 2 + 9000] = b"\xa5" * 9000
    db.write_bytes(bytes(b))
    hs = HistoryStore(db)
    hs.open(thorough=True)
    assert hs.is_favorite("çay") and len(hs.recent(9999)) > 100
    hs.close()


def test_a_locked_database_is_not_thrown_away(tmp_path: Path) -> None:
    from dictz.storage import safedb

    assert not safedb.damaged(sqlite3.OperationalError("database is locked"))
    assert not safedb.damaged(sqlite3.OperationalError("disk I/O error"))


CLOSING = """
import sys, time
from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QApplication, QDialog
from dictz.ui.tools_windows import Task
app = QApplication([])
d = QDialog()
d.task = Task(lambda k: time.sleep(1.5), d)
d.task.start()
QTimer.singleShot(100, d.deleteLater)   # the window goes, the thread still runs
QTimer.singleShot(600, app.quit)
app.exec()
from dictz.app import _leave
_leave(7)
"""


def test_closing_while_a_thread_runs() -> None:
    pytest.importorskip("PySide6")
    env = {**os.environ, "QT_QPA_PLATFORM": "offscreen", "DICTZ_NO_WEBENGINE": "1"}
    p = subprocess.run([sys.executable, "-c", CLOSING], cwd=ROOT, env=env, capture_output=True, text=True, timeout=60)
    assert p.returncode == 7, p.stderr[-1500:]


def test_gloss(tmp_path: Path, capsys, monkeypatch) -> None:
    from dictz.cli import main

    monkeypatch.setenv("DICTZ_DATA_DIR", str(tmp_path / "data"))
    f = tmp_path / "EN-TR.dsl"
    f.write_text('#NAME "EN-TR"\n#INDEX_LANGUAGE "English"\n#CONTENTS_LANGUAGE "Turkish"\n\n'
                 "book\n\t[b]book[/b] /bʊk/ [p]n.[/p]\n\t[m1]kitap[/m]\n\nlook up\n\t[m1]aramak[/m]\n", encoding="utf-16")
    assert main(["add", str(f)]) == 0
    capsys.readouterr()
    assert main(["gloss", "Look up these books!"]) == 0
    assert capsys.readouterr().out.splitlines() == ["Look up  aramak", "these    —", "books    book: n. kitap"]
    assert main(["gloss", "zzz"]) == 1
