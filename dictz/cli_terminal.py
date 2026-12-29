"""The commands of 0.4.5 that make the terminal a place to work in: the
full-screen dictionary, cards, spelling, rhymes, anagrams, examples. The Rust
edition: ``dictz-rs/src/cli_terminal.rs``."""
from __future__ import annotations

import contextlib
import csv
import io
import json
import os
import sys
from pathlib import Path

COMMANDS: list[tuple[str, str]] = [
    ("tui", "the whole dictionary in the terminal: type, choose, read"),
    ("cards", "learn your favourites with cards, in the terminal"),
    ("spell", "find the words of a text that no dictionary knows"),
    ("rhyme", "words that end like this one"),
    ("anagram", "words made of these letters (? = any letter)"),
    ("online", "online sources: list, test, ask, add, remove, for LANG (Wikipedia, Wiktionary …)"),
    ("examples", "ready-made commands to copy, by topic or command"),
]
EXAMPLES = Path(__file__).parent / "resources" / "cli_examples.json"
ONLINE_ACTIONS = ("list", "test", "ask", "add", "remove", "for", "on", "off")
#: What `dictz online add` calls a source → its setting.
ONLINE_KINDS = {"wiki": "sources.wikipedia", "dict": "sources.dict_servers", "lingualibre": "sources.lingualibre",
                "forvo": "sources.forvo_langs", "program": "sources.programs", "website": "sources.websites"}


def _print_json(obj) -> None:
    print(json.dumps(obj, ensure_ascii=False, indent=2))


def add_parsers(add) -> None:
    t = add("tui")
    t.add_argument("word", nargs="*", help="start with this word")
    t.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")

    c = add("cards")
    c.add_argument("--folder", metavar="NAME", help="only the favourites of this folder")
    c.add_argument("--looked", action="store_true", help="the words you looked up instead of the favourites")
    c.add_argument("--all", action="store_true", help="every card, not only those whose time has come")
    c.add_argument("--due", action="store_true", help="only print the words whose time has come")
    c.add_argument("-n", "--limit", type=int, default=20, metavar="N", help="at most N cards (default 20)")

    s = add("spell")
    s.add_argument("file", nargs="?", default="-", help="a text file, or - for the input (default)")
    s.add_argument("-d", "--dict", action="append", metavar="NAME", help="only this dictionary (repeatable)")
    s.add_argument("-g", "--group", metavar="GROUP", help="only the dictionaries of this group")
    s.add_argument("-w", "--words", action="store_true", help="only the unknown words, one per line")
    s.add_argument("--json", action="store_true")

    r = add("rhyme")
    r.add_argument("word")
    r.add_argument("-n", "--limit", type=int, default=30, metavar="N")
    r.add_argument("--json", action="store_true")

    a = add("anagram")
    a.add_argument("letters")
    a.add_argument("-s", "--short", action="store_true", help="shorter words too (three letters or more)")
    a.add_argument("-n", "--limit", type=int, default=100, metavar="N")
    a.add_argument("--json", action="store_true")

    o = add("online")
    o.add_argument("action", nargs="?", default="list", choices=ONLINE_ACTIONS,
                   help="list (default) | test [WORD] | ask WORD | add KIND VALUE | remove KIND VALUE | "
                        "for LANG … | on | off; KIND = " + ", ".join(ONLINE_KINDS))
    o.add_argument("args", nargs="*", metavar="WORD|KIND|VALUE|LANG")
    o.add_argument("--json", action="store_true")

    e = add("examples")
    e.add_argument("topic", nargs="?", help="a command or a topic")
    e.add_argument("--json", action="store_true")


def split_line(line: str) -> list[str]:
    """The arguments of a typed command: quotes keep spaces together, a
    backslash is a backslash (Windows paths)."""
    out: list[str] = []
    cur, quote, inside = "", "", False
    for ch in line:
        if quote:
            if ch == quote:
                quote = ""
            else:
                cur += ch
        elif ch in "'\"" and not cur:
            quote, inside = ch, True
        elif ch.isspace():
            if cur or inside:
                out.append(cur)
            cur, inside = "", False
        else:
            cur += ch
    return [*out, cur] if cur or inside else out


# --------------------------------------------------------------------- tui

class Book:
    """The opened dictionaries as a :class:`~dictz.core.tui.Source`."""

    def __init__(self, ctx, names: list[str] | None = None):
        from .cli import _forms

        self.ctx, self.names = ctx, names
        self.qm = ctx.qm(names)
        self.forms = lambda w: _forms(ctx.prefs, w)
        self._articles: tuple[str, list] = ("\0", [])

    def words(self, text: str) -> list[tuple[str, bool]]:
        p = self.ctx.prefs
        out = [(s.word, bool(s.fuzzy)) for s in self.qm.suggest(text, 200)] if p["search.fuzzy"] else [
            (w, False) for w, _ in self.ctx.index.search_headword(text, 200, self.qm.loaded_names())]
        if not out:
            out = [(f, True) for f in self.forms(text) if self.qm.found_in(f)]
        return out

    def articles(self, word: str) -> list[tuple[str, str, str, str]]:
        if self._articles[0] != word:
            from .core.htmltext import to_text

            got = self.qm.search(word, exact=True, max_articles=int(self.ctx.prefs["search.max_articles"]))
            if not got:
                for f in self.forms(word):
                    got += self.qm.search(f, exact=True)
            out = []
            for e in got:
                pair = self.qm.langs(e.dictionary_id)
                langs = f"{pair[0].upper()} → {pair[1].upper()}" if pair else ""
                out.append((self.qm.title(e.dictionary_id), langs, e.headword, to_text(e.definition)))
            self._articles = (word, out)
        return self._articles[1]

    def pieces(self, text: str) -> list[tuple[str, str]]:
        return [(h, self.qm.meaning(h, 200)[0]) for h in self.qm.phrase_parts(text, self.forms)]

    def favourites(self) -> list[str]:
        return self.ctx.history.favorites(100_000)

    def history(self) -> list[str]:
        return self.ctx.history.recent(1000)

    def dictionaries(self) -> list[tuple[str, bool, int]]:
        return [(r["name"], bool(r["enabled"]), int(r["word_count"] or 0)) for r in self.ctx.rows()]

    def is_favourite(self, word: str) -> bool:
        return self.ctx.history.is_favorite(word)

    def toggle_favourite(self, word: str) -> bool:
        return self.ctx.history.toggle_favorite(word)

    def switch(self, name: str) -> None:
        on = not next((r["enabled"] for r in self.ctx.rows() if r["name"] == name), True)
        if on and name not in self.qm.loaded_names():
            self.qm.restore_from_index(names=[name], enabled_only=False)
        self.qm.set_enabled(name, on)
        self._articles = ("\0", [])

    def record(self, word: str) -> None:
        if self.ctx.prefs["history.enabled"]:
            self.ctx.history.record(word)

    def random(self) -> str:
        e = self.qm.random_entry()
        return e.headword if e else ""

    def say(self, word: str) -> str:
        from .cli import say_quietly

        d = self.qm.found_in(word)
        pair = self.qm.langs(d[0]) if d else None
        return say_quietly(self.ctx, word, pair[0] if pair else "")


def cmd_tui(ctx, args) -> int:
    from .cli import _use_color
    from .cli_tools import group_names

    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        print("error: `dictz tui` needs a terminal; for scripts use `dictz lookup`", file=sys.stderr)
        return 2
    from .core.tui import Screen
    from .termio import run

    screen = Screen(Book(ctx, group_names(ctx, args.group) if args.group else None))
    if args.word:
        screen.open(" ".join(args.word))
    run(screen, _use_color(args))
    return 0


# --------------------------------------------------------------------- lookup's other shapes

def lookup_words(args) -> list[str]:
    """``--file``: every line a word."""
    text = sys.stdin.read() if args.file == "-" else Path(args.file).read_text(encoding="utf-8-sig")
    return [w for w in dict.fromkeys(x.strip() for x in text.split("\n")) if w]


def write_entries(found: list[tuple[str, list]], fmt: str) -> None:
    """``found``: (searched word, its articles)."""
    from .core.htmltext import gist, to_text

    rows = [(w, e) for w, entries in found for e in entries]
    if fmt == "json":
        _print_json([{"word": w, "dictionary": e.dictionary_id, "headword": e.headword, "definition": e.definition,
                      "text": to_text(e.definition)} for w, e in rows])
    elif fmt in ("tsv", "csv"):
        table = [("word", "headword", "dictionary", "text")]
        table += [(w, e.headword, e.dictionary_id, " ".join(to_text(e.definition).split())) for w, e in rows]
        if fmt == "tsv":
            for r in table:
                print("\t".join(x.replace("\t", " ") for x in r))
        else:
            buf = io.StringIO()
            csv.writer(buf, lineterminator="\n").writerows(table)
            print(buf.getvalue(), end="")
    elif fmt == "brief":
        wide = max((len(w) for w, _ in found), default=0)
        for w, entries in found:
            text = next((g for e in entries if (g := gist(e.definition, e.headword, 100))), "—")
            other = f"{entries[0].headword}: " if entries and entries[0].headword.lower() != w.lower() else ""
            print(f"{w:<{wide}}  {other}{text}")
    else:
        for w, entries in found:
            print(f"# {w}\n" if fmt == "md" else f"<h2>{_esc(w)}</h2>")
            for e in entries:
                if fmt == "md":
                    print(f"## {e.dictionary_id}\n\n**{e.headword}**\n")
                    for ln in to_text(e.definition).split("\n"):
                        if ln.strip():
                            lead = (len(ln) - len(ln.lstrip(" "))) // 2
                            print(f"{'  ' * max(0, lead - 1)}- {ln.strip()}")
                    print()
                else:
                    print(f"<h3>{_esc(e.headword)} <small>{_esc(e.dictionary_id)}</small></h3>\n{e.definition}")


def _esc(s: str) -> str:
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def show_articles(entries, out, pager: bool | None) -> None:
    """Articles for eyes: wrapped to the terminal, in colours, page by page when
    they are longer than the screen."""
    from .core.htmltext import to_text
    from .core.term import article, cut, paint, width

    size = os.get_terminal_size(sys.stdout.fileno())
    room = max(24, min(size.columns, 100))
    text: list[str] = []
    last = None
    for e in entries:
        if e.dictionary_id != last:
            last = e.dictionary_id
            name = cut(last, room - 6)
            text.append(paint([("── ", "bar"), (name, "head"), (" " + "─" * (room - width(name) - 4), "bar")], out.color))
        text += [paint(x, out.color) for x in article(e.headword, to_text(e.definition), room)]
        text.append("")
    body = "\n".join(text)
    if pager is not False and len(text) > size.lines - 1:
        import shutil
        import subprocess

        cmd = os.environ.get("DICTZ_PAGER") or os.environ.get("PAGER") or ("less" if shutil.which("less") else "")
        if cmd:
            env = {**os.environ, "LESS": os.environ.get("LESS") or "FRX", "LESSCHARSET": "utf-8"}
            with contextlib.suppress(OSError):
                subprocess.run(cmd, shell=True, input=body, text=True, encoding="utf-8", env=env, check=False)  # noqa: S602
                return
    print(body)


# --------------------------------------------------------------------- cards

def cmd_cards(ctx, args) -> int:
    from .cli import Out, _use_color
    from .cli_tools import print_event
    from .core import course as crs
    from .core.htmltext import to_text

    p = crs.Progress(ctx.data_dir)
    if args.looked:
        items = ctx.history.history_items(300)
        words = [x["word"] for x in items]
        if not words:
            print("Nothing looked up yet.", file=sys.stderr)
            return 1
        deck = words if args.all else p.looked_words(items)
    else:
        words = ctx.history.favorites(100_000) if args.folder is None else ctx.history.favorites_in(args.folder, 100_000)
        if not words:
            print("No favourites yet. Keep a word: dictz favorites add WORD", file=sys.stderr)
            return 1
        deck = list(words) if args.all else p.due_words("*", words)
    if args.due:
        print("\n".join(deck))
        return 0 if deck else 1
    deck = deck[:args.limit]
    if not deck:
        print("Nothing to repeat now. Every card: dictz cards --all")
        return 0
    qm, out = ctx.qm(), Out(_use_color(args))
    print(f"{len(deck)} cards. Enter turns a card, then: y = knew it, n = did not, q = stop.")
    known = asked = 0
    for i, word in enumerate(deck, 1):
        print(f"\n{out.dim(f'{i}/{len(deck)}')}  {out.bold(word)}", end="  ", flush=True)
        line = sys.stdin.readline()
        if not line or line.strip().lower() == "q":
            break
        got = qm.search(word, exact=True, max_articles=3)
        for ln in (to_text(got[0].definition).split("\n") if got else ["(no dictionary that is on has it)"])[:12]:
            print(f"  {ln}")
        print("y/n? ", end="", flush=True)
        line = sys.stdin.readline()
        if not line or line.strip().lower() == "q":
            break
        ok = line.strip().lower() in ("y", "yes", "e", "evet", "+", "1")
        p.grade("*", word, ok)
        if args.looked:
            p.looked_up()
        asked += 1
        known += ok
    event = p.round_over()
    p.save()
    print(f"\n{known} of {asked} known")
    print_event(event)
    return 0


# --------------------------------------------------------------------- spelling, rhymes, anagrams

def tokens(line: str) -> list[str]:
    """The words of a line; an apostrophe between letters belongs to the word."""
    from .core.term import is_letter

    out, cur = [], ""
    for i, ch in enumerate(line):
        if is_letter(ch) or (cur and ch in "'’" and i + 1 < len(line) and is_letter(line[i + 1])):
            cur += ch
        elif cur:
            out.append(cur)
            cur = ""
    return [*out, cur] if cur else out


def cmd_spell(ctx, args) -> int:
    from .cli import _forms
    from .cli_tools import _chosen

    try:
        text = sys.stdin.read() if args.file == "-" else Path(args.file).read_text(encoding="utf-8-sig", errors="replace")
    except OSError as e:
        print(f"error: {e.strerror}: {args.file}", file=sys.stderr)
        return 2
    qm = ctx.qm(_chosen(ctx, args))
    known: dict[str, bool] = {}
    bad: dict[str, list[int]] = {}
    for no, line in enumerate(text.split("\n"), 1):
        for w in tokens(line):
            low = w.lower()
            if len(w) < 2:
                continue
            if low not in known:
                known[low] = bool(qm.found_in(w) or (low != w and qm.found_in(low))
                                  or any(qm.found_in(f) for f in _forms(ctx.prefs, low)))
            if not known[low]:
                bad.setdefault(w, []).append(no)
    rows = []
    for w, lines in bad.items():
        near = [] if args.words else [x for x, _ in qm.fuzzy(w.lower(), 3, 70.0)]
        rows.append({"word": w, "lines": list(dict.fromkeys(lines)), "suggestions": near})
    if args.json:
        _print_json(rows)
    elif args.words:
        for r in rows:
            print(r["word"])
    else:
        wide = max((len(r["word"]) for r in rows), default=0)
        for r in rows:
            at = ", ".join(map(str, r["lines"][:5])) + ("…" if len(r["lines"]) > 5 else "")
            print(f"{r['word']:<{wide}}  line {at}" + ("  → " + ", ".join(r["suggestions"]) if r["suggestions"] else ""))
        print(f"{len(rows)} unknown of {len(known)} different words", file=sys.stderr)
    return 1 if rows else 0


_VOWELS = set("aeiouyâäàáãåæéèêëíìîïıöôóòõøœüùúûýÿăąęėīūōēāаеёиоуыэюяіїєαεηιουωάέήίόύώ")


def rhymes(word: str, words: list[str], limit: int) -> list[str]:
    """Words with the same end, from the last vowel on: the longest common end
    first, then the shorter word."""
    w = word.lower()
    at = next((i for i in range(len(w) - 1, -1, -1) if w[i] in _VOWELS), max(0, len(w) - 2))
    if at == len(w) - 1 and at > 0:  # ends in a vowel: the sound before it too
        at -= 1
    end = w[at:]
    out = []
    for x in words:
        low = x.lower()
        if low == w or not low.endswith(end) or " " in low:
            continue
        n = 0
        while n < min(len(low), len(w)) and low[-1 - n] == w[-1 - n]:
            n += 1
        out.append((-n, len(low), low, x))
    return list(dict.fromkeys(x for *_, x in sorted(out)))[:limit]


def anagrams(letters: str, words: list[str], short: bool, limit: int) -> list[str]:
    """Words made of exactly these letters, or (``short``) of some of them."""
    from collections import Counter

    from .core.term import is_letter

    have = Counter(c for c in letters.lower() if is_letter(c))
    blanks = letters.count("?")
    size = sum(have.values()) + blanks
    out = []
    for x in words:
        low = x.lower()
        if not all(map(is_letter, low)) or len(low) > size or (len(low) < 3 if short else len(low) != size):
            continue
        if low == letters.lower():
            continue
        if sum((Counter(low) - have).values()) <= blanks:
            out.append((-len(low), low, x))
    return list(dict.fromkeys(x for *_, x in sorted(out)))[:limit]


def _headwords(ctx) -> list[str]:
    return ctx.index.headwords([r["name"] for r in ctx.rows() if r["enabled"]])


def _print_words(words: list[str], as_json: bool) -> int:
    if as_json:
        _print_json(words)
    else:
        for w in words:
            print(w)
    return 0 if words else 1


def cmd_rhyme(ctx, args) -> int:
    return _print_words(rhymes(args.word, _headwords(ctx), args.limit), args.json)


def cmd_anagram(ctx, args) -> int:
    return _print_words(anagrams(args.letters, _headwords(ctx), args.short, args.limit), args.json)


# --------------------------------------------------------------------- online sources

def ask_online(ctx, word: str) -> list[tuple[object, list, float]]:
    """Every source at once, in the settings' order: (source, its articles, seconds)."""
    import time
    from concurrent.futures import ThreadPoolExecutor

    from .services import sources as src

    timeout = float(ctx.prefs["sources.timeout"])

    def one(s):
        t = time.perf_counter()
        return s, src.fetch(s, word, timeout), time.perf_counter() - t

    all_ = src.configured(ctx.prefs)
    if not all_:
        return []
    with ThreadPoolExecutor(8) as pool:
        return list(pool.map(one, all_))


def online_entries(ctx, word: str) -> list:
    """The online articles of ``word`` (none when online is switched off)."""
    from .parsers.base import DictionaryEntry

    if not ctx.prefs["sources.online"]:
        print("offline: sources.online is off (dictz online on)", file=sys.stderr)
        return []
    return [DictionaryEntry(headword=h, definition=text, dictionary_id=name)
            for _, got, _ in ask_online(ctx, word) for name, h, text in got]


def cmd_online(ctx, args) -> int:
    from .cli import Out, _table, _use_color, print_articles
    from .services import sources as src

    p, action, rest = ctx.prefs, args.action, args.args
    if action in ("on", "off"):
        p.set("sources.online", action == "on", save=True)
        print(f"online sources: {action}")
        return 0
    if action in ("add", "remove"):
        if len(rest) < 2 or rest[0] not in ONLINE_KINDS:
            print(f"error: usage: dictz online {action} KIND VALUE (KIND: {', '.join(ONLINE_KINDS)})", file=sys.stderr)
            return 2
        key, value = ONLINE_KINDS[rest[0]], " ".join(rest[1:])
        old = [str(x) for x in p[key]]
        if action == "remove":
            new = [x for x in old if x != value and x.split(" | ")[0] != value]
        else:
            new = old if value in old else [*old, value]
        if new == old:
            print("not there" if action == "remove" else "already there")
            return int(action == "remove")
        p.set(key, new, save=True)
        print(("removed " if action == "remove" else "added ") + value)
        return 0
    if action == "for":
        if not rest:
            print("error: usage: dictz online for LANG … (tr en)", file=sys.stderr)
            return 2
        p.set("sources.wikipedia", src.with_wikis(p["sources.wikipedia"], rest), save=True)
    if action == "ask":
        if not rest:
            print("error: usage: dictz online ask WORD", file=sys.stderr)
            return 2
        got = online_entries(ctx, " ".join(rest))
        if args.json:
            from .core.htmltext import to_text

            _print_json([{"dictionary": e.dictionary_id, "headword": e.headword, "text": to_text(e.definition)}
                         for e in got])
        elif got and sys.stdout.isatty():
            show_articles(got, Out(_use_color(args)), None)
        else:
            print_articles(got, Out(_use_color(args)))
        return 0 if got else 1
    all_ = src.configured(p)
    if not all_:
        print("no online sources yet; Wikipedia and Wiktionary of your languages: dictz online for en tr")
        return 0
    if action == "test":
        word = " ".join(rest) or "water"
        rows = [(s, got, sec) for s, got, sec in ask_online(ctx, word)]
        if args.json:
            _print_json([{"kind": s.kind, "name": s.name, "answers": len(got)} for s, got, _ in rows])
        else:
            print(_table([["✓" if got else "–", s.name, s.kind, f"{len(got)}", f"{sec:.1f} s"] for s, got, sec in rows],
                         ["", "source", "kind", "answers", "time"]))
        return 0 if all(got for _, got, _ in rows) else 1
    if args.json:
        _print_json([{"kind": s.kind, "name": s.name, "target": s.target} for s in all_])
        return 0
    print(_table([[s.kind, s.name, s.target] for s in all_], ["kind", "name", "address"]))
    print("\nonline: " + ("on" if p["sources.online"] else "off"))
    return 0


# --------------------------------------------------------------------- examples

def cmd_examples(ctx, args) -> int:
    from .cli import ALIASES, Out, _use_color

    topics = json.loads(EXAMPLES.read_text(encoding="utf-8"))
    if args.topic:
        want = ALIASES.get(args.topic, args.topic).lower()
        topics = [{**t, "examples": rows} for t in topics
                  if (rows := t["examples"] if want == t["topic"] else
                      [e for e in t["examples"] if e[0].split()[1] == want or f"dct {want} " in f"{e[0]} "])]
        if not topics:
            print(f"error: no examples for {args.topic!r} (see `dictz examples`)", file=sys.stderr)
            return 1
    if args.json:
        _print_json(topics)
        return 0
    out = Out(_use_color(args))
    for i, t in enumerate(topics):
        print(("\n" if i else "") + out.head(t["topic"]))
        for cmd, what in t["examples"]:
            print(f"  {out.dim('# ' + what)}\n  {out.bold(cmd)}")
    return 0


HANDLERS = {"tui": cmd_tui, "cards": cmd_cards, "spell": cmd_spell, "rhyme": cmd_rhyme, "anagram": cmd_anagram,
            "examples": cmd_examples,
            "online": cmd_online}

