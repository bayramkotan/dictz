from dictz.core.matching import loose_key, loose_matches, wildcard_match, wildcard_matches


def test_loose() -> None:
    assert loose_key("Ice-Cream") == "icecream"
    assert loose_key(" o’clock ") == "oclock"
    words = ["ice cream", "icecream", "ice-cream", "ices"]
    assert loose_matches("ice-cream", words, 10) == ["ice cream", "icecream"]


def test_wildcard() -> None:
    assert wildcard_match("ab*", "abc")
    assert wildcard_match("a?c", "abc")
    assert wildcard_match("*ing", "going")
    assert not wildcard_match("a?c", "abbc")
    assert wildcard_match("a*b*c", "axxbyyc")
    words = ["Apple", "apply", "maple"]
    low = [w.lower() for w in words]
    assert wildcard_matches("APPL?", words, low, 10) == ["Apple", "apply"]
    assert wildcard_matches("*", words, low, 10) == []


def test_registry_title(tmp_path) -> None:
    import json

    from dictz.storage.registry import Registry

    reg = Registry(tmp_path / "dictionaries.json")
    name = reg.register("Oxford", tmp_path / "o.ifo")
    reg.set_title(name, "  OALD  ")
    assert Registry(tmp_path / "dictionaries.json").items[0]["title"] == "OALD"
    reg.set_title(name, "")
    raw = json.loads((tmp_path / "dictionaries.json").read_text(encoding="utf-8"))
    assert "title" not in raw["dictionaries"][0]
