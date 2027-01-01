"""Regenerate the parity samples and golden files.

    python tests/data/parity/make_samples.py

* ``sample.dsl`` (+ ``sample.dsl.files.zip``) and ``sample.bgl`` are small,
  hand-made dictionaries that exercise most DSL / Babylon features.
* ``*_golden.json`` hold what the **Python edition** reads from them
  (headwords, definitions, metadata) and RapidFuzz scores. The Rust crate's
  ``tests/parity.rs`` must produce exactly the same, and
  ``tests/test_parity.py`` checks the Python side still does.
"""
from __future__ import annotations

import gzip
import json
import struct
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
sys.path.insert(0, str(ROOT))

DSL_TEXT = """﻿#NAME "dictz parity sample"
#INDEX_LANGUAGE "English"
#CONTENTS_LANGUAGE "Turkish"

apple
apples
\t[m1][b]elma[/b] [p]i.[/p] {{inline comment}}[/m]
\t[m2][trn]meyve[/trn], [i]kırmızı[/i] [c]yeşil[/c] [c red]kırmızı[/c][/m]
\t[m3][ex][lang id=1033]An ~ a day.[/lang][/ex][/m]
\t[m2]see [ref]pear[/ref] and <<orange juice>>[/m]
\t[s]apple.png[/s] [s]apple.wav[/s]
\t[s]Apple.OGG[/s] [s]apple.spx[/s] [s]leaf.WEBP[/s] [s]notes.txt[/s]

go (to) {[']}x{[/']}
\t[m1]gitmek[/m]
\t[m1][com]informal[/com] [*]extra[/*][/m]

rock & roll
\t[m0]müzik türü \\[not a tag\\] a\\ b[/m]
\t[url]example.org[/url] [url target="https://dictz.example/"]site[/url]

H[sub]2[/sub]O
\tsu, x[sup]2[/sup] [t]wɔːtə[/t]

broken
\t[b unclosed

pear
\tarmut
"""

PNG_1PX = (
    b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02"
    b"\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc\xf8\xcf\xc0\x00\x00\x03\x01"
    b"\x01\x00\xc9\xfe\x92\xef\x00\x00\x00\x00IEND\xaeB`\x82"
)


def _wav_silence(ms: int = 50, rate: int = 8000) -> bytes:
    n = rate * ms // 1000
    data = b"\x00\x00" * n
    return (
        b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVE"
        + b"fmt " + struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16)
        + b"data" + struct.pack("<I", len(data)) + data
    )


def write_dsl() -> None:
    (HERE / "sample.dsl").write_bytes(b"\xff\xfe" + DSL_TEXT.encode("utf-16-le"))
    with zipfile.ZipFile(HERE / "sample.dsl.files.zip", "w", zipfile.ZIP_DEFLATED) as z:
        info = zipfile.ZipInfo("apple.png", date_time=(2026, 1, 1, 0, 0, 0))
        z.writestr(info, PNG_1PX)
        info = zipfile.ZipInfo("sounds/Apple.WAV", date_time=(2026, 1, 1, 0, 0, 0))
        z.writestr(info, _wav_silence())


# ------------------------------------------------------------------ BGL

def _block(kind: int, data: bytes) -> bytes:
    n = len(data)
    if n < 12:
        return bytes([((n + 4) << 4) | kind]) + data
    if n < 256:
        return bytes([kind, n]) + data
    return bytes([(1 << 4) | kind]) + struct.pack(">H", n) + data


def _info(code: int, value: bytes) -> bytes:
    return _block(3, struct.pack(">H", code) + value)


def _entry1(word: bytes, defi: bytes, alts: list[bytes] = ()) -> bytes:
    d = bytes([len(word)]) + word + struct.pack(">H", len(defi)) + defi
    for a in alts:
        d += bytes([len(a)]) + a
    return _block(1, d)


def _entry11(word: bytes, alts: list[bytes], defi: bytes) -> bytes:
    d = struct.pack(">BI", 0, len(word)) + word + struct.pack(">I", len(alts))
    for a in alts:
        d += struct.pack(">I", len(a)) + a
    d += struct.pack(">I", len(defi)) + defi
    return _block(11, d)


# a 1×1 PNG wrapped in an .ico, stored in the BGL info block 0x0B
BGL_ICON = (struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 1, 1, 0, 0, 1, 32, len(PNG_1PX), 22)
            + PNG_1PX)


def write_bgl() -> None:
    t = "cp1254"
    body = b""
    body += _block(0, bytes([8, 0x4B]))                       # default charset cp1254
    body += _info(0x01, "dictz parity BGL — Türkçe".encode(t))
    body += _info(0x02, "Bayram Kotan".encode(t))
    body += _info(0x09, "Örnek sözlük\x00".encode(t))
    body += _info(0x07, struct.pack(">I", 0))                 # English
    body += _info(0x08, struct.pack(">I", 13))                # Turkish
    body += _info(0x1A, bytes([0x41]))                        # source cp1252
    body += _info(0x1B, bytes([0x4B]))                        # target cp1254
    body += _info(0x11, struct.pack(">I", 0))                 # not utf-8
    body += _info(0x0B, BGL_ICON)                             # dictionary icon (.ico)
    body += _block(2, b"\x05a.png" + PNG_1PX)                 # resource (ignored)
    # 1: part of speech + alternates (one with a leading slash) + $index$
    body += _entry1(
        b"apple$1$",
        "<b>elma</b>, meyve\x14\x02\x30".encode(t)[:-3] + b"\x14\x02\x30",
        [b"apples", b"/apple", b"apple"],
    )
    # 2: entities in key and definition, Babylon char references, newlines
    body += _entry1(
        b"A &amp; B",
        b"caf&eacute; &#65;&#x42; &lt;tag&gt; <charset c=T>011F;0131;</charset> &csdot;\r\n\r\nline2\x01",
    )
    # 3: title field + transcription field
    title = b"<b>Book</b>"
    trans = b"buk"
    body += _entry1(
        b"book",
        "kitap; defter".encode(t) + b"\x14\x18" + bytes([len(title)]) + title
        + b"\x50\x1b" + bytes([len(trans)]) + trans,
    )
    # 4: <charset c=U> section in a cp1254 definition
    body += _entry1(b"cherry", "kiraz ".encode(t) + b"<charset c=U>\xc3\xa7ilek</charset> \xfc")
    # 5: type 11 block
    body += _entry11(b"door", [b"doors", b"Door"], "kapı<br>".encode(t))
    # 6: empty definition (dropped), duplicate headword (first wins)
    body += _entry1(b"empty", b"")
    body += _entry1(b"book", b"second book")
    # 7: html tags in key are stripped
    body += _entry1(b"<font face='x'>fig</font>", "incir".encode(t))
    body += _block(4, b"")
    gz = gzip.compress(body, mtime=0)
    (HERE / "sample.bgl").write_bytes(b"\x12\x34\x00\x01\x00\x06" + gz)


def write_stardict_sample() -> None:
    """sample.ifo / .idx / .dict / .syn: a StarDict with synonyms ("went" →
    "go"), a synonym that is a headword itself (left out), one pointing past
    the end of the .idx (left out) and two synonyms differing only in case."""
    import struct

    entries = [("go", "gitmek"), ("goose", "kaz"), ("Mouse", "fare; bilgisayar faresi"), ("run", "koşmak"),
               ("ışık", "light")]
    body, idx = b"", b""
    for w, d in entries:
        data = d.encode("utf-8")
        idx += w.encode("utf-8") + b"\x00" + struct.pack(">II", len(body), len(data))
        body += data
    syn = [("went", 0), ("gone", 0), ("geese", 1), ("mice", 2), ("Mice", 2), ("ran", 3), ("Ran", 0),
           ("run", 0), ("nowhere", 99), ("Işık", 4)]
    raw = b"".join(w.encode("utf-8") + b"\x00" + struct.pack(">I", i) for w, i in syn)
    sd = HERE / "stardict"  # its own folder: tests that add the parity folder see only the DSL and BGL
    sd.mkdir(exist_ok=True)
    (sd / "sample.dict").write_bytes(body)
    (sd / "sample.idx").write_bytes(idx)
    (sd / "sample.syn").write_bytes(raw)
    (sd / "sample.ifo").write_text(
        "StarDict's dict ifo file\nversion=2.4.2\nbookname=Synonym Test\n"
        f"wordcount={len(entries)}\nsynwordcount={len(syn)}\nidxfilesize={len(idx)}\nsametypesequence=m\n",
        encoding="utf-8")


SYN_QUERIES = ["went", "WENT", "gone", "geese", "mice", "Mice", "MICE", "ran", "Ran", "run", "nowhere",
               "Işık", "ışık", "g", "mi", "x"]


# --------------------------------------------------------------- golden

FUZZY_PAIRS = [
    ("apple", "apple"), ("aple", "apple"), ("appel", "apple"), ("kitap", "kitab"),
    ("Apple", "APPLE"), ("ışık", "isik"), ("İstanbul", "istanbul"), ("çiçek", "cicek"),
    ("", ""), ("abc", ""), ("colour", "color"), ("teh", "the"), ("dictionary", "dictionnaire"),
    ("Straße", "strasse"), ("москва", "Москва"), ("εὐχαριστῶ", "ευχαριστω"),
]


def golden_for(path: Path) -> dict:
    from dictz.core.query_manager import parser_for

    d = parser_for(path)(path)
    d.load()
    m = d.metadata
    return {
        "meta": {
            "name": m.name, "author": m.author, "description": m.description,
            "source": m.source_language, "target": m.target_language, "count": m.word_count,
        },
        "entries": [[e.headword, e.definition] for e in d.iter_entries()],
    } | ({
        "synonyms": [list(p) for p in d.synonyms()],
        "search_words": d.search_words(),
        "lookups": {f"{q}|{int(exact)}": [e.headword for e in d.lookup(q, exact)]
                    for q in SYN_QUERIES for exact in (True, False)},
    } if m.format == "stardict" else {})


TEXT_SNIPPETS = [
    "plain text\nsecond line\n\n  indented",
    "<b>apple</b> <i>n.</i><br/>elma<p style=\"padding-left:2em;margin:0\">meyve</p>",
    "<ul><li>one</li><li>two <a href=\"bword://x\">x</a></li></ul><hr/>end",
    "a &amp; b &lt;c&gt; &#65;&#x42; &nbsp;x &foo; &#xZZ; &#; & z",
    "<div style=\"margin-left: 24px\">px indent</div><blockquote>quoted</blockquote>",
    "<pre>keep   spaces\n  and lines</pre>after",
    "<p>open<p>second <u>under</u> <a href=\"sound://s.wav\">play</a></p>",
    "<style>b{}</style><script>x</script><!-- c --><img src=\"p.png\"/> text <object data=\"a.mp3\"><param/></object>",
    "<font color=red>c</font>   many    spaces\t\ttabs",
    "x < y and y > z",
]


def _icon_rgba() -> bytes:
    from dictz.core.icon import app_icon_rgba

    return app_icon_rgba(64)


def _fnv1a64(data: bytes) -> str:
    h = 0xcbf29ce484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def _rs(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def _num(x) -> str:
    return "None" if x is None else f"Some({float(x)!r})"


AUDIO_CASES = [
    ("mpv", "/usr/bin/mpv", "/c/a b.wav", 80, 1.0, ""),
    ("ffplay", "ffplay", "/c/x.mp3", 100, 0.75, ""),
    ("vlc", r"C:\Program Files\VideoLAN\VLC\vlc.exe", r"C:\c\x.wav", 55, 1.25, ""),
    ("mplayer", "mplayer", "x.ogg", 120, 2.0, ""),
    ("command", "", "/c/x.wav", 30, 0.5, "play -q --volume {volume} {file} tempo {speed}"),
    ("command", "", "/c/x.wav", 30, 1.0, "mpv --title 'a b'"),
    ("command", "", "/c/x.wav", 30, 1.0, "   "),
    ("command", "", r"C:\c\x.wav", 64, 0.9, '"C:\\Program Files\\mpv\\mpv.exe" --speed={speed} --volume={volume}'),
    ("system", "", "/c/x.wav", 30, 1.0, ""),
]


INSTALL_CASES = [
    (pl, sy, tools)
    for pl in ("mpv", "ffplay", "vlc", "mplayer")
    for sy, tools in (("linux", ("pkexec", "sudo", "pacman")), ("linux", ("sudo", "apt-get")),
                      ("linux", ("pkexec", "dnf")), ("linux", ("pkexec", "zypper")), ("linux", ("pacman",)),
                      ("linux", ("pkexec",)), ("windows", ("winget",)), ("windows", ()),
                      ("macos", ("brew",)), ("macos", ()))
]


def write_audio_golden() -> None:
    """audio_golden.json: external player command lines and padded WAVs (Rust: audioplay.rs)."""
    import io
    import struct
    import wave

    from dictz.core import audio

    def make(ch: int, width: int, rate: int, n: int) -> bytes:
        out = io.BytesIO()
        with wave.open(out, "wb") as w:
            w.setnchannels(ch)
            w.setsampwidth(width)
            w.setframerate(rate)
            w.writeframes(bytes((i * 7) % 256 for i in range(n * ch * width)))
        return out.getvalue()

    wavs = [make(1, 2, 22050, 1000), make(2, 1, 8000, 333), make(2, 2, 44100, 10)]
    g = {
        "commands": [[*c, audio.player_command(*c)] for c in AUDIO_CASES],
        "wavs": [[w.hex(), audio.pad_wav(w).hex()] for w in wavs],
        "not_wav": [b"ID3\x03junk".hex(), b"RIFF\x10\x00\x00\x00WAVEfmt ".hex()],
        "pcm": [b"\x01\x02\x03\x04".hex(), audio.pcm_to_wav(b"\x01\x02\x03\x04", 16000, 1, 2).hex()],
        "tail_ms": audio.TAIL_MS,
        "installs": [[pl, sy, list(tools), audio.install_command(pl, sy, tools)] for pl, sy, tools in INSTALL_CASES],
    }
    _ = struct
    (HERE / "audio_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def write_rust_schema() -> None:
    """Regenerate the schema block of dictz-rs/src/settings.rs from the Python schema."""
    from dictz.storage.settings import SCHEMA, SECTIONS

    kinds = {"bool": "Bool", "int": "Int", "float": "Float", "str": "Str", "choice": "Choice",
             "color": "Color", "list": "List"}
    out = ["// BEGIN GENERATED SCHEMA — written by tests/data/parity/make_samples.py from dictz/storage/settings.py",
           "/// Preference sections: (id, title).",
           "pub const SECTIONS: &[(&str, &str)] = &["]
    out += [f"    ({_rs(a)}, {_rs(b)})," for a, b in SECTIONS]
    out += ["];", "", "/// Every setting (same order as the Python edition).", "pub static SCHEMA: &[Setting] = &["]
    for st in SCHEMA:
        if st.kind == "bool":
            d = f"Def::Bool({'true' if st.default else 'false'})"
        elif st.kind == "int":
            d = f"Def::Int({int(st.default)})"
        elif st.kind == "float":
            d = f"Def::Float({float(st.default)!r})"
        elif st.kind == "list":
            d = "Def::List"
        else:
            d = f"Def::Str({_rs(st.default)})"
        choices = "&[" + ", ".join(f"({_rs(a)}, {_rs(b)})" for a, b in st.choices) + "]"
        out += ["    Setting {", f"        key: {_rs(st.key)},", f"        kind: Kind::{kinds[st.kind]},",
                f"        default: {d},", f"        label: {_rs(st.label)},", f"        help: {_rs(st.help)},",
                f"        min: {_num(st.min)},", f"        max: {_num(st.max)},", f"        choices: {choices},",
                "    },"]
    out += ["];", "// END GENERATED SCHEMA"]
    rs = ROOT / "dictz-rs" / "src" / "settings.rs"
    text = rs.read_text(encoding="utf-8")
    a = text.index("// BEGIN GENERATED SCHEMA")
    b = text.index("// END GENERATED SCHEMA") + len("// END GENERATED SCHEMA")
    rs.write_text(text[:a] + "\n".join(out) + text[b:], encoding="utf-8")


def write_golden() -> None:
    from rapidfuzz import fuzz

    for name in ("sample.dsl", "sample.bgl", "stardict/sample.ifo"):
        g = golden_for(HERE / name)
        stem = {"ifo": "stardict"}.get(name.split(".")[1], name.split(".")[1])
        (HERE / f"{stem}_golden.json").write_text(
            json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
        )
    from dictz.core.htmltext import to_text

    texts = list(TEXT_SNIPPETS)
    for name in ("dsl_golden.json", "bgl_golden.json"):
        texts += [e[1] for e in json.loads((HERE / name).read_text(encoding="utf-8"))["entries"]]
    seen: set[str] = set()
    pairs = [[t, to_text(t)] for t in texts if not (t in seen or seen.add(t))]
    (HERE / "text_golden.json").write_text(json.dumps(pairs, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    from dictz.core.prettytext import pretty_text  # plain-text articles (0.3.1)

    samples = json.loads((HERE / "pretty_samples.json").read_text(encoding="utf-8"))
    (HERE / "pretty_golden.json").write_text(
        json.dumps([pretty_text(s) for s in samples], ensure_ascii=False, indent=1), encoding="utf-8")
    from dictz.core.media import MediaResolver  # MDict (0.3.5)
    from dictz.parsers.mdict import MdictDictionary

    md = {}
    for f in ("sample.mdx", "old.mdx"):
        d = MdictDictionary(HERE / "mdict" / f)
        d.load()
        md[f] = {"name": d.metadata.name, "description": d.metadata.description,
                 "entries": [[w, d.article(w)] for w in d.headwords()]}
    r = MediaResolver(HERE / "mdict" / "sample.mdx")
    md["mdd"] = {n: (r.read(n) or b"").hex() for n in ("apple.png", "apple.wav", "sample.css", "missing.png")}
    (HERE / "mdict_golden.json").write_text(json.dumps(md, ensure_ascii=False, indent=1), encoding="utf-8")
    from dictz.parsers.simple import DictdDictionary, XdxfDictionary  # formats I (0.3.4)

    simple = {}
    for key, cls, rel in (("dictd", DictdDictionary, "dictd/sample.index"), ("xdxf", XdxfDictionary, "sample.xdxf")):
        d = cls(HERE / rel)
        d.load()
        m = d.metadata
        simple[key] = {"name": m.name, "description": m.description, "source": m.source_language,
                       "target": m.target_language, "entries": [[w, d._entries[w]] for w in d.headwords()]}
    from dictz.parsers.dsl import DSLDictionary
    from dictz.parsers.slob import SlobDictionary  # formats I c (0.4.3)

    for key, cls, rel in (("slob", SlobDictionary, "slob/sample-lzma2.slob"), ("abrv", DSLDictionary, "abrv/words.dsl")):
        d = cls(HERE / rel)
        d.load()
        m = d.metadata
        simple[key] = {"name": m.name, "description": m.description, "source": m.source_language,
                       "target": m.target_language, "entries": [[w, d._entries[w]] for w in d.headwords()]}
    from dictz.parsers.zim import ZimDictionary, zim_lookup  # formats II

    d = ZimDictionary(HERE / "zim" / "sample-zstd.zim")
    d.load()
    m = d.metadata
    simple["zim"] = {"name": m.name, "description": m.description, "source": m.source_language,
                     "target": m.target_language, "author": m.author,
                     "entries": [[e.headword, e.definition] for e in d.iter_entries()], "synonyms": d.synonyms(),
                     "picture": (zim_lookup(d.path, "img/apple.png") or b"").hex()}
    (HERE / "simple_golden.json").write_text(json.dumps(simple, ensure_ascii=False, indent=1), encoding="utf-8")
    from dictz.core.dictident import dict_kind, dict_langs, pair_matches  # pairs and kinds (0.3.3)

    ks = json.loads((HERE / "kinds_samples.json").read_text(encoding="utf-8"))
    out = {"dicts": [], "matches": []}
    for s in ks["samples"]:
        p = dict_langs(*s[:5])
        out["dicts"].append([list(p) if p else None, dict_kind(s[2], p, s[5])])
    for c in ks["cases"]:
        out["matches"].append(pair_matches(tuple(c[0]) if c[0] else None, c[1], c[2], c[3]))
    (HERE / "kinds_golden.json").write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    from dictz.core.htmltext import article_sounds  # the sound button's list (0.3.2)

    samples = json.loads((HERE / "sounds_samples.json").read_text(encoding="utf-8"))
    (HERE / "sounds_golden.json").write_text(
        json.dumps([article_sounds(s) for s in samples], ensure_ascii=False, indent=1), encoding="utf-8")
    from dictz.storage.settings import schema_as_json

    (HERE / "settings_schema.json").write_text(
        json.dumps(schema_as_json(), ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    from dictz.cli import COMMANDS, completion_script

    rs_dir = ROOT / "dictz-rs" / "src" / "completion"
    rs_dir.mkdir(exist_ok=True)
    for shell in ("bash", "zsh", "fish", "powershell"):
        text = completion_script(shell)
        (HERE / f"completion_{shell}.txt").write_text(text, encoding="utf-8", newline="\n")
        # the Rust edition embeds the same scripts (include_str!)
        (rs_dir / f"{shell}.txt").write_text(text, encoding="utf-8", newline="\n")
    (HERE / "cli_commands.json").write_text(json.dumps(COMMANDS, ensure_ascii=False, indent=1) + "\n",
                                            encoding="utf-8")
    from dictz.core.shortcuts import SHORTCUTS

    (HERE / "shortcuts.json").write_text(json.dumps(SHORTCUTS, ensure_ascii=False, indent=1) + "\n",
                                         encoding="utf-8")
    from dictz.core.hotkeys import parse_hotkey
    from dictz.core.scantext import DoubleCopy, clean_scan_text

    scan_cases = ["  Hello, ", '"apple."', "two  words", "a\nb", "123", "", "(kitap)…", "x" * 90,
                  "İstanbul’da", "«merhaba»", "  — dash —  ", "e-mail", "C++", "naïve café", "tab\tsep",
                  "x" * 80, "x" * 81, "¿qué?", "日本語", "...", "'quoted'"]
    double_seq = [["a", 0], ["a", 300], ["a", 400], ["a", 1000], ["a", 1600], ["b", 1700], ["a", 1800],
                  ["a", 2400], ["a", 2401]]
    d = DoubleCopy(500)
    hotkey_cases = ["Ctrl+F11", "ctrl+alt+d", "Shift+Super+Space", "F5", "Ctrl+PgUp", "Alt+Enter",
                    "a", "Ctrl+", "Hyper+A", "Ctrl+F25", "Win+1", "Cmd+Shift+K"]

    def hk(text):
        try:
            h = parse_hotkey(text)
            return {"ok": True, "mods": sorted(h.mods), "key": h.key, "text": str(h)}
        except ValueError as exc:
            return {"ok": False, "error": str(exc)}

    scan = {
        "clean": [[t, clean_scan_text(t, 80)] for t in scan_cases],
        "double_copy_500": [[t, ms, d.feed(t, ms)] for t, ms in double_seq],
        "hotkeys": [[t, hk(t)] for t in hotkey_cases],
        "icon_fnv1a64": _fnv1a64(_icon_rgba()),
    }
    (HERE / "scan_golden.json").write_text(json.dumps(scan, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    write_rust_schema()
    write_dictident_golden()
    fz = [[a, b, fuzz.ratio(a.lower(), b.lower())] for a, b in FUZZY_PAIRS]
    (HERE / "fuzzy_golden.json").write_text(json.dumps(fz, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


IDENT_NAMES = [
    "Adil Hindistan En2Tr", "Erzin English-Turkish Dictionary", "Babylon English-English", "English2Turkish",
    "English-Turkish Dictionary v0.2", "Mustafa YILDIZ Sözlüğü", "saja english to turkish", "Longman DOCE",
    "İngilizce → Türkçe", "dictz parity BGL — Türkçe", "Oxford", "x", "123", "", "de-en", "En > Fr", "Ar2Tr",
    "Osmanlıca-Türkçe Lügat", "日本語-English", "Русский - English", "sample", "WordNet 3.0", "fr/de",
    "Collins Cobuild 5", "Kubbealtı Lugatı", "ıspanak", "Ölçü", "the dictionary",
    # 0.4.2: two language names with only a space; never two short codes
    "English Kurdish v1.1 by Galip", "Arabic English Lexicon", "en de dict", "Deutsch - Turkisch Wörterbuch v0",
]
LANG_CASES = ["English", "en", "ENG", "Türkçe", "TÜRKÇE", "İngilizce", "Turkish", "Deutsch", "fr", "Klingon", "",
              " russian ", "Farsi", "中文", "osmanlıca", "OSMANLICA"]
PAIR_CASES = [["English", "Turkish", "x"], ["", "", "En2Tr"], ["Klingon", "Vulcan", "a"], ["English", "", "De-Fr"]]


def write_dictident_golden() -> None:
    from dictz.core import dictident as di

    g = {
        "names": [[n, di.monogram(n), di.color(n), list(di.languages_from_name(n) or [])] for n in IDENT_NAMES],
        "language_code": [[c, di.language_code(c)] for c in LANG_CASES],
        "pair": [[a, b, n, list(di.language_pair(a, b, n) or [])] for a, b, n in PAIR_CASES],
        "bgl_icon_fnv1a64": f"{di.fnv1a64(di.bgl_icon(HERE / 'sample.bgl') or b''):016x}",
    }
    (HERE / "dictident_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n",
                                                encoding="utf-8")


REGISTRY_ITEMS = [
    {"name": "İngilizce–Türkçe Cep Sözlüğü", "path": "/dicts/a/pocket.ifo", "format": "stardict", "enabled": True,
     "word_count": 6, "source_lang": "English", "target_lang": "Turkish", "description": "cep",
     "mtime": 1700000000.5, "indexed": True},
    {"name": "İngilizce–Türkçe Cep Sözlüğü (2)", "path": "/dicts/b/pocket.ifo", "format": "stardict",
     "enabled": False, "word_count": 6, "mtime": 0.0, "indexed": False},
    {"name": "Universal", "path": "/dicts/universal-en-ru.dsl", "format": "dsl",
     "view": {"note": "genel", "closed": True, "scale": 110}},
]
UNIQUE_CASES = [["A", [], "A"], ["A", ["A"], "A (2)"], ["A", ["A", "A (2)"], "A (3)"], ["  B ", ["B"], "B (2)"],
                ["", [], "?"], ["A", ["A (2)"], "A"]]


VIEW_CASES = [{}, {"closed": True, "scale": 120}, {"closed": "yes", "scale": 9, "font": " Amiri ", "x": 1},
              {"rtl": True, "no_images": False, "no_fulltext": True, "note": "okul sözlüğü", "scale": 100},
              {"scale": 1000.7, "font": "", "note": "  "}, [], None]


def write_look_golden() -> None:
    """Article styles and what can be set for one dictionary."""
    from dictz.core import look

    g = {"styles": look.STYLES, "serif": look.SERIF, "scripts": list(look.SCRIPTS),
         "views": [[c, look.clean_view(c)] for c in VIEW_CASES]}
    (HERE / "look_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def write_registry_golden() -> None:
    """dictionaries.json: the exact text both editions write, unique names, path ids."""
    from dictz.storage.registry import Registry, fnv1a64, unique_name

    reg = Registry(None)
    reg.items = [Registry._clean({**d, "id": f"{fnv1a64(d['path'].encode()):016x}"}) for d in REGISTRY_ITEMS]
    text = json.dumps({"version": 1, "dictionaries": reg.items}, ensure_ascii=False, indent=1) + "\n"
    g = {
        "file": text,
        "unique": [[b, t, unique_name(b, set(t))] for b, t, _ in UNIQUE_CASES],
        "fnv1a64": [[x, f"{fnv1a64(x.encode()):016x}"] for x in ["", "a", "/dicts/a/pocket.ifo",
                                                                   "C:\\Sözlük\\x.ifo"]],
    }
    assert [u[2] for u in g["unique"]] == [u[2] for u in UNIQUE_CASES]
    (HERE / "registry_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n",
                                               encoding="utf-8")


def write_articles_golden() -> None:
    """articles_golden.db: the article store of sample.dsl written by the Python
    edition; the Rust parity test reads it and must get its own parser's answers."""
    from dictz.core.query_manager import QueryManager
    from dictz.storage import articles

    out = HERE / "articles_golden.db"
    articles.build(QueryManager.open_file(HERE / "sample.dsl"), out)
    _fix_stamp(out)
    out = HERE / "articles_stardict_golden.db"
    articles.build(QueryManager.open_file(HERE / "stardict" / "sample.ifo"), out)
    _fix_stamp(out)


def _fix_stamp(out: Path) -> None:
    # a fixed stamp: the golden file must not depend on the checkout's mtimes
    import sqlite3

    con = sqlite3.connect(str(out))
    con.execute("UPDATE meta SET value = 'golden' WHERE key = 'stamp'")
    con.commit()
    con.execute("VACUUM")
    con.close()


def write_ui_icons() -> None:
    """dictz-rs/src/uiicons/*.png: the interface icons (dictz/resources/icons/*.svg)
    drawn white on transparent at 48 px; the Rust edition tints them."""
    import os

    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtCore import QByteArray, QRectF, Qt
    from PySide6.QtGui import QGuiApplication, QImage, QPainter
    from PySide6.QtSvg import QSvgRenderer

    _app = QGuiApplication.instance() or QGuiApplication([])
    src = ROOT / "dictz" / "resources" / "icons"
    out = ROOT / "dictz-rs" / "src" / "uiicons"
    out.mkdir(exist_ok=True)
    for old in out.glob("*.png"):
        old.unlink()
    for f in sorted(src.glob("*.svg")):
        r = QSvgRenderer(QByteArray(f.read_text(encoding="utf-8").replace("currentColor", "#ffffff").encode()))
        img = QImage(48, 48, QImage.Format.Format_ARGB32)
        img.fill(Qt.GlobalColor.transparent)
        p = QPainter(img)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        r.render(p, QRectF(0, 0, 48, 48))
        p.end()
        img.save(str(out / f"{f.stem}.png"))


def write_i18n() -> None:
    """Rust copy of the interface catalogues and flags (embedded with include_str!/include_bytes!)."""
    import shutil

    root = HERE.parents[2]
    src = root / "dictz" / "resources" / "i18n"
    catalog = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in sorted(src.glob("*.json"))}
    out = root / "dictz-rs" / "src" / "i18n" / "catalog.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(catalog, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n",
                   encoding="utf-8")
    flags = root / "dictz-rs" / "src" / "flags"
    flags.mkdir(parents=True, exist_ok=True)
    for f in (root / "dictz" / "resources" / "flags").iterdir():
        shutil.copyfile(f, flags / f.name)
    # the interface themes (dictz-rs/src/gui/themes.rs embeds them)
    shutil.copyfile(root / "dictz" / "resources" / "themes.json", root / "dictz-rs" / "src" / "gui" / "themes.json")


def write_languages() -> None:
    """``dictz/resources/languages.json`` (ISO 639-3 table: code, 639-1 code,
    English name) from pycountry when installed; the Rust edition embeds a
    copy (``dictz-rs/src/center/languages.json``)."""
    out = ROOT / "dictz" / "resources" / "languages.json"
    try:
        import pycountry
    except ImportError:
        pycountry = None
    if pycountry is not None:
        rows = []
        for lang in pycountry.languages:
            rows.append([lang.alpha_3, getattr(lang, "alpha_2", ""), lang.name])
        rows.sort()
        text = "[\n" + ",\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n]\n"
        out.write_text(text, encoding="utf-8")
    rs = ROOT / "dictz-rs" / "src" / "center"
    rs.mkdir(parents=True, exist_ok=True)
    (rs / "languages.json").write_bytes(out.read_bytes())


# ------------------------------------------------------------------ 0.3.6
MORPH_WORDS = ["kalemler", "books", "went", "running", "cities", "carried", "happier", "kitabı", "geliyorum",
               "evlerimizden", "bigger", "knives", "studying", "dog's", "go", "a", "two words", "Kalemlerde",
               "kindness", "easily", "ağacı"]
HUNSPELL_WORDS = {"en_TEST": ["books", "cities", "carried", "carrying", "reopened", "opening", "unhappy", "boxes",
                              "plays", "replayed", "making", "Dictionaries", "book", "xyz", "played"],
                  "tr_LONG": ["kalemler", "kitaplar", "masade", "kalemi", "masa", "kalemlerde"]}
TRANSLIT_CASES = [["privet", "ru"], ["shchuka", "ru"], ["Moskva", "ru"], ["kalimeras", "el"], ["thalassa", "el"],
                  ["konnichiha", "ja-hira"], ["kitto", "ja-kata"], ["matcha", "ja-hira"], ["shin'ya", "ja-hira"],
                  ["ktb", "ar"], ["mrHbA", "ar"], ["Mueller", "de"], ["Strasse", "de"], ["shchi", "uk"], ["yizhak", "uk"],
                  ["bielaruskaja", "be"], ["xyz", "zz"]]
EXCHANGE_HISTORY = [{"word": "apple", "time": 1765500000, "count": 3},
                    {"word": 'say "hi", ok', "time": 1765400000, "count": 1, "definition": "line1\nline2\t<b>"},
                    {"word": "kalem", "time": 0, "count": 2}]
EXCHANGE_FAVORITES = [{"word": "kalem", "time": 1765500000, "note": "pen, pencil"},
                      {"word": "kitap", "time": 0, "note": ""},
                      {"word": "Straße & <tag>", "time": 1765300000, "note": "çok\nsatır", "definition": "x"}]
EXCHANGE_INPUTS = [["txt", "# GoldenDict history\nword one\n\n  two  \nword one\n"],
                   ["json", '["a", "b", {"word": "c", "time": "2025-12-12T00:00:00Z", "note": "n"}, 5]'],
                   ["json", '{"words": ["x", "y"]}'],
                   ["csv", "Kelime,Tarih\nfoo,2025-01-02\n\"b,ar\",\nbaz,1700000000\n"],
                   ["tsv", "front\tback\nalpha\tAlpha <b>x</b>\nbeta\n"],
                   ["html", "<ul><li>one</li><li data-word=\"t&amp;w\"><b>t&amp;w</b><time>2025-12-12T10:00:00Z</time></li></ul>"],
                   ["md", "# x\n- **bold** (2025-12-12T10:00:00Z) — note here\n* plain\n- **only**\n"]]
SOURCE_PREFS = {"sources.wikipedia": ["en", "Vikisözlük | https://tr.wiktionary.org/w", "de.wikipedia.org",
                                      "# off", "https://example.org/wiki/api.php"],
                "sources.dict_servers": ["dict://dict.org", "dict.org/wn", "Yerel | localhost:2629/fd-eng-tur"],
                "sources.lingualibre": ["eng", "TUR"],
                "sources.forvo_key": "KEY1", "sources.forvo_langs": ["en", "tr"],
                "sources.programs": ["Espeak | espeak -q --stdout %GDWORD%", "fortune"],
                "sources.websites": ["Google | https://www.google.com/search?q=%GDWORD%", "https://tureng.com/en/turkish-english/"]}
MW_ANSWERS = [
    ['{"batchcomplete":true,"query":{"pages":[{"pageid":1,"title":"Apple","extract":"<p><b>Apple</b> is a fruit.</p>\\n<!-- c -->"}]}}', "https://en.wikipedia.org/w"],
    ['{"query":{"pages":[{"title":"Zzz","missing":true}]}}', "https://en.wikipedia.org/w"],
    ['{"parse":{"title":"kalem","text":"<div><style>.a{}</style><p>Bir <a href=\\"/wiki/yaz%C4%B1_arac%C4%B1#T\\">yazı aracı</a>, <a href=\\"/w/index.php?x=1\\">x</a> <img src=\\"//upload.wikimedia.org/a.png\\"><span class=\\"mw-editsection\\">[edit]</span></p></div>"}}', "https://tr.wiktionary.org/w"],
    ['not json', "https://x.org/w"],
]
LL_ANSWER = ('{"query":{"search":[{"title":"File:LL-Q1860 (eng)-Wodencafe-house.wav"},'
             '{"title":"File:LL-Q1860 (eng)-X-houses.wav"},{"title":"File:LL-Q150 (fra)-Y-house.wav"},'
             '{"title":"File:LL-Q1860 (eng)-Back ache-House.wav"}]}}')
FORVO_ANSWER = ('{"attributes":{"total":2},"items":[{"username":"anna","country":"United States",'
                '"pathmp3":"https://apifree.forvo.com/audio/abc"},{"username":"bob","pathogg":"http://x.org/b.ogg"},'
                '{"username":"c"}]}')
DICT_ANSWER = ("220 dict.org server\r\n250 ok\r\n150 2 definitions retrieved\r\n"
               '151 "house" wn "WordNet (r) 3.0 (2006)"\r\nhouse\r\n    n 1: a dwelling\r\n..dot line\r\n.\r\n'
               '151 "house" gcide "The Collaborative International Dictionary of English v.0.48"\r\nHouse \\House\\\r\n.\r\n'
               "250 ok [d/m/c = 2/0/20; 0.000r 0.000u 0.000s]\r\n221 bye\r\n")
COMMANDS_SPLIT = ['espeak -q --stdout %GDWORD%', '"C:\\Program Files\\x\\y.exe" /w "%GDWORD%"',
                  "sh -c 'echo \"$1\"' _ %GDWORD%", 'a\\ b c""d \'\'', "plain", "  spaced   out  ", 'mix"ed q"uote']


def write_036_golden() -> None:
    from dictz.core import morph, translit
    from dictz.core import shortcuts as sc
    from dictz.services import anki, sources
    from dictz.storage import exchange

    hs = {}
    for name, words in HUNSPELL_WORDS.items():
        h = morph.Hunspell(HERE / "hunspell" / f"{name}.aff")
        hs[name] = [[w, h.stems(w)] for w in words]
    m = {"builtin": [[w, morph.builtin_candidates(w)] for w in MORPH_WORDS], "hunspell": hs}
    (HERE / "morph_golden.json").write_text(json.dumps(m, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    tl = {"cases": [[w, c, translit.transliterate(w, c)] for w, c in TRANSLIT_CASES],
          "alternatives": [[w, translit.alternatives(w, ["ru", "el", "de", "ja-hira"])] for w in
                           ("privet", "Mueller", "kalem", "привет", "nn")]}
    (HERE / "translit_golden.json").write_text(json.dumps(tl, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    ex = {"history": EXCHANGE_HISTORY, "favorites": EXCHANGE_FAVORITES, "exports": [], "inputs": []}
    for kind, recs in (("history", EXCHANGE_HISTORY), ("favorites", EXCHANGE_FAVORITES)):
        for fmt, _n in exchange.FORMATS:
            text = exchange.export(kind, recs, fmt)
            ex["exports"].append([kind, fmt, text, exchange.parse(text, fmt)])
    # 0.4.4: a favourite in a folder
    rec = [{**EXCHANGE_FAVORITES[0], "folder": "Okul, 5. sınıf"}, EXCHANGE_FAVORITES[1]]
    for fmt in ("csv", "json"):
        EXCHANGE_INPUTS.append([fmt, exchange.export("favorites", rec, fmt)])
    for fmt, text in EXCHANGE_INPUTS:
        ex["inputs"].append([fmt, text, exchange.parse(text, fmt)])
    ex["format_of"] = [[n, exchange.format_of(n)] for n in ("a.TXT", "b.htm", "c", "d.json", "e.markdown", "f.xyz")]
    (HERE / "exchange_golden.json").write_text(json.dumps(ex, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    word = "çay & cake/2"
    src = {
        "prefs": SOURCE_PREFS,
        "configured": [[s.kind, s.name, s.target, s.extra] for s in sources.configured(SOURCE_PREFS)],
        "word": word,
        "mediawiki_url": [sources.mediawiki_url(b, word) for b in ("https://en.wikipedia.org/w", "https://tr.wiktionary.org/w")],
        "website_url": [sources.website_url(u, word) for u in ("https://x.org/?q=%GDWORD%&a=1", "https://y.org/w/")],
        "lingualibre_url": sources.lingualibre_url("eng", "a.b(c)"),
        "forvo_url": sources.forvo_url("K Y", "en", word),
        "mediawiki": [[t, b, sources.parse_mediawiki(t, b)] for t, b in MW_ANSWERS],
        "lingualibre": [LL_ANSWER, sources.parse_lingualibre(LL_ANSWER, "eng", "house")],
        "forvo": [FORVO_ANSWER, [list(x) for x in sources.parse_forvo(FORVO_ANSWER)]],
        "dict": [DICT_ANSWER, [list(x) for x in sources.parse_dict_response(DICT_ANSWER)]],
        "split": [[c, sources.split_command(c), sources.program_args(c, "w x")] for c in COMMANDS_SPLIT],
        "sound_article": sources.sound_article([("https://a/b.ogg", "b <1>"), ("3.mp3", "x/3.mp3")]),
        "website_article": sources.website_article("G", "https://g/?q=a&b", "a&b"),
    }
    sys.path.insert(0, str(HERE.parents[1]))
    from test_center import all_entries  # Sözlük Merkezi: answers → entries, built-in sources

    from dictz.center.model import starter
    from dictz.center.sources import BUILTIN, clean

    every = [e for some in all_entries().values() for e in some]
    begin = {f"{own}|{' '.join(ls)}": [e["id"] for e in starter(every, ls, own)] for own, ls in (
        ("tr", ["en", "de", "af"]), ("en", ["tr", "en", "af", "af"]), ("de", ["fr", "bg", "de"]), ("xx", ["en"]))}
    for name, value in (("starter_golden.json", begin), ("center_golden.json", all_entries()), ("sources_golden.json", [clean(s) for s in BUILTIN])):
        (HERE / name).write_text(json.dumps(value, ensure_ascii=False, indent=1, sort_keys=name[0] == "s"), encoding="utf-8")
    (HERE / "extra_sources_golden.json").write_text(json.dumps(src, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    prefs = {"anki.tags": "dictz, vocab  en", "anki.deck": "", "anki.model": "Basic", "anki.front_field": "Front",
             "anki.back_field": "", "anki.allow_duplicates": True}
    an = {"prefs": prefs, "front": "kalem", "back": anki.note_back("pen\n<pencil> & co\n"),
          "request": anki.note_request(prefs, "kalem", anki.note_back("pen\n<pencil> & co\n")),
          "with_sound": anki.note_request(prefs, "Ice cream!", "x", ("a/ice.MP3", b"\x00\x01snd")),
          "errors": [[t, anki.answer_error(t)] for t in ('{"result": 1, "error": null}',
                                                         '{"result": null, "error": "duplicate"}', "oops")]}
    (HERE / "anki_golden.json").write_text(json.dumps(an, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    lines = ["anki=Ctrl+K", "print=", "bogus=X", "no equals", "favorite = Ctrl+K "]
    keys = sc.effective(lines)
    shc = {"actions": [list(a) for a in sc.ACTIONS], "fixed": [list(a) for a in sc.FIXED],
           "lines": lines, "overrides": sc.overrides(lines), "effective": keys, "to_lines": sc.to_lines(keys),
           "conflicts": sc.conflicts(keys), "rows": [list(r) for r in sc.rows(lines)]}
    (HERE / "shortcuts_golden.json").write_text(json.dumps(shc, ensure_ascii=False, indent=1) + "\n",
                                                encoding="utf-8")
    import shutil

    shutil.copyfile(ROOT / "dictz" / "resources" / "translit.json", ROOT / "dictz-rs" / "src" / "translit.json")


VOICE_LANG_CASES = [
    [["EN", "TR"], "house"], [["TR", "EN"], "kalem"], [["NB", "EN"], "hus"], [["XX", "TR"], "ağaç"],
    [None, "قلم"], [None, "پدر"], [None, "ٹوپی"], [None, "привет"], [None, "привіт"], [None, "сәлем"],
    [None, "здраво љубав"], [None, "გამარჯობა"], [None, "你好"], [None, "नमस्ते"], [None, "house"],
    [["ZZ", "EN"], "house"], [["el", "en"], "σπίτι"], [["pt-BR", "en"], "casa"], [["", ""], "İstanbul"],
    [None, "שלום"], [None, "かな漢字"], [None, "한국어"], [None, "σπίτι"], [None, "ไทย"], [None, "தமிழ்"],
]
SPOKEN_CASES = ["house", "kalem {n}", "go (went, gone) [ɡəʊ]", "<b>book</b>|books", "a/b_c ;",
                "  many   spaces  ", "قَلَمٌـ", "x" * 320]


def write_038_golden() -> None:
    from dictz.core import voices

    lines = ["en = en_GB-alan-medium", "tr = off", "de = fr_FR-tom-medium", "xx = y", "no equals",
             " FR = fr_FR-siwis-medium "]
    g = {
        "languages": voices.languages(),
        "names": [[x, voices.language_name(x), voices.sample(x)] for x in ("tr", "en", "ar", "zz")],
        "voices_for": [[x, voices.voices_for(x)] for x in ("en", "tr", "ar", "zz")],
        "describe": [[k, voices.describe(k)] for k in ("en_US-ryan-medium", "en_US-libritts_r-medium",
                                                         "de_DE-thorsten-high", "tr_TR-dfki-medium", "nope")],
        "archive_url": voices.archive_url("tr_TR-dfki-medium"),
        "lang_code": [[c, voices.lang_code(c)] for c in ("EN", "tr", "nb", "NN", "pt-BR", "zh_CN", "xx", "", "UK")],
        "voice_lang": [[pair, w, voices.voice_lang(tuple(pair) if pair else None, w)] for pair, w in VOICE_LANG_CASES],
        "spoken": [[x, voices.spoken_text(x)] for x in SPOKEN_CASES],
        "lines": lines,
        "overrides": voices.overrides(lines),
        "chosen": [[x, voices.chosen(lines, x)] for x in ("en", "tr", "de", "fr", "ru", "zz")],
        "set_choice": [voices.set_choice(lines, "ru", "ru_RU-irina-medium"), voices.set_choice(lines, "en", "en_US-ryan-medium"),
                       voices.set_choice([], "tr", "off")],
        "cache_name": [voices.cache_name("tr_TR-dfki-medium", 1.0, "kalem"), voices.cache_name("en_US-ryan-medium", 1.25, "çay")],
        "wav": voices.wav_bytes(22050, b"\x01\x00\xff\x7f").hex(),
        "utterance": [[x, voices.utterance(x)] for x in ("house", "house.", "Ne?", "kalem ", "", "قلم؟", "go!")],
        "padded": [len(voices.padded(r, b"\x01\x00")) for r in (22050, 16000)],
    }
    (HERE / "voices_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    import shutil

    shutil.copyfile(ROOT / "dictz" / "resources" / "voices.json", ROOT / "dictz-rs" / "src" / "voices.json")


def write_sysvoice_golden() -> None:
    from dictz.core import sysvoice as sv

    listing = ("Alex                en_US    # Most people recognize me by my voice.\n"
               "Bad News            en_US    # The light you see\nYelda               tr_TR    # Merhaba, benim adım Yelda.\n"
               "Carmit              he_IL    # שלום\nbroken\nEddy (German (Germany)) de_DE    # Hallo!\n")
    g = {
        "extra": [[k, *v] for k, v in sv.EXTRA.items()],
        "listing": listing,
        "mac_voice": [[x, sv.mac_voice(listing, x)] for x in ("tr", "en", "he", "de", "ja")],
        "command": [[a, list(sv.command(*a))] for a in (
            ("linux", "espeak-ng", "he", "-שלום.", 1.0, "/tmp/a.wav", ""),
            ("linux", "espeak", "zh", "你好", 9, "/tmp/a.wav", ""),
            ("macos", "/usr/bin/say", "tr", "kalem.", 1.25, "/tmp/a b.wav", "Yelda"),
            ("windows", "powershell", "ja", "$(calc) 'x'", 0.7, "C:\\a.wav", ""))],
    }
    (HERE / "sysvoice_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


STUDY = {  # word: (language, articles)
    "house": ("en", [
        ("Simple English", "house", ["EN", "EN"], '<div class="dz-head"><i class="dz-pos">noun</i> <span class="dz-ipa">[…]</span> '
         '<span class="dz-ipa">/haʊs/</span></div><ol class="dz-senses"><li>A building that one family lives in.<div class="dz-ex">'
         '<i>They live in a big house.</i></div></li><li><small class="dz-tag">slang</small> A bad thing.<div class="dz-ex">'
         '<i>That is so house of you.</i></div></li></ol><div class="dz-forms"><small><b>houses</b> <i>plural</i></small></div><hr>'
         '<div class="dz-head"><i class="dz-pos">verb</i></div><ol class="dz-senses"><li>To give a home.<div class="dz-ex">'
         '<i>The building houses a school.</i></div><div class="dz-forms"><small><a href="bword://put up">put up</a></small></div></li></ol>'),
        ("English–Turkish", "House", ["EN", "TR"], '<div class="dz-head"><i class="dz-pos">Özel ad</i></div><ol class="dz-senses"><li>Bir soyadı.</li></ol>'),
        ("English–German", "house", ["EN", "DE"], '<div class="dz-head"><i class="dz-pos">Substantiv</i></div><ol class="dz-senses"><li>Haus'
         '<div class="dz-ex"><i>In this house lives a family.</i> <span class="dz-tr">— In diesem Haus wohnt eine Familie.</span></div></li></ol>'),
        ("Sözlük", "house", None, "<b>house</b> <i>(i.)</i><br>1. ev<br>2. konut &amp; yurt")]),
    "öğretmen": ("tr", [("Türkçe", "öğretmen", ["TR", "TR"], "öğretmen; mesleği bilgi öğretmek olan kimse, muallim, muallime: "
                         "okulda ders veren, çocukları yetiştiren ve onlara yol gösteren insan; hoca<br>Öğretmen sınıfa girdi.")]),
    "爱": ("zh", [("汉英", "爱", ["ZH", "EN"], '<ol class="dz-senses"><li>to love<div class="dz-ex"><i>我很爱我的家人和朋友们。</i></div></li></ol>')]),
    "filled": ("en", [("English–Turkish", "filled", ["EN", "TR"], "fill sözcüğünün geçmiş zamanı")]),
}


def write_study() -> None:
    """Teaching words (0.4.7): what the articles say and the steps of a round."""
    from dictz.core import course, study

    c, facts, rounds = course.load(), [], []
    entries = {w: [{"title": a, "headword": h, "pair": p, "html": x} for a, h, p, x in e] for w, (_, e) in STUDY.items()}
    for word, (lang, _) in STUDY.items():
        for native in ("tr", "de", "en"):
            for key in (lang, "*"):
                w = study.StudyWord(key, "" if key == "*" else lang, word)
                f = study.facts(word, w.lang, native, entries[word])
                s = study.Studied(w, f)
                facts.append({"word": word, "lang": w.lang, "native": native, "senses": f.senses, "examples": f.examples, "ipa": f.ipa,
                              "forms": f.forms, "near": f.near, "source": f.source, "own": f.own, "of": f.lang, "meaning": s.meaning,
                              "gap": s.gap, "form": s.is_form})
    for lang, native, unit in (("en", "tr", 6), ("tr", "en", 17), ("ja", "de", 4), ("ar", "fr", 9), ("en", "tr", 22)):
        g = study.topics(c, lang, native)[unit % (25 if lang in ("en", "tr") else 19)]
        pool = [study.Studied(w, study.facts(w.word, lang, native, entries["house"])) for w in g.words[:14]]
        for seed in (3, 8):
            steps = study.plan(pool[:5], [(w, i) for i, w in enumerate(pool[5:10])], pool, native, course.Dice(seed), voice=seed == 3)
            rounds.append({"lang": lang, "native": native, "group": g.id, "count": len(g.words), "seed": seed,
                           "steps": [[s.drill, s.item.word.word, [o.word.word for o in s.options], s.letters] for s in steps]})
    lists = [[lang, [[g.id, len(g.words), g.words[7].word, g.words[7].reading, g.words[7].meaning] for g in study.lists(c, lang, "tr")]]
             for lang in ("en", "zh", "sw", "nl")]
    (HERE / "study_golden.json").write_text(json.dumps({
        "entries": entries, "facts": facts, "rounds": rounds, "lists": lists,
        "written": [[a, b, study.written(a, b)] for a, b in ((" Journey", "journey"), ("schon", "schön"), ("jurney", "journey"), ("", "a"), ("İNEK", "inek"))],
        "spots": [[a, b, lang, study.spot(a, b, lang)] for a, b, lang in (
            ("The houses and a House.", "house", "en"), ("warehouse", "house", "en"), ("我爱你", "爱", "zh"), ("अंगूर है", "अंगू", "hi"))],
    }, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def write_course() -> None:
    """The picture course: Rust's copy of the words, the pictures in one zip
    (stored, fixed dates: the same bytes every time), and plans to compare."""
    import shutil
    import zipfile

    from dictz.core import course

    src, out = ROOT / "dictz" / "resources" / "course", ROOT / "dictz-rs" / "src" / "course"
    out.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src / "course.json", out / "course.json")
    shutil.copyfile(src.parent / "wordlists.zip", out / "wordlists.zip")
    shutil.copyfile(src.parent / "keyboards.json", ROOT / "dictz-rs" / "src" / "keyboards.json")
    shutil.copyfile(src / "LICENSE-noto-emoji.txt", out / "LICENSE-noto-emoji.txt")
    with zipfile.ZipFile(out / "pics.zip", "w", zipfile.ZIP_STORED) as z:
        for f in sorted((src / "pics").glob("*.png")):
            z.writestr(zipfile.ZipInfo(f.stem, (2026, 1, 1, 0, 0, 0)), f.read_bytes())
    c = course.load()
    plans = {}
    for lang in ("en", "de", "ja", "hi", "ar"):
        for unit in (c.units[0], c.units[2], c.units[4]):
            for n in range(course.LESSONS):
                key = f"{lang}|{unit.id}|{n}"
                plans[key] = [[s.ask, s.word.id, [o.id for o in s.options], s.letters]
                              for s in course.plan(unit, n, lang, 7 + n, voice=n != 1)]
    typed = [("Elma", "elma"), ("grand mère", "grand-mère"), ("ISIK", "ışık"), ("İyi", "iyi"), ("uber", "über"),
             ("りんご", "りんご"), ("elma", "alma"), ("s il vous plait", "s'il vous plaît")]
    (HERE / "course_golden.json").write_text(json.dumps({
        "plans": plans,
        "letters": {w: course.letters(w) for w in ("नमस्ते", "अंगूर", "étoile", "أحمر", "ice")},
        "same": [[a, b, course.same(a, b)] for a, b in typed],
    }, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def tools_golden(work: Path) -> dict:
    """0.4.3: what the full-text search, the converter, the groups and the
    web service give for the shared samples (``work`` = an empty folder)."""
    import hashlib

    from dictz import __version__
    from dictz.core import convert, matching, serve
    from dictz.core.groups import Groups
    from dictz.core.media import MediaResolver
    from dictz.core.query_manager import QueryManager
    from dictz.storage import fulltext
    from dictz.storage.indexer import IndexStore

    out: dict = {}
    queries = ["apple", "elm*", "an apple", '"an apple" day', "elma -apples", '-"an apple" elma', "-apple", "*", "",
               "a\"b", "x -", "日本語", "C++ dili", "kırmızı yeşil", "it's"]
    out["match"] = {f"{m}|{q}": fulltext.match_query(q, m) for q in queries for m in fulltext.MODES}
    texts = ["<b>el</b>ma &amp; <i>x</i><br>y", "<style>p{}</style>a<script>1<2</script>b", "日本語の本", "a < b", "düz"]
    out["index_text"] = {t: fulltext.index_text(t) for t in texts}
    lists = {
        "tsv": "## name = Deneme\n## from = en\n## to = tr\n# not\ncolor|colour\trenk\\nton\ncat\t<b>kedi</b>\n"
               "cat\tpisi\nboş\n日本\tJaponya, ülke; ad\n",
        "csv": '\ufeffword,definition\r\napple,"elma, ""meyve"""\r\nzoo,1. hayvanat bahçesi; park [ad]\r\n',
        "json": '{"name": "J", "to": "tr", "entries": [{"headword": "go", "definition": "gitmek", "synonyms": '
                '["went", "go"]}, ["run", "koşmak"], 5]}',
        "txt": "bir\tone (number)\niki\tn. two, pair n.\n",
    }
    books = []
    out["lists"] = {}
    for ext, text in lists.items():
        b = convert.read_list(text, ext, "list")
        books.append(b)
        out["lists"][ext] = {
            "text": text, "name": b.name, "from": b.source, "to": b.target,
            "entries": [list(e) for e in b.entries], "synonyms": [list(x) for x in b.synonyms]}
    d = QueryManager.open_file(HERE / "sample.dsl")
    sample = convert.from_dictionary(d, MediaResolver(HERE / "sample.dsl").read)
    out["meanings"] = [[e.definition, convert.meanings(e.definition)] for e in d.iter_entries()]
    out["dsl_lines"] = [[t, convert.dsl_lines(t)] for t in [
        "plain [x] text\nsecond", "<p>a <b>b <i>c</b> d</i></p>", "<ul><li>x<li>y</ul>z", "<b>a<br>b</b>",
        '<div style="margin-left:2em">q<div>r</div></div>', '<span style="color: Red">s</span><hr>t',
        "<a href='sound://a b.wav'>play</a> <a href=\"entry://x\">x</a>", "<table><tr><td>1</td><td>2</td></tr></table>"]]
    everything = {"sample": sample, "merged": convert.merge([sample, *books], ""),
                  "kept": convert.keep(convert.merge([sample]), "^[a-m]", None, {"apples"}),
                  "reversed": convert.reverse(sample, "")}
    out["files"] = {}
    for key, book in everything.items():
        for fmt in convert.FORMATS:
            folder = work / key / fmt
            convert.write(book, folder / "x", fmt)
            for f in sorted(p for p in folder.rglob("*") if p.is_file()):
                out["files"][f"{key}/{fmt}/{f.relative_to(folder).as_posix()}"] = hashlib.md5(f.read_bytes()).hexdigest()  # noqa: S324
    data = work / "data"
    data.mkdir()
    index = IndexStore(data / "dictz_index.db")
    index.open()
    qm = QueryManager(index)
    for f in ("sample.dsl", "sample.bgl", "stardict/sample.ifo"):
        qm.add_dictionary(HERE / f)
    rows = [(qm.dict_id(n), n) for n in qm.loaded_names()]
    out["search"] = {f"{m}|{q}": [[h.dictionary, h.headword, h.snippet]
                                  for h in fulltext.search(data, rows, q, m, 10)]
                     for q, m in (("elma", "all"), ("ELM* -noun", "all"), ("armut gitmek", "any"),
                                  ("apple day", "near"), ("an apple", "phrase"), ("müzik turu", "all"),
                                  (r"\bel\w+a", "regex"), ("(", "regex"), ("^.{3,9}t\\w", "regex"))}
    out["phrases"] = {q: qm.phrase_parts(q) for q in ("the apple, pear!", "go to x apple", "apple", "zz qq")}
    out["regex"] = {p: qm.regex_matches(p, 5) for p in ("^A", "o+", "(", "e$")}
    out["regex_of"] = {p: matching.regex_of(p) for p in ("/a/", " /^x$/ ", "//", "/a", "a/b")}
    g = Groups(None)
    g.set("Tıp", [rows[0][0], rows[1][0], rows[0][0]])
    g.set("B", [rows[2][0]])
    g.set_active("Tıp")
    out["groups"] = g.to_text().replace(rows[0][0], "ID0").replace(rows[1][0], "ID1").replace(rows[2][0], "ID2")
    qm.set_group(g.ids("Tıp"))
    out["group_words"] = [s.word for s in qm.suggest("g", 20)]
    qm.set_group(None)
    service = serve.Service(qm, data)
    out["serve"] = {t: [r[0], r[1], json.loads(r[2]) if "json" in r[1] else hashlib.md5(r[2]).hexdigest()]  # noqa: S324
                    for t in ("/api/lookup?q=pear", "/api/lookup?q=appel", "/api/lookup?q=apple+pear",
                              "/api/suggest?q=ap&limit=1", "/api/search?q=armut", "/api/dicts", "/nothing", "/",
                              "/media/dictz%20parity%20sample/apple.png", "/media/dictz%20parity%20sample/none.png",
                              "/media/dictz%20parity%20sample/notes.txt")
                    for r in (service.answer(t),)}
    from dictz.core import dictserve

    me = dictserve.Session(service)
    first = qm.loaded_names()[0]
    out["dict"] = [[x, me.answer(x).replace(__version__, "VERSION")] for x in (
        "CLIENT test", "SHOW DB", "SHOW STRAT", "SHOW INFO d1", "SHOW INFO d99", "SHOW SERVER", "DEFINE * apple",
        "DEFINE ! apple", "define d2 'apple'", 'DEFINE * "zz qq"', "DEFINE d99 apple", "MATCH * prefix app",
        "MATCH * . app", "MATCH ! exact apple", "MATCH * re ^a.*e$", "MATCH * lev aple", "MATCH * soundex x",
        "MATCH * exact qqq", "DEFINE apple", "STATUS", "HELP", "OPTION MIME", "DEFINE ! apple", "XYZ", "", "QUIT")]
    out["of_day"] = [[d, (lambda e: [e.dictionary_id, e.headword] if e else None)(qm.word_of_day(d))]
                     for d in range(738000, 738012)]
    qm.set_enabled(first, False)
    out["hidden"] = {w: qm.hidden_in(w) for w in ("apple", "go", "zz")}
    qm.set_enabled(first, True)
    from dictz.core import chinese

    out["chinese"] = {w: chinese.alternatives(w) for w in ("漢語", "汉语", "头发", "後面", "台湾", "日本", "abc", " 发 ")}
    out["hosts"] = {f"{h}|{b}": serve.host_allowed(h, b) for h in (
        "127.0.0.1:8765", "localhost", "[::1]:80", "evil.com", "192.168.1.5:80", "") for b in ("127.0.0.1", "0.0.0.0")}
    qm.close_all()
    index.close()
    return out


def write_tools_golden() -> None:
    import shutil
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        g = tools_golden(Path(tmp))
    (HERE / "tools_golden.json").write_text(json.dumps(g, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    shutil.copyfile(ROOT / "dictz" / "resources" / "serve.html", ROOT / "dictz-rs" / "src" / "serve.html")


def write_terminal_golden() -> None:
    import shutil

    from terminal_samples import terminal_golden  # beside this file

    (HERE / "term_golden.json").write_text(json.dumps(terminal_golden(), ensure_ascii=False, indent=1) + "\n",
                                           encoding="utf-8")
    shutil.copyfile(ROOT / "dictz" / "resources" / "cli_examples.json", ROOT / "dictz-rs" / "src" / "cli_examples.json")


if __name__ == "__main__":
    write_languages()
    write_i18n()
    write_dsl()
    write_bgl()
    write_stardict_sample()
    write_audio_golden()
    write_golden()
    write_registry_golden()
    write_look_golden()
    write_ui_icons()
    write_articles_golden()
    write_036_golden()
    write_038_golden()
    write_sysvoice_golden()
    write_tools_golden()
    write_course()
    write_study()
    write_terminal_golden()
    print("written:", sorted(p.name for p in HERE.iterdir()))
