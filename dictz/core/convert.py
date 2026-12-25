"""Convert, merge, filter, turn around and make dictionaries (0.4.3).

Same rules and byte-identical files as the Rust edition
(``dictz-rs/src/convert.rs``; ``tests/data/parity/convert`` checks it).

A :class:`Book` is a dictionary in memory. It comes from any dictionary dictz
reads, or from a plain word list — ``.tsv`` / ``.txt`` (word TAB meaning),
``.csv`` (word, meaning) or ``.json`` — so a word list becomes a real
dictionary: ``dct convert words.tsv words.ifo``.

Word lists: several headwords for one meaning are written ``color|colour``;
a line ``## name = My dictionary`` (also author, description, from, to) gives
the details; other ``#`` lines are skipped. In ``.tsv`` ``\\n``, ``\\t`` and
``\\\\`` stand for a new line, a tab and a backslash.
"""
from __future__ import annotations

import json
import re
import struct
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from .htmltext import decode_entities, looks_like_html, to_text

LIST_EXTENSIONS = (".tsv", ".txt", ".csv", ".json")
FORMATS = ("stardict", "dsl", "tsv", "csv", "json", "html", "txt")
_BY_EXT = {"ifo": "stardict", "dsl": "dsl", "tsv": "tsv", "csv": "csv", "json": "json",
           "html": "html", "htm": "html", "txt": "txt"}
_EXT = {"stardict": ".ifo"}
_HEAD_KEYS = ("name", "author", "description", "from", "to")


@dataclass
class Book:
    name: str = ""
    author: str = ""
    description: str = ""
    source: str = ""
    target: str = ""
    entries: list[tuple[str, str]] = field(default_factory=list)
    synonyms: list[tuple[str, str]] = field(default_factory=list)  # (synonym, headword)
    media: list[Callable[[str], bytes | None]] = field(default_factory=list)


def format_for(path: Path | str) -> str | None:
    name = str(path).lower()
    return _BY_EXT.get(name.rsplit(".", 1)[-1]) if "." in name else None


def is_word_list(path: Path | str) -> bool:
    return str(path).lower().endswith(LIST_EXTENSIONS)


# ------------------------------------------------------------------ reading

def from_dictionary(d, media: Callable[[str], bytes | None] | None = None) -> Book:
    m = d.metadata
    return Book(m.name, m.author, m.description, m.source_language, m.target_language,
                [(e.headword, e.definition) for e in d.iter_entries()], list(d.synonyms()),
                [media] if media is not None else [])


def _unescape_tsv(s: str) -> str:
    out: list[str] = []
    i = 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s) and s[i + 1] in "nt\\":
            out.append({"n": "\n", "t": "\t", "\\": "\\"}[s[i + 1]])
            i += 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def _escape_tsv(s: str) -> str:
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\r", "").replace("\n", "\\n")


def _set_head(book: Book, key: str, value: str) -> None:
    attr = {"from": "source", "to": "target"}.get(key, key)
    setattr(book, attr, value)


def _add(book: Book, heads: str, meaning: str) -> None:
    words = [w.strip() for w in heads.split("|") if w.strip()]
    if words and meaning.strip():
        book.entries.append((words[0], meaning.strip()))
        book.synonyms += [(w, words[0]) for w in words[1:]]


def read_list(text: str, ext: str, name: str) -> Book:
    """A word list (``ext`` without the dot)."""
    from ..storage.exchange import _csv_rows

    text = text.lstrip("\ufeff")
    book = Book(name=name)
    if ext == "json":
        data = json.loads(text)
        items = data
        if isinstance(data, dict):
            if isinstance(data.get("entries"), list):
                for k in _HEAD_KEYS:
                    if isinstance(data.get(k), str) and data[k]:
                        _set_head(book, k, data[k])
                items = data["entries"]
            else:
                items = [{"headword": k, "definition": v} for k, v in data.items()]
        for it in items if isinstance(items, list) else []:
            if isinstance(it, (list, tuple)) and len(it) > 1:
                w, d, syn = it[0], it[1], []
            elif isinstance(it, dict):
                w = it.get("headword", it.get("word"))
                d = it.get("definition", it.get("meaning"))
                syn = it.get("synonyms") or []
            else:
                continue
            if isinstance(w, str) and isinstance(d, str) and w.strip() and d.strip():
                book.entries.append((w.strip(), d.strip()))
                book.synonyms += [(s.strip(), w.strip()) for s in syn if isinstance(s, str) and s.strip()]
        return _tidy(book)
    body: list[str] = []
    for line in text.replace("\r\n", "\n").split("\n"):
        if line.startswith("##") and "=" in line:
            key, _, value = line[2:].partition("=")
            if key.strip().lower() in _HEAD_KEYS:
                _set_head(book, key.strip().lower(), value.strip())
                continue
        if not line.startswith("#"):
            body.append(line)
    if ext == "csv":
        rows = _csv_rows("\n".join(body), ",")
        if rows and rows[0][0].strip().lower() in ("word", "headword", "kelime"):
            rows = rows[1:]
        for r in rows:
            if len(r) > 1:
                _add(book, r[0], r[1])
    else:
        for line in body:
            head, tab, meaning = line.partition("\t")
            if tab:
                _add(book, _unescape_tsv(head), _unescape_tsv(meaning))
    return _tidy(book)


def as_html(definition: str) -> str:
    if looks_like_html(definition):
        return definition
    s = definition.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    return s.replace("\n", "<br>")


def _tidy(book: Book) -> Book:
    """One article per headword (the same headword again: a line between),
    no synonym that is a headword, no broken or double synonym."""
    seen: dict[str, int] = {}
    out: list[list[str]] = []
    for w, d in book.entries:
        if w in seen:
            old = out[seen[w]]
            if d != old[1]:
                old[1] = as_html(old[1]) + "<hr>" + as_html(d)
        else:
            seen[w] = len(out)
            out.append([w, d])
    book.entries = [(w, d) for w, d in out]
    pairs = dict.fromkeys((s, w) for s, w in book.synonyms if s not in seen and w in seen)
    book.synonyms = list(pairs)
    return book


# ------------------------------------------------------------------ changes

def merge(books: list[Book], name: str = "") -> Book:
    """One dictionary out of several. With more than one, every article says
    which dictionary it came from."""
    out = Book(name=name or " + ".join(b.name for b in books))
    for a in ("author", "source", "target"):
        values = list(dict.fromkeys(getattr(b, a) for b in books if getattr(b, a)))
        setattr(out, a, values[0] if len(values) == 1 else (", ".join(values) if a == "author" else ""))
    if len(books) == 1:
        out.description = books[0].description
    for b in books:
        label = as_html(b.name.replace("<", "(").replace(">", ")"))
        for w, d in b.entries:
            out.entries.append((w, d if len(books) == 1 else f'<p><small>{label}</small></p>{as_html(d)}'))
        out.synonyms += b.synonyms
        out.media += b.media
    return _tidy(out)


def keep(book: Book, match: str = "", words: set[str] | None = None, without: set[str] | None = None) -> Book:
    """Only the headwords that match a regular expression / are (not) in a list
    (compared in lower case)."""
    rx = re.compile(match, re.IGNORECASE) if match else None

    def ok(w: str) -> bool:
        low = w.lower()
        return ((rx is None or rx.search(w) is not None) and (words is None or low in words)
                and (without is None or low not in without))

    book.entries = [(w, d) for w, d in book.entries if ok(w)]
    return _tidy(book)


_NUMBER = re.compile(r"^(?:\d{1,2}|[a-zA-Z]|[IVX]{1,4})[.)]\s*")
_BRACKETS = re.compile(r"\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}|/[^/\s][^/]*/")
_TAIL = re.compile(r"(?:\s+[^\W\d_]{1,4}\.)+$")
_LABEL = re.compile(r"^(?:[^\W\d_]{1,5}\.\s*)+", re.UNICODE)


def meanings(definition: str) -> list[str]:
    """The short meanings of an article (at most three words each): what a
    turned-around dictionary gets as headwords."""
    out: list[str] = []
    for line in to_text(definition).split("\n"):
        s = _BRACKETS.sub(" ", line).strip().lstrip("•-–—▶♪ ").strip()
        s = _LABEL.sub("", _NUMBER.sub("", s)).strip()
        for part in re.split(r"[,;:]", s):
            p = _TAIL.sub("", " ".join(_NUMBER.sub("", part.strip()).split())).strip(" .!?\"'«»“”")
            if p and len(p.split()) <= 3 and len(p) <= 40 and any(c.isalpha() for c in p) and p not in out:
                out.append(p)
    return out


def reverse(book: Book, name: str = "") -> Book:
    """Meaning → headword(s). A machine-made list: good for bilingual word
    lists, rough for long articles."""
    back: dict[str, list[str]] = {}
    for w, d in book.entries:
        for m in meanings(d):
            if m != w:
                hits = back.setdefault(m, [])
                if w not in hits:
                    hits.append(w)
    entries = [(m, "<br>".join(f'<a href="bword://{_attr(w)}">{as_html(w)}</a>' for w in ws))
               for m, ws in back.items()]
    return Book(name or f"{book.name} (reversed)", book.author, book.description, book.target, book.source, entries)


# ------------------------------------------------------------------ writing

def _attr(s: str) -> str:
    return s.replace("&", "&amp;").replace('"', "&quot;").replace("<", "&lt;").replace(">", "&gt;")


def _sort_key(word: str) -> tuple[bytes, bytes]:
    """StarDict's order: ASCII letters without case, then the bytes."""
    b = word.encode("utf-8")
    return b.lower(), b  # bytes.lower changes ASCII only


def _one_line(s: str) -> str:
    return " ".join(s.split())


def stardict_files(book: Book) -> dict[str, bytes]:
    """Suffix → content of the ``.ifo`` / ``.idx`` / ``.dict`` / ``.syn`` files."""
    entries = sorted(((w, d) for w, d in book.entries if 0 < len(w.encode()) < 256), key=lambda e: _sort_key(e[0]))
    number = {w: i for i, (w, _d) in enumerate(entries)}
    idx, data = bytearray(), bytearray()
    for w, d in entries:
        body = as_html(d).encode("utf-8")
        idx += w.encode("utf-8") + b"\0" + struct.pack(">II", len(data), len(body))
        data += body
    if len(data) > 0xFFFFFFFF:
        raise ValueError("a StarDict file holds at most 4 GB")
    syn = bytearray()
    pairs = sorted(((s, w) for s, w in book.synonyms if w in number and 0 < len(s.encode()) < 256),
                   key=lambda p: (_sort_key(p[0]), number[p[1]]))
    for s, w in pairs:
        syn += s.encode("utf-8") + b"\0" + struct.pack(">I", number[w])
    ifo = ["StarDict's dict ifo file", "version=2.4.2", f"wordcount={len(entries)}"]
    if pairs:
        ifo.append(f"synwordcount={len(pairs)}")
    ifo += [f"idxfilesize={len(idx)}", f"bookname={_one_line(book.name) or 'dictz'}"]
    if book.author.strip():
        ifo.append(f"author={_one_line(book.author)}")
    if book.description.strip():
        ifo.append(f"description={_one_line(book.description)}")
    ifo.append("sametypesequence=h")
    out = {".ifo": ("\n".join(ifo) + "\n").encode(), ".idx": bytes(idx), ".dict": bytes(data)}
    if pairs:
        out[".syn"] = bytes(syn)
    return out


_DSL_ESC = re.compile(r"([\\\[\]{}()~@#^<>])")


def _dsl_escape(s: str) -> str:
    return _DSL_ESC.sub(r"\\\1", s)


_HREF = re.compile(r'href\s*=\s*"([^"]*)"|href\s*=\s*\'([^\']*)\'', re.IGNORECASE)
_SRC = re.compile(r'(?:src|data)\s*=\s*"([^"]*)"|(?:src|data)\s*=\s*\'([^\']*)\'', re.IGNORECASE)
_COLOR = re.compile(r'color\s*[=:]\s*["\']?\s*([a-zA-Z]+)', re.IGNORECASE)
_PAD = re.compile(r"(?:padding|margin)-left\s*:\s*(\d+)(?:\.\d+)?em", re.IGNORECASE)
_DSL_TAGS = {"b": "b", "strong": "b", "i": "i", "em": "i", "u": "u", "ins": "u", "sub": "sub", "sup": "sup",
             "s": "", "small": ""}
_BLOCKS = {"p", "div", "li", "ul", "ol", "tr", "table", "blockquote", "h1", "h2", "h3", "h4", "h5", "h6", "dd", "dt",
           "dl", "br", "hr"}


def _group(m: re.Match | None) -> str:
    return decode_entities(next((g for g in m.groups() if g is not None), "")) if m else ""


def dsl_lines(definition: str) -> list[str]:
    """An article's lines in Lingvo DSL. A tag never runs over a line's end."""
    html = as_html(definition)
    lines: list[str] = []
    cur: list[str] = []
    stack: list[tuple[str, str, str]] = []  # (html tag, DSL opening, DSL closing)
    indent = [("", 1)]  # (open block tag, its depth)
    skip = ""

    def flush() -> None:
        text = "".join(cur)
        plain = re.sub(r"\[/?(?:b|i|u|sub|sup|c)[^\]]*\]", "", text).strip()
        if plain:
            closing = "".join(c for _t, _o, c in reversed(stack))
            lines.append(f"[m{min(indent[-1][1], 9)}]{' '.join(text.split())}{closing}[/m]")
        cur.clear()
        cur.extend(o for _t, o, _c in stack if o)

    i, n = 0, len(html)
    while i < n:
        lt = html.find("<", i)
        if lt != i:
            text = html[i:lt if lt >= 0 else n]
            if not skip:
                cur.append(_dsl_escape(re.sub(r"\s+", " ", decode_entities(text))))
            i = lt if lt >= 0 else n
            continue
        gt = html.find(">", i)
        if gt < 0:
            break
        raw = html[i + 1:gt]
        i = gt + 1
        closing = raw.startswith("/")
        m = re.match(r"/?([a-zA-Z][a-zA-Z0-9]*)", raw)
        if not m:
            continue
        tag = m.group(1).lower()
        if skip:
            if closing and tag == skip:
                skip = ""
            continue
        if tag in ("script", "style", "object", "audio"):
            if closing:
                continue
            src = _group(_SRC.search(raw))
            if src and tag in ("object", "audio"):
                cur.append(f"[s]{src}[/s]")
            if not raw.endswith("/"):
                skip = tag
            continue
        if tag in ("td", "th"):
            cur.append(" ")
            continue
        if tag == "img":
            src = _group(_SRC.search(raw))
            if src and not src.startswith("data:"):
                cur.append(f"[s]{src}[/s]")
            continue
        if tag in _BLOCKS:
            flush()
            if tag in ("br", "hr"):
                continue
            if closing:
                at = next((k for k in range(len(indent) - 1, 0, -1) if indent[k][0] == tag), None)
                if at is not None:
                    del indent[at:]
                continue
            if tag in ("li", "p") and indent[-1][0] == tag:  # one that was not closed
                indent.pop()
            pad = _PAD.search(raw)
            step = 1 if tag in ("li", "blockquote", "dd") else 0
            indent.append((tag, max(1, int(pad.group(1))) if pad else indent[-1][1] + step))
            continue
        if closing:
            at = next((k for k in range(len(stack) - 1, -1, -1) if stack[k][0] == tag), None)
            if at is not None:
                over = stack[at + 1:]
                cur.extend(c for _t, _o, c in reversed(stack[at:]))
                del stack[at:]
                cur.extend(o for _t, o, _c in over)
                stack.extend(over)
            continue
        if raw.endswith("/"):
            continue
        opening = close = ""
        if tag in _DSL_TAGS and _DSL_TAGS[tag]:
            opening, close = f"[{_DSL_TAGS[tag]}]", f"[/{_DSL_TAGS[tag]}]"
        elif tag == "a":
            href = _group(_HREF.search(raw))
            if href.startswith("sound://"):
                cur.append(f"[s]{href[8:]}[/s]")
                skip = "a"
                continue
            if href.startswith(("bword://", "entry://")):
                opening, close = "[ref]", "[/ref]"
            elif href.startswith(("http://", "https://")):
                opening, close = "[url]", "[/url]"
        elif tag in ("font", "span"):
            color = _COLOR.search(raw)
            if color:
                opening, close = f"[c {color.group(1).lower()}]", "[/c]"
        stack.append((tag, opening, close))
        cur.append(opening)
    for _t, _o, c in reversed(stack):
        cur.append(c)
    stack.clear()
    flush()
    return lines


_LINGVO = {"AR": "Arabic", "DE": "German", "EL": "Greek", "EN": "English", "ES": "Spanish", "FA": "Persian",
           "FR": "French", "IT": "Italian", "JA": "Japanese", "KO": "Korean", "LA": "Latin", "NL": "Dutch",
           "PL": "Polish", "PT": "Portuguese", "RU": "Russian", "TR": "Turkish", "UK": "Ukrainian", "ZH": "Chinese"}


def _lingvo(lang: str) -> str:
    return _LINGVO.get(lang.strip().upper(), lang.strip())


def dsl_text(book: Book) -> str:
    out = [f'#NAME "{_one_line(book.name)}"', f'#INDEX_LANGUAGE "{_lingvo(book.source)}"',
           f'#CONTENTS_LANGUAGE "{_lingvo(book.target)}"', ""]
    syn: dict[str, list[str]] = {}
    for s, w in book.synonyms:
        syn.setdefault(w, []).append(s)
    for w, d in book.entries:
        out += [_dsl_escape(x) for x in (w, *syn.get(w, []))]
        out += [f"\t{ln}" for ln in dsl_lines(d) or ["[m1]…[/m]"]]
    return "\r\n".join(out) + "\r\n"


def _heads(book: Book) -> list[tuple[str, str]]:
    """Entries with their synonyms: ``color|colour``."""
    syn: dict[str, list[str]] = {}
    for s, w in book.synonyms:
        syn.setdefault(w, []).append(s)
    return [("|".join([w, *syn.get(w, [])]), d) for w, d in book.entries]


def text_file(book: Book, fmt: str) -> str:
    from ..storage.exchange import _csv_cell

    info = [(k, _one_line(getattr(book, {"from": "source", "to": "target"}.get(k, k)))) for k in _HEAD_KEYS]
    if fmt == "json":
        syn: dict[str, list[str]] = {}
        for s, w in book.synonyms:
            syn.setdefault(w, []).append(s)
        data: dict = {k: v for k, v in info if v}
        data["entries"] = [{"headword": w, "definition": d, **({"synonyms": syn[w]} if w in syn else {})}
                           for w, d in book.entries]
        return json.dumps(data, ensure_ascii=False, indent=1) + "\n"
    if fmt == "tsv":
        head = "".join(f"## {k} = {v}\n" for k, v in info if v)
        return head + "".join(f"{_escape_tsv(w)}\t{_escape_tsv(d)}\n" for w, d in _heads(book))
    if fmt == "csv":
        return "word,definition\n" + "".join(f"{_csv_cell(w)},{_csv_cell(d)}\n" for w, d in _heads(book))
    if fmt == "txt":
        parts = []
        for w, d in _heads(book):
            parts.append(w.replace("|", ", ") + "\n")
            parts += [f"  {ln}\n" if ln else "\n" for ln in to_text(d).split("\n")]
            parts.append("\n")
        return "".join(parts)
    title = _attr(book.name)
    rows = "".join(f"<article><h2>{_attr(w.replace('|', ', '))}</h2>{as_html(d)}</article>\n" for w, d in _heads(book))
    return ('<!DOCTYPE html>\n<html><head><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width,initial-scale=1">'
            f"<title>{title}</title>\n<style>:root{{color-scheme:light dark}}body{{max-width:44em;margin:2em auto;"
            "padding:0 1em;font:17px/1.55 Georgia,serif}h2{font-size:1.15em;margin:1.6em 0 .2em}"
            f"img{{max-width:100%}}</style></head>\n<body><h1>{title}</h1>\n{rows}</body></html>\n")


_MEDIA = re.compile(r"""(?:\ssrc|\sdata)\s*=\s*(?:"([^"]*)"|'([^']*)')|sound://([^"'>]*)""", re.IGNORECASE)


def media_names(book: Book) -> list[str]:
    """Pictures and sounds the articles use, each once."""
    out: dict[str, None] = {}
    for _w, d in book.entries:
        if "<" in d:
            for m in _MEDIA.finditer(d):
                name = _group(m).strip()
                if name.startswith("sound://"):
                    name = name[8:]
                if name and not name.startswith(("data:", "http://", "https://")):
                    out[name] = None
    return list(out)


def _copy_media(book: Book, folder: Path) -> int:
    from .media import _safe_relative

    n = 0
    for name in media_names(book) if book.media else []:
        rel = _safe_relative(name)
        data = next((x for x in (read(name) for read in book.media) if x is not None), None)
        if rel is None or data is None:
            continue
        target = folder.joinpath(*rel.parts)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        n += 1
    return n


PICTURE_EXTS = ("png", "jpg", "jpeg", "gif", "webp", "bmp", "svg")
MEDIA_EXTS = (*PICTURE_EXTS, "mp3", "ogg", "wav", "flac", "m4a")


def take_media(path: Path | str, folder: Path) -> str:
    """Copy a picture or a sound next to one's own dictionary
    (``res/<name>``) and return what shows it in a meaning (0.4.4)."""
    path = Path(path)
    data = path.read_bytes()
    ext = path.suffix[1:].lower()
    stem = re.sub(r"[^\w-]+", "_", path.stem).strip("_") or "file"
    res = folder / "res"
    res.mkdir(parents=True, exist_ok=True)
    name, n = f"{stem}.{ext}", 1
    while (res / name).exists() and (res / name).read_bytes() != data:
        n += 1
        name = f"{stem}_{n}.{ext}"
    (res / name).write_bytes(data)
    return f'<img src="{name}">' if ext in PICTURE_EXTS else f'<a href="sound://{name}">🔊</a>'


def write(book: Book, target: Path | str, fmt: str, media: bool = True) -> tuple[Path, int]:
    """Write the dictionary; returns (the file, how many media files went along).
    ``target`` without a fitting ending gets it (``words`` → ``words.ifo``)."""
    target = Path(target)
    if format_for(target) != fmt:
        target = target.with_name(target.name + _EXT.get(fmt, f".{fmt}"))
    target.parent.mkdir(parents=True, exist_ok=True)
    base = str(target)[: -len(target.suffix)]
    count = 0
    if fmt == "stardict":
        files = stardict_files(book)
        for old in (".idx.gz", ".dict.dz", ".syn", ".syn.dz"):  # what an older one left would be read instead
            Path(base + old).unlink(missing_ok=True)
        for ext, data in files.items():
            Path(base + ext).write_bytes(data)
        if media:
            count = _copy_media(book, target.parent / "res")
    elif fmt == "dsl":
        target.write_bytes(b"\xff\xfe" + dsl_text(book).encode("utf-16-le"))
        if media:
            count = _copy_media(book, Path(f"{target}.files"))
    else:
        target.write_bytes(text_file(book, fmt).encode("utf-8"))
        if fmt == "html" and media:
            count = _copy_media(book, target.parent)
    return target, count


def add_to(qm, book: Book, path: Path | str) -> str:
    """Add a written dictionary to dictz; its languages come from the book
    (a StarDict file cannot hold them). Returns its name in the list."""
    from .dictident import language_code

    d = qm.add_dictionary(Path(path).absolute(), reindex=True)
    name = d.metadata.name
    a, b = language_code(book.source), language_code(book.target)
    if a and b:
        qm.set_langs(name, a, b)
    return name
