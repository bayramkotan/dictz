"""The From / To filter of the query manager (0.3.3)."""

from pathlib import Path

from dictz.core.query_manager import QueryManager

PARITY = Path(__file__).parent / "data" / "parity"


def test_filter_limits_search_and_counts():
    qm = QueryManager(index_store=None)
    dsl = qm.add_dictionary(PARITY / "sample.dsl").metadata.name
    sd = qm.add_dictionary(PARITY / "stardict" / "sample.ifo").metadata.name
    assert qm.langs(dsl) == ("EN", "TR")
    assert qm.kind(sd) == "thesaurus"
    counts = qm.pair_counts()
    assert counts[("EN", "TR")] == 1 and counts[("?", "?")] == 1
    qm.set_pair_filter("tr", "en")
    assert not qm.passes_filter(dsl) and not qm.passes_filter(sd)
    qm.set_pair_filter("tr", "en", both=True)
    assert qm.passes_filter(dsl) and not qm.passes_filter(sd)
    names = [n for n, _ in qm.enabled_snapshot()]
    assert names == [dsl]
    qm.set_pair_filter()
    assert sorted(n for n, _ in qm.enabled_snapshot()) == sorted([dsl, sd])
