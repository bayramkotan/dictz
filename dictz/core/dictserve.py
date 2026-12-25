"""The DICT protocol (RFC 2229, 0.4.4): ``dictz serve --dict-port 2628`` lets
other programs ask the dictionaries — ``dict``, GNOME Dictionary, KDE's
Kdict, Emacs, GoldenDict's "DICT servers". Same answers as the Rust edition
(``dictz-rs/src/dictserve.rs``).

Databases are ``d1``, ``d2`` … in list order; ``*`` asks every dictionary,
``!`` stops at the first that has the word.
"""
from __future__ import annotations

import re
import socketserver

from .. import __version__
from .htmltext import to_text

DEFAULT_PORT = 2628
STRATEGIES = (("exact", "the same word"), ("prefix", "words that start so"), ("re", "regular expression"),
              ("lev", "words close to it (did you mean)"))
MOST = 100
_WORD = re.compile(r'"((?:[^"\\]|\\.)*)"|\'((?:[^\'\\]|\\.)*)\'|(\S+)')


def words_of(line: str) -> list[str]:
    """The atoms and "quoted strings" of a command line."""
    out = []
    for m in _WORD.finditer(line):
        quoted = m.group(1) if m.group(1) is not None else m.group(2)
        out.append(m.group(3) if quoted is None else re.sub(r"\\(.)", r"\1", quoted))
    return out


def _quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _text(lines: list[str], mime: bool) -> str:
    """A text answer: lines that start with a dot get another one."""
    head = "Content-type: text/plain; charset=utf-8\r\n\r\n" if mime else ""
    return head + "".join(("." + x if x.startswith(".") else x) + "\r\n" for x in lines) + ".\r\n"


class Session:
    """One connection; ``service`` is a :class:`dictz.core.serve.Service`."""

    def __init__(self, service):
        self.service = service
        self.mime = False
        self.closed = False

    @staticmethod
    def greeting() -> str:
        return f"220 dictz {__version__} <mime> <dictz@local>\r\n"

    def _dbs(self) -> list[tuple[str, str]]:
        names = [n for n, _d in self.service.qm.enabled_snapshot()]
        return [(f"d{i}", n) for i, n in enumerate(names, 1)]

    def _asked(self, db: str) -> list[tuple[str, str]] | None:
        dbs = self._dbs()
        return dbs if db in ("*", "!") else [x for x in dbs if x[0] == db] or None

    def answer(self, line: str) -> str:
        with self.service.lock:
            return self._answer(words_of(line))

    def _answer(self, w: list[str]) -> str:
        cmd = w[0].upper() if w else ""
        if cmd == "DEFINE" and len(w) == 3:
            return self._define(w[1], w[2])
        if cmd == "MATCH" and len(w) == 4:
            return self._match(w[1], w[2], w[3])
        if cmd == "SHOW" and len(w) >= 2:
            return self._show([x.upper() for x in w[1:2]] + w[2:])
        if cmd == "CLIENT":
            return "250 ok\r\n"
        if cmd == "STATUS":
            return "210 dictz is ready\r\n"
        if cmd == "OPTION" and len(w) == 2 and w[1].upper() == "MIME":
            self.mime = True
            return "250 ok\r\n"
        if cmd == "HELP":
            return "113 help text follows\r\n" + _text(
                ["DEFINE database word", "MATCH database strategy word", "SHOW DB", "SHOW STRAT",
                 "SHOW INFO database", "SHOW SERVER", "OPTION MIME", "CLIENT text", "STATUS", "HELP", "QUIT"],
                self.mime) + "250 ok\r\n"
        if cmd == "QUIT":
            self.closed = True
            return "221 bye\r\n"
        if cmd in ("DEFINE", "MATCH", "SHOW", "OPTION"):
            return "501 wrong parameters\r\n"
        return "500 unknown command\r\n"

    def _define(self, db: str, word: str) -> str:
        dbs = self._asked(db)
        if dbs is None:
            return "550 no such database\r\n"
        out, n = [], 0
        for ident, name in dbs:
            hits = self.service.qm.search(word, exact=True, dictionaries=[name], max_articles=MOST)
            for e in hits:
                n += 1
                out.append(f"151 {_quote(e.headword)} {ident} {_quote(name)}\r\n"
                           + _text([e.headword, *("  " + x if x else "" for x in to_text(e.definition).split("\n"))],
                                   self.mime))
            if hits and db == "!":
                break
        if not n:
            return "552 no match\r\n"
        return f"150 {n} definitions retrieved\r\n" + "".join(out) + "250 ok\r\n"

    def _match(self, db: str, strat: str, word: str) -> str:
        dbs = self._asked(db)
        if dbs is None:
            return "550 no such database\r\n"
        strat = "prefix" if strat == "." else strat.lower()
        if strat not in dict(STRATEGIES):
            return "551 no such strategy\r\n"
        qm = self.service.qm
        near: list[str] = []
        if strat == "re":
            near = qm.regex_matches(word, MOST)
        elif strat == "lev":
            near = [x for x, _ in qm.fuzzy(word, 10, self.service.cutoff) or []]
        rows: list[str] = []
        for ident, name in dbs:
            if strat in ("exact", "prefix"):
                got = [e.headword for e in qm.search(word, exact=strat == "exact", dictionaries=[name],
                                                     max_articles=MOST)]
            else:
                got = [x for x in near if qm.search(x, exact=True, dictionaries=[name], max_articles=1)]
            new = [f"{ident} {_quote(x)}" for x in dict.fromkeys(got)]
            rows += new
            if new and db == "!":
                break
        if not rows:
            return "552 no match\r\n"
        return f"152 {len(rows)} matches found\r\n" + _text(rows, self.mime) + "250 ok\r\n"

    def _show(self, w: list[str]) -> str:
        if w[0] in ("DB", "DATABASES"):
            dbs = self._dbs()
            if not dbs:
                return "554 no databases present\r\n"
            return (f"110 {len(dbs)} databases present\r\n" + _text([f"{i} {_quote(n)}" for i, n in dbs], self.mime)
                    + "250 ok\r\n")
        if w[0] in ("STRAT", "STRATEGIES"):
            return (f"111 {len(STRATEGIES)} strategies available\r\n"
                    + _text([f"{i} {_quote(n)}" for i, n in STRATEGIES], self.mime) + "250 ok\r\n")
        if w[0] == "INFO" and len(w) == 2:
            dbs = self._asked(w[1])
            if dbs is None or w[1] in ("*", "!"):
                return "550 no such database\r\n"
            row = next(r for r in self.service.dicts()["dictionaries"] if r["name"] == dbs[0][1])
            return "112 database information follows\r\n" + _text(
                [row["name"], f"{row['from'] or '?'} - {row['to'] or '?'}", f"{row['words']} words"],
                self.mime) + "250 ok\r\n"
        if w[0] == "SERVER":
            return "114 server information follows\r\n" + _text(
                [f"dictz {__version__}", f"{len(self._dbs())} dictionaries"], self.mime) + "250 ok\r\n"
        return "501 wrong parameters\r\n"


def make_server(service, host: str, port: int) -> socketserver.ThreadingTCPServer:
    class Handler(socketserver.StreamRequestHandler):
        timeout = 300

        def handle(self) -> None:
            s = Session(service)
            self.wfile.write(s.greeting().encode())
            while not s.closed:
                try:
                    line = self.rfile.readline(4096)
                except OSError:  # a silent client: five minutes are enough
                    return
                if not line:
                    return
                try:
                    text = s.answer(line.decode("utf-8", "replace"))
                except Exception:  # noqa: BLE001 — one bad request must not end the service
                    text = "420 server temporarily unavailable\r\n"
                self.wfile.write(text.encode())

    class Server(socketserver.ThreadingTCPServer):
        daemon_threads = True
        allow_reuse_address = True

        def handle_error(self, request, client_address) -> None:
            pass  # the client went away

    return Server((host, port), Handler)
