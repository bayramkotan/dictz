"""0.4.5: the terminal — `dct tui`, cards, spelling, rhymes, lookup's shapes."""
from __future__ import annotations

import io
import json
import shlex
import sys
from pathlib import Path

import pytest

from dictz.center.net import is_host
from dictz.cli import build_parser, is_bare_word, main
from dictz.termio import keys

sys.path.insert(0, str(Path(__file__).parent / "data" / "parity"))
PARITY = Path(__file__).parent / "data" / "parity"


@pytest.fixture
def cli(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("DICTZ_DATA_DIR", str(tmp_path / "data"))
    src = tmp_path / "words.dsl"
    src.write_text('#NAME "Words"\n#INDEX_LANGUAGE "English"\n#CONTENTS_LANGUAGE "Turkish"\n\n'
                   "night\n\t[p]n.[/p] gece\nlight\n\tışık\nlisten\n\tdinlemek\nsilent\n\tsessiz\n",
                   encoding="utf-16")

    def run(*args: str, text: str = "") -> tuple[int, str, str]:
        monkeypatch.setattr(sys, "stdin", io.StringIO(text))
        try:
            code = main(list(args))
        except SystemExit as e:
            code = e.code
        got = capsys.readouterr()
        return code, got.out, got.err

    assert run("add", str(src))[0] == 0
    return run


def test_golden() -> None:
    from terminal_samples import terminal_golden

    want = json.loads((PARITY / "term_golden.json").read_text(encoding="utf-8"))
    assert json.loads(json.dumps(terminal_golden())) == want


def test_keys_of_a_terminal() -> None:
    assert keys("a\x1b[A\x1bOB\x1b[5~é\r\x7f\x04\t\x1b[Z\x1b[1;5C\x1bOP\x1b") == [
        "a", "up", "down", "pgup", "é", "enter", "backspace", "ctrl-d", "tab", "backtab", "f1", "esc"]


def test_every_example_is_a_command() -> None:
    root = Path(__file__).resolve().parent.parent
    text = (root / "dictz" / "resources" / "cli_examples.json").read_text(encoding="utf-8")
    assert text == (root / "dictz-rs" / "src" / "cli_examples.json").read_text(encoding="utf-8")
    for topic in json.loads(text):
        for cmd, what in topic["examples"]:
            argv = shlex.split(cmd.split(" < ")[0])[1:]
            build_parser().parse_args(["lookup", *argv] if is_bare_word(argv[0]) else argv)
            assert what


def test_lookup_in_other_shapes(cli, tmp_path) -> None:
    words = tmp_path / "list.txt"
    words.write_text("night\n\nzzz\nlight\nnight\n", encoding="utf-8")
    code, out, err = cli("lookup", "--file", str(words), "--format", "csv")
    assert code == 1
    assert out.splitlines() == ["word,headword,dictionary,text", "night,night,Words,n. gece", "light,light,Words,ışık"]
    assert "zzz" in err
    assert cli("lookup", "--brief", "light")[1] == "light  ışık\n"
    assert json.loads(cli("lookup", "--format", "json", "light")[1])[0]["text"] == "ışık"
    assert "**light**" in cli("lookup", "--file", "-", "--format", "md", text="light\n")[1]
    assert cli("lookup")[0] == 2
    assert cli("lookup", "--file", str(tmp_path / "none"))[0] == 2


def test_a_mistyped_command(cli) -> None:
    code, _, err = cli("lookpu", "--no-fuzzy")
    assert code == 1
    assert "lookup" in err


def test_spell_rhyme_anagram(cli) -> None:
    code, out, _ = cli("spell", "--json", text="A nigth of light\nnigth\n")
    assert code == 1
    assert json.loads(out)[0] == {"word": "nigth", "lines": [1, 2], "suggestions": ["night"]}
    assert cli("spell", text="light night")[0] == 0
    assert cli("rhyme", "night")[1] == "light\n"
    assert cli("anagram", "listen")[1] == "silent\n"


def test_cards(cli) -> None:
    assert cli("cards")[0] == 1
    cli("favorites", "add", "night")
    cli("favorites", "add", "light")
    assert len(cli("cards", "--due")[1].split()) == 2
    code, out, _ = cli("cards", text="\ny\n\nn\n")
    assert code == 0
    assert "1 of 2 known" in out
    assert "night" not in cli("cards", "--due")[1]


def test_a_command_in_the_shell(cli) -> None:
    out = cli("shell", text=':favorites add "night light"\n:favorites\n:sttas\nlight\n:lookup\n:q\n')[1]
    assert "night light" in out
    assert ":stats?" in out
    assert "ışık" in out


def test_the_screen_needs_a_terminal(cli) -> None:
    assert cli("tui")[0] == 2


def test_the_screen_with_real_dictionaries(cli, tmp_path) -> None:
    import argparse

    from dictz.cli import Ctx
    from dictz.cli_terminal import Book
    from dictz.core.tui import Screen

    ctx = Ctx(argparse.Namespace())
    try:
        s = Screen(Book(ctx))
        for k in ["n", "i", "enter", "ctrl-d"]:
            s.key(k)
        text = "\n".join("".join(t for t, _ in line) for line in s.frame(90, 14)[0])
        assert "gece" in text and "★" in text and "EN → TR" in text
        assert ctx.history.recent(5) == ["night"]
        for k in ["tab", "tab", "tab", " "]:
            s.key(k)
        assert not ctx.rows()[0]["enabled"]
        s.key(" ")
        s.open("silent")
        assert "sessiz" in str(s.frame(90, 14))
    finally:
        ctx.close()


# --------------------------------------------------------------------- catalog, online sources, reading aloud

def _entry(**kw) -> dict:
    from dictz.center.model import normalize

    base = {"id": "x", "name": "Tiny", "format": "stardict", "source_lang": "en", "target_lang": ["tr"]}
    return normalize({**base, **kw}, kw.pop("source", "a"), "")


def test_the_same_dictionary_once() -> None:
    from dictz.center.model import unique

    a = _entry(id="1", source="a", date="2024-01-01")
    b = _entry(id="2", source="b", name="TINY!", date="2025-01-01")
    c = _entry(id="3", source="c", date="2025-01-01", headwords=5)
    d = _entry(id="4", source="c", target_lang=["de"])
    assert [e["id"] for e in unique([a, b, c, d])] == ["c:3", "c:4"]
    assert [e["id"] for e in unique([a, b, c, d], keep=["a:1"])] == ["a:1", "c:4"]
    twice = [_entry(id="1", source="a"), _entry(id="2", source="a")]
    assert unique(twice) == twice  # one source knows why it has two


def test_preview_leaves_nothing_behind(tmp_path) -> None:
    from dictz.center.install import Installer
    from dictz.center.preview import preview, samples
    from dictz.center.sources import center_dir

    src = tmp_path / "tiny.dsl"
    src.write_text('#NAME "Tiny"\n\n' + "".join(f"word{c}\n\tmeaning {c}\n" for c in "abcdefgh"), encoding="utf-16")
    e = _entry(format="dsl", files=[{"url": src.as_uri(), "size": src.stat().st_size}])
    inst = Installer(tmp_path / "data")
    got = preview(inst, e, "", 3)
    assert got["words"] == 8
    assert [w for w, _ in got["articles"]] == ["wordc", "worde", "wordg"]
    assert preview(inst, e, "wordb")["articles"][0][1].endswith("meaning b</p>") or "meaning b" in str(
        preview(inst, e, "wordb"))
    assert not (center_dir(tmp_path / "data") / "preview").exists()
    assert not inst.installed()
    assert samples(["1", "ab", "abc"], 3) == ["abc"]


def test_online_sources(cli) -> None:
    say = f'{sys.executable} -c "import sys; print(sys.argv[1] * 2)" %GDWORD%'
    assert "no online sources" in cli("online")[1]
    assert cli("online", "add", "program", f"Twice | {say}")[0] == 0
    assert "Twice" in cli("online")[1]
    assert json.loads(cli("online", "test", "ab", "--json")[1]) == [{"kind": "program", "name": "Twice", "answers": 1}]
    out = cli("lookup", "--online", "light")[1]
    assert "ışık" in out and "lightlight" in out
    cli("online", "off")
    assert "lightlight" not in cli("lookup", "--online", "light")[1]
    assert cli("online", "remove", "program", "Twice")[0] == 0
    cli("online", "for", "tr")
    rows = cli("online")[1].split()
    assert any(is_host(w, "tr.wiktionary.org") for w in rows)


def test_the_language_of_a_text() -> None:
    from dictz.core.voices import text_lang

    known = {"the": ["en"], "light": ["en", "fr"], "le": ["fr"]}
    assert text_lang("The light, le", lambda w: known.get(w.lower(), [])) == "en"
    assert text_lang("привет", lambda w: []) == "ru"
    assert text_lang("xyz", lambda w: [], "de") == "de"
    assert text_lang("xyz", lambda w: []) == ""
