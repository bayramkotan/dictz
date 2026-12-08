#!/usr/bin/env python3
"""Build StarDict dictionaries with IPA and sounds from Wiktionary (0.2.9).

The data is kaikki.org's wiktextract extract of a Wiktionary edition (one JSON
object per line). Every language with enough words becomes one dictionary
``wiktionary-<src>-<dst>``: the edition's own language is the
target (English Wiktionary → ``tr → en``, ``en → en``; Turkish Wiktionary →
``tr → tr``, ``en → tr``, …).

An article has the part of speech, the IPA, a 🔊 link per pronunciation
(``sound://https://upload.wikimedia.org/…mp3``: dictz downloads it when it is
played), the senses with one example each, the inflected forms, the
etymology in short and links to base forms (``houses`` → ``house``).

Each dictionary is a zip of ``.ifo`` + ``.idx`` + dictzip ``.dict.dz`` (read
article by article, so big dictionaries stay small in memory, also on
phones), and a line in ``catalog-<edition>.json`` for the dictz catalog.

    python scripts/wiktionary_build.py --edition en --input en.jsonl.gz \\
        --out out/en --base-url https://github.com/OWNER/dictz/releases/download/TAG/

Run by ``.github/workflows/dictz-data.yml``. Standard library only (``orjson``
is used when installed, for speed).
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import html
import json
import struct
import sys
import time
import zipfile
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from dictz.center import langs  # noqa: E402
from dictz.parsers.dictdata import write_dictzip  # noqa: E402

try:
    import orjson

    loads = orjson.loads
except ImportError:  # pragma: no cover
    loads = json.loads

LICENSE = "CC-BY-SA-4.0"
MAX_SENSES = 12
MAX_IPA = 3
MAX_SOUNDS = 2
MAX_EXAMPLE = 220
MAX_ETYMOLOGY = 320
SKIP_CODES = {"mul"}  # Translingual: symbols, taxa

# Wiktionary editions on kaikki.org and their language codes
EDITION_LANG = {"simple": "en"}


def esc(s: str) -> str:
    return html.escape(s, quote=False)


def sound_url(snd: dict) -> str:
    """The address dictz plays: mp3 first (every phone plays it), else ogg."""
    for k in ("mp3_url", "ogg_url"):
        u = snd.get(k) or ""
        if u.startswith("https://"):
            return u
    return ""


def article(e: dict) -> str:
    """One wiktextract entry (a word as one part of speech) as HTML."""
    pos = e.get("pos_title") or e.get("pos") or ""
    head = [f'<span class="pos" style="color:#8a6d3b;font-style:italic">{esc(pos)}</span>'] if pos else []
    ipas, seen = [], set()
    sounds = e.get("sounds") or []
    for s in sounds:
        ipa = (s.get("ipa") or "").strip()
        if ipa and ipa not in seen and len(ipas) < MAX_IPA:
            seen.add(ipa)
            tags = ", ".join(t for t in (s.get("tags") or s.get("raw_tags") or [])[:2])
            label = f'<span style="color:gray;font-size:smaller">{esc(tags)}</span> ' if tags else ""
            ipas.append(f'{label}<span class="ipa">{esc(ipa)}</span>')
    head += ipas
    urls = []
    for s in sounds:
        u = sound_url(s)
        if u and u not in urls and len(urls) < MAX_SOUNDS:
            urls.append(u)
    for u in urls:
        head.append(f'<a href="sound://{html.escape(u, quote=True)}">🔊</a>')
    out = [f"<div>{' '.join(head)}</div>"] if head else []
    items = []
    for sense in (e.get("senses") or [])[:MAX_SENSES]:
        glosses = sense.get("glosses") or sense.get("raw_glosses") or []
        if not glosses:
            continue
        g = esc("; ".join(glosses[-1:]) if len(glosses) > 1 else glosses[0])
        for f in sense.get("form_of") or sense.get("alt_of") or []:
            w = (f.get("word") or "").strip()
            if w:
                link = f'<a href="bword://{html.escape(w, quote=True)}">{esc(w)}</a>'
                g = g.replace(esc(w), link, 1) if esc(w) in g else f"{g} → {link}"
        tags = [t for t in (sense.get("tags") or [])[:3] if t not in ("form-of", "alt-of")]
        if tags:
            g = f'<span style="color:gray;font-size:smaller">({esc(", ".join(tags))})</span> {g}'
        for ex in (sense.get("examples") or [])[:1]:
            t = (ex.get("text") or "").strip()
            if t:
                t = t if len(t) <= MAX_EXAMPLE else t[:MAX_EXAMPLE].rsplit(" ", 1)[0] + "…"
                tr = (ex.get("english") or ex.get("translation") or "").strip()
                g += f'<br><span style="color:#5a7a5a">{esc(t)}</span>'
                if tr:
                    g += f' <span style="color:gray">— {esc(tr[:MAX_EXAMPLE])}</span>'
        items.append(f"<li>{g}</li>")
    if not items:
        return ""
    out.append(f"<ol>{''.join(items)}</ol>")
    forms = []
    for f in e.get("forms") or []:
        w, tags = (f.get("form") or "").strip(), f.get("tags") or []
        if w and w != e.get("word") and not {"table-tags", "inflection-template", "romanization"} & set(tags):
            forms.append(f'{esc(w)} <span style="color:gray;font-size:smaller">{esc(" ".join(tags[:2]))}</span>')
        if len(forms) >= 8:
            break
    if forms:
        out.append(f"<div>{', '.join(forms)}</div>")
    ety = (e.get("etymology_text") or "").strip()
    if ety:
        ety = ety if len(ety) <= MAX_ETYMOLOGY else ety[:MAX_ETYMOLOGY].rsplit(" ", 1)[0] + "…"
        out.append(f'<div style="color:gray;font-size:smaller">{esc(ety)}</div>')
    return "".join(out)


def open_input(src: str):
    """A path or an https address; ``.gz`` is decompressed while read."""
    if src.startswith(("https://", "http://")):
        import urllib.request

        req = urllib.request.Request(src, headers={"User-Agent": "dictz-data builder (+https://github.com/bayramkotan/dictz)"})
        raw = urllib.request.urlopen(req, timeout=120)  # noqa: S310
    else:
        raw = open(src, "rb")  # noqa: SIM115
    return gzip.open(raw, "rb") if src.endswith(".gz") else raw


class Spool:
    """Articles per language, written to one temporary file each."""

    def __init__(self, folder: Path):
        self.folder = folder
        folder.mkdir(parents=True, exist_ok=True)
        self.buf: dict[str, list[bytes]] = {}
        self.size: dict[str, int] = {}
        self.words: dict[str, set] = {}
        self.ipa: dict[str, int] = {}
        self.audio: dict[str, int] = {}
        self.names: dict[str, str] = {}

    def add(self, code: str, word: str, body: str, has_ipa: bool, has_audio: bool) -> None:
        line = (word.replace("\t", " ").replace("\n", " ") + "\t" + body.replace("\n", " ") + "\n").encode()
        b = self.buf.setdefault(code, [])
        b.append(line)
        self.size[code] = self.size.get(code, 0) + len(line)
        self.words.setdefault(code, set()).add(word)
        self.ipa[code] = self.ipa.get(code, 0) + has_ipa
        self.audio[code] = self.audio.get(code, 0) + has_audio
        if self.size[code] > 1 << 20:
            self.flush(code)

    def flush(self, code: str) -> None:
        if self.buf.get(code):
            with open(self.folder / f"{code}.tsv", "ab") as f:
                f.writelines(self.buf[code])
            self.buf[code] = []
            self.size[code] = 0

    def flush_all(self) -> None:
        for c in list(self.buf):
            self.flush(c)


def stardict_key(w: bytes) -> tuple:
    return (w.lower(), w)


def write_stardict(folder: Path, base: str, bookname: str, description: str,
                   arts: dict[str, list[str]]) -> int:
    """``base.ifo/.idx/.dict.dz`` in ``folder``; returns the word count."""
    words = sorted(arts, key=lambda w: stardict_key(w.encode()))
    body = bytearray()
    idx = bytearray()
    for w in words:
        a = "<hr>".join(arts[w]).encode()
        idx += w.encode() + b"\x00" + struct.pack(">II", len(body), len(a))
        body += a
    folder.mkdir(parents=True, exist_ok=True)
    (folder / f"{base}.idx").write_bytes(idx)
    data = bytes(body)
    chunk = max(58315, -(-len(data) // 32000))
    try:
        if chunk > 64000:
            raise ValueError
        write_dictzip(data, folder / f"{base}.dict.dz", chunk_len=chunk)
    except ValueError:  # too big for one dictzip table: a plain .dict (still zipped for the download)
        (folder / f"{base}.dict").write_bytes(data)
    ifo = ["StarDict's dict ifo file", "version=3.0.0", f"bookname={bookname}", f"wordcount={len(words)}",
           f"idxfilesize={len(idx)}", "sametypesequence=h", "author=Wiktionary contributors",
           "website=https://kaikki.org/", f"description={description}",
           f"date={datetime.now(timezone.utc).strftime('%Y.%m.%d')}"]
    (folder / f"{base}.ifo").write_text("\n".join(ifo) + "\n", encoding="utf-8")
    return len(words)


def lang_name(code: str, fallback: str) -> str:
    return langs.name(code) or fallback or code


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--edition", required=True, help="kaikki.org edition: en, de, fr, tr, simple, …")
    ap.add_argument("--input", required=True, help="the edition's JSONL (.gz), a path or an https address")
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--base-url", required=True, help="where the zips will be downloaded from (ends with /)")
    ap.add_argument("--min-words", type=int, default=1000, help="smaller languages are left out")
    ap.add_argument("--limit", type=int, default=0, help="read only this many lines (tests)")
    a = ap.parse_args(argv)
    edition = a.edition
    target = EDITION_LANG.get(edition, edition)
    tmp = a.out / "spool"
    sp = Spool(tmp)
    t0, n = time.time(), 0
    with open_input(a.input) as f:
        for line in f:
            n += 1
            if a.limit and n > a.limit:
                break
            try:
                e = loads(line)
            except ValueError:
                continue
            code, word = (e.get("lang_code") or "").lower(), (e.get("word") or "").strip()
            if not code or not word or code in SKIP_CODES or "-" in code or len(code) > 3:
                continue
            body = article(e)
            if not body:
                continue
            sp.names.setdefault(code, e.get("lang") or "")
            sounds = e.get("sounds") or []
            sp.add(code, word, body, any(s.get("ipa") for s in sounds), any(sound_url(s) for s in sounds))
            if n % 500000 == 0:
                print(f"{n:,} lines, {len(sp.words)} languages, {time.time() - t0:.0f} s", flush=True)
    sp.flush_all()
    print(f"read {n:,} lines in {time.time() - t0:.0f} s", flush=True)
    a.out.mkdir(parents=True, exist_ok=True)
    rows = []
    tag = "" if edition == target else f" ({edition})"
    for code in sorted(sp.words, key=lambda c: -len(sp.words[c])):
        count = len(sp.words[code])
        p = tmp / f"{code}.tsv"
        if count < a.min_words or not p.exists():
            p.unlink(missing_ok=True)
            continue
        arts: dict[str, list[str]] = {}
        with open(p, encoding="utf-8") as f:
            for line in f:
                w, _, body = line.rstrip("\n").partition("\t")
                arts.setdefault(w, []).append(body)
        p.unlink()
        src_name = lang_name(code, sp.names.get(code, ""))
        dst_name = lang_name(target, target)
        simple = " Simple" if edition == "simple" else ""
        book = f"Wiktionary{simple} {src_name}–{dst_name}"
        base = f"wiktionary-{code}-{target}" + ("" if edition == target else f"-{edition}")
        extras = []
        if sp.ipa.get(code):
            extras.append("IPA")
        if sp.audio.get(code):
            extras.append("sounds")
        desc = (f"{src_name} words explained in {dst_name}, from the {dst_name}{simple} Wiktionary "
                f"(kaikki.org / wiktextract){', with ' + ' and '.join(extras) if extras else ''}. "
                "Licence: CC BY-SA 4.0 / GFDL, Wiktionary contributors.")
        d = a.out / "build" / base
        words = write_stardict(d, base, book, desc, arts)
        del arts
        zpath = a.out / f"{base}.zip"
        with zipfile.ZipFile(zpath, "w", zipfile.ZIP_DEFLATED) as z:
            for fp in sorted(d.iterdir()):
                z.write(fp, f"{base}/{fp.name}",
                        compress_type=zipfile.ZIP_STORED if fp.suffix == ".dz" else zipfile.ZIP_DEFLATED)
        for fp in d.iterdir():
            fp.unlink()
        d.rmdir()
        h = hashlib.sha256()
        with open(zpath, "rb") as f:
            for b in iter(lambda: f.read(1 << 20), b""):
                h.update(b)
        sample = ", ".join(sorted(sp.words[code], key=lambda w: (len(w), w))[:6])
        rows.append({
            "id": base,
            "name": book + tag,
            "description": desc,
            "source_lang": code,
            "target_lang": [target],
            "kind": "monolingual" if code == target else "bilingual",
            "format": "stardict",
            "headwords": words,
            "version": datetime.now(timezone.utc).strftime("%Y.%m"),
            "date": datetime.now(timezone.utc).strftime("%Y-%m-%d"),
            "license": LICENSE,
            "license_url": "https://creativecommons.org/licenses/by-sa/4.0/",
            "author": "Wiktionary contributors",
            "homepage": "https://kaikki.org/",
            "tags": ["wiktionary", *(["ipa"] if sp.ipa.get(code) else []),
                     *(["audio"] if sp.audio.get(code) else [])],
            "sample": sample,
            "files": [{"url": a.base_url + zpath.name, "size": zpath.stat().st_size,
                       "sha256": h.hexdigest(), "archive": "zip"}],
        })
        print(f"{base}: {words:,} words, {zpath.stat().st_size / 1e6:.1f} MB", flush=True)
    for p in tmp.glob("*.tsv"):
        p.unlink()
    (a.out / f"catalog-{edition}.json").write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"{len(rows)} dictionaries", flush=True)
    return 0


def merge(parts: list[Path], out: Path) -> int:
    """``catalog.json`` of every ``catalog-<edition>.json``: biggest first."""
    rows = []
    for p in parts:
        rows += json.loads(p.read_text(encoding="utf-8"))
    rows.sort(key=lambda r: (r["source_lang"] != r["target_lang"][0], -r["headwords"]))
    cat = {"catalog": {"schema": 1, "name": "dictz-data: Wiktionary",
                       "updated": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                       "license": LICENSE, "include": []},
           "dictionaries": rows}
    out.write_text(json.dumps(cat, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"{out}: {len(rows)} dictionaries")
    return 0


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "merge":
        sys.exit(merge([Path(p) for p in sys.argv[3:]], Path(sys.argv[2])))
    sys.exit(main())
