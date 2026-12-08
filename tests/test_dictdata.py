"""StarDict data read article by article (0.2.9): plain .dict and dictzip."""
import gzip

from dictz.parsers.dictdata import DictData, write_dictzip
from dictz.parsers.stardict import StarDictDictionary


def test_dictzip_any_span_and_still_gzip(tmp_path):
    data = bytes(i % 251 for i in range(300_000))
    dz = tmp_path / "t.dict.dz"
    write_dictzip(data, dz, chunk_len=1000)
    d = DictData(tmp_path / "t.dict", dz)
    assert d.kind == "dictzip"
    for o, s in [(0, 10), (995, 10), (12_345, 4000), (299_990, 50), (5, 0)]:
        assert d.read(o, s) == data[o:o + s]
    assert gzip.decompress(dz.read_bytes()) == data
    (tmp_path / "p.dict").write_bytes(data)
    p = DictData(tmp_path / "p.dict", tmp_path / "p.dict.dz")
    assert p.kind == "plain" and p.read(12_345, 4000) == data[12_345:16_345]
    (tmp_path / "g.dict.dz").write_bytes(gzip.compress(data))
    g = DictData(tmp_path / "g.dict", tmp_path / "g.dict.dz")
    assert g.kind == "memory" and g.read(12_345, 4000) == data[12_345:16_345]


def test_stardict_with_dictzip(tmp_path):
    words = sorted(["apple", "book", "cat"])
    body, idx = b"", b""
    for w in words:
        art = f"<b>{w}</b> article".encode()
        idx += w.encode() + b"\x00" + len(body).to_bytes(4, "big") + len(art).to_bytes(4, "big")
        body += art
    (tmp_path / "t.ifo").write_text(
        "StarDict's dict ifo file\nversion=3.0.0\nbookname=T\nwordcount=3\n"
        f"idxfilesize={len(idx)}\nsametypesequence=h\n", encoding="utf-8")
    (tmp_path / "t.idx").write_bytes(idx)
    write_dictzip(body, tmp_path / "t.dict.dz", chunk_len=7)
    sd = StarDictDictionary(tmp_path / "t.ifo")
    sd.load()
    assert sd.lookup("book")[0].definition == "<b>book</b> article"
    sd.close()
