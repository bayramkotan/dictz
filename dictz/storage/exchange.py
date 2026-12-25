"""Export and import of the history and the favourites (0.3.6).

Formats (chosen by the file's extension): ``.txt`` (one word a line),
``.csv``, ``.tsv`` (Anki: word TAB article, imported in Anki with
*File → Import*), ``.json``, ``.html`` (a page to open in a browser) and
``.md``. Every one of them can be read back; a JSON or plain word list from
another program (GoldenDict's history file is one word a line) is read too.

A record is a dict: ``word``, ``time`` (seconds since 1970, UTC), and
optionally ``count`` (history), ``note`` and ``folder`` (favourites) and ``definition``
(the article as text, for ``.tsv`` / ``.html``).

Same output byte for byte as ``dictz-rs/src/exchange.rs``
(``tests/data/parity/exchange_golden.json``).
"""
from __future__ import annotations

import html
import json
import re
from datetime import datetime, timezone

FORMATS: list[tuple[str, str]] = [
    ("txt", "Metin"), ("csv", "CSV"), ("tsv", "Anki (TSV)"), ("json", "JSON"), ("html", "HTML"), ("md", "Markdown"),
]
KINDS = {"history": "Geçmiş", "favorites": "Favoriler"}


def format_of(name: str) -> str:
    """The format from a file name (``"x.TXT"`` → ``"txt"``); ``txt`` when unknown."""
    ext = name.rsplit(".", 1)[-1].lower() if "." in name else ""
    return {"htm": "html", "markdown": "md", "text": "txt"}.get(ext, ext if ext in dict(FORMATS) else "txt")


def iso(t: float) -> str:
    if not t:
        return ""
    return datetime.fromtimestamp(int(t), tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def parse_iso(s: str) -> float:
    s = s.strip()
    m = re.fullmatch(r"(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d):(\d\d)(?::(\d\d))?)?Z?", s)
    if not m:
        try:
            v = float(s)
        except ValueError:
            return 0.0
        return v if v == v and abs(v) != float("inf") else 0.0
    y, mo, d, h, mi, se = (int(x) if x else 0 for x in m.groups())
    try:
        return float(datetime(y, mo, d, h, mi, se, tzinfo=timezone.utc).timestamp())
    except ValueError:  # 2025-13-40
        return 0.0


def _csv_cell(s: str) -> str:
    if any(c in s for c in ',"\n\r'):
        return '"' + s.replace('"', '""') + '"'
    return s


def _one_line(s: str) -> str:
    return " ".join(s.split())


def export(kind: str, records: list[dict], fmt: str) -> str:
    """The text of the export file."""
    fav = kind == "favorites"
    if fmt == "csv":
        head = "word,added,note" if fav else "word,last_looked_up,count"
        folders = fav and any(r.get("folder") for r in records)
        rows = [head + (",folder" if folders else "")]
        for r in records:
            third = r.get("note", "") if fav else str(int(r.get("count", 1) or 1))
            cells = [r["word"], iso(r.get("time", 0)), third] + ([r.get("folder", "")] if folders else [])
            rows.append(",".join(_csv_cell(x) for x in cells))
        return "\n".join(rows) + "\n"
    if fmt == "tsv":
        # Anki's import: front TAB back (newlines in the back as <br>)
        out = ["#separator:tab", "#html:true", "#columns:Front\tBack"]
        for r in records:
            back = html.escape(r.get("definition", "") or r.get("note", "")).replace("\n", "<br>").replace("\t", " ")
            out.append(f"{_one_line(r['word'])}\t{back}")
        return "\n".join(out) + "\n"
    if fmt == "json":
        items = []
        for r in records:
            item: dict = {"word": r["word"], "time": iso(r.get("time", 0))}
            if fav and r.get("note"):
                item["note"] = r["note"]
            if fav and r.get("folder"):
                item["folder"] = r["folder"]
            if not fav:
                item["count"] = int(r.get("count", 1) or 1)
            if r.get("definition"):
                item["definition"] = r["definition"]
            items.append(item)
        return json.dumps({"dictz": kind, "version": 1, "items": items}, ensure_ascii=False, indent=1) + "\n"
    if fmt == "html":
        title = "dictz — " + ("favourites" if fav else "history")
        out = ["<!doctype html>", '<html><head><meta charset="utf-8">', f"<title>{title}</title>",
               "<style>body{font:15px/1.5 system-ui,sans-serif;max-width:46em;margin:2em auto;padding:0 1em}"
               "li{margin:.4em 0}time{color:#888;font-size:.85em;margin-left:.6em}"
               ".d{white-space:pre-wrap;color:#444;margin:.2em 0 0}</style>",
               f"</head><body><h1>{title}</h1>", f'<ol class="dictz-{kind}">']
        for r in records:
            w = html.escape(r["word"])
            line = f'<li data-word="{w}"><b>{w}</b><time>{iso(r.get("time", 0))}</time>'
            if fav and r.get("note"):
                line += f' <i>{html.escape(r["note"])}</i>'
            if r.get("definition"):
                line += f'<p class="d">{html.escape(r["definition"])}</p>'
            out.append(line + "</li>")
        out += ["</ol>", "</body></html>"]
        return "\n".join(out) + "\n"
    if fmt == "md":
        out = ["# dictz — " + ("favourites" if fav else "history"), ""]
        for r in records:
            line = f"- **{r['word']}**"
            if r.get("time"):
                line += f" ({iso(r['time'])})"
            if fav and r.get("note"):
                line += f" — {_one_line(r['note'])}"
            out.append(line)
        return "\n".join(out) + "\n"
    return "".join(_one_line(r["word"]) + "\n" for r in records)


def _csv_rows(text: str, sep: str) -> list[list[str]]:
    rows: list[list[str]] = []
    row: list[str] = []
    cell: list[str] = []
    q = False
    i = 0
    while i < len(text):
        c = text[i]
        if q:
            if c == '"':
                if i + 1 < len(text) and text[i + 1] == '"':
                    cell.append('"')
                    i += 1
                else:
                    q = False
            else:
                cell.append(c)
        elif c == '"' and not cell:
            q = True
        elif c == sep:
            row.append("".join(cell))
            cell = []
        elif c in "\r\n":
            if c == "\r" and i + 1 < len(text) and text[i + 1] == "\n":
                i += 1
            row.append("".join(cell))
            rows.append(row)
            row, cell = [], []
        else:
            cell.append(c)
        i += 1
    if cell or row:
        row.append("".join(cell))
        rows.append(row)
    return [r for r in rows if any(x.strip() for x in r)]


_LI = re.compile(r'<li\b[^>]*?data-word="([^"]*)"[^>]*>(.*?)</li>|<li\b[^>]*>(.*?)</li>', re.S | re.I)
_TIME = re.compile(r"<time>([^<]*)</time>")
_TAG = re.compile(r"<[^>]+>")


def parse(text: str, fmt: str) -> list[dict]:
    """Records from an export file (any of :data:`FORMATS`); words in file
    order, each once (the first one wins)."""
    text = text.lstrip("﻿")
    out: list[dict] = []
    if fmt == "json":
        try:
            data = json.loads(text)
        except ValueError:
            data = []
        items = data.get("items", data.get("words", [])) if isinstance(data, dict) else data
        for it in items if isinstance(items, list) else []:
            if isinstance(it, str):
                out.append({"word": it, "time": 0.0})
            elif isinstance(it, dict) and isinstance(it.get("word"), str):
                r: dict = {"word": it["word"], "time": parse_iso(str(it.get("time", "") or ""))}
                if isinstance(it.get("note"), str) and it["note"]:
                    r["note"] = it["note"]
                if isinstance(it.get("folder"), str) and it["folder"].strip():
                    r["folder"] = _one_line(it["folder"])
                if isinstance(it.get("count"), int) and it["count"] > 0:
                    r["count"] = it["count"]
                out.append(r)
    elif fmt in ("csv", "tsv"):
        rows = _csv_rows(text, "," if fmt == "csv" else "\t")
        rows = [r for r in rows if not r[0].startswith("#")]
        if rows and rows[0] and rows[0][0].strip().lower() in ("word", "kelime", "front"):
            rows = rows[1:]
        for r in rows:
            rec: dict = {"word": r[0], "time": parse_iso(r[1]) if fmt == "csv" and len(r) > 1 else 0.0}
            if fmt == "csv" and len(r) > 2 and r[2].strip():
                if r[2].strip().isdigit():
                    rec["count"] = int(r[2].strip())
                else:
                    rec["note"] = r[2]
            if fmt == "csv" and len(r) > 3 and r[3].strip():
                rec["folder"] = _one_line(r[3])
            out.append(rec)
    elif fmt == "html":
        for m in _LI.finditer(text):
            word = html.unescape(m.group(1)) if m.group(1) is not None else ""
            body = m.group(2) if m.group(1) is not None else m.group(3)
            tm = _TIME.search(body or "")
            if not word:
                word = html.unescape(_TAG.sub("", body or ""))
            out.append({"word": word, "time": parse_iso(tm.group(1)) if tm else 0.0})
    elif fmt == "md":
        for line in text.splitlines():
            m = re.match(r"\s*[-*+]\s+(?:\*\*(.+?)\*\*|(.+?))(?:\s+\((\d{4}-[^)]*)\))?(?:\s+—\s+(.*))?\s*$", line)
            if m:
                rec = {"word": (m.group(1) or m.group(2) or ""), "time": parse_iso(m.group(3) or "")}
                if m.group(4):
                    rec["note"] = m.group(4)
                out.append(rec)
    else:
        for line in text.splitlines():
            if line.strip() and not line.lstrip().startswith("#"):
                out.append({"word": line, "time": 0.0})
    seen: set[str] = set()
    clean: list[dict] = []
    for r in out:
        r["word"] = _one_line(r["word"])
        if r["word"] and r["word"] not in seen:
            seen.add(r["word"])
            clean.append(r)
    return clean
