"""Command line of the 0.4.3 tools (same commands and output as the Rust
edition's ``dictz-rs/src/cli_tools.rs``):

    dct search WORDS…             words inside the articles
    dct words [PATTERN]           headwords by wildcard or regular expression
    dct convert SOURCE… -o FILE   convert, merge, filter, turn around, make a dictionary
    dct groups [ACTION] …         named sets of dictionaries
    dct serve                     the dictionaries as a local web service
    dct learn [LANGUAGE [TOPIC]]  the picture course: topics, words, a lesson in the terminal
    dct doctor --fix              put right what is broken
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import threading
import time
from pathlib import Path

TOOL_COMMANDS = [
    ("search", "find words inside the articles (full text)"),
    ("words", "list headwords by wildcard or regular expression"),
    ("convert", "convert, merge, filter or turn around dictionaries; make one from a word list"),
    ("groups", "named sets of dictionaries: list, show, set, add, drop, rename, delete, use"),
    ("serve", "the dictionaries as a local web page and JSON service"),
    ("learn", "learn words by topic: 28 languages, lessons, days in a row"),
    ("streak", "your days in a row: flame, calendar, medal, awards, today's tasks"),
    ("view", "how one dictionary's articles look: folded, pictures, size, font, a note"),
    ("stats", "words and disk space per dictionary, format and language pair"),
    ("report", "what a problem report says about this computer (nothing is sent)"),
]
GROUP_ACTIONS = ("list", "show", "set", "add", "drop", "rename", "delete", "use")


def _print_json(obj) -> None:
    print(json.dumps(obj, ensure_ascii=False, indent=2))


def _group(n: int) -> str:
    return f"{n:,}"


def add_parsers(add) -> None:
    from .core import convert
    from .storage import fulltext

    se = add("search")
    se.add_argument("text", nargs="*", help="words; \"a phrase\", wor* (beginning), -word (without)")
    se.add_argument("-m", "--mode", choices=fulltext.MODES, default="all",
                    help="every word (all), one of them (any), as typed (phrase), close together (near)")
    se.add_argument("-d", "--dict", action="append", metavar="NAME", help="only this dictionary (repeatable)")
    se.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")
    se.add_argument("-n", "--limit", type=int, default=20, metavar="N", help="articles per dictionary")
    se.add_argument("--build", action="store_true", help="only build the missing search indexes")
    se.add_argument("--json", action="store_true")
    se.add_argument("--no-color", action="store_true", default=argparse.SUPPRESS, help=argparse.SUPPRESS)

    wo = add("words")
    wo.add_argument("pattern", nargs="?", default="", help="text found in the word; * and ? are wildcards")
    wo.add_argument("-r", "--regex", action="store_true", help="PATTERN is a regular expression")
    wo.add_argument("-d", "--dict", action="append", metavar="NAME", help="only this dictionary (repeatable)")
    wo.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")
    wo.add_argument("-n", "--limit", type=int, default=0, metavar="N", help="at most N words")
    wo.add_argument("--count", action="store_true", help="only how many")
    wo.add_argument("--json", action="store_true")

    co = add("convert")
    co.add_argument("source", nargs="+", help="dictionary names or files; .tsv .csv .json .txt word lists too")
    co.add_argument("-o", "--output", metavar="FILE", required=True,
                    help="the new file: .ifo (StarDict), .dsl, .tsv, .csv, .json, .html, .txt")
    co.add_argument("-t", "--to", choices=convert.FORMATS, help="format, when the file name does not say")
    co.add_argument("--name", metavar="NAME", default="", help="name of the new dictionary")
    co.add_argument("--match", metavar="REGEX", default="", help="keep only headwords that match")
    co.add_argument("--words", metavar="FILE", help="keep only the headwords listed in FILE (one per line)")
    co.add_argument("--without", metavar="FILE", help="leave out the headwords listed in FILE")
    co.add_argument("--reverse", action="store_true", help="meanings become the headwords")
    co.add_argument("--no-media", action="store_true", help="do not copy pictures and sounds")
    co.add_argument("--add", action="store_true", help="add the new dictionary to dictz")

    gr = add("groups")
    gr.add_argument("action", nargs="?", default="list", choices=GROUP_ACTIONS)
    gr.add_argument("args", nargs="*", metavar="GROUP / DICTIONARY")
    gr.add_argument("--json", action="store_true")

    le = add("learn")
    le.add_argument("lang", nargs="?", default="", metavar="LANGUAGE", help="code of the language to learn: en, de, ja …")
    le.add_argument("topic", nargs="?", default="", metavar="TOPIC", help="a topic: its name or number")
    le.add_argument("--from", dest="source", default="", metavar="LANGUAGE",
                    help="language of the explanations (default: the interface language)")
    le.add_argument("-l", "--lesson", type=int, choices=(1, 2, 3), help="play this lesson of TOPIC in the terminal")
    le.add_argument("--due", action="store_true", help="the words whose time to review has come")
    le.add_argument("--json", action="store_true")
    le.add_argument("--seed", type=int, default=None, help=argparse.SUPPRESS)

    add("streak").add_argument("--json", action="store_true")

    vw = add("view")
    vw.add_argument("name", help="the dictionary")
    for flag, what in (("closed", "start folded"), ("no-images", "hide its pictures"),
                       ("rtl", "text from right to left"), ("no-fulltext", "leave it out of `dictz search`")):
        vw.add_argument(f"--{flag}", choices=("on", "off"), help=what)
    vw.add_argument("--scale", type=int, metavar="PERCENT", help="text size, 50 - 300")
    vw.add_argument("--font", metavar="NAME", help="font of its articles (\"\" = as the others)")
    vw.add_argument("--note", metavar="TEXT", help="your note above its articles")
    vw.add_argument("--voice", metavar="LANG", help="language its headwords are read in (en, tr …; off = no speaker)")
    vw.add_argument("--clear", action="store_true", help="back to the defaults")
    vw.add_argument("--json", action="store_true")

    st = add("stats")
    st.add_argument("--compact", action="store_true", help="give unused room in dictz's databases back to the disk")
    st.add_argument("--json", action="store_true")

    add("report").add_argument("--open", action="store_true", help="open the page the report is sent from")

    sv = add("serve")
    sv.add_argument("-p", "--port", type=int, default=8765, metavar="N")
    sv.add_argument("--host", default="127.0.0.1", metavar="ADDRESS",
                    help="0.0.0.0 opens it to your network (anyone there can read the dictionaries)")
    sv.add_argument("--dict-port", type=int, default=0, metavar="N",
                    help="also answer DICT clients (RFC 2229: dict, GNOME Dictionary, Emacs) here; usual port: 2628")
    sv.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")
    sv.add_argument("--open", action="store_true", help="open the page in the browser")


def cmd_report(ctx, args) -> int:
    from .core import crash, report

    edition, system, extra = report.here()
    extra += crash.summary(ctx.data_dir / crash.FOLDER)
    text = report.build(edition, system, ctx.prefs["general.language"] or "-", ctx.rows(), doctor_problems(ctx), extra)
    print(text, end="")
    if args.open:
        import webbrowser

        webbrowser.open(report.issue_url("", "\n\n---\n" + text))
    return 0


def cmd_stats(ctx, args) -> int:
    from .core import stats

    if args.compact:
        freed, busy = stats.compact(ctx.data_dir)
        print(f"freed {stats.human(freed)}" + (f", {busy} databases in use" if busy else ""), file=sys.stderr)
    st = stats.build(ctx.data_dir, ctx.index)
    if args.json:
        _print_json(st)
        return 0
    rows = st["dictionaries"]
    for d in sorted(rows, key=lambda d: (-d["words"], d["name"])):
        print(f"{_group(d['words']):>12}  {stats.human(d['files']):>7} + {stats.human(d['data']):<7}  "
              f"{d['pair'] or '—':<9}  {d['format']:<9} {d['name']}{'' if d['on'] else '  (off)'}")
    print()
    for key, title in (("format", "format"), ("pair", "languages")):
        print(f"{title}:")
        for k, n, w in stats.totals(st, key):
            print(f"  {k or '—':<10} {n:>4}  {_group(w):>12} words")
    files, data = sum(d["files"] for d in rows), sum(d["data"] for d in rows)
    print(f"\n{len(rows)} dictionaries, {_group(sum(d['words'] for d in rows))} words; files {stats.human(files)}, "
          f"made by dictz {stats.human(data)}, databases {stats.human(st['databases'])}")
    return 0


def cmd_view(ctx, args) -> int:
    """What is set for one dictionary alone (:mod:`dictz.core.look`)."""
    (name,) = ctx.resolve_names([args.name])
    reg = ctx.index.registry
    view = {} if args.clear else dict((reg.get(name) or {}).get("view", {}))
    for key in ("closed", "no_images", "rtl", "no_fulltext"):
        value = getattr(args, key)
        if value is not None:
            view[key] = value == "on"
    for key in ("scale", "font", "note", "voice"):
        value = getattr(args, key)
        if value is not None:
            view[key] = value
    if args.clear or any(getattr(args, k) is not None
                         for k in ("closed", "no_images", "rtl", "no_fulltext", "scale", "font", "note", "voice")):
        reg.set_view(name, view)
    view = (reg.get(name) or {}).get("view", {})
    if args.json:
        _print_json({"name": name, "view": view})
        return 0
    print(name)
    for key, value in view.items():
        print(f"  {key.replace('_', '-')}: {'on' if value is True else value}")
    if not view:
        print("  as the others")
    return 0


def group_names(ctx, group: str) -> list[str]:
    """The dictionaries of a group, in list order."""
    from .core.groups import Groups

    g = Groups(ctx.data_dir)
    name = g.find(group)
    if name is None:
        raise SystemExit(f"error: no group named {group!r} (see `dictz groups`)")
    ids = set(g.ids(name))
    return [r["name"] for r in ctx.rows() if r["id"] in ids and r["enabled"]]


def _chosen(ctx, args) -> list[str] | None:
    names = ctx.resolve_names(args.dict) if getattr(args, "dict", None) else None
    if args.group:
        inside = group_names(ctx, args.group)
        names = inside if names is None else [n for n in names if n in inside]
    return names


# ------------------------------------------------------------------ search

def _progress(name: str, done: int, total: int) -> None:
    if sys.stderr.isatty():
        end = "\n" if done >= total else ""
        print(f"\rindexing {name}: {done * 100 // max(1, total)}%", end=end, file=sys.stderr, flush=True)


def cmd_search(ctx, args) -> int:
    from .cli import Out, _use_color
    from .storage import fulltext

    qm = ctx.qm(_chosen(ctx, args))
    rows = [(qm.dict_id(n), n) for n in qm.loaded_names()]
    if args.build:
        n = 0
        for i, name in rows:
            if not fulltext.is_ready(ctx.data_dir, i):
                n += fulltext.build(ctx.data_dir, i, lambda d, t, nm=name: _progress(nm, d, t))
        print(f"{_group(n)} articles indexed")
        return 0
    text = " ".join(args.text)
    if not text.strip():
        print("error: search needs WORDS", file=sys.stderr)
        return 2
    hits = fulltext.search(ctx.data_dir, rows, text, args.mode, max(1, args.limit), _progress)
    if args.json:
        _print_json([{"dictionary": h.dictionary, "headword": h.headword,
                      "snippet": h.snippet.replace(fulltext.OPEN, "").replace(fulltext.CLOSE, "")} for h in hits])
        return 0 if hits else 1
    out = Out(_use_color(args))
    if not hits:
        print(out.err(f"Nothing found for '{text}'."), file=sys.stderr)
        return 1
    last = None
    for h in hits:
        if h.dictionary != last:
            last = h.dictionary
            print(out.head(f"== {last} =="))
        a, b = ("\x1b[1;33m", "\x1b[0m") if out.color else ("", "")
        print(f"{out.bold(h.headword)}: " + h.snippet.replace(fulltext.OPEN, a).replace(fulltext.CLOSE, b))
    return 0


def cmd_words(ctx, args) -> int:
    from .core import matching

    qm = ctx.qm(_chosen(ctx, args))
    words = qm.all_headwords()
    pat = args.pattern.strip()
    if args.regex and pat:
        try:
            re.compile(pat, re.IGNORECASE)
        except re.error:
            print(f"error: not a valid regular expression: {pat}", file=sys.stderr)
            return 2
        words = matching.regex_matches(pat, words, len(words))
    elif matching.has_wildcard(pat):
        low = pat.lower()
        words = [w for w in words if matching.wildcard_match(low, w.lower())]
    elif pat:
        low = pat.lower()
        words = [w for w in words if low in w.lower()]
    if args.limit > 0:
        words = words[:args.limit]
    if args.count:
        print(len(words))
    elif args.json:
        _print_json(words)
    else:
        for w in words:
            print(w)
    return 0 if words else 1


# ------------------------------------------------------------------ convert

def _book(ctx, source: str):
    """A file, a word list or a dictionary of the list."""
    from .cli import _open_known
    from .core import convert
    from .core.media import MediaResolver

    path = Path(source).expanduser()
    if path.is_file():
        if convert.is_word_list(path):
            text = path.read_bytes().decode("utf-8", "replace")
            return convert.read_list(text, path.suffix[1:].lower(), path.stem)
        path = path.absolute()
    elif not convert.is_word_list(path):
        (name,) = ctx.resolve_names([source])
        path = Path(ctx.index.get_dictionary(name)["path"])
    else:
        raise SystemExit(f"error: no such file: {source}")
    d = _open_known(ctx, path, ctx.index.registry.by_path(path))
    return convert.from_dictionary(d, MediaResolver(path).read)


def _word_set(file: str | None) -> set[str] | None:
    if not file:
        return None
    try:
        text = Path(file).expanduser().read_bytes().decode("utf-8", "replace")
    except OSError as e:
        raise SystemExit(f"error: {file}: {e.strerror}") from None
    return {ln.strip().lower() for ln in text.lstrip("\ufeff").splitlines() if ln.strip()}


def cmd_convert(ctx, args) -> int:
    from .core import convert

    fmt = args.to or convert.format_for(args.output)
    if fmt is None:
        print("error: which format? End the file name in .ifo .dsl .tsv .csv .json .html .txt or use --to",
              file=sys.stderr)
        return 2
    try:
        books = [_book(ctx, s) for s in args.source]
        book = convert.merge(books, args.name)
        if args.match or args.words or args.without:
            book = convert.keep(book, args.match, _word_set(args.words), _word_set(args.without))
        if args.reverse:
            book = convert.reverse(book, args.name)
        if not book.entries:
            print("error: nothing to write: no entries", file=sys.stderr)
            return 1
        path, media = convert.write(book, Path(args.output).expanduser(), fmt, not args.no_media)
    except re.error:
        print(f"error: not a valid regular expression: {args.match}", file=sys.stderr)
        return 2
    except (OSError, ValueError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    extra = f", {_group(len(book.synonyms))} synonyms" if book.synonyms else ""
    extra += f", {_group(media)} media files" if media else ""
    print(f"wrote {path}: {_group(len(book.entries))} entries{extra}")
    if args.add:
        if fmt not in ("stardict", "dsl"):
            print("error: --add needs a .ifo or .dsl file", file=sys.stderr)
            return 2
        print(f"added: {convert.add_to(ctx.qm([]), book, path)}")
    return 0


# ------------------------------------------------------------------ groups

def cmd_groups(ctx, args) -> int:
    from .core.groups import Groups

    g = Groups(ctx.data_dir)
    names = {r["id"]: r["name"] for r in ctx.rows()}

    def inside(name: str) -> list[str]:
        ids = set(g.ids(name))
        return [n for i, n in names.items() if i in ids]

    if args.action == "list":
        if args.json:
            _print_json([{"name": n, "active": n == g.active, "dictionaries": inside(n)} for n in g.names()])
        elif not g.items:
            print("No groups. Make one: dictz groups set NAME DICTIONARY…")
        else:
            for n in g.names():
                print(f"{'*' if n == g.active else ' '} {n}  ({len(inside(n))})")
        return 0
    if args.action == "use" and not args.args:
        g.set_active("")
        print("searching every dictionary")
        return 0
    if not args.args:
        print(f"error: groups {args.action} needs a GROUP", file=sys.stderr)
        return 2
    wanted, rest = args.args[0], args.args[1:]
    name = g.find(wanted)
    if name is None and args.action not in ("set", "add"):
        print(f"error: no group named {wanted!r} (see `dictz groups`)", file=sys.stderr)
        return 1
    name = name or wanted.strip()
    if args.action == "show":
        if args.json:
            _print_json(inside(name))
        else:
            for n in inside(name):
                print(n)
        return 0
    if args.action == "use":
        g.set_active(name)
        print(f"active group: {name}")
        return 0
    if args.action == "delete":
        g.delete(name)
        print(f"deleted: {name}")
        return 0
    if args.action == "rename":
        if len(rest) != 1 or not g.rename(name, rest[0]):
            print("error: groups rename needs GROUP NEW-NAME (a name not in use)", file=sys.stderr)
            return 2
        print(f"renamed: {name} -> {rest[0].strip()}")
        return 0
    by_name = {n: i for i, n in names.items()}
    ids = [by_name[n] for n in ctx.resolve_names(rest)]
    if not ids:
        print(f"error: groups {args.action} needs GROUP DICTIONARY…", file=sys.stderr)
        return 2
    getattr(g, args.action)(name, ids)
    print(f"{name}: {len(inside(name))} dictionaries")
    return 0


# ------------------------------------------------------------------ serve

def cmd_serve(ctx, args) -> int:
    from .cli import _forms
    from .core import serve

    qm = ctx.qm(group_names(ctx, args.group) if args.group else None)
    p = ctx.prefs
    service = serve.Service(qm, ctx.data_dir, float(p["search.fuzzy_cutoff"]), lambda w: _forms(p, w))
    try:
        srv = serve.make_server(service, args.host, args.port)
    except OSError as e:
        print(f"error: cannot listen on {args.host}:{args.port}: {e.strerror}", file=sys.stderr)
        return 1
    ask = None
    if args.dict_port:
        from .core import dictserve

        try:
            ask = dictserve.make_server(service, args.host, args.dict_port)
        except OSError as e:
            srv.server_close()
            print(f"error: cannot listen on {args.host}:{args.dict_port}: {e.strerror}", file=sys.stderr)
            return 1
        threading.Thread(target=ask.serve_forever, daemon=True).start()
    shown = "127.0.0.1" if args.host in ("0.0.0.0", "::") else args.host
    url = f"http://{shown}:{srv.server_address[1]}/"
    print(f"dictz: {len(qm.loaded_names())} dictionaries at {url}  (Ctrl+C stops it)", flush=True)
    if ask is not None:
        print(f"dictz: DICT protocol at dict://{shown}:{ask.server_address[1]}/", flush=True)
    if args.open:
        import webbrowser

        webbrowser.open(url)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        print()
    finally:
        srv.server_close()
        if ask is not None:
            ask.shutdown()
            ask.server_close()
    return 0


# ------------------------------------------------------------------ doctor

def doctor_problems(ctx) -> list:
    from .core import repair

    out = [repair.Problem("part", p.package.split(">")[0], p.use, "install it", p.module)
           for p in repair.missing_parts()]
    folders = [f for f in ctx.prefs["dictionaries.folders"] if str(f).strip()]
    return out + repair.check_data(ctx.data_dir, ctx.rows(), folders)


def fix_problems(ctx, problems: list, out) -> int:
    """Fix what can be; returns how many are left."""
    from .core import repair

    left = 0
    parts = [p for p in repair.PARTS if any(x.kind == "part" and x.target == p.module for x in problems)]
    if parts:
        cmd = repair.install_command(parts)
        if cmd is None:
            print("  this copy cannot install parts by itself: download the newest one (dictz update)")
            left += len(parts)
        else:
            print("  " + " ".join(cmd))
            ok = repair.install_parts(parts, lambda ln: print(f"    {ln}"))
            left += 0 if ok else len(parts)

    def reopen(name: str) -> None:
        qm = ctx.qm([])
        row = ctx.index.get_dictionary(name)
        d, _built = qm.open_cached(row["path"], ctx.data_dir)
        d.metadata.name = name
        ctx.index.register_dictionary(d)
        ctx.index.index_dictionary(d)
        d.close()

    for p in problems:
        if p.kind == "part":
            continue
        try:
            ok = bool(p.fix) and repair.fix_data(p, ctx.index, reopen)
        except Exception as e:  # noqa: BLE001 — one that cannot be fixed must not stop the rest
            print(out.err(f"  {p.name}: {e}"))
            ok = False
        left += 0 if ok else 1
        if ok:
            print(f"  fixed: {p.kind} {p.name}")
    return left


# ------------------------------------------------------------------ learn

def cmd_learn(ctx, args) -> int:
    from .core import course as crs
    from .core import i18n

    course = crs.load()
    p = crs.Progress(ctx.data_dir)
    for code in (args.lang, args.source):
        if code and not course.has(code):
            print(f"error: no course for {code!r}; there are: {' '.join(x for x, _ in course.langs)}", file=sys.stderr)
            return 1
    if not args.lang and not args.due:
        if args.json:
            _print_json([{"lang": x, "name": n, "learnt": p.learnt(x), "chosen": x == p.lang} for x, n in course.langs])
            return 0
        for x, n in course.langs:
            k = p.learnt(x)
            print(f"{'*' if x == p.lang else ' '} {x:<4} {n}" + (f"  ({k} learnt)" if k else ""))
        print("\nTopics of a language: dictz learn LANGUAGE")
        return 0
    lang = args.lang or p.lang
    if not lang:
        print("error: which language? For example: dictz learn en", file=sys.stderr)
        return 2
    native = args.source or crs.explained_in(course, lang, i18n.current())

    def rows(words) -> None:
        if args.json:
            _print_json([{"word": w.of(lang), "reading": w.reading(lang), "meaning": w.of(native)} for w in words])
            return
        for w in words:
            r = w.reading(lang)
            print(w.of(lang) + (f" [{r}]" if r else "") + f" = {w.of(native)}")

    if args.due:
        rows(p.due(course, lang))
        return 0
    if not args.topic:
        if args.json:
            _print_json([{"topic": u.id, "title": i18n.t(u.title), "words": len(u.words),
                          "stars": [p.stars_of(lang, u.id, k) for k in range(crs.LESSONS)]} for u in course.units])
            return 0
        print(f"{course.name(lang)}: {p.learnt(lang)} learnt, {p.streak_now()} days in a row")
        for i, u in enumerate(course.units, 1):
            stars = " ".join("*" * n + "-" * (3 - n) for n in (p.stars_of(lang, u.id, k) for k in range(crs.LESSONS)))
            print(f"{i:>2}  {stars}  {u.id:<11} {i18n.t(u.title)}")
        print(f"\nA lesson: dictz learn {lang} TOPIC --lesson 1")
        return 0
    unit = course.unit(args.topic)
    if unit is None:
        print(f"error: no topic {args.topic!r} (see `dictz learn {lang}`)", file=sys.stderr)
        return 1
    if args.lesson is None:
        rows(unit.words)
        return 0
    seed = args.seed if args.seed is not None else int(time.time())
    return _lesson(crs, p, unit, args.lesson - 1, lang, native, seed)


def _lesson(crs, p, unit, lesson: int, lang: str, native: str, seed: int) -> int:
    """A lesson in the terminal: numbers to choose, words to type."""
    steps = [s for s in crs.plan(unit, lesson, lang, seed, voice=False) if s.ask != "match"]
    dice = crs.Dice(seed + 1)
    asked = right = 0
    i = 0
    while i < len(steps):
        s = steps[i]
        i += 1
        word, meaning = s.word.of(lang), s.word.of(native)
        if s.ask == "meet":
            r = s.word.reading(lang)
            print(f"\n  {word}" + (f" [{r}]" if r else "") + f" = {meaning}")
            continue
        if s.ask == "build":
            print(f"\n{meaning} = ?   ({' '.join(s.letters)})")
        else:
            shown = [o.of(native if s.ask == "picture" else lang) for o in s.options]
            print(f"\n{word if s.ask == 'picture' else meaning} = ?")
            print("   " + "   ".join(f"{k}) {x}" for k, x in enumerate(shown, 1)))
        print("> ", end="", flush=True)
        line = sys.stdin.readline()
        if not line:
            print("\nstopped")
            p.save()
            return 0
        line = line.strip()
        if s.ask == "build":
            ok = crs.same(line, word)
        else:
            ok = line == str(next(k for k, o in enumerate(s.options, 1) if o.id == s.word.id))
        if not s.again:
            asked += 1
            right += ok
        p.grade(lang, word, ok)
        if ok:
            print("right")
        else:
            print(f"no: {word} = {meaning}")
            steps.append(crs.step(s.ask, s.word, unit, lang, dice, again=True))
    stars = crs.stars_for(right, asked)
    p.lang = lang
    p.finish(lang, unit.id, lesson, stars)
    event = p.round_over(lesson=True)
    p.save()
    print(f"\n{'*' * stars}{'-' * (3 - stars)}  {right} of {asked} right")
    print_event(event)
    return 0


def print_event(e) -> None:
    """What the day that was just done brought."""
    if e is None:
        return
    print(f"Today counts: {e.streak} days in a row" + (f" - {e.badge} days, a badge!" if e.badge else ""))
    if e.saved:
        print(f"{e.saved} missed days covered by a streak saver")
    if e.freeze:
        print("A streak saver earned: it covers a day you miss")
    if e.back:
        print(f"Your {e.back} days came back")


FLAME_NAMES = ("no flame yet", "spark", "flame", "blue flame", "purple flame", "golden flame")
MEDAL_NAMES = ("no medal yet", "bronze", "silver", "gold")
AWARD_NAMES = {"row": "longest row", "days": "days learned", "words": "words learned",
               "looked": "learned from look-ups", "answers": "words answered", "whole": "whole days"}


def cmd_streak(ctx, args) -> int:
    """The days in a row, the last weeks, the month's medal, the awards and
    what is left for today."""
    from datetime import date

    from .core import course as crs
    from .core import streak as rules

    p = crs.Progress(ctx.data_dir)
    row, today = p.row, date.today().toordinal()
    lang = p.lang if crs.load().has(p.lang) else ""
    tasks = row.tasks(len(p.due(crs.load(), lang)) if lang else 0, len(p.looked_words(ctx.history.history_items(300))))
    monday = today - (today - 1) % 7
    days = range(monday - 21, today + 1)
    squares = [row.day(n, today) for n in days]
    now, goal, lost = row.now(today), row.goal(today)[1], row.rescue(today)
    d = date.today()
    done, whole, medal = row.month(d.year, d.month)
    week, before = row.week(today), row.week(today, 1)
    awards = [(k, v, *rules.steps(k, v)) for k, v in p.values().items()]
    if args.json:
        _print_json({"days": now, "longest": row.best, "freezes": row.left(today), "today": row.done(today),
                     "answers": p.today, "goal": p.goal, "next_badge": row.next_badge(),
                     "tasks": [{"task": n, "done": k, "of": of} for n, k, of in tasks], "last_weeks": squares,
                     "flame": rules.flame(now), "next_mark": goal, "comes_back": lost,
                     "month": {"days": done, "whole": whole, "medal": medal}, "week": week, "last_week": before,
                     "awards": [{"award": k, "count": v, "step": n, "next": to} for k, v, n, _, to in awards]})
        return 0
    print(f"{now} days in a row ({FLAME_NAMES[rules.flame(now)]}), the longest {row.best}, savers {row.left(today)}")
    if goal:
        print(f"next mark: {goal} days")
    if lost:
        print(f"your {lost} days can still come back: {min(p.today, rules.BACK)} of {rules.BACK} words today")
    print("\n  Mo Tu We Th Fr Sa Su")
    marks = ["*" if k < 0 else "O" if rules.iso(n) in row.whole else "x" if k else "."
             for n, k in zip(days, squares, strict=True)]
    for i in range(0, len(marks), 7):
        print("".join(f"  {m}" for m in marks[i:i + 7]))
    print("\nx = done, O = every task done, * = covered by a streak saver")
    print(f"this month: {done} days, {whole} whole, {MEDAL_NAMES[medal]}")
    print(f"this week: {sum(week)} words, last week {sum(before)}")
    print("\nawards")
    for name, value, _, last, to in awards:
        full = min(10 * (value - last) // (to - last), 10) if to else 10
        print(f"  {AWARD_NAMES[name]:<22} [{'#' * full}{'-' * (10 - full)}] {value}" + (f" / {to}" if to else ""))
    print(f"\ntoday: {'done' if row.done(today) else 'not done yet'}, {p.today} of {p.goal} words")
    names = {"review": "old words", "looked": "words you looked up", "lesson": "a lesson"}
    for n, k, of in tasks:
        print(f"  [{'x' if k >= of else ' '}] {names[n]} {k}/{of}")
    print("\nA lesson: dictz learn; the words you looked up: dictz cards --looked")
    return 0


HANDLERS = {"search": cmd_search, "words": cmd_words, "convert": cmd_convert, "groups": cmd_groups,
            "serve": cmd_serve, "learn": cmd_learn, "streak": cmd_streak, "view": cmd_view, "stats": cmd_stats,
            "report": cmd_report}
