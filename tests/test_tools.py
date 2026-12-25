"""0.4.3: full-text search, converter, groups, repair, web service, bare word."""
from __future__ import annotations

import gc
import json
import os
import shutil
import sqlite3
import threading
import urllib.error
import urllib.request
from pathlib import Path

import pytest

from dictz.cli import is_bare_word, is_cli_invocation
from dictz.core import convert, repair, serve
from dictz.core.groups import Groups
from dictz.core.query_manager import QueryManager
from dictz.storage import articles, fulltext
from dictz.storage.indexer import IndexStore
from tests.data.parity.make_samples import tools_golden
from tests.test_cli import data_dir, run  # noqa: F401 — the fixture

ROOT = Path(__file__).resolve().parent.parent
PARITY = ROOT / "tests" / "data" / "parity"


def test_tools_golden(tmp_path) -> None:
    want = json.loads((PARITY / "tools_golden.json").read_text(encoding="utf-8"))
    got = json.loads(json.dumps(tools_golden(tmp_path)))
    for key in want:
        assert got[key] == want[key], key
    assert (ROOT / "dictz/resources/serve.html").read_bytes() == (ROOT / "dictz-rs/src/serve.html").read_bytes()


def test_bare_word(tmp_path) -> None:
    f = tmp_path / "apple"
    f.write_text("x")
    assert is_bare_word("apple") and is_cli_invocation(["apple"])
    assert not is_bare_word("En-Tr.dsl") and not is_bare_word("lookup") and not is_bare_word("-V")
    assert not is_bare_word(str(f)) and not is_bare_word("a/b")


@pytest.fixture()
def qm(tmp_path):
    index = IndexStore(tmp_path / "dictz_index.db")
    index.open()
    q = QueryManager(index)
    q.add_dictionary(PARITY / "sample.dsl")
    yield q
    q.close_all()
    index.close()


def test_index_is_built_again_when_the_store_changes(tmp_path, qm) -> None:
    name = qm.loaded_names()[0]
    i = qm.dict_id(name)
    assert not fulltext.is_ready(tmp_path, i)
    seen: list = []
    assert len(fulltext.search(tmp_path, [(i, name)], "elma", on_build=lambda *a: seen.append(a))) == 2
    assert seen and fulltext.is_ready(tmp_path, i)
    con = sqlite3.connect(articles.store_path(tmp_path, i))
    con.execute("UPDATE meta SET value='other' WHERE key='stamp'")
    con.commit()
    con.close()
    assert not fulltext.is_ready(tmp_path, i)


def test_cancelled_build_leaves_nothing(tmp_path, qm) -> None:
    i = qm.dict_id(qm.loaded_names()[0])
    with pytest.raises(fulltext.Cancelled):
        fulltext.build(tmp_path, i, cancelled=lambda: True)
    assert list((tmp_path / fulltext.INDEX_DIR).iterdir()) == []


def test_removed_dictionary_takes_its_index_along(tmp_path, qm) -> None:
    name = qm.loaded_names()[0]
    i = qm.dict_id(name)
    fulltext.build(tmp_path, i)
    qm.remove_dictionary(name)
    assert not fulltext.index_path(tmp_path, i).exists()


def test_converted_dictionaries_read_back(tmp_path, qm) -> None:
    d = next(iter(qm.dictionaries.values()))
    book = convert.from_dictionary(d, qm.media(d.metadata.name).read)
    for fmt in ("stardict", "dsl"):
        path, media = convert.write(book, tmp_path / fmt / "x", fmt)
        assert media == 2
        got = QueryManager.open_file(path)
        assert sorted(got.headwords()) == sorted(d.headwords())
        assert "elma" in got.lookup("apple")[0].definition
    book2 = convert.read_list((tmp_path / "stardict" / "x.ifo").name, "txt", "n")
    assert book2.entries == []


def test_synonyms_survive_stardict(tmp_path) -> None:
    book = convert.read_list("color|colour\trenk\n", "tsv", "n")
    path, _ = convert.write(book, tmp_path / "x", "stardict")
    d = QueryManager.open_file(path)
    assert d.lookup("colour")[0].headword == "color"
    # written again without synonyms: the old .syn must not stay
    convert.write(convert.read_list("a\tb\n", "tsv", "n"), tmp_path / "x", "stardict")
    assert not (tmp_path / "x.syn").exists()


def test_groups_file(tmp_path, qm) -> None:
    i = qm.dict_id(qm.loaded_names()[0])
    g = Groups(tmp_path)
    g.set("Tıp", [i, "x"])
    g.set_active("Tıp")
    g = Groups(tmp_path)
    assert g.active == "Tıp" and g.ids("Tıp") == [i, "x"] and g.find("tıp") == "Tıp"
    assert g.rename("Tıp", "Med") and Groups(tmp_path).active == "Med"
    qm.set_group(["none"])
    assert qm.search("apple") == [] and qm.suggest("app") == []
    qm.set_group([i])
    assert qm.search("apple")
    g.delete("Med")
    assert Groups(tmp_path).active == "" and Groups(tmp_path).items == []
    (tmp_path / "groups.json").write_text("broken")
    assert Groups(tmp_path).items == []


def test_repair_moved_damaged_leftover(data_dir, tmp_path_factory, capsys) -> None:  # noqa: F811
    place = tmp_path_factory.mktemp("dicts")
    (place / "a").mkdir()
    shutil.copy(PARITY / "sample.dsl", place / "a" / "sample.dsl")
    assert run(capsys, "add", str(place / "a" / "sample.dsl"))[0] == 0
    assert run(capsys, "groups", "set", "G", "dictz parity sample")[0] == 0
    os.rename(place / "a", place / "b")
    (data_dir / "articles" / "dead.db").write_bytes(b"x")
    rc, out, _ = run(capsys, "doctor", "--json")
    kinds = {p["kind"] for p in json.loads(out)}
    assert rc == 1 and {"moved", "leftover"} <= kinds
    run(capsys, "doctor", "--fix")
    rows = [p["kind"] for p in json.loads(run(capsys, "doctor", "--json")[1])]
    assert not {"moved", "leftover", "missing"} & set(rows)
    assert "elma" in run(capsys, "lookup", "-g", "G", "apple")[1]
    # a store that is not a database any more
    gc.collect()  # Windows: the runs above must have let go of it
    store = next((data_dir / "articles").glob("*.db"))
    store.write_bytes(store.read_bytes()[:4096] + b"\0" * 9000)
    assert "damaged" in [p["kind"] for p in json.loads(run(capsys, "doctor", "--json")[1])]
    run(capsys, "doctor", "--fix")
    assert "elma" in run(capsys, "lookup", "apple")[1]


def test_no_command_leaves_a_database_open(data_dir, tmp_path_factory, capsys, monkeypatch) -> None:  # noqa: F811
    """Windows cannot delete an open file: `doctor --fix` left the old article
    store there whenever an earlier command's connection was still alive."""
    still_open: set[int] = set()

    class Watched(sqlite3.Connection):
        def __init__(self, *a, **k):
            super().__init__(*a, **k)
            still_open.add(id(self))
            kept.append(self)  # never garbage collected, so an id is never used twice

        def close(self):
            super().close()
            still_open.discard(id(self))

    kept: list = []
    real = sqlite3.connect
    monkeypatch.setattr(sqlite3, "connect", lambda *a, **k: real(*a, **{"factory": Watched, **k}))
    place = tmp_path_factory.mktemp("dicts")
    shutil.copy(PARITY / "sample.dsl", place / "sample.dsl")
    for args in (["add", str(place / "sample.dsl")], ["lookup", "apple"], ["fuzzy", "aple"], ["suggest", "ap"],
                 ["search", "fruit"], ["words", "a*"], ["dicts"], ["info", "dictz parity sample"], ["random"],
                 ["history"], ["reindex"], ["dump", "dictz parity sample"],
                 ["convert", "dictz parity sample", str(place / "out.dsl"), "--add"], ["doctor", "--json"], ["doctor", "--fix"], ["lookup", "x", "--dict", "none"]):
        run(capsys, *args)
        assert not still_open, args
    assert kept


def test_near_never_scans_home() -> None:
    assert repair._near(Path.home() / "x.ifo") == []
    assert repair._near(Path("/x.ifo")) == []


def test_convert_and_search_cli(data_dir, tmp_path, capsys) -> None:  # noqa: F811
    words = tmp_path / "words.tsv"
    words.write_text("## from = en\n## to = tr\nsun|the sun\tgüneş\nmoon\tay\n", encoding="utf-8")
    rc, out, _ = run(capsys, "convert", str(words), "-o", str(tmp_path / "mine.ifo"), "--name", "Mine", "--add")
    assert rc == 0 and "2 entries, 1 synonyms" in out and "added: Mine" in out
    assert "EN→TR" in run(capsys, "dicts")[1]
    assert run(capsys, "search", "gunes")[1].splitlines() == ["== Mine ==", "sun: güneş"]
    assert run(capsys, "words", "m*n")[1] == "moon\n"
    assert run(capsys, "words", "-r", "(")[0] == 2
    assert "Words in it: sun, moon" in run(capsys, "lookup", "sun and moon")[2]
    assert run(capsys, "convert", "Mine", "-o", str(tmp_path / "x"))[0] == 2
    assert run(capsys, "convert", "Mine", "--match", "zzz", "-o", str(tmp_path / "x.tsv"))[0] == 1
    assert run(capsys, "convert", "Mine", "--reverse", "-o", str(tmp_path / "r.tsv"))[0] == 0
    assert "güneş\t" in (tmp_path / "r.tsv").read_text(encoding="utf-8")


def test_web_service(tmp_path, qm) -> None:
    srv = serve.make_server(serve.Service(qm, tmp_path), "127.0.0.1", 0)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{srv.server_address[1]}"
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        r = json.loads(opener.open(base + "/api/lookup?q=pear").read())
        assert r["entries"][0]["text"] == "armut"
        assert b"<title>dictz" in opener.open(base + "/").read()
        with pytest.raises(urllib.error.HTTPError) as e:
            opener.open(urllib.request.Request(base + "/api/dicts", headers={"Host": "evil.com"}))
        assert e.value.code == 403
    finally:
        srv.shutdown()
        srv.server_close()


def test_view_of_one_dictionary(data_dir, tmp_path_factory, capsys) -> None:  # noqa: F811
    place = tmp_path_factory.mktemp("dicts")
    for n in ("a", "b"):
        (place / n).mkdir()
        shutil.copy(PARITY / "sample.dsl", place / n / "sample.dsl")
        assert run(capsys, "add", str(place / n / "sample.dsl"))[0] == 0
    first = "dictz parity sample"
    rc, out, _ = run(capsys, "view", first, "--closed", "on", "--scale", "500", "--note", "okul", "--json")
    assert rc == 0 and json.loads(out)["view"] == {"closed": True, "scale": 300, "note": "okul"}
    hits = json.loads(run(capsys, "search", "elma", "--json")[1])
    assert len({h["dictionary"] for h in hits}) == 2
    run(capsys, "view", first, "--no-fulltext", "on")
    hits = json.loads(run(capsys, "search", "elma", "--json")[1])
    assert {h["dictionary"] for h in hits} == {first + " (2)"}
    # asked for by name, it is searched
    assert json.loads(run(capsys, "search", "elma", "-d", first, "--json")[1])
    run(capsys, "view", first, "--clear")
    assert json.loads(run(capsys, "view", first, "--json")[1])["view"] == {}
