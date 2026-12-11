"""Plain-text articles marked with the dz-* classes (0.3.1); the Rust edition
checks the same golden file (dictz-rs/tests/parity.rs)."""

import json
from pathlib import Path

from dictz.core.prettytext import pretty_text

DATA = Path(__file__).parent / "data" / "parity"


def test_golden_file_matches():
    samples = json.loads((DATA / "pretty_samples.json").read_text(encoding="utf-8"))
    golden = json.loads((DATA / "pretty_golden.json").read_text(encoding="utf-8"))
    assert [pretty_text(s) for s in samples] == golden


def test_parts_marked():
    h = pretty_text("house /haʊs/ <n>\n1. a building\ne.g. a big house\nSyn: home")
    assert '<span class="dz-ipa">/haʊs/</span>' in h
    assert '<i class="dz-pos">n</i>' in h
    assert '<b class="dz-num">1.</b> a building' in h
    assert '<div class="dz-ex"><i>e.g. a big house</i></div>' in h
    assert '<b class="dz-lab">Syn:</b> home' in h


def test_nothing_invented():
    assert pretty_text("a < b & c") == "a &lt; b &amp; c"
    h = pretty_text("in 1990 a van. was here")
    assert "dz-num" not in h and "dz-pos" not in h


def test_html_detection_golden():
    from dictz.core.htmltext import looks_like_html

    cases = json.loads((DATA / "html_detect.json").read_text(encoding="utf-8"))
    assert {s: looks_like_html(s) for s in cases} == cases


def test_sounds_golden():
    from dictz.core.htmltext import article_sounds

    samples = json.loads((DATA / "sounds_samples.json").read_text(encoding="utf-8"))
    golden = json.loads((DATA / "sounds_golden.json").read_text(encoding="utf-8"))
    assert [[list(x) for x in article_sounds(s)] for s in samples] == golden


def test_kinds_and_pairs_golden():
    from dictz.core.dictident import dict_kind, dict_langs, pair_matches

    ks = json.loads((DATA / "kinds_samples.json").read_text(encoding="utf-8"))
    g = json.loads((DATA / "kinds_golden.json").read_text(encoding="utf-8"))
    got = []
    for s in ks["samples"]:
        p = dict_langs(*s[:5])
        got.append([list(p) if p else None, dict_kind(s[2], p, s[5])])
    assert got == g["dicts"]
    assert [pair_matches(tuple(c[0]) if c[0] else None, c[1], c[2], c[3]) for c in ks["cases"]] == g["matches"]
