"""Extra sources (0.3.6) — GoldenDict's *Sources* tabs: sound folders,
Wikipedia / MediaWiki, websites, DICT servers, programs, Lingua Libre and
Forvo. (Morphology and transliteration are ``core/morph.py`` and
``core/translit.py``.)

Every source gives articles like a dictionary does; their "dictionary" is
the source's name. Sound folders are local and answer at once; the others
(network, programs) are asked in the background and their articles are added
to the page when they arrive.

The pure parts — the settings lines, the addresses, reading the answers —
are the same as ``dictz-rs/src/sources.rs`` (``extra_sources_golden.json``).
"""
from __future__ import annotations

import html
import json
import re
import zipfile
import zlib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from urllib.parse import quote, unquote

from ..center.net import is_host
from ..core.media import media_kind

WORD = "%GDWORD%"
SOUND_EXTS = (".mp3", ".ogg", ".oga", ".opus", ".wav", ".flac", ".m4a", ".aac", ".spx")


@dataclass(frozen=True)
class Source:
    kind: str  # wiki | website | dict | program | lingualibre | forvo
    name: str  # the "dictionary" name its articles get
    target: str  # address / command / language
    extra: str = ""  # DICT database, Forvo key


def _name_and_value(line: str) -> tuple[str, str]:
    """``"Name | value"`` → (name, value); ``"value"`` → ("", value)."""
    if " | " in line:
        a, b = line.split(" | ", 1)
        return a.strip(), b.strip()
    if "|" in line and "://" not in line.split("|", 1)[0]:
        a, b = line.split("|", 1)
        return a.strip(), b.strip()
    return "", line.strip()


def _lines(values) -> list[str]:
    return [str(v).strip() for v in values if str(v).strip() and not str(v).strip().startswith("#")]


def wiki_base(entry: str) -> tuple[str, str]:
    """``"en"`` → ("Wikipedia (en)", "https://en.wikipedia.org/w");
    ``"https://tr.wiktionary.org/w"`` → ("tr.wiktionary.org", that)."""
    name, v = _name_and_value(entry)
    if re.fullmatch(r"[a-z]{2,3}(?:-[a-z]+)?", v):
        return name or f"Wikipedia ({v})", f"https://{v}.wikipedia.org/w"
    v = v.rstrip("/")
    if v.endswith("/api.php"):
        v = v[: -len("/api.php")]
    if not v.startswith(("http://", "https://")):
        v = "https://" + v
    host = v.split("://", 1)[1].split("/", 1)[0]
    if "/" not in v.split("://", 1)[1]:
        v += "/w"
    return name or host, v


def dict_server(entry: str) -> tuple[str, str, int, str]:
    """``"dict://dict.org/wn"`` → (name, host, port, database ``*`` = all)."""
    name, v = _name_and_value(entry)
    v = re.sub(r"^dict://", "", v)
    hostport, _, db = v.partition("/")
    host, _, port = hostport.partition(":")
    p = int(port) if port.isdigit() else 2628
    return name or host, host, p, (db.strip() or "*")


def configured(prefs) -> list[Source]:
    """The network / program sources from the settings, in this order:
    Wikipedia, DICT servers, Lingua Libre, Forvo, programs, websites."""
    out: list[Source] = []
    for e in _lines(prefs["sources.wikipedia"]):
        name, base = wiki_base(e)
        out.append(Source("wiki", name, base))
    for e in _lines(prefs["sources.dict_servers"]):
        name, host, port, db = dict_server(e)
        if host:
            out.append(Source("dict", name, f"{host}:{port}", db))
    for e in _lines(prefs["sources.lingualibre"]):
        lang = e.lower()
        out.append(Source("lingualibre", f"Lingua Libre ({lang})", lang))
    key = str(prefs["sources.forvo_key"]).strip()
    if key:
        for e in _lines(prefs["sources.forvo_langs"]):
            out.append(Source("forvo", f"Forvo ({e.lower()})", e.lower(), key))
    for e in _lines(prefs["sources.programs"]):
        name, cmd = _name_and_value(e)
        if cmd:
            out.append(Source("program", name or split_command(cmd)[0], cmd))
    for e in _lines(prefs["sources.websites"]):
        name, url = _name_and_value(e)
        if url:
            out.append(Source("website", name or url.split("://", 1)[-1].split("/", 1)[0], url))
    return out


def with_wikis(lines, langs: list[str]) -> list[str]:
    """``sources.wikipedia`` with Wikipedia and Wiktionary of these languages (0.4.5)."""
    out = [str(x) for x in lines]
    for lang in map(str.lower, langs):
        out += [x for x in (lang, f"Wiktionary ({lang}) | https://{lang}.wiktionary.org/w") if x not in out]
    return out


# ------------------------------------------------------------------ addresses

def mediawiki_url(base: str, word: str) -> str:
    q = quote(word, safe="")
    if is_host(base, "wikipedia.org"):
        return (f"{base}/api.php?action=query&prop=extracts&exintro=1&redirects=1&format=json"
                f"&formatversion=2&titles={q}")
    return (f"{base}/api.php?action=parse&page={q}&prop=text&redirects=1&format=json&formatversion=2"
            "&disableeditsection=1&disablelimitreport=1")


def website_url(template: str, word: str) -> str:
    return template.replace(WORD, quote(word, safe="")) if WORD in template else template + quote(word, safe="")


def lingualibre_url(lang: str, word: str) -> str:
    esc = re.sub(r"([\\/.()\[\]{}*+?|^$])", r"\\\1", word)
    query = f'"{word}" intitle:/LL-Q[0-9]+ \\({lang}\\)-[^-]+-{esc}\\.wav/i'
    return ("https://commons.wikimedia.org/w/api.php?action=query&format=json&list=search&srnamespace=6"
            f"&srlimit=20&srsearch={quote(query, safe='')}")


def forvo_url(key: str, lang: str, word: str) -> str:
    return (f"https://apifree.forvo.com/key/{quote(key, safe='')}/format/json/action/word-pronunciations"
            f"/word/{quote(word, safe='')}/language/{quote(lang, safe='')}")


# ------------------------------------------------------------------ answers

_DROP = re.compile(r"<script\b.*?</script\b[^>]*>|<style\b.*?</style\b[^>]*>|<!--.*?--!?>|<span class=\"mw-editsection\".*?</span>",
                   re.S | re.I)


def parse_mediawiki(text: str, base: str) -> str:
    """The article HTML from a MediaWiki answer ("" = no such page). Links to
    other pages become dictz look-ups, ``//`` addresses ``https:``."""
    try:
        data = json.loads(text)
    except ValueError:
        return ""
    if not isinstance(data, dict):
        return ""
    body = ""
    if isinstance(data.get("query"), dict):
        pages = data["query"].get("pages") or []
        if pages and isinstance(pages, list) and not pages[0].get("missing"):
            body = pages[0].get("extract") or ""
    elif isinstance(data.get("parse"), dict):
        body = data["parse"].get("text") or ""
        if isinstance(body, dict):
            body = body.get("*", "")
    body = _DROP.sub("", body).strip()
    if not body:
        return ""
    origin = "/".join(base.split("/")[:3])  # https://host

    def link(m: re.Match) -> str:
        page = unquote(m.group(2)).replace("_", " ").split("#", 1)[0]
        return f'{m.group(1)}"bword:{html.escape(page)}"'

    body = re.sub(r'(href=)"/wiki/([^"#:]+(?:#[^"]*)?)"', link, body)
    body = re.sub(r'(href=)"/', lambda m: f'{m.group(1)}"{origin}/', body)
    body = re.sub(r'((?:src|href)=)"//', r'\1"https://', body)
    return body


def parse_lingualibre(text: str, lang: str, word: str) -> list[str]:
    """Commons addresses of the Lingua Libre recordings of ``word``."""
    try:
        hits = json.loads(text).get("query", {}).get("search", [])
    except (ValueError, AttributeError):
        return []
    want_end = f"-{word.lower()}.wav"
    out = []
    for h in hits:
        title = str(h.get("title", ""))
        bare = title.split(":", 1)[1] if title.startswith("File:") else title
        low = bare.lower()
        if low.startswith("ll-q") and f"({lang})-" in low and low.endswith(want_end):
            out.append("https://commons.wikimedia.org/wiki/Special:FilePath/" + quote(bare.replace(" ", "_")))
    return list(dict.fromkeys(out))


def parse_forvo(text: str) -> list[tuple[str, str]]:
    """(address, who) of each Forvo pronunciation; the address gets
    ``#.mp3`` so dictz knows it is a sound."""
    try:
        items = json.loads(text).get("items", [])
    except (ValueError, AttributeError):
        return []
    out = []
    for it in items if isinstance(items, list) else []:
        url = str(it.get("pathmp3") or it.get("pathogg") or "")
        if url.startswith("http"):
            who = " ".join(x for x in (str(it.get("username") or ""), f"({it['country']})" if it.get("country")
                                       else "") if x)
            url = url.replace("http://", "https://", 1)
            out.append((url if media_kind(url) == "audio" else url + "#.mp3", who))
    return out


def parse_dict_response(text: str) -> list[tuple[str, str]]:
    """(database description, definition) from a DICT server's answer to
    ``DEFINE`` (RFC 2229): each ``151`` block up to its lone ``.``."""
    out: list[tuple[str, str]] = []
    lines = text.replace("\r\n", "\n").split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("151 "):
            m = re.match(r'151 "(?:[^"]*)" (\S+) "?([^"]*)"?', line)
            db = (m.group(2).strip() or m.group(1)) if m else line[4:]
            body: list[str] = []
            i += 1
            while i < len(lines) and lines[i] != ".":
                body.append(lines[i][1:] if lines[i].startswith("..") else lines[i])
                i += 1
            out.append((db, "\n".join(body).strip("\n")))
        i += 1
    return out


def sound_article(urls: list[tuple[str, str]]) -> str:
    """Speaker links (``sound://…``) for the article of a pronunciation source."""
    parts = []
    for url, label in urls:
        parts.append(f'<p><a href="sound://{html.escape(url)}">🔊</a> {html.escape(label)}</p>')
    return "".join(parts)


def website_article(name: str, url: str, word: str) -> str:
    return (f'<p><a href="{html.escape(url)}">{html.escape(name)}: {html.escape(word)}</a></p>'
            f'<p class="dz-ex">{html.escape(url)}</p>')


def split_command(cmd: str) -> list[str]:
    """A command line into arguments: spaces separate, "…" and '…' group,
    a backslash keeps the next letter (Windows paths' ``\\`` are kept when
    not before a quote or space)."""
    out: list[str] = []
    cur: list[str] = []
    q = ""
    have = False
    i = 0
    while i < len(cmd):
        c = cmd[i]
        if q:
            if c == q:
                q = ""
            elif c == "\\" and q == '"' and i + 1 < len(cmd) and cmd[i + 1] in '"\\':
                i += 1
                cur.append(cmd[i])
            else:
                cur.append(c)
        elif c in "\"'":
            q = c
            have = True
        elif c == "\\" and i + 1 < len(cmd) and cmd[i + 1] in "\"' ":
            i += 1
            cur.append(cmd[i])
        elif c.isspace():
            if cur or have:
                out.append("".join(cur))
            cur, have = [], False
        else:
            cur.append(c)
        i += 1
    if cur or have:
        out.append("".join(cur))
    return out


def program_args(cmd: str, word: str) -> list[str]:
    """The program's arguments with %GDWORD% replaced; the word is added at
    the end when the command does not say where it goes."""
    args = split_command(cmd)
    if not any(WORD in a for a in args):
        return args + [word]
    return [a.replace(WORD, word) for a in args]


def program_article(output: str) -> str:
    output = output.strip()
    if not output:
        return ""
    return output


# ------------------------------------------------------------------ sound folders

class SoundFolders:
    """Sound files named after words (``house.mp3``), like GoldenDict's
    *Sound Dirs*. ``read(name)`` gives the bytes of a file found by
    :meth:`lookup` (the window plays them like a dictionary's sounds)."""

    NAME = "Ses klasörleri"

    def __init__(self, folders: list[str]) -> None:
        # a file, or (zip, name in it): packs may stay zipped (0.4.4)
        self.files: dict[str, list[Path | tuple[Path, str]]] = {}
        for folder in folders:
            root = Path(str(folder)).expanduser()
            if root.is_file():
                self._add_zip(root)
                continue
            if not root.is_dir():
                continue
            for p in sorted(root.rglob("*")):
                if p.suffix.lower() in SOUND_EXTS and p.is_file():
                    self.files.setdefault(p.stem.lower(), []).append(p)
                elif p.suffix.lower() == ".zip" and p.is_file():
                    self._add_zip(p)
        self._by_key: dict[str, Path | tuple[Path, str]] = {}

    def _add_zip(self, path: Path) -> None:
        try:
            with zipfile.ZipFile(path) as z:
                names = sorted(z.namelist())
        except (OSError, zipfile.BadZipFile, ValueError):
            return
        for n in names:
            inner = PurePosixPath(n)
            if inner.suffix.lower() in SOUND_EXTS and not n.endswith("/"):
                self.files.setdefault(inner.stem.lower(), []).append((path, n))

    def __len__(self) -> int:
        return sum(len(v) for v in self.files.values())

    def lookup(self, word: str) -> str:
        """The article for ``word`` ("" = no file)."""
        hits = self.files.get(word.strip().lower(), [])
        links = []
        for p in hits:
            name = PurePosixPath(p[1]).name if isinstance(p, tuple) else p.name
            key = f"{len(self._by_key)}{PurePosixPath(name).suffix.lower()}"
            for k, v in self._by_key.items():
                if v == p:
                    key = k
                    break
            self._by_key[key] = p
            links.append((key, f"{p[0].stem if isinstance(p, tuple) else p.parent.name}/{name}"))
        return sound_article(links)

    def read(self, name: str) -> bytes | None:
        p = self._by_key.get(name)
        try:
            if isinstance(p, tuple):
                with zipfile.ZipFile(p[0]) as z:
                    return z.read(p[1]) if z.getinfo(p[1]).file_size <= 64 << 20 else None
            return p.read_bytes() if p else None
        except (OSError, KeyError, ValueError, RuntimeError, EOFError, zipfile.BadZipFile, zlib.error):
            return None  # moved, damaged or locked: no sound


class RemoteSounds:
    """The media resolver of an online source: ``https`` sounds only."""

    def read(self, name: str) -> bytes | None:
        from ..core.media import remote_sound

        return remote_sound(name)


# ------------------------------------------------------------------ fetching

def _get(url: str, timeout: float) -> str:
    import urllib.request

    from ..center.net import USER_AGENT

    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:  # noqa: S310 — addresses built above
        return r.read(8 << 20).decode("utf-8", "replace")


def dict_define(host: str, port: int, db: str, word: str, timeout: float) -> str:
    import socket

    with socket.create_connection((host, port), timeout=timeout) as s:
        s.settimeout(timeout)
        w = word.replace('"', "").replace("\\", "")
        s.sendall(f'CLIENT dictz\r\nDEFINE {db} "{w}"\r\nQUIT\r\n'.encode())
        chunks = []
        while True:
            b = s.recv(65536)
            if not b:
                break
            chunks.append(b)
            if sum(len(c) for c in chunks) > (4 << 20):
                break
    return b"".join(chunks).decode("utf-8", "replace")


def run_program(cmd: str, word: str, timeout: float) -> str:
    import subprocess

    args = program_args(cmd, word)
    try:
        r = subprocess.run(args, capture_output=True, timeout=timeout, check=False)  # noqa: S603 — the user's own command
    except (OSError, subprocess.SubprocessError):
        return ""
    return r.stdout.decode("utf-8", "replace")


def fetch(src: Source, word: str, timeout: float = 8.0) -> list[tuple[str, str, str]]:
    """``[(dictionary name, headword, article)]`` from one source; ``[]`` when
    it has nothing (or cannot be reached)."""
    try:
        if src.kind == "wiki":
            body = parse_mediawiki(_get(mediawiki_url(src.target, word), timeout), src.target)
            return [(src.name, word, body)] if body else []
        if src.kind == "website":
            return [(src.name, word, website_article(src.name, website_url(src.target, word), word))]
        if src.kind == "lingualibre":
            urls = parse_lingualibre(_get(lingualibre_url(src.target, word), timeout), src.target, word)
            labels = [(u, unquote(u.rsplit("/", 1)[-1]).replace("_", " ")) for u in urls]
            return [(src.name, word, sound_article(labels))] if urls else []
        if src.kind == "forvo":
            items = parse_forvo(_get(forvo_url(src.extra, src.target, word), timeout))
            return [(src.name, word, sound_article(items))] if items else []
        if src.kind == "dict":
            host, _, port = src.target.rpartition(":")
            defs = parse_dict_response(dict_define(host, int(port), src.extra, word, timeout))
            return [(f"{src.name}: {db}", word, text) for db, text in defs if text.strip()]
        if src.kind == "program":
            body = program_article(run_program(src.target, word, timeout))
            return [(src.name, word, body)] if body else []
    except (OSError, ValueError):
        return []
    return []
