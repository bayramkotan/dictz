"""DictD and XDXF (0.3.4): headwords and articles as in the golden file the
Rust edition checks too."""

import json
from pathlib import Path

from dictz.core.query_manager import QueryManager, is_dictionary_file
from dictz.parsers.simple import DictdDictionary, XdxfDictionary, dictd_number

DATA = Path(__file__).parent / "data" / "parity"


def _dump(d):
    d.load()
    m = d.metadata
    return {"name": m.name, "description": m.description, "source": m.source_language,
            "target": m.target_language, "entries": [[w, d._entries[w]] for w in d.headwords()]}


def test_golden():
    g = json.loads((DATA / "simple_golden.json").read_text(encoding="utf-8"))
    assert _dump(DictdDictionary(DATA / "dictd" / "sample.index")) == g["dictd"]
    assert _dump(XdxfDictionary(DATA / "sample.xdxf")) == g["xdxf"]


def test_numbers_and_files(tmp_path):
    assert (dictd_number("A"), dictd_number("BA"), dictd_number("!")) == (0, 64, -1)
    assert is_dictionary_file(DATA / "dictd" / "sample.index")
    stray = tmp_path / "x.index"
    stray.write_text("not dictd")
    assert not is_dictionary_file(stray)
    assert is_dictionary_file(DATA / "sample.xdxf")


def test_lookup_through_the_query_manager():
    qm = QueryManager(index_store=None)
    name = qm.add_dictionary(DATA / "sample.xdxf").metadata.name
    assert qm.langs(name) == ("EN", "TR")
    hits = qm.dictionaries[name].lookup("HOUSE")
    assert hits and "<abr>n.</abr>" in hits[0].definition


def test_mdict_golden():
    from dictz.core.media import MediaResolver
    from dictz.parsers.mdict import MdictDictionary, ripemd128

    assert ripemd128(b"").hex() == "cdf26213a150dc3ecb610f18f6b38b46"
    g = json.loads((DATA / "mdict_golden.json").read_text(encoding="utf-8"))
    for f in ("sample.mdx", "old.mdx"):
        d = MdictDictionary(DATA / "mdict" / f)
        d.load()
        got = {"name": d.metadata.name, "description": d.metadata.description,
               "entries": [[w, d.article(w)] for w in d.headwords()]}
        assert got == g[f], f
    r = MediaResolver(DATA / "mdict" / "sample.mdx")
    assert {n: (r.read(n) or b"").hex() for n in g["mdd"]} == g["mdd"]


def test_mdict_link_and_lookup():
    qm = QueryManager(index_store=None)
    name = qm.add_dictionary(DATA / "mdict" / "sample.mdx").metadata.name
    hits = qm.dictionaries[name].lookup("houses")
    assert hits and hits[0].definition.startswith('<div class="ex">ev, konut')
