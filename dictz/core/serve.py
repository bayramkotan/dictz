"""``dictz serve``: the dictionaries as a small local web service (0.4.3).

Same addresses and answers as the Rust edition (``dictz-rs/src/serve.rs``)::

    /                               a search page
    /api/lookup?q=WORD              {"query", "entries": [{dictionary, headword, html, text}], "suggestions"}
    /api/suggest?q=PREFIX&limit=N   {"query", "words"}
    /api/search?q=WORDS&mode=M      {"query", "hits": [{dictionary, headword, snippet}]}   (inside the articles)
    /api/dicts                      {"dictionaries": [{name, from, to, words}]}
    /media/DICTIONARY/FILE          a picture or sound of an article

Read only. It listens on this computer alone (127.0.0.1) unless ``--host``
says otherwise. A request whose ``Host`` is a foreign name is refused, so a
web page open in the browser cannot read the dictionaries through a renamed
address; pages of other sites get no permission to read the answers either.
"""
from __future__ import annotations

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit

from .htmltext import to_text
from .media import _MIME

DEFAULT_PORT = 8765
PAGE = Path(__file__).resolve().parent.parent / "resources" / "serve.html"
_AUDIO_MIME = {"wav": "audio/wav", "mp3": "audio/mpeg", "ogg": "audio/ogg", "oga": "audio/ogg", "opus": "audio/ogg",
               "spx": "audio/ogg", "flac": "audio/flac", "m4a": "audio/mp4", "aac": "audio/aac"}


def host_allowed(host: str, bound: str) -> bool:
    """``Host`` header check: this computer by any of its names, or a plain IP
    address when the service was opened to the network on purpose."""
    name = host.rsplit(":", 1)[0] if not host.endswith("]") else host
    name = name.strip("[]").lower()
    if name in ("127.0.0.1", "localhost", "::1"):
        return True
    if bound in ("127.0.0.1", "localhost", "::1"):
        return False
    return name == bound.lower() or all(p.isdigit() for p in name.split(".")) or ":" in name


class Service:
    """Answers one request at a time (``answer`` is called under a lock)."""

    def __init__(self, qm, data_dir: Path | None, fuzzy_cutoff: float = 60.0, forms=None):
        self.qm = qm
        self.data_dir = data_dir
        self.cutoff = fuzzy_cutoff
        self.forms = forms
        self.lock = threading.Lock()

    def answer(self, target: str) -> tuple[int, str, bytes]:
        """(status, content type, body) for a request target."""
        u = urlsplit(target)
        args = parse_qs(u.query, keep_blank_values=True)
        q = args.get("q", [""])[0].strip()
        try:
            limit = max(1, min(500, int(args.get("limit", ["0"])[0]) or 50))
        except ValueError:
            limit = 50
        with self.lock:
            if u.path == "/":
                return 200, "text/html; charset=utf-8", PAGE.read_bytes()
            if u.path == "/api/lookup":
                return self._json(self.lookup(q, limit))
            if u.path == "/api/suggest":
                return self._json({"query": q, "words": [s.word for s in self.qm.suggest(q, limit)]})
            if u.path == "/api/search":
                return self._json(self.search(q, args.get("mode", ["all"])[0], limit))
            if u.path == "/api/dicts":
                return self._json(self.dicts())
            if u.path.startswith("/media/"):
                name, _, file = u.path[len("/media/"):].partition("/")
                resolver = self.qm.media(unquote(name))
                data = resolver.read(unquote(file)) if resolver is not None and "://" not in unquote(file) else None
                ext = unquote(file).rsplit(".", 1)[-1].lower()
                mime = _MIME.get(ext) or _AUDIO_MIME.get(ext)
                if data is not None and mime is not None:
                    return 200, mime, data
        return self._json({"error": "not found"}, 404)

    @staticmethod
    def _json(obj: dict, status: int = 200) -> tuple[int, str, bytes]:
        return status, "application/json; charset=utf-8", json.dumps(obj, ensure_ascii=False).encode()

    def lookup(self, q: str, limit: int) -> dict:
        entries = self.qm.search(q, exact=True, max_articles=limit)
        if not entries and self.forms is not None:
            for f in self.forms(q):
                entries += self.qm.search(f, exact=True, max_articles=limit - len(entries))
                if len(entries) >= limit:
                    break
        near = [] if entries or not q else (self.qm.phrase_parts(q, self.forms)
                                            or [w for w, _ in self.qm.fuzzy(q, 10, self.cutoff) or []])
        return {"query": q, "entries": [{"dictionary": e.dictionary_id, "headword": e.headword, "html": e.definition,
                                         "text": to_text(e.definition)} for e in entries], "suggestions": near}

    def search(self, q: str, mode: str, limit: int) -> dict:
        from ..storage import fulltext

        hits = []
        if self.data_dir is not None and q:
            rows = [(self.qm.dict_id(n), n) for n, _d in self.qm.enabled_snapshot()]
            hits = fulltext.search(self.data_dir, rows, q, mode if mode in fulltext.MODES else "all", limit)
        return {"query": q, "hits": [{"dictionary": h.dictionary, "headword": h.headword, "snippet": h.snippet}
                                     for h in hits]}

    def dicts(self) -> dict:
        out = []
        for name, d in self.qm.enabled_snapshot():
            f, t = self.qm.langs(name) or ("", "")
            out.append({"name": name, "from": f, "to": t, "words": d.metadata.word_count})
        return {"dictionaries": out}


def make_server(service: Service, host: str, port: int) -> ThreadingHTTPServer:
    class Handler(BaseHTTPRequestHandler):
        server_version = "dictz"
        sys_version = ""
        timeout = 20

        def do_GET(self) -> None:  # noqa: N802 — http.server's name
            if not host_allowed(self.headers.get("Host", ""), host):
                status, mime, body = 403, "text/plain", b"wrong host\n"
            else:
                try:
                    status, mime, body = service.answer(self.path)
                except Exception as e:  # noqa: BLE001 — one bad request must not stop the service
                    status, mime, body = Service._json({"error": str(e)}, 500)
            self.send_response(status)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("X-Content-Type-Options", "nosniff")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *args) -> None:
            pass

    srv = ThreadingHTTPServer((host, port), Handler)
    srv.daemon_threads = True
    return srv
