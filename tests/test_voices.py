"""0.3.8: read aloud with an AI voice — the catalog, which language a word is
read in, the chosen voices, unpacking a voice; the golden file the Rust
edition checks too (voices_golden.json)."""
from __future__ import annotations

import io
import json
import sys
import tarfile
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent / "data" / "parity"
sys.path.insert(0, str(HERE))

import make_samples as ms  # noqa: E402

from dictz.core import voices  # noqa: E402
from dictz.storage.settings import Preferences  # noqa: E402


def _g():
    return json.loads((HERE / "voices_golden.json").read_text(encoding="utf-8"))


def test_golden_is_current(tmp_path, monkeypatch) -> None:
    before = (HERE / "voices_golden.json").read_text(encoding="utf-8")
    monkeypatch.setattr(ms, "HERE", tmp_path)
    monkeypatch.setattr(ms, "ROOT", tmp_path)
    (tmp_path / "dictz" / "resources").mkdir(parents=True)
    (tmp_path / "dictz-rs" / "src").mkdir(parents=True)
    (tmp_path / "dictz" / "resources" / "voices.json").write_text("{}", encoding="utf-8")
    ms.write_038_golden()
    assert (tmp_path / "voices_golden.json").read_text(encoding="utf-8") == before


def test_rust_has_the_same_catalog() -> None:
    root = HERE.parent.parent.parent
    assert (root / "dictz-rs" / "src" / "voices.json").read_bytes() == voices.CATALOG_FILE.read_bytes()


def test_catalog_is_whole() -> None:
    cat = voices.catalog()
    for lang, entry in cat["languages"].items():
        assert entry["name"] and entry["hello"]
        assert cat["voices"][f"system-{lang}"]["lang"] == lang  # the computer's own voice (0.4.4)
        if entry["default"] == "off":
            assert voices.voices_for(lang) == [f"system-{lang}"]
            continue
        assert entry["default"] in cat["voices"], lang
        assert cat["voices"][entry["default"]]["lang"] == lang
    for key, v in cat["voices"].items():
        if voices.is_system(key):
            continue
        assert key.startswith(f"{v['lang']}_") and v["bytes"] > 10_000_000
        assert v["quality"] in ("x_low", "medium", "high")


def test_golden_answers() -> None:
    g = _g()
    assert g["voice_lang"][0][2] == "en"           # an English dictionary's word: English
    assert g["voice_lang"][1][2] == "tr"           # a Turkish one's: Turkish
    assert dict(g["chosen"])["tr"] == "off"
    assert voices.chosen([], "tr") == "tr_TR-dfki-medium"
    assert voices.spoken_text("go (went, gone) [ɡəʊ]") == "go"
    assert dict(g["utterance"])["house"] == "house."


def test_settings_exist() -> None:
    p = Preferences.defaults()
    assert p["voice.enabled"] is True and p["voice.speaker"] is True and p["voice.auto"] is False
    assert p["voice.speed"] == 1.0 and p["voice.voices"] == []
    assert p.set("voice.speed", 5) == 2.0


def _archive(tmp_path: Path, key: str, with_model: bool = True) -> Path:
    path = tmp_path / f"vits-piper-{key}.tar.bz2"
    with tarfile.open(path, "w:bz2") as tar:
        def add(name: str, data: bytes) -> None:
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))

        if with_model:
            add(f"vits-piper-{key}/{key}.onnx", b"\0" * 1_100_000)
        add(f"vits-piper-{key}/tokens.txt", b"_ 0\n")
        add(f"vits-piper-{key}/espeak-ng-data/phontab", b"x")
        add("../evil.txt", b"no")
        add(f"vits-piper-{key}/../../evil2.txt", b"no")
    return path


def test_unpack_install_remove(tmp_path) -> None:
    key = "tr_TR-dfki-medium"
    where = tmp_path / "voices"
    where.mkdir()
    voices.unpack(_archive(tmp_path, key), key, where)
    assert voices.installed(key, where)
    assert voices.installed_voices(where) == [key]
    # one espeak-ng-data for every voice, kept when a voice is deleted (0.3.9)
    assert (where / "espeak-ng-data").is_dir() and not (where / key / "espeak-ng-data").exists()
    other = "en_US-lessac-medium"
    voices.unpack(_archive(tmp_path, other), other, where)
    assert not (where / other / "espeak-ng-data").exists()
    voices.remove(other, where)
    assert (where / "espeak-ng-data" / "phontab").is_file()
    assert not (tmp_path / "evil.txt").exists() and not (where / "evil2.txt").exists()
    voices.remove(key, where)
    assert not voices.installed(key, where)


def test_unpack_without_model_fails(tmp_path) -> None:
    key = "en_US-ryan-medium"
    with pytest.raises(voices.VoiceError):
        voices.unpack(_archive(tmp_path, key, with_model=False), key, tmp_path)
    assert not (tmp_path / key).exists()


def test_wav_header() -> None:
    w = voices.wav_bytes(22050, b"\x01\x00\xff\x7f")
    assert w[:4] == b"RIFF" and w[8:16] == b"WAVEfmt " and len(w) == 48
    assert w.hex() == _g()["wav"]


def test_cli_voice_list_and_set(tmp_path, monkeypatch, capsys) -> None:
    from dictz import cli

    monkeypatch.setenv("DICTZ_DATA_DIR", str(tmp_path))
    assert cli.main(["voice", "set", "tr", "tr_TR-fahrettin-medium"]) == 0
    assert cli.main(["voice", "list", "--json"]) == 0
    out = capsys.readouterr().out
    data = json.loads(out[out.index("{"):])
    tr = next(r for r in data["languages"] if r["lang"] == "tr")
    assert tr["voice"] == "tr_TR-fahrettin-medium" and tr["installed"] is False
    assert cli.main(["voice", "set", "tr", "default"]) == 0
    with pytest.raises(SystemExit):
        cli.main(["voice", "set", "tr", "en_US-ryan-medium"])
