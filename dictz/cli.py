"""dictz command line (Python edition).

    dictz                       open the window
    dictz FILE...               add dictionaries, open the window
    dictz <command> [options]   see `dictz help` / `dictz <command> --help`

The Rust edition (`cargo install dictz`) has the same commands, options and
output. Nothing here imports Qt.
"""
from __future__ import annotations

import argparse
import contextlib
import json
import os
import re
import sys
import time
from pathlib import Path

from . import __version__
from .cli_center import CENTER_COMMANDS
from .cli_center import HANDLERS as CENTER_HANDLERS
from .cli_center import add_parsers as add_center_parsers
from .cli_terminal import COMMANDS as TERMINAL_COMMANDS
from .cli_terminal import HANDLERS as TERMINAL_HANDLERS
from .cli_terminal import add_parsers as add_terminal_parsers
from .cli_tools import HANDLERS as TOOL_HANDLERS
from .cli_tools import TOOL_COMMANDS
from .cli_tools import add_parsers as add_tool_parsers

COMMANDS = [
    ("gui", "open the window (default)"),
    ("lookup", "look a word up and print the articles"),
    ("suggest", "headwords starting with a prefix (+ fuzzy fill)"),
    ("fuzzy", "\"did you mean\" candidates for a word"),
    ("random", "a random article"),
    ("gloss", "a sentence word by word: each word and its meaning"),
    ("dicts", "list dictionaries"),
    ("add", "add dictionary files or folders"),
    ("remove", "remove dictionaries from dictz (files are kept)"),
    ("enable", "enable dictionaries"),
    ("disable", "disable dictionaries"),
    ("move", "change a dictionary's position"),
    ("info", "details of a dictionary (name or file)"),
    ("pairs", "language pairs of the dictionaries (--matrix: a table)"),
    ("langs", "show or set a dictionary's languages and kind by hand"),
    ("reindex", "rebuild the search index"),
    ("scan", "find dictionary files in folders"),
    ("dump", "export a dictionary as tsv / json / txt"),
    ("stem", "base forms of a word (morphology, transliteration)"),
    ("voice", "read words aloud with an AI voice: list, download, remove, set, say"),
    ("history", "lookup history (--export / --import FILE)"),
    ("favorites", "favorite words (export / import FILE)"),
    ("config", "show and change settings"),
    ("paths", "where dictz keeps its files"),
    ("doctor", "check the installation and the dictionaries, repair them (--fix)"),
    ("selftest", "headless self-test (exit 0 = OK)"),
    ("update", "update this copy of dictz"),
    ("version", "print the version"),
    ("completion", "shell completion script"),
    ("shell", "interactive lookup prompt"),
    ("show", "bring the running window to the front (starts dictz if needed)"),
    ("popup", "look a word up in the running dictz's scan popup"),
    ("watch", "turn clipboard / selection scanning on or off"),
    ("shortcut", "create desktop and menu shortcuts (--remove deletes them)"),
    *CENTER_COMMANDS,
    *TOOL_COMMANDS,
    *TERMINAL_COMMANDS,
    ("help", "show help"),
]
ALIASES = {"l": "lookup", "s": "suggest", "ls": "dicts", "rm": "remove", "fav": "favorites",
           "upgrade": "update", "f": "fuzzy"}
COMMAND_NAMES = {c for c, _ in COMMANDS} | set(ALIASES)

EDITION = "Python edition"

# `dictz` and its short name `dct` are the same program.
PROGRAM_NAMES = ("dictz", "dct")

# Every spelling of "print the version" people type.
VERSION_FLAGS = {"-v", "-V", "--version", "--Version", "--VERSION", "-version", "-Version", "-VERSION"}


def normalize_args(argv: list[str]) -> list[str]:
    """``dct --Version`` / ``dct -version`` → ``--version`` (before argparse sees them)."""
    return ["--version" if a in VERSION_FLAGS else a for a in argv]


def program_name() -> str:
    """``dct`` when started as dct, else ``dictz``."""
    name = re.split(r"[\\/]", sys.argv[0])[-1].lower() if sys.argv and sys.argv[0] else ""
    for suffix in (".exe", ".py"):
        name = name.removesuffix(suffix)
    return "dct" if name == "dct" else "dictz"


# --------------------------------------------------------------------- output

class Out:
    def __init__(self, color: bool):
        self.color = color

    def c(self, text: str, code: str) -> str:
        return f"\x1b[{code}m{text}\x1b[0m" if self.color else text

    def bold(self, t: str) -> str:
        return self.c(t, "1")

    def head(self, t: str) -> str:
        return self.c(t, "1;36")

    def dim(self, t: str) -> str:
        return self.c(t, "2")

    def err(self, t: str) -> str:
        return self.c(t, "1;31")


def _use_color(args) -> bool:
    if getattr(args, "no_color", False) or os.environ.get("NO_COLOR"):
        return False
    return sys.stdout.isatty()


def _print_json(obj) -> None:
    print(json.dumps(obj, ensure_ascii=False, indent=2))


def _table(rows: list[list[str]], header: list[str]) -> str:
    widths = [len(h) for h in header]
    for r in rows:
        for i, cell in enumerate(r):
            widths[i] = max(widths[i], len(cell))
    lines = ["  ".join(h.ljust(widths[i]) for i, h in enumerate(header)).rstrip()]
    for r in rows:
        lines.append("  ".join(cell.ljust(widths[i]) for i, cell in enumerate(r)).rstrip())
    return "\n".join(lines)


def _group(n: int) -> str:
    return f"{n:,}"


# --------------------------------------------------------------------- context

class Ctx:
    """Lazily opened stores."""

    def __init__(self, args):
        from .app import user_data_dir

        self.args = args
        self.data_dir = user_data_dir()
        self._index = None
        self._history = None
        self._qm = None
        self._prefs = None
        self.opened: list = []  # dictionaries a command opened by itself

    @property
    def prefs(self):
        if self._prefs is None:
            from .storage.settings import SETTINGS_FILE, Preferences

            self._prefs = Preferences.load(self.data_dir / SETTINGS_FILE)
        return self._prefs

    @property
    def index(self):
        if self._index is None:
            from .storage.indexer import IndexStore

            self._index = IndexStore(self.data_dir / "dictz_index.db")
            self._index.open()
        return self._index

    @property
    def history(self):
        if self._history is None:
            from .storage.history import HistoryStore

            self._history = HistoryStore(self.data_dir / "dictz_history.db")
            self._history.open()
        return self._history

    def qm(self, names: list[str] | None = None, load: bool = True):
        """QueryManager with the enabled (or the given) dictionaries loaded."""
        if self._qm is None:
            from .core.query_manager import QueryManager

            self._qm = QueryManager(self.index)
            if load:
                _, errors = self._qm.restore_from_index(names=names, enabled_only=names is None)
                for e in errors:
                    print(f"warning: {e}", file=sys.stderr)
        return self._qm

    def rows(self):
        return self.index.list_dictionaries(enabled_only=False)

    def close(self) -> None:
        """Close every database now, not when Python gets to it: Windows
        cannot delete or replace a file that is still open."""
        for d in self.opened:
            d.close()
        self.opened.clear()
        if self._qm is not None:
            self._qm.close_all()
        for store in (self._history, self._index):
            if store is not None:
                store.close()
        self._qm = self._history = self._index = None

    def resolve_names(self, wanted: list[str]) -> list[str]:
        """Exact name, else case-insensitive, else unique substring."""
        names = [r["name"] for r in self.rows()]
        out = []
        for w in wanted:
            if w in names:
                out.append(w)
                continue
            ci = [n for n in names if n.lower() == w.lower()]
            sub = [n for n in names if w.lower() in n.lower()]
            if len(ci) == 1:
                out.append(ci[0])
            elif len(sub) == 1:
                out.append(sub[0])
            elif not sub:
                raise SystemExit(f"error: no dictionary named {w!r} (see `dictz dicts`)")
            else:
                raise SystemExit(f"error: {w!r} matches several dictionaries: " + ", ".join(sub))
        return out


# --------------------------------------------------------------------- commands

def _article_text(definition: str) -> str:
    from .core.htmltext import to_text

    return to_text(definition)


def print_articles(entries, out: Out) -> None:
    last = None
    for e in entries:
        if e.dictionary_id != last:
            last = e.dictionary_id
            print(out.head(f"== {e.dictionary_id} =="))
        print(out.bold(e.headword))
        for line in _article_text(e.definition).split("\n"):
            print(f"  {line}" if line else "")
        print()


def _find(qm, p, word: str, names: list[str] | None, limit: int, prefix: bool) -> list:
    """The articles of a word, or of its base forms: kalemler → kalem, books →
    book, privet → привет (0.3.6)."""
    entries = qm.search(word, exact=not prefix, dictionaries=names, max_articles=limit)
    if not entries and not prefix:
        for form in _forms(p, word):
            entries += qm.search(form, exact=True, dictionaries=names, max_articles=limit - len(entries))
            if len(entries) >= limit:
                break
    return entries


def cmd_lookup(ctx: Ctx, args) -> int:
    fmt = args.format or ("json" if args.json else "brief" if args.brief else "text")
    if not args.word and not args.file:
        print("error: give a word, or --file FILE (- = the input)", file=sys.stderr)
        return 2
    names = ctx.resolve_names(args.dict) if args.dict else None
    if args.group:
        from .cli_tools import group_names

        inside = group_names(ctx, args.group)
        names = inside if names is None else [n for n in names if n in inside]
    qm = ctx.qm(names)
    p = ctx.prefs
    limit = args.limit or int(p["search.max_articles"])
    if args.file or fmt not in ("text", "json"):  # a list of words, or another shape (0.4.5)
        from .cli_terminal import lookup_words, write_entries

        try:
            words = lookup_words(args) if args.file else [" ".join(args.word).strip()]
        except OSError as e:
            print(f"error: {e.strerror}: {args.file}", file=sys.stderr)
            return 2
        found = [(w, _find(qm, p, w, names, limit, args.prefix)) for w in words]
        if p["history.enabled"] and not args.no_history and not args.file and found[0][1]:
            ctx.history.record(words[0])
        missing = [w for w, e in found if not e]
        if fmt == "text":
            for _w, entries in found:
                if entries:
                    print_articles(entries, Out(_use_color(args)))
        else:
            write_entries(found, fmt)
        if missing:
            print("No results for: " + ", ".join(missing), file=sys.stderr)
        return 1 if missing else 0
    word = " ".join(args.word).strip()
    started = time.perf_counter()
    entries = _find(qm, p, word, names, limit, args.prefix)
    if not entries and not args.prefix and p["search.prefix_fallback"]:
        from .core import fuzzy as _fz

        entries = _fz.closest_first(word, qm.search(word, exact=False, dictionaries=names, max_articles=limit),
                                    lambda e: e.headword)
        # "fuly" starts no real word: "did you mean fully" beats "fulyie" (0.4.1)
        if entries and args.fuzzy is not False and p["search.fuzzy"]:
            near = qm.fuzzy(word, 1, float(p["search.fuzzy_cutoff"]))
            if near and _fz.prefer_suggestion(word, [e.headword for e in entries], near[0][0]):
                entries = []
    if not entries and args.fuzzy is not False and p["search.fuzzy"]:
        cands = qm.fuzzy(word, int(p["search.fuzzy_limit"]), float(p["search.fuzzy_cutoff"]))
        if args.fuzzy and cands:
            entries = qm.search(cands[0][0], exact=True, dictionaries=names, max_articles=limit)
    else:
        cands = []
    if args.online:
        from .cli_terminal import online_entries

        entries = [*entries, *online_entries(ctx, word)]
    elapsed = (time.perf_counter() - started) * 1000
    if p["history.enabled"] and entries and not args.no_history:
        ctx.history.record(word)
    out = Out(_use_color(args))
    if fmt == "json":
        _print_json([{"dictionary": e.dictionary_id, "headword": e.headword, "definition": e.definition,
                      "text": _article_text(e.definition)} for e in entries])
        return 0 if entries else 1
    if not entries:
        print(out.err(f"No results for '{word}'."), file=sys.stderr)
        parts = qm.phrase_parts(word, lambda w: _forms(p, w))  # a phrase: its words (0.4.3)
        if parts:
            print("Words in it: " + ", ".join(parts), file=sys.stderr)
        elif cands:
            print("Did you mean: " + ", ".join(f"{w} ({s:.0f}%)" for w, s in cands), file=sys.stderr)
        if near := _near_command(args.word[0]) if getattr(args, "bare", False) else "":
            print(f"A command? {program_name()} {near}", file=sys.stderr)
        return 1
    if args.html:
        for e in entries:
            print(f"<!-- {e.dictionary_id} -->\n<h3>{e.headword}</h3>\n{e.definition}\n")
    elif sys.stdout.isatty() and not args.plain:
        from .cli_terminal import show_articles

        show_articles(entries, out, args.pager)
    else:
        print_articles(entries, out)
    if args.verbose:
        n = len({e.dictionary_id for e in entries})
        print(out.dim(f"{len(entries)} articles in {n} dictionaries, {elapsed:.0f} ms"), file=sys.stderr)
    return 0


def cmd_suggest(ctx: Ctx, args) -> int:
    from .core import fuzzy

    p = ctx.prefs
    enabled = [r["name"] for r in ctx.rows() if r["enabled"]]
    prefix = " ".join(args.prefix).strip()
    words = [w for w, _ in ctx.index.search_headword(prefix, limit=args.limit, dictionaries=enabled)]
    words = fuzzy.rank(prefix, list(dict.fromkeys(words)))
    items = [{"word": w, "fuzzy": False} for w in words]
    if p["search.fuzzy"] and not args.no_fuzzy and len(items) < int(p["search.fuzzy_fill_below"]):
        seen = set(words)
        for w, _s in fuzzy.extract(prefix, ctx.index.headwords(enabled), int(p["search.fuzzy_limit"]),
                                   float(p["search.fuzzy_cutoff"])):
            if len(items) >= args.limit:
                break
            if w not in seen:
                seen.add(w)
                items.append({"word": w, "fuzzy": True})
    if args.json:
        _print_json(items)
    else:
        for it in items:
            print(("≈ " if it["fuzzy"] else "") + it["word"])
    return 0 if items else 1


def cmd_fuzzy(ctx: Ctx, args) -> int:
    from .core import fuzzy

    p = ctx.prefs
    enabled = [r["name"] for r in ctx.rows() if r["enabled"]]
    word = " ".join(args.word).strip()
    limit = args.limit if args.limit is not None else int(p["search.fuzzy_limit"])
    cutoff = args.cutoff if args.cutoff is not None else float(p["search.fuzzy_cutoff"])
    hits = fuzzy.extract(word, ctx.index.headwords(enabled), limit, cutoff)
    if args.json:
        _print_json([{"word": w, "score": s} for w, s in hits])
    else:
        for w, s in hits:
            print(f"{s:6.2f}  {w}")
    return 0 if hits else 1


def cmd_gloss(ctx: Ctx, args) -> int:
    text = " ".join(args.text).strip()
    if text == "-":
        text = sys.stdin.read()
    p = ctx.prefs
    qm = ctx.qm(ctx.resolve_names(args.dict) if args.dict else None)
    # one word is a sentence too
    pieces = qm.phrase_pieces(text, lambda w: _forms(p, w)) or [
        (w, w if qm.found_in(w) else next((f for f in _forms(p, w) if qm.found_in(f)), "")) for w in text.split()[:1]]
    rows = [{"text": part, "headword": hit, **dict(zip(("meaning", "dictionary"), qm.meaning(hit) if hit else ("", ""),
                                                       strict=True))} for part, hit in pieces]
    if args.json:
        _print_json(rows)
    else:
        out = Out(_use_color(args))
        wide = max((len(r["text"]) for r in rows), default=0)
        for r in rows:
            other = f"{r['headword']}: " if r["headword"].lower() != r["text"].lower() else ""
            print(f"{r['text']:<{wide}}  " + (other + r["meaning"] if r["headword"] else out.dim("—")))
    return 0 if any(r["headword"] for r in rows) else 1


def cmd_random(ctx: Ctx, args) -> int:
    names = ctx.resolve_names([args.dict]) if args.dict else None
    qm = ctx.qm(names)
    if args.day:
        from datetime import date

        e = qm.word_of_day(date.today().toordinal())
    else:
        e = qm.random_entry(names[0] if names else None)
    if e is None:
        print("No dictionaries.", file=sys.stderr)
        return 1
    if args.json:
        _print_json({"dictionary": e.dictionary_id, "headword": e.headword, "definition": e.definition,
                     "text": _article_text(e.definition)})
    else:
        print_articles([e], Out(_use_color(args)))
    return 0


def _pair_kind(r) -> tuple[tuple[str, str] | None, str]:
    """A list row's pair and kind (hand-set first), like the window shows them."""
    from .core import dictident

    pair = dictident.dict_langs(r["source_lang"] or "", r["target_lang"] or "", r["name"],
                                r.get("lang_from", ""), r.get("lang_to", ""))
    return pair, dictident.dict_kind(r["name"], pair, r.get("kind", ""))


def _row_dict(i: int, r) -> dict:
    pair, kind = _pair_kind(r)
    return {"position": i + 1, "name": r["name"], "enabled": bool(r["enabled"]), "format": r["format"],
            "words": int(r["word_count"] or 0), "path": r["path"],
            "source_language": r["source_lang"] or "", "target_language": r["target_lang"] or "",
            "pair": f"{pair[0]}-{pair[1]}" if pair else "", "kind": kind,
            "exists": Path(r["path"]).exists()}


def _pair_filter(args) -> tuple[str, str, bool]:
    return ((getattr(args, "lang_from", None) or "").upper(), (getattr(args, "lang_to", None) or "").upper(),
            bool(getattr(args, "both", False)))


def _keep_row(r: dict, f: str, t: str, both: bool, kind: str) -> bool:
    from .core import dictident

    pair = tuple(r["pair"].split("-", 1)) if r["pair"] else None
    return dictident.pair_matches(pair, f, t, both) and (not kind or r["kind"] == kind)


def cmd_dicts(ctx: Ctx, args) -> int:
    if getattr(args, "export", None):
        from .center.transfer import export_list

        n = export_list(Path(args.export).expanduser(), ctx.data_dir, args.export_format or "")
        print(f"exported {n} dictionaries → {args.export}")
        return 0
    rows = [_row_dict(i, r) for i, r in enumerate(ctx.rows())]
    f, to, both = _pair_filter(args)
    rows = [r for r in rows if _keep_row(r, f, to, both, getattr(args, "kind", None) or "")]
    if args.names:
        for r in rows:
            print(r["name"])
        return 0
    if args.json:
        _print_json(rows)
        return 0
    if not rows:
        print("No dictionaries. Add one with: dictz add FILE")
        return 0
    table = [[str(r["position"]), "yes" if r["enabled"] else "no", r["name"], r["format"], _group(r["words"]),
              r["pair"].replace("-", "→") or "?", r["kind"], r["path"] + ("" if r["exists"] else "  (missing)")]
             for r in rows]
    print(_table(table, ["#", "on", "name", "format", "words", "pair", "kind", "path"]))
    total = sum(r["words"] for r in rows if r["enabled"])
    print(f"\n{sum(1 for r in rows if r['enabled'])} of {len(rows)} enabled · {_group(total)} words")
    return 0


def _expand_paths(paths: list[str], recursive: bool) -> list[Path]:
    from .core.query_manager import scan_folder

    out: list[Path] = []
    for p in paths:
        pp = Path(p).expanduser().absolute()
        if pp.is_dir():
            out.extend(scan_folder(pp, recursive))
        else:
            out.append(pp)
    return out


def _prepare_all(ctx: Ctx, paths: list[str], rebuild: bool, jobs: int) -> dict[str, str]:
    """Read several dictionaries at once in worker processes, like the
    window does (``dictionaries.build_workers``; ``-j`` overrides it).
    Returns ``{path: error}`` for the files that could not be read; the
    others then open from their fresh article stores in a moment."""
    from .core.loading import Preparer, worker_count

    if len(paths) < 2:
        return {}
    setting = jobs if jobs > 0 else int(ctx.prefs["dictionaries.build_workers"])
    pool = Preparer(worker_count(setting, len(paths)))
    errors: dict[str, str] = {}
    try:
        futures = {pool.submit(p, str(ctx.data_dir), rebuild): p for p in paths}
        total = len(futures)
        for i, (fut, p) in enumerate(futures.items(), 1):
            try:
                fut.result()
            except Exception as exc:  # noqa: BLE001
                errors[p] = str(exc) or exc.__class__.__name__
            if sys.stderr.isatty():
                print(f"\r{i}/{total} read", end="", file=sys.stderr, flush=True)
        if sys.stderr.isatty():
            print(file=sys.stderr)
    finally:
        pool.kill()
    return errors


def cmd_add(ctx: Ctx, args) -> int:
    qm = ctx.qm(load=False)
    files = _expand_paths(args.paths, args.recursive)
    if not files:
        print("No dictionary files found.", file=sys.stderr)
        return 1
    failed = _prepare_all(ctx, [str(f) for f in files], args.reindex, getattr(args, "jobs", 0))
    # dictionaries.json keeps the order: a new file goes to the end, a known one keeps its place
    rc = 0
    for f in files:
        if str(f) in failed:
            print(f"error: {f}: {failed[str(f)]}", file=sys.stderr)
            rc = 1
            continue
        try:
            if len(files) > 1:
                # the store was (re)built just now by a worker: only the search index is left
                d = qm.add_dictionary(f)
                if args.reindex:
                    ctx.index.index_dictionary(d)
            else:
                d = qm.add_dictionary(f, reindex=args.reindex)
        except Exception as exc:  # noqa: BLE001
            print(f"error: {f}: {exc}", file=sys.stderr)
            rc = 1
            continue
        name = d.metadata.name
        if args.disabled:
            ctx.index.set_enabled(name, False)
        print(f"added: {name} ({d.metadata.format}, {_group(d.metadata.word_count)} words)")
    return rc


def cmd_remove(ctx: Ctx, args) -> int:
    for n in ctx.resolve_names(args.names):
        ctx.index.remove_dictionary(n)
        print(f"removed: {n}")
    return 0


def cmd_enable(ctx: Ctx, args, on: bool = True) -> int:
    for n in ctx.resolve_names(args.names):
        ctx.index.set_enabled(n, on)
        print(f"{'enabled' if on else 'disabled'}: {n}")
    return 0


def cmd_move(ctx: Ctx, args) -> int:
    (name,) = ctx.resolve_names([args.name])
    names = [r["name"] for r in ctx.rows()]
    i = names.index(name)
    where = args.where.lower()
    if where == "up":
        j = i - 1
    elif where == "down":
        j = i + 1
    elif where == "top":
        j = 0
    elif where == "bottom":
        j = len(names) - 1
    else:
        try:
            j = int(where) - 1
        except ValueError:
            raise SystemExit("error: position must be up, down, top, bottom or a number") from None
    j = max(0, min(len(names) - 1, j))
    names.insert(j, names.pop(i))
    ctx.index.set_order(names)
    print(f"{name}: position {j + 1}")
    return 0


def _open_known(ctx: Ctx, path: Path, row):
    """A dictionary in the list opens from its article store; any other file is parsed."""
    from .core.query_manager import QueryManager

    try:
        if row is None:
            d = QueryManager.open_file(path)
        else:
            d, _built = QueryManager.open_cached(path, ctx.index.db_path.parent)
    except Exception as e:  # noqa: BLE001 — a missing or broken file: one line, no traceback
        raise SystemExit(f"error: {e}") from None
    ctx.opened.append(d)
    if row is not None:
        d.metadata.name = row["name"]
    return d


def cmd_pairs(ctx: Ctx, args) -> int:
    """How many dictionaries each language pair has (0.3.3)."""
    counts: dict[tuple[str, str], int] = {}
    for r in ctx.rows():
        if args.enabled and not r["enabled"]:
            continue
        pair = _pair_kind(r)[0] or ("?", "?")
        counts[pair] = counts.get(pair, 0) + 1
    order = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    if args.json:
        _print_json([{"from": a, "to": b, "count": n} for (a, b), n in order])
        return 0
    if not order:
        print("No dictionaries. Add one with: dictz add FILE")
        return 0
    if args.matrix:
        srcs = sorted({a for a, _ in counts})
        dsts = sorted({b for _, b in counts})
        table = [[a] + [str(counts.get((a, b), "")) or "·" for b in dsts] for a in srcs]
        print(_table(table, ["from \\ to"] + dsts))
        return 0
    print(_table([[a, b, str(n)] for (a, b), n in order], ["from", "to", "dictionaries"]))
    return 0


def cmd_langs(ctx: Ctx, args) -> int:
    """Show or set a dictionary's languages and kind by hand (0.3.3)."""
    from .core import dictident

    (name,) = ctx.resolve_names([args.name])
    reg = ctx.index.registry
    if args.clear:
        reg.set_langs(name, "", "", "")
    elif args.lang_from or args.kind:
        if bool(args.lang_from) != bool(args.lang_to):
            print("give both languages: dictz langs NAME FROM TO", file=sys.stderr)
            return 2
        if args.kind and args.kind not in dictident.KINDS:
            print(f"kind is one of: {', '.join(dictident.KINDS)}", file=sys.stderr)
            return 2
        old = reg.get(name) or {}
        reg.set_langs(name, args.lang_from or old.get("lang_from", ""), args.lang_to or old.get("lang_to", ""),
                      args.kind or old.get("kind", ""))
    r = reg.get(name) or {}
    pair, kind = _pair_kind(r)
    info = {"name": name, "pair": f"{pair[0]}-{pair[1]}" if pair else "", "kind": kind,
            "set_by_hand": bool(r.get("lang_from") or r.get("kind"))}
    if args.json:
        _print_json(info)
        return 0
    print(f"{name}: {info['pair'].replace('-', ' → ') or '?'} · {kind}"
          + (" (set by hand)" if info["set_by_hand"] else ""))
    return 0


def cmd_info(ctx: Ctx, args) -> int:
    target = " ".join(args.target)
    from .storage.indexer import file_mtime

    if Path(target).expanduser().exists():
        path = Path(target).expanduser()
    else:
        (name,) = ctx.resolve_names([target])
        path = Path(ctx.index.get_dictionary(name)["path"])
    row = ctx.index.registry.by_path(path)
    d = _open_known(ctx, path, row)
    m = d.metadata
    info = {"name": m.name, "format": m.format, "words": m.word_count, "path": str(path),
            "source_language": m.source_language, "target_language": m.target_language,
            "author": m.author, "description": m.description,
            "size_bytes": path.stat().st_size if path.exists() else 0,
            "modified": time.strftime("%Y-%m-%d %H:%M UTC", time.gmtime(file_mtime(path))),
            "in_dictz": row is not None, "enabled": bool(row["enabled"]) if row else False}
    if args.json:
        _print_json(info)
        return 0
    for k, v in info.items():
        if isinstance(v, bool):
            v = "yes" if v else "no"
        if v not in ("", None):
            print(f"{k.replace('_', ' '):16} {v}")
    return 0


def cmd_reindex(ctx: Ctx, args) -> int:
    names = ctx.resolve_names(args.names) if args.names else [r["name"] for r in ctx.rows()]
    from .core.query_manager import QueryManager

    rows = {n: ctx.index.get_dictionary(n) for n in names}
    failed = _prepare_all(ctx, [r["path"] for r in rows.values()], True, args.jobs)
    rc = 0
    for n in names:
        row = rows[n]
        if row["path"] in failed:
            print(f"error: {n}: {failed[row['path']]}", file=sys.stderr)
            rc = 1
            continue
        try:
            d, _built = QueryManager.open_cached(row["path"], ctx.index.db_path.parent,
                                                 rebuild=len(rows) < 2)
            ctx.opened.append(d)
            d.metadata.name = n
            count = ctx.index.index_dictionary(d)
            print(f"reindexed: {n} ({_group(count)} headwords)")
        except Exception as exc:  # noqa: BLE001
            print(f"error: {n}: {exc}", file=sys.stderr)
            rc = 1
    return rc


def cmd_scan(ctx: Ctx, args) -> int:
    from .storage.registry import norm_path

    files = _expand_paths(args.folders, not args.no_recursive)
    known = {norm_path(r["path"]) for r in ctx.rows()}
    for f in files:
        mark = "added" if norm_path(f) in known else "new"
        print(f"{mark:6} {f}")
    if args.add:
        new = [f for f in files if norm_path(f) not in known]
        if new:
            ns = argparse.Namespace(paths=[str(f) for f in new], recursive=False, reindex=False, disabled=False,
                                    jobs=0)
            return cmd_add(ctx, ns)
    return 0


def cmd_dump(ctx: Ctx, args) -> int:

    target = args.target
    if Path(target).expanduser().exists():
        path = Path(target).expanduser()
    else:
        (name,) = ctx.resolve_names([target])
        path = Path(ctx.index.get_dictionary(name)["path"])
    d = _open_known(ctx, path, ctx.index.registry.by_path(path))
    fh = open(args.output, "w", encoding="utf-8", newline="\n") if args.output else sys.stdout  # noqa: SIM115
    try:
        if args.format == "json":
            json.dump([{"headword": e.headword, "definition": e.definition} for e in d.iter_entries()],
                      fh, ensure_ascii=False, indent=1)
            fh.write("\n")
        else:
            for e in d.iter_entries():
                if args.format == "tsv":
                    defi = e.definition.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")
                    fh.write(f"{e.headword}\t{defi}\n")
                else:
                    fh.write(e.headword + "\n")
                    for line in _article_text(e.definition).split("\n"):
                        fh.write(f"  {line}\n" if line else "\n")
                    fh.write("\n")
    finally:
        if fh is not sys.stdout:
            fh.close()
    if args.output:
        print(f"wrote {_group(d.metadata.word_count)} entries to {args.output}", file=sys.stderr)
    return 0


def _forms(p, word: str) -> list[str]:
    """Base forms and other alphabets of ``word`` the settings ask for."""
    from .core import chinese, translit
    from .core.morph import Morphology

    out = chinese.alternatives(word)
    out += translit.alternatives(word, [c for c in p["morphology.transliteration"] if c.strip()])
    if p["morphology.enabled"]:
        out += Morphology(list(p["morphology.folders"]), bool(p["morphology.builtin"]),
                          list(p["morphology.disabled"])).forms(word)
    return [f for f in dict.fromkeys(out) if f != word]


def cmd_stem(ctx: Ctx, args) -> int:
    word = " ".join(args.word).strip()
    forms = _forms(ctx.prefs, word)
    if args.json:
        _print_json(forms)
    else:
        for f in forms:
            print(f)
    return 0 if forms else 1


def _voice_key(arg: str, lines: list[str]) -> tuple[str, str]:
    """LANG or VOICE → (lang, voice)."""
    from .core import voices

    v = voices.catalog()["voices"].get(arg)
    if v is not None:
        return v["lang"], arg
    lang = voices.lang_code(arg)
    if not lang:
        raise SystemExit(f"error: {arg!r} is neither a language with a voice nor a voice (see `dictz voice list`)")
    return lang, voices.chosen(lines, lang)


def _play_wav(ctx: Ctx, wav: Path, quiet: bool = False) -> bool:
    """Play a WAV with an external player (the CLI has no player of its own).
    ``quiet``: the player neither writes to the terminal nor reads its keys."""
    import subprocess

    null = dict.fromkeys(("stdin", "stdout", "stderr"), subprocess.DEVNULL) if quiet else {}

    from .core import audio

    p = ctx.prefs
    for name in ([p["audio.player"]] if p["audio.player"] in audio.EXTERNAL else []) + list(audio.EXTERNAL):
        program = audio.find_program(name)
        if program:
            cmd = audio.player_command(name, program, str(wav), int(p["audio.volume"]), 1.0)
            return subprocess.run(cmd, check=False, **null).returncode == 0
    for name, extra in (("paplay", []), ("aplay", ["-q"]), ("afplay", [])):
        program = audio.find_program(name)
        if program:
            return subprocess.run([program, *extra, str(wav)], check=False, **null).returncode == 0
    if sys.platform == "win32":
        import winsound

        winsound.PlaySound(str(wav), winsound.SND_FILENAME)
        return True
    return False


def say_quietly(ctx: Ctx, word: str, lang: str = "") -> str:
    """Say ``word`` while the terminal stays usable; "" or why not."""
    import threading

    from .core import voices

    p = ctx.prefs
    text = voices.spoken_text(word)
    lang = voices.lang_code(lang) or voices.guess_lang(text)
    if not text or not lang:
        return "No voice reads this language."
    key = voices.chosen(list(p["voice.voices"]), lang)
    if key == "off":
        return f"{lang} is switched off: dictz voice set {lang} default"
    if not voices.available():
        return "The voice needs sherpa-onnx: pip install sherpa-onnx"
    where = voices.folder(p)
    if not voices.installed(key, where):
        return f"No voice yet: dictz voice download {lang}"
    speed, cache = float(p["voice.speed"]), ctx.data_dir / "media-cache"

    def run() -> None:
        with contextlib.suppress(Exception):
            _play_wav(ctx, voices.speak_file(key, where, text, speed, cache), quiet=True)

    threading.Thread(target=run, daemon=True).start()
    return ""


def cmd_voice(ctx: Ctx, args) -> int:
    from .core import voices

    p = ctx.prefs
    where = voices.folder(p)
    action = args.action or "list"
    lines = list(p["voice.voices"])
    if action == "list":
        rows = []
        for lang in voices.languages():
            key = voices.chosen(lines, lang)
            rows.append({"lang": lang, "name": voices.language_name(lang), "voice": key,
                         "installed": key != "off" and voices.installed(key, where),
                         "voices": voices.voices_for(lang)})
        if args.json:
            _print_json({"engine": voices.available(), "folder": str(where), "languages": rows})
            return 0
        print(f"engine: {'sherpa-onnx' if voices.available() else 'not installed (pip install sherpa-onnx)'}")
        print(f"folder: {where}")
        for r in rows:
            mark = "✓" if r["installed"] else " "
            desc = "off" if r["voice"] == "off" else f"{r['voice']}  ({voices.describe(r['voice'])})"
            print(f" {mark} {r['lang']:3} {r['name']:18} {desc}")
            if args.all:
                for k in r["voices"]:
                    print(f"          {k}  ({voices.describe(k)})")
        return 0
    if action in ("download", "remove"):
        if not args.args:
            raise SystemExit(f"error: usage: dictz voice {action} LANG|VOICE …")
        for a in args.args:
            _lang, key = _voice_key(a, lines)
            if key == "off":
                continue
            if action == "remove":
                voices.remove(key, where)
                print(f"removed {key}")
                continue
            if voices.installed(key, where):
                print(f"{key}: already downloaded")
                continue
            print(f"downloading {key} ({voices.describe(key)}) …", file=sys.stderr)

            last = [-1]

            def show(done: int, total: int, key=key, last=last) -> None:
                pct = done * 100 // max(1, total)
                if pct != last[0]:
                    last[0] = pct
                    print(f"\r{key}: {pct}%", end="", file=sys.stderr, flush=True)

            try:
                voices.download(key, where, progress=show)
            except voices.VoiceError as exc:
                print(file=sys.stderr)
                raise SystemExit(f"error: {exc}") from None
            print(f"\r{key}: downloaded to {where / key}", file=sys.stderr)
        return 0
    if action == "set":
        if len(args.args) != 2:
            raise SystemExit("error: usage: dictz voice set LANG VOICE|off|default")
        lang = voices.lang_code(args.args[0])
        key = args.args[1]
        if not lang:
            raise SystemExit(f"error: no voice reads {args.args[0]!r}")
        if key == "default":
            key = voices.default_voice(lang)
        if key != "off" and voices.catalog()["voices"].get(key, {}).get("lang") != lang:
            raise SystemExit(f"error: {key!r} is not a voice of {lang} (see `dictz voice list --all`)")
        p.set("voice.voices", voices.set_choice(lines, lang, key), save=True)
        print(f"{lang} = {key}")
        return 0
    # say
    text = voices.spoken_text(" ".join(args.args))
    if not text:
        raise SystemExit("error: usage: dictz voice say WORD … [-l LANG] [-o FILE.wav]")
    lang = voices.lang_code(args.lang) if args.lang else ""
    if not lang and args.lang:
        raise SystemExit(f"error: no voice reads {args.lang!r}")
    if not lang:
        qm = ctx.qm()
        entries = qm.search(text, exact=True, max_articles=1)
        lang = voices.lang_for(
            qm.view(entries[0].dictionary_id).get("voice", ""), qm.langs(entries[0].dictionary_id), text) if entries else voices.guess_lang(text)
    if not lang:
        raise SystemExit("error: the language is not known; give it with -l (e.g. -l en)")
    key = voices.chosen(lines, lang)
    if key == "off":
        raise SystemExit(f"error: {lang} is switched off (dictz voice set {lang} default)")
    if not voices.available():
        raise SystemExit("error: the AI voice needs sherpa-onnx: pip install sherpa-onnx")
    if not voices.installed(key, where):
        print(f"downloading {key} ({voices.describe(key)}) …", file=sys.stderr)
        try:
            voices.download(key, where)
        except voices.VoiceError as exc:
            raise SystemExit(f"error: {exc}") from None
    speed = args.speed if args.speed else float(p["voice.speed"])
    try:
        wav = voices.speak_file(key, where, text, speed, ctx.data_dir / "media-cache")
    except voices.VoiceError as exc:
        raise SystemExit(f"error: {exc}") from None
    if args.output:
        import shutil

        shutil.copyfile(wav, args.output)
        print(f"wrote {args.output} ({lang}, {key})", file=sys.stderr)
        return 0
    if not _play_wav(ctx, wav):
        print(f"no player found; the sound is {wav}", file=sys.stderr)
    return 0


def _export_import(ctx: Ctx, kind: str, export: str | None, import_: str | None, fmt: str | None) -> int:
    from .storage import exchange

    h = ctx.history
    if export:
        f = fmt or exchange.format_of(export)
        records = h.favorite_items() if kind == "favorites" else h.history_items()
        text = exchange.export(kind, records, f)
        if export == "-":
            sys.stdout.write(text)
        else:
            Path(export).write_text(text, encoding="utf-8")
            print(f"wrote {len(records)} words to {export}", file=sys.stderr)
        return 0
    f = fmt or exchange.format_of(import_ or "")
    text = sys.stdin.read() if import_ == "-" else Path(import_ or "").read_text(encoding="utf-8", errors="replace")
    records = exchange.parse(text, f)
    n = h.import_favorites(records) if kind == "favorites" else h.import_history(records)
    print(f"added {n} of {len(records)} words")
    return 0


def cmd_history(ctx: Ctx, args) -> int:
    if args.export or args.import_:
        return _export_import(ctx, "history", args.export, args.import_, args.format)
    if args.clear:
        ctx.history.clear_history()
        print("history cleared")
        return 0
    if args.remove:
        ctx.history.remove_history(args.remove)
        return 0
    words = ctx.history.recent(args.limit)
    if args.json:
        _print_json(words)
    else:
        for w in words:
            print(w)
    return 0


def cmd_favorites(ctx: Ctx, args) -> int:
    action = args.action or "list"
    if action in ("export", "import"):
        if not args.words:
            raise SystemExit(f"error: favorites {action} needs a FILE (- = standard input / output)")
        return _export_import(ctx, "favorites", args.words[0] if action == "export" else None,
                              args.words[0] if action == "import" else None, args.format)
    if action == "add":
        for w in args.words:
            ctx.history.add_favorite(w)
            if args.folder is not None:
                ctx.history.set_folder(w, args.folder)
            print(f"added: {w}")
    elif action == "remove":
        for w in args.words:
            ctx.history.remove_favorite(w)
            print(f"removed: {w}")
    elif action == "clear":
        ctx.history.clear_favorites()
        print("favorites cleared")
    elif action == "folders":
        rows = ctx.history.folders()
        if args.json:
            _print_json([{"name": f, "words": n} for f, n in rows])
        else:
            for f, n in rows:
                print(f"{f}  ({n})")
    else:
        words = (ctx.history.favorites(args.limit) if args.folder is None
                 else ctx.history.favorites_in(args.folder, args.limit))
        if args.json:
            _print_json(words)
        else:
            for w in words:
                print(w)
    return 0


def _fmt_value(v) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, list):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, float):
        return f"{v:g}"
    return str(v)


def cmd_config(ctx: Ctx, args) -> int:
    from .storage.settings import SCHEMA, SCHEMA_BY_KEY, SECTIONS

    p = ctx.prefs
    action = args.action or "list"
    if action == "path":
        print(p.path)
    elif action == "get":
        if args.key not in p.values:
            raise SystemExit(f"error: unknown setting {args.key!r} (see `dictz config list`)")
        print(_fmt_value(p[args.key]))
    elif action == "set":
        if args.value is None:
            raise SystemExit("error: usage: dictz config set KEY VALUE")
        value = args.value
        s = SCHEMA_BY_KEY.get(args.key)
        if s is not None and s.kind == "list" and value.strip().startswith("["):
            value = json.loads(value)
        try:
            v = p.set(args.key, value, save=True)
        except (KeyError, ValueError) as exc:
            raise SystemExit(f"error: {exc}") from None
        print(f"{args.key} = {_fmt_value(v)}")
    elif action == "reset":
        try:
            p.reset(args.key)
        except KeyError as exc:
            raise SystemExit(f"error: {exc}") from None
        p.save()
        print(f"reset: {args.key or 'all settings'}")
    elif action == "export":
        data = json.dumps(p.export(), ensure_ascii=False, indent=2)
        if args.key:
            Path(args.key).write_text(data + "\n", encoding="utf-8")
            print(f"exported to {args.key}")
        else:
            print(data)
    elif action == "import":
        if not args.key:
            raise SystemExit("error: usage: dictz config import FILE")
        errors = p.import_dict(json.loads(Path(args.key).read_text(encoding="utf-8")))
        p.save()
        for e in errors:
            print(f"warning: {e}", file=sys.stderr)
        print(f"imported {args.key}")
    else:  # list
        if args.json:
            _print_json([{"key": s.key, "value": p[s.key], "default": s.default, "kind": s.kind,
                          "label": s.label} for s in SCHEMA])
            return 0
        out = Out(_use_color(args))
        for sec_id, title in SECTIONS:
            print(out.head(f"[{sec_id}] {title}"))
            for s in SCHEMA:
                if s.key.split(".")[0] != sec_id:
                    continue
                v = _fmt_value(p[s.key])
                changed = p[s.key] != s.default
                extra = ""
                if s.kind == "choice":
                    extra = " (" + "|".join(c[0] for c in s.choices) + ")"
                elif s.min is not None:
                    lo, hi = (int(s.min), int(s.max)) if s.kind == "int" else (f"{s.min:g}", f"{s.max:g}")
                    extra = f" ({lo}–{hi})"
                line = f"  {s.key:34} {v:22} {s.label}{extra}"
                print(out.bold(line) if changed else line)
            print()
    return 0


def _paths(ctx: Ctx) -> dict:
    from .storage.settings import SETTINGS_FILE

    d = ctx.data_dir
    return {"data_dir": str(d), "settings": str(d / SETTINGS_FILE), "index_db": str(d / "dictz_index.db"),
            "history_db": str(d / "dictz_history.db"), "media_cache": str(d / "media-cache"),
            "executable": sys.executable if getattr(sys, "frozen", False) else str(Path(sys.argv[0]).resolve())}


def cmd_paths(ctx: Ctx, args) -> int:
    paths = _paths(ctx)
    if args.json:
        _print_json(paths)
    else:
        for k, v in paths.items():
            print(f"{k:12} {v}")
    return 0


def cmd_doctor(ctx: Ctx, args) -> int:
    from .cli_tools import doctor_problems, fix_problems

    if args.json or args.fix or args.dry_run:
        out = Out(_use_color(args))
        problems = doctor_problems(ctx)
        if args.json:
            _print_json([{"kind": p.kind, "name": p.name, "detail": p.detail, "fix": p.fix} for p in problems])
            return 1 if problems else 0
        for p in problems:
            print(f"{p.kind}: {p.name} — {p.detail}" + (f"  → {p.fix}" if p.fix else ""))
        if not problems:
            print("nothing to fix")
            return 0
        if args.dry_run:
            return 1
        left = fix_problems(ctx, problems, out)
        print("everything is fixed" if not left else f"{left} left")
        return 1 if left else 0
    import platform

    from .core.updater import detect_install
    from .selftest import run as selftest

    out = Out(_use_color(args))
    inst = detect_install()
    print(out.head("dictz doctor"))
    print(f"  version      {__version__} ({EDITION})")
    print(f"  install      {inst.kind} — {inst.detail}")
    print(f"  python       {platform.python_version()} ({sys.executable})")
    print(f"  platform     {platform.platform()}")
    try:
        import pyglossary

        print(f"  pyglossary   {getattr(pyglossary, '__version__', '?')}")
    except ImportError:
        print(f"  pyglossary   {out.err('missing')} (DSL / Babylon need it)")
    try:
        import PySide6

        print(f"  PySide6      {PySide6.__version__}")
    except ImportError:
        print(f"  PySide6      {out.err('missing')} (needed for the window)")
    for k, v in _paths(ctx).items():
        print(f"  {k:12} {v}")
    st = ctx.index.stats()
    print(f"  index        {st['dictionaries']} dictionaries, {_group(st['entries'])} headwords")
    print(f"  history      {_group(ctx.history.count())} lookups, {len(ctx.history.favorites(100000))} favorites")
    problems = doctor_problems(ctx)
    print(out.head("problems"))
    for p in problems:
        print(out.err(f"  {p.kind}: {p.name} — {p.detail}"))
    if any(p.fix for p in problems):
        print("  put right with: dictz doctor --fix")
    elif not problems:
        print("  none")
    print(out.head("selftest"))
    rc = selftest()
    return 1 if (rc or problems) else 0


def cmd_version(ctx: Ctx, args) -> int:
    if getattr(args, "json", False):
        import platform

        _print_json({"version": __version__, "edition": "python", "python": platform.python_version()})
    else:
        print(f"dictz {__version__} ({EDITION})")
    return 0


def completion_script(shell: str) -> str:
    cmds = " ".join(sorted({c for c, _ in COMMANDS} | set(ALIASES)))
    names = " ".join(sorted(c for c, _ in COMMANDS))
    dict_cmds = "remove rm enable disable move info reindex dump random"
    if shell == "bash":
        return f"""# dictz bash completion — add to ~/.bashrc:  eval "$(dictz completion bash)"
_dictz() {{
    local cur prev
    cur="${{COMP_WORDS[COMP_CWORD]}}"
    prev="${{COMP_WORDS[1]}}"
    if [ "$COMP_CWORD" -eq 1 ]; then
        COMPREPLY=( $(compgen -W "{cmds} --version --help" -- "$cur") )
        return
    fi
    case "$prev" in
        enable|disable|remove|rm|move|info|reindex|dump)
            local IFS=$'\\n'
            COMPREPLY=( $(compgen -W "$(dictz dicts --names 2>/dev/null)" -- "$cur") ) ;;
        config) COMPREPLY=( $(compgen -W "list get set reset path export import" -- "$cur") ) ;;
        favorites|fav) COMPREPLY=( $(compgen -W "list add remove folders clear export import" -- "$cur") ) ;;
        completion) COMPREPLY=( $(compgen -W "bash zsh fish powershell" -- "$cur") ) ;;
        watch) COMPREPLY=( $(compgen -W "on off toggle status" -- "$cur") ) ;;
        shortcut) COMPREPLY=( $(compgen -W "--remove --desktop-only --menu-only" -- "$cur") ) ;;
        sources) COMPREPLY=( $(compgen -W "list add edit remove enable disable default up down refresh export import reset" -- "$cur") ) ;;
        catalog) COMPREPLY=( $(compgen -W "search show languages updates build check preview" -- "$cur") ) ;;
        downloads) COMPREPLY=( $(compgen -W "list clear" -- "$cur") ) ;;
        online) COMPREPLY=( $(compgen -W "list test ask add remove for on off" -- "$cur") ) ;;
        setup) COMPREPLY=( $(compgen -W "export import show" -- "$cur") ) ;;
        add|scan|spell) COMPREPLY=( $(compgen -f -- "$cur") ) ;;
        examples|help) COMPREPLY=( $(compgen -W "{names}" -- "$cur") ) ;;
        lookup|l|tui|rhyme|popup|fuzzy|f|stem)
            [ "${{#cur}}" -ge 2 ] || return
            local IFS=$'\\n'
            COMPREPLY=( $(dictz suggest --no-fuzzy -n 30 -- "$cur" 2>/dev/null) ) ;;
    esac
}}
complete -o default -F _dictz dictz dct
"""
    if shell == "zsh":
        return f"""#compdef dictz dct
# dictz zsh completion — add to ~/.zshrc:  eval "$(dictz completion zsh)"
_dictz() {{
    if (( CURRENT == 2 )); then
        compadd -- {cmds}
        return
    fi
    case "${{words[2]}}" in
        enable|disable|remove|rm|move|info|reindex|dump) compadd -- ${{(f)"$(dictz dicts --names 2>/dev/null)"}} ;;
        config) compadd -- list get set reset path export import ;;
        favorites|fav) compadd -- list add remove folders clear export import ;;
        completion) compadd -- bash zsh fish powershell ;;
        watch) compadd -- on off toggle status ;;
        shortcut) compadd -- --remove --desktop-only --menu-only ;;
        sources) compadd -- list add edit remove enable disable default up down refresh export import reset ;;
        catalog) compadd -- search show languages updates build check preview ;;
        downloads) compadd -- list clear ;;
        online) compadd -- list test ask add remove for on off ;;
        setup) compadd -- export import show ;;
        examples|help) compadd -- {names} ;;
        lookup|l|tui|rhyme|popup|fuzzy|f|stem)
            (( ${{#words[CURRENT]}} >= 2 )) && compadd -U -- ${{(f)"$(dictz suggest --no-fuzzy -n 30 -- "${{words[CURRENT]}}" 2>/dev/null)"}} ;;
        *) _files ;;
    esac
}}
compdef _dictz dictz dct
"""
    if shell == "fish":
        lines = ["# dictz fish completion — save as ~/.config/fish/completions/dictz.fish",
                 "complete -c dictz -f"]
        for c, desc in COMMANDS:
            lines.append(f"complete -c dictz -n '__fish_use_subcommand' -a {c} -d '{desc.replace(chr(39), '')}'")
        lines.append(f"complete -c dictz -n '__fish_seen_subcommand_from {dict_cmds}' "
                     "-a '(dictz dicts --names 2>/dev/null)'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from config' "
                     "-a 'list get set reset path export import'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from favorites fav' -a 'list add remove folders clear export import'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from completion' -a 'bash zsh fish powershell'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from watch' -a 'on off toggle status'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from shortcut' -l remove -l desktop-only -l menu-only")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from sources' "
                     "-a 'list add edit remove enable disable default up down refresh export import reset'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from catalog' "
                     "-a 'search show languages updates build check preview'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from downloads' -a 'list clear'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from online' -a 'list test ask add remove for on off'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from setup' -a 'export import show'")
        lines.append(f"complete -c dictz -n '__fish_seen_subcommand_from examples help' -a '{names}'")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from lookup l tui rhyme popup fuzzy f stem' "
                     "-a '(dictz suggest --no-fuzzy -n 30 -- (commandline -ct) 2>/dev/null)'")
        lines.append("complete -c dct -w dictz")
        lines.append("complete -c dictz -n '__fish_seen_subcommand_from add scan spell' -F")
        return "\n".join(lines) + "\n"
    if shell == "powershell":
        quoted = ", ".join(f"'{c}'" for c in sorted({c for c, _ in COMMANDS} | set(ALIASES)))
        return f"""# dictz PowerShell completion — add to $PROFILE:  dictz completion powershell | Out-String | Invoke-Expression
Register-ArgumentCompleter -Native -CommandName dictz, dct -ScriptBlock {{
    param($wordToComplete, $commandAst, $cursorPosition)
    $words = $commandAst.CommandElements | ForEach-Object {{ $_.ToString() }}
    if ($words.Count -le 2) {{
        @({quoted}) | Where-Object {{ $_ -like "$wordToComplete*" }} |
            ForEach-Object {{ [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }}
        return
    }}
    switch ($words[1]) {{
        {{ $_ -in 'enable','disable','remove','rm','move','info','reindex','dump' }} {{
            dictz dicts --names | Where-Object {{ $_ -like "$wordToComplete*" }} |
                ForEach-Object {{ [System.Management.Automation.CompletionResult]::new("'$_'", $_, 'ParameterValue', $_) }}
        }}
        {{ $_ -in 'lookup','l','tui','rhyme','popup','fuzzy','f','stem' }} {{
            if ($wordToComplete.Length -ge 2) {{
                dictz suggest --no-fuzzy -n 30 -- $wordToComplete |
                    ForEach-Object {{ [System.Management.Automation.CompletionResult]::new("'$($_ -replace "'", "''")'", $_, 'ParameterValue', $_) }}
            }}
        }}
        {{ $_ -in 'examples','help' }} {{ @({quoted}) | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'config' {{ @('list','get','set','reset','path','export','import') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'completion' {{ @('bash','zsh','fish','powershell') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'watch' {{ @('on','off','toggle','status') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'shortcut' {{ @('--remove','--desktop-only','--menu-only') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'sources' {{ @('list','add','edit','remove','enable','disable','default','up','down','refresh','export','import','reset') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'catalog' {{ @('search','show','languages','updates','build','check','preview') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'downloads' {{ @('list','clear') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'online' {{ @('list','test','ask','add','remove','for','on','off') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
        'setup' {{ @('export','import','show') | Where-Object {{ $_ -like "$wordToComplete*" }} }}
    }}
}}
"""
    raise SystemExit("error: shell must be bash, zsh, fish or powershell")


def cmd_completion(ctx: Ctx, args) -> int:
    sys.stdout.write(completion_script(args.shell))
    return 0


def _run_line(line: str) -> None:
    """A command typed in the shell; its end is not the shell's end."""
    from .cli_terminal import split_line

    try:
        main(split_line(line))
    except SystemExit as e:
        if isinstance(e.code, str):
            print(e.code)


def cmd_shell(ctx: Ctx, args) -> int:
    qm = ctx.qm()
    with contextlib.suppress(ImportError):  # line editing, history; Tab completes words and commands
        import readline

        def complete(text: str, state: int) -> str | None:
            if state == 0:
                found[:] = ([f":{c}" for c in sorted(COMMAND_NAMES) if c.startswith(text[1:])] if text.startswith(":")
                            else [s.word for s in qm.suggest(text, 30) if not s.fuzzy] if len(text) > 1 else [])
            return found[state] if state < len(found) else None

        found: list[str] = []
        readline.set_completer_delims("")
        readline.set_completer(complete)
        readline.parse_and_bind("tab: complete")
    out = Out(_use_color(args))
    n = len(qm.loaded_names())
    print(f"dictz {__version__} — {n} dictionaries. Type a word; :help for commands, :q to quit.")
    while True:
        try:
            line = input("dictz> ").strip()
        except (EOFError, KeyboardInterrupt):
            print()
            return 0
        if not line:
            continue
        if line in (":q", ":quit", ":exit"):
            return 0
        if line in (":h", ":help", "?"):
            print(":fuzzy WORD   did-you-mean candidates\n:suggest P    prefix suggestions\n"
                  ":dicts        list dictionaries\n:random       random article\n"
                  ":COMMAND …    any dictz command (:stats, :favorites add WORD, :gloss …)\n:q            quit")
            continue
        if line.startswith(":fuzzy "):
            for w, s in qm.fuzzy(line[7:].strip()):
                print(f"{s:6.2f}  {w}")
            continue
        if line.startswith(":suggest "):
            for s in qm.suggest(line[9:].strip(), 30):
                print(("≈ " if s.fuzzy else "") + s.word)
            continue
        if line == ":dicts":
            for name in qm.loaded_names():
                print(("  " if qm.is_enabled(name) else "- ") + name)
            continue
        if line == ":random":
            e = qm.random_entry()
            if e:
                print_articles([e], out)
            continue
        if line.startswith(":") and len(line) > 1:
            if line[1:].split()[0] not in COMMAND_NAMES:
                near = _near_command(line[1:].split()[0])
                print(f"No such command: {line.split()[0]}" + (f" (:{near}?)" if near else ""))
                continue
            ctx.close()  # the command may change the list of dictionaries
            _run_line(line[1:])
            qm = ctx.qm()
            continue
        entries = qm.search(line, exact=True) or qm.search(line, exact=False)
        if entries:
            if sys.stdout.isatty():
                from .cli_terminal import show_articles

                show_articles(entries, out, None)
            else:
                print_articles(entries, out)
            if ctx.prefs["history.enabled"]:
                ctx.history.record(line)
        else:
            cands = qm.fuzzy(line)
            print(out.err(f"No results for '{line}'.")
                  + (" Did you mean: " + ", ".join(w for w, _ in cands) if cands else ""))


def cmd_update(ctx: Ctx, args) -> int:
    from .core.updater import run_update

    return run_update(check_only=args.check, assume_yes=args.yes)


def _start_detached(extra: list[str]) -> bool:
    """Start the window in the background (``dictz gui …``)."""
    import subprocess

    if getattr(sys, "frozen", False):
        cmd = [sys.executable, "gui", *extra]
    else:
        cmd = [sys.executable, "-m", "dictz", "gui", *extra]
    kw: dict = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    if sys.platform == "win32":
        kw["creationflags"] = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    else:
        kw["start_new_session"] = True
    try:
        subprocess.Popen(cmd, **kw)  # noqa: S603
        return True
    except OSError as exc:
        print(f"error: cannot start dictz: {exc}", file=sys.stderr)
        return False


def cmd_show(ctx: Ctx, args) -> int:
    from .core.instance import send

    answer = send(ctx.data_dir, {"cmd": "show"})
    if answer and answer.get("ok"):
        return 0
    print("dictz is not running; starting it.")
    return 0 if _start_detached([]) else 1


def cmd_popup(ctx: Ctx, args) -> int:
    from .core.instance import send

    word = " ".join(args.word).strip()
    answer = send(ctx.data_dir, {"cmd": "popup", "word": word})
    if answer and answer.get("ok"):
        return 0
    if answer:
        print(f"error: {answer.get('error', 'failed')}", file=sys.stderr)
        return 1
    print("dictz is not running; starting it.")
    return 0 if _start_detached(["--popup", word]) else 1


def cmd_watch(ctx: Ctx, args) -> int:
    from .core.instance import send

    answer = send(ctx.data_dir, {"cmd": "scan", "state": args.state})
    if not answer:
        print("error: dictz is not running (start it with `dictz` or `dictz show`)", file=sys.stderr)
        return 1
    if not answer.get("ok"):
        print(f"error: {answer.get('error', 'failed')}", file=sys.stderr)
        return 1
    print("scanning: " + ("on" if answer.get("scan") else "off"))
    return 0


def cmd_shortcut(ctx: Ctx, args) -> int:
    from .core.desktop import create_shortcuts, remove_shortcuts

    desktop = not args.menu_only
    menu = not args.desktop_only
    try:
        if args.remove:
            paths = remove_shortcuts(desktop, menu)
            for p in paths:
                print(f"removed: {p}")
            if not paths:
                print("No dictz shortcuts found.")
            return 0
        paths = create_shortcuts(ctx.data_dir, desktop, menu)
    except (OSError, RuntimeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    for p in paths:
        print(f"created: {p}")
    if not paths:
        print("No desktop or menu folder found.")
        return 1
    return 0


def cmd_selftest(ctx: Ctx, args) -> int:
    from .selftest import run

    return run()


# --------------------------------------------------------------------- parser

def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog=program_name(),
        description=f"dictz {__version__} — offline dictionary (StarDict, DSL, Babylon). "
                    "Without a command the window opens.",
        epilog="`dct` is the short name of `dictz`. Same commands in the Rust edition "
               "(cargo install dictz). `dictz <command> --help` for details.",
    )
    p.add_argument("-v", "-V", "--version", action="store_true",
                   help="print the version and exit (also --Version, -version)")
    p.add_argument("--selftest", action="store_true", help=argparse.SUPPRESS)
    p.add_argument("--data-dir", metavar="DIR", help="use another data folder (also DICTZ_DATA_DIR)")
    p.add_argument("--no-color", action="store_true", help="no colors (also NO_COLOR)")
    sub = p.add_subparsers(dest="command", metavar="<command>")

    def add(name: str, aliases: list[str] | None = None):
        helptext = dict(COMMANDS)[name]
        return sub.add_parser(name, aliases=aliases or [], help=helptext, description=helptext)

    g = add("gui")
    g.add_argument("files", nargs="*", help="dictionary files to add first")
    g.add_argument("--popup", metavar="WORD", help="open the scan popup with WORD (empty = clipboard)")

    lk = add("lookup", ["l"])
    lk.add_argument("word", nargs="*")
    lk.add_argument("-d", "--dict", action="append", metavar="NAME", help="only this dictionary (repeatable)")
    lk.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")
    lk.add_argument("-p", "--prefix", action="store_true", help="all headwords starting with WORD")
    lk.add_argument("-f", "--fuzzy", action="store_true", default=None,
                    help="when nothing matches, show the closest headword's article")
    lk.add_argument("--no-fuzzy", dest="fuzzy", action="store_false", help="no did-you-mean list")
    lk.add_argument("-n", "--limit", type=int, default=None, metavar="N", help="at most N articles")
    lk.add_argument("--json", action="store_true", help="JSON output")
    lk.add_argument("--format", choices=["text", "brief", "json", "tsv", "csv", "md", "html"],
                    help="shape of the output")
    lk.add_argument("-b", "--brief", action="store_true", help="one line per word: --format brief")
    lk.add_argument("--file", metavar="FILE", help="look up every line of FILE (- = the input)")
    lk.add_argument("-o", "--online", action="store_true", help="ask the online sources too (see `dictz online`)")
    lk.add_argument("--plain", action="store_true", help="on a terminal too: no wrapping, no pager")
    lk.add_argument("--pager", action=argparse.BooleanOptionalAction, default=None,
                    help="long articles page by page (default: when they do not fit)")
    lk.add_argument("--html", action="store_true", help="print the raw HTML definitions")
    lk.add_argument("--no-history", action="store_true", help="do not record in the history")
    lk.add_argument("--verbose", action="store_true", help="counts and timing on stderr")
    lk.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    sg = add("suggest", ["s"])
    sg.add_argument("prefix", nargs="+")
    sg.add_argument("-n", "--limit", type=int, default=30, metavar="N")
    sg.add_argument("--no-fuzzy", action="store_true", help="prefix matches only")
    sg.add_argument("--json", action="store_true")

    fz = add("fuzzy", ["f"])
    fz.add_argument("word", nargs="+")
    fz.add_argument("-n", "--limit", type=int, default=None, metavar="N")
    fz.add_argument("-c", "--cutoff", type=float, default=None, metavar="PCT", help="minimum similarity 0–100")
    fz.add_argument("--json", action="store_true")

    gs = add("gloss")
    gs.add_argument("text", nargs="+", help="the sentence, or - to read it from the input")
    gs.add_argument("-d", "--dict", action="append", metavar="NAME", help="only this dictionary (repeatable)")
    gs.add_argument("--json", action="store_true")
    gs.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    rd = add("random")
    rd.add_argument("-d", "--dict", metavar="NAME")
    rd.add_argument("--day", action="store_true", help="the word of the day: the same one until midnight")
    rd.add_argument("--json", action="store_true")
    rd.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    ds = add("dicts", ["ls"])
    ds.add_argument("--json", action="store_true")
    ds.add_argument("--names", action="store_true", help="names only, one per line")
    ds.add_argument("--export", metavar="FILE", help="write the list (with licences) to FILE")
    ds.add_argument("--format", dest="export_format", choices=["csv", "json", "txt"],
                    help="for --export (default: by the file's extension)")
    ds.add_argument("--from", dest="lang_from", metavar="LANG", help="only dictionaries from this language (en)")
    ds.add_argument("--to", dest="lang_to", metavar="LANG", help="only dictionaries into this language (tr)")
    ds.add_argument("--both", action="store_true", help="with --from / --to: the other direction too")
    ds.add_argument("--kind", choices=["bilingual", "monolingual", "thesaurus", "encyclopedia", "unknown"])

    pr = add("pairs")
    pr.add_argument("--matrix", action="store_true", help="rows = from, columns = to")
    pr.add_argument("--enabled", action="store_true", help="enabled dictionaries only")
    pr.add_argument("--json", action="store_true")

    lg = add("langs")
    lg.add_argument("name", metavar="NAME")
    lg.add_argument("lang_from", nargs="?", metavar="FROM", help="e.g. en")
    lg.add_argument("lang_to", nargs="?", metavar="TO", help="e.g. tr")
    lg.add_argument("--kind", choices=["bilingual", "monolingual", "thesaurus", "encyclopedia", "unknown"])
    lg.add_argument("--clear", action="store_true", help="find them from the file and name again")
    lg.add_argument("--json", action="store_true")

    ad = add("add")
    ad.add_argument("paths", nargs="+", metavar="PATH", help="dictionary files or folders")
    ad.add_argument("-r", "--recursive", action="store_true", help="search folders recursively")
    ad.add_argument("--reindex", action="store_true", help="rebuild the index even if known")
    ad.add_argument("--disabled", action="store_true", help="add but keep disabled")
    ad.add_argument("-j", "--jobs", type=int, default=0, metavar="N",
                    help="dictionaries read at once (default: the build_workers setting)")

    rm = add("remove", ["rm"])
    rm.add_argument("names", nargs="+", metavar="NAME")

    en = add("enable")
    en.add_argument("names", nargs="+", metavar="NAME")
    di = add("disable")
    di.add_argument("names", nargs="+", metavar="NAME")

    mv = add("move")
    mv.add_argument("name", metavar="NAME")
    mv.add_argument("where", metavar="up|down|top|bottom|POSITION")

    inf = add("info")
    inf.add_argument("target", nargs="+", metavar="NAME|FILE")
    inf.add_argument("--json", action="store_true")

    ri = add("reindex")
    ri.add_argument("names", nargs="*", metavar="NAME", help="default: all")
    ri.add_argument("-j", "--jobs", type=int, default=0, metavar="N",
                    help="dictionaries read at once (default: the build_workers setting)")

    sc = add("scan")
    sc.add_argument("folders", nargs="+", metavar="FOLDER")
    sc.add_argument("--no-recursive", action="store_true")
    sc.add_argument("--add", action="store_true", help="add the new ones")

    dp = add("dump")
    dp.add_argument("target", metavar="NAME|FILE")
    dp.add_argument("-F", "--format", choices=["tsv", "json", "txt"], default="tsv")
    dp.add_argument("-o", "--output", metavar="FILE")

    st = add("stem")
    st.add_argument("word", nargs="+")
    st.add_argument("--json", action="store_true")

    vc = add("voice")
    vc.add_argument("action", nargs="?", choices=["list", "download", "remove", "set", "say"])
    vc.add_argument("args", nargs="*", metavar="LANG|VOICE|WORD")
    vc.add_argument("-l", "--lang", metavar="LANG", help="say: the language (default: the dictionary's, or the script's)")
    vc.add_argument("-o", "--output", metavar="FILE", help="say: write the WAV instead of playing it")
    vc.add_argument("--speed", type=float, metavar="X", help="say: 0.5–2 (default: the voice.speed setting)")
    vc.add_argument("--all", action="store_true", help="list: every voice of each language")
    vc.add_argument("--json", action="store_true")

    hs = add("history")
    hs.add_argument("-n", "--limit", type=int, default=50, metavar="N")
    hs.add_argument("--json", action="store_true")
    hs.add_argument("--clear", action="store_true", help="delete all history")
    hs.add_argument("--remove", metavar="WORD", help="delete one word from the history")
    hs.add_argument("--export", metavar="FILE", help="write the history (.txt .csv .tsv .json .html .md; - = stdout)")
    hs.add_argument("--import", dest="import_", metavar="FILE", help="add the words of an exported file")
    hs.add_argument("-F", "--format", choices=["txt", "csv", "tsv", "json", "html", "md"],
                    help="file format (default: from the file name)")

    fv = add("favorites", ["fav"])
    fv.add_argument("action", nargs="?", choices=["list", "add", "remove", "folders", "clear", "export", "import"])
    fv.add_argument("words", nargs="*", metavar="WORD|FILE")
    fv.add_argument("--folder", metavar="NAME", help="list / add: only in this folder (an existing word moves there)")
    fv.add_argument("-F", "--format", choices=["txt", "csv", "tsv", "json", "html", "md"],
                    help="file format for export / import (default: from the file name)")
    fv.add_argument("-n", "--limit", type=int, default=500, metavar="N")
    fv.add_argument("--json", action="store_true")

    cf = add("config")
    cf.add_argument("action", nargs="?", choices=["list", "get", "set", "reset", "path", "export", "import"])
    cf.add_argument("key", nargs="?", metavar="KEY|FILE")
    cf.add_argument("value", nargs="?", metavar="VALUE")
    cf.add_argument("--json", action="store_true")
    cf.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    pa = add("paths")
    pa.add_argument("--json", action="store_true")

    dr = add("doctor")
    dr.add_argument("--fix", action="store_true", help="put right what can be put right")
    dr.add_argument("--dry-run", action="store_true", help="only say what --fix would do")
    dr.add_argument("--json", action="store_true", help="the problems as JSON")
    dr.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)
    add("selftest")

    up = add("update", ["upgrade"])
    up.add_argument("--check", action="store_true", help="only check, do not install")
    up.add_argument("-y", "--yes", action="store_true", help="do not ask")

    vs = add("version")
    vs.add_argument("--json", action="store_true")

    cp = add("completion")
    cp.add_argument("shell", choices=["bash", "zsh", "fish", "powershell"])

    sh = add("shell")
    sh.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    add("show")
    pp = add("popup")
    pp.add_argument("word", nargs="*", help="default: the clipboard text")
    sc2 = add("shortcut")
    sc2.add_argument("--remove", action="store_true", help="delete the shortcuts")
    sc2.add_argument("--desktop-only", action="store_true", help="only the desktop shortcut")
    sc2.add_argument("--menu-only", action="store_true", help="only the menu / Start menu entry")
    wt = add("watch")
    wt.add_argument("state", nargs="?", choices=["on", "off", "toggle", "status"], default="status")

    add_center_parsers(add)
    add_tool_parsers(add)

    add_terminal_parsers(add)

    hp = add("help")
    hp.add_argument("topic", nargs="?", metavar="COMMAND")
    return p


HANDLERS = {
    "lookup": cmd_lookup, "suggest": cmd_suggest, "fuzzy": cmd_fuzzy, "random": cmd_random, "gloss": cmd_gloss,
    "dicts": cmd_dicts, "add": cmd_add, "remove": cmd_remove, "pairs": cmd_pairs, "langs": cmd_langs,
    "enable": lambda c, a: cmd_enable(c, a, True), "disable": lambda c, a: cmd_enable(c, a, False),
    "move": cmd_move, "info": cmd_info, "reindex": cmd_reindex, "scan": cmd_scan, "dump": cmd_dump,
    "history": cmd_history, "favorites": cmd_favorites, "stem": cmd_stem, "voice": cmd_voice, "config": cmd_config, "paths": cmd_paths,
    "doctor": cmd_doctor, "selftest": cmd_selftest, "update": cmd_update, "version": cmd_version,
    "completion": cmd_completion, "shell": cmd_shell, "show": cmd_show, "popup": cmd_popup,
    "watch": cmd_watch, "shortcut": lambda c, a: cmd_shortcut(c, a),
    **CENTER_HANDLERS,
    **TOOL_HANDLERS,
    **TERMINAL_HANDLERS,
}


def is_cli_invocation(argv: list[str]) -> bool:
    """True when argv asks for a CLI command (not just files for the GUI)."""
    if not argv:
        return False
    first = argv[0]
    return first.startswith("-") or first in COMMAND_NAMES or first in VERSION_FLAGS or is_bare_word(first)


def _near_command(word: str) -> str:
    """The command a mistyped one was probably meant to be, or ""."""
    from .core import fuzzy

    hit = fuzzy.extract(word.lower(), [c for c, _ in COMMANDS], 1, 75.0)
    return hit[0][0] if hit else ""


def is_bare_word(first: str) -> bool:
    """``dct apple`` is ``dct lookup apple`` (0.4.3): the first argument is no
    command, no option and no file."""
    if not first.strip() or first.startswith("-") or first in COMMAND_NAMES:
        return False
    low = first.lower()
    if low.endswith((".ifo", ".dsl", ".dz", ".bgl", ".xdxf", ".mdx", ".slob", ".zim", ".index", ".zip")) or "/" in first or "\\" in first:
        return False
    return not Path(first).exists()


def main(argv: list[str] | None = None) -> int:
    argv = normalize_args(sys.argv[1:] if argv is None else argv)
    bare = bool(argv) and is_bare_word(argv[0])
    if bare:
        argv = ["lookup", *argv]
    parser = build_parser()
    args = parser.parse_args(argv)
    args.bare = bare
    if args.data_dir:
        os.environ["DICTZ_DATA_DIR"] = str(Path(args.data_dir).expanduser())
    if args.version:
        print(f"dictz {__version__} ({EDITION})")
        return 0
    if args.selftest:
        from .selftest import run

        return run()
    cmd = ALIASES.get(args.command, args.command)
    if cmd is None or cmd == "gui":
        from .app import run_gui

        return run_gui(getattr(args, "files", []) or [], popup=getattr(args, "popup", None))
    if cmd == "help":
        if args.topic:
            parser.parse_args([ALIASES.get(args.topic, args.topic), "--help"])
        parser.print_help()
        return 0
    if not hasattr(args, "no_color"):
        args.no_color = False
    ctx = Ctx(args)
    try:
        return HANDLERS[cmd](ctx, args) or 0
    except BrokenPipeError:
        return 0
    except KeyboardInterrupt:
        return 130
    finally:
        ctx.close()
