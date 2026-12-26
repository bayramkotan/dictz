"""Query manager: orchestrates lookups across all loaded dictionaries.

Mirrors ``dictz-rs/src/query.rs`` (Rust edition).
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from ..parsers.babylon import BabylonDictionary
from ..parsers.base import Dictionary, DictionaryEntry
from ..parsers.dsl import ABBREVIATIONS, DSLDictionary
from ..parsers.mdict import MdictDictionary
from ..parsers.simple import DictdDictionary, XdxfDictionary
from ..parsers.slob import SlobDictionary
from ..parsers.stardict import StarDictDictionary
from ..parsers.zim import ZimDictionary
from ..storage.indexer import IndexStore
from . import fuzzy as _fuzzy
from .media import MediaResolver
from .suggest import Candidates, merge_suggestions

_PARSER_REGISTRY: dict[str, type[Dictionary]] = {
    ".ifo": StarDictDictionary,
    ".dsl": DSLDictionary,
    ".bgl": BabylonDictionary,
    ".index": DictdDictionary,  # 0.3.4
    ".xdxf": XdxfDictionary,
    ".mdx": MdictDictionary,  # 0.3.5
    ".slob": SlobDictionary,  # 0.4.3
    ".zim": ZimDictionary,
}

# Suggestions are filled up with fuzzy matches when fewer prefix hits exist.
FUZZY_FILL_BELOW = 10


def parser_for(path: Path | str) -> type[Dictionary]:
    p = Path(path)
    suffix = p.suffix.lower()
    if suffix == ".dz":
        inner_suffix = p.with_suffix("").suffix.lower()
        if inner_suffix in _PARSER_REGISTRY:
            return _PARSER_REGISTRY[inner_suffix]
    if suffix in _PARSER_REGISTRY:
        return _PARSER_REGISTRY[suffix]
    raise ValueError(f"No parser registered for file: {p}")


def supported_extensions() -> list[str]:
    return sorted(_PARSER_REGISTRY.keys())


def is_dictionary_file(path: Path | str) -> bool:
    """.ifo, .dsl(.dz), .bgl, .xdxf(.dz), and a DictD .index that has its
    .dict / .dict.dz beside it (0.3.4). Same as ``query::is_dictionary_file``."""
    name = Path(path).name.lower()
    if name.endswith(".index"):
        base = str(path)[: -len(".index")]
        return Path(base + ".dict.dz").exists() or Path(base + ".dict").exists()
    if name.endswith(ABBREVIATIONS):
        return False
    return name.endswith((".ifo", ".dsl", ".dsl.dz", ".bgl", ".xdxf", ".xdxf.dz", ".mdx", ".slob", ".zim"))


def scan_folder(folder: Path | str, recursive: bool = True) -> list[Path]:
    """Dictionary files (.ifo, .dsl, .dsl.dz, .bgl) under ``folder``, sorted.

    Same rules as the Rust edition's ``query::scan_folder``.
    """
    root = Path(folder).expanduser()
    if root.is_file():
        return [root] if is_dictionary_file(root) else []
    if not root.is_dir():
        return []
    out: list[Path] = []
    stack = [root]
    while stack:
        d = stack.pop()
        try:
            entries = sorted(d.iterdir(), key=lambda p: p.name)
        except OSError:
            continue
        for e in entries:
            if e.is_dir():
                if recursive and not e.name.startswith(".") and not e.name.lower().endswith(".files"):
                    stack.append(e)
            elif is_dictionary_file(e):
                out.append(e)
    return sorted(out, key=lambda p: str(p).lower())


def folder_sources(prefs) -> list[tuple[str, bool]]:
    """Dictionary folders from the settings: ``(folder, recursive)`` in order.

    ``dictionaries.folders`` lists them; a folder that is also in
    ``dictionaries.flat_folders`` is scanned without its subfolders. Same rule
    as the Rust edition's ``query::folder_sources``.
    """
    flat = {str(f) for f in prefs["dictionaries.flat_folders"]}
    return [(str(f), str(f) not in flat) for f in prefs["dictionaries.folders"] if str(f).strip()]


def set_folder_sources(prefs, sources: list[tuple[str, bool]]) -> None:
    """Write ``(folder, recursive)`` pairs back to the two settings (duplicates dropped)."""
    seen: set[str] = set()
    folders, flat = [], []
    for f, rec in sources:
        f = str(f).strip()
        if not f or f in seen:
            continue
        seen.add(f)
        folders.append(f)
        if not rec:
            flat.append(f)
    prefs.set("dictionaries.folders", folders)
    prefs.set("dictionaries.flat_folders", flat)


def add_folder_source(prefs, folder: Path | str, recursive: bool | None = None) -> bool:
    """Add a folder to the dictionary folders (kept for every start).

    Returns ``False`` when it is already there. ``recursive=None`` uses the
    ``dictionaries.recursive`` setting.
    """
    folder = str(Path(folder).expanduser().absolute())
    sources = folder_sources(prefs)
    if any(f == folder for f, _ in sources):
        return False
    rec = bool(prefs["dictionaries.recursive"]) if recursive is None else bool(recursive)
    set_folder_sources(prefs, sources + [(folder, rec)])
    return True


def scan_sources(prefs, data_dir: Path | str | None = None) -> list[Path]:
    """Dictionary files in every dictionary folder (each with its own recursion).

    With ``data_dir`` the folders' listings come from ``scan_cache.json``: a
    folder that has not changed since the last scan is not listed again.
    """
    if data_dir is None:
        out: list[Path] = []
        for folder, rec in folder_sources(prefs):
            out += scan_folder(folder, rec)
        return out
    from ..storage.scancache import SCAN_CACHE_FILE, ScanCache

    cache = ScanCache(Path(data_dir) / SCAN_CACHE_FILE)
    out = []
    for folder, rec in folder_sources(prefs):
        out += cache.scan(folder, rec)
    cache.save()
    return out


def _changed(row, path: Path) -> bool:
    from ..storage.indexer import file_mtime

    try:
        stored = float(row["mtime"] or 0)
    except (IndexError, KeyError, TypeError, ValueError):
        stored = 0.0
    return stored > 0 and abs(file_mtime(path) - stored) > 1e-6


@dataclass(frozen=True)
class Suggestion:
    word: str
    fuzzy: bool = False


class QueryManager:
    """Coordinates lookups across dictionaries, in the user's order."""

    def __init__(self, index_store: IndexStore | None = None):
        self.dictionaries: dict[str, Dictionary] = {}
        self.enabled_names: set[str] = set()
        # the From / To filter (0.3.3): (from, to, both directions); "" = any
        self.pair_filter: tuple[str, str, bool] = ("", "", False)
        # the dictionary group (0.4.3): only these ids are searched; None = all
        self.group_ids: set[str] | None = None
        self._ids: dict[str, str] = {}
        self.index_store = index_store
        self._order: list[str] = []
        self._media: dict[str, MediaResolver] = {}
        self.candidates = Candidates()  # fuzzy candidates, shared with the suggestion thread
        # dictionaries in the list that could not be opened: name -> reason.
        # They stay in the list (and in the dictionary manager), never dropped.
        self.failed: dict[str, str] = {}

    # ------------------------------------------------------------ loading

    @property
    def data_dir(self) -> Path | None:
        """The data folder (where the article stores live), when there is an index."""
        return self.index_store.db_path.parent if self.index_store is not None else None

    def add_dictionary(self, path: Path | str, reindex: bool = False) -> Dictionary:
        if self.data_dir is not None:
            dictionary, _built = self.open_cached(path, self.data_dir, rebuild=reindex)
        else:
            dictionary = self.open_file(path)
        if self.index_store is not None:
            # a unique name per file: a second "X" becomes "X (2)"
            self.index_store.register_dictionary(dictionary)
        else:
            from ..storage.registry import unique_name

            taken = {n for n, d in self.dictionaries.items()
                     if str(d.metadata.file_path) != str(dictionary.metadata.file_path)}
            dictionary.metadata.name = unique_name(dictionary.metadata.name, taken)
        name = dictionary.metadata.name
        if name in self.dictionaries:
            self._order.remove(name)
        self.dictionaries[name] = dictionary
        self._order.append(name)
        self._media[name] = MediaResolver(path)
        self.enabled_names.add(name)
        if self.index_store is not None:
            already_indexed = self.index_store.is_indexed(name)
            if reindex or not already_indexed:
                self.index_store.index_dictionary(dictionary)
        self._persist_order()
        return dictionary

    def restore_from_index(self, names: list[str] | None = None, enabled_only: bool = False,
                           reindex_changed: bool = False, progress=None) -> tuple[list[str], list[str]]:
        """Reload dictionaries recorded in the index (start-up, CLI).

        ``names`` limits which ones, ``enabled_only`` skips disabled ones,
        ``reindex_changed`` rebuilds the index of files modified since they
        were indexed. ``progress(i, total, name)`` is called before each.
        Returns (loaded names, error messages).
        """
        if self.index_store is None:
            return [], []
        rows = [r for r in self.index_store.list_dictionaries(enabled_only=False)
                if (names is None or r["name"] in names) and (not enabled_only or r["enabled"])
                and r["name"] not in self.dictionaries]
        loaded: list[str] = []
        errors: list[str] = []
        for i, row in enumerate(rows):
            if progress is not None:
                progress(i, len(rows), row["name"])
            path = Path(row["path"])
            try:
                dictionary, built = self.open_row(row, self.data_dir, self.index_store)
            except Exception as exc:  # noqa: BLE001 — report and keep going
                errors.append(f"{path}: {exc}")
                self.failed[row["name"]] = str(exc)
                continue
            self.attach(dictionary, path, bool(row["enabled"]))
            if _changed(row, path) and (built or reindex_changed):
                self.index_store.index_dictionary(dictionary)
            loaded.append(dictionary.metadata.name)
        return loaded, errors

    @staticmethod
    def open_file(path: Path | str) -> Dictionary:
        """Parse a dictionary file (safe to call from a worker thread)."""
        dictionary = parser_for(path)(path)
        dictionary.load()
        return dictionary

    @staticmethod
    def open_row(row: dict, data_dir: Path | str, store: IndexStore | None = None) -> tuple[Dictionary, bool]:
        """Open a dictionary of the list. When its files still have the stamp
        kept in ``dictionaries.json`` nothing but the list is read (no store,
        no file); otherwise the store is checked or rebuilt and the list is
        brought up to date (``store``)."""
        d, built = QueryManager.open_cached(row["path"], data_dir, row=row)
        d.metadata.name = row["name"]  # the name in the list (may be "X (2)")
        if store is not None and not getattr(d, "lazy", False):
            store.register_dictionary(d)  # new stamp / counts / languages into the list
        return d, built

    @staticmethod
    def open_cached(path: Path | str, data_dir: Path | str, rebuild: bool = False,
                    row: dict | None = None) -> tuple[Dictionary, bool]:
        """Open a dictionary from its article store; parse it and build the
        store first when the store is missing, old or ``rebuild`` is set.

        Returns ``(dictionary, built)``. Safe to call from a worker thread.
        When the store cannot be written (read-only data folder) the parsed
        dictionary is returned instead.
        """
        import sqlite3

        from ..storage import articles
        from ..storage.registry import path_id

        store = articles.store_path(data_dir, path_id(path))
        if (not rebuild and row is not None and row.get("stamp")
                and row["stamp"] == articles.source_stamp(path) and store.is_file()):
            # the fast path: everything from dictionaries.json, nothing opened
            meta = {"name": row["name"], "description": row.get("description", ""),
                    "author": row.get("author", ""), "source_lang": row.get("source_lang", ""),
                    "target_lang": row.get("target_lang", ""), "format": row.get("format", ""),
                    "word_count": str(row.get("word_count") or 0)}
            return articles.StoredDictionary(store, path, meta=meta), False
        if not rebuild and articles.is_fresh(store, path):
            try:
                d = articles.StoredDictionary(store, path)
                d.load()
                return d, False
            except sqlite3.Error:
                pass
        parsed = QueryManager.open_file(path)
        try:
            articles.build(parsed, store)
        except (OSError, sqlite3.Error):
            return parsed, True
        parsed.close()
        d = articles.StoredDictionary(store, path)
        d.load()
        return d, True

    def rebuild(self, name: str) -> int:
        """Read a dictionary's file again: new article store and headword index."""
        old = self.dictionaries[name]
        path = old.metadata.file_path
        old.close()  # Windows: an open store cannot be replaced
        if self.data_dir is not None:
            d, _ = self.open_cached(path, self.data_dir, rebuild=True)
        else:
            d = self.open_file(path)
        d.metadata.name = name
        self.dictionaries[name] = d
        return self.index_store.index_dictionary(d) if self.index_store is not None else d.metadata.word_count

    def attach(self, dictionary: Dictionary, path: Path | str, enabled: bool = True) -> None:
        """Add an already-loaded dictionary at the end of the list (no indexing);
        one with a name already there (a rebuilt dictionary) keeps its place."""
        name = dictionary.metadata.name
        self.failed.pop(name, None)
        old = self.dictionaries.get(name)
        if old is not None and old is not dictionary:
            old.close()
        self.dictionaries[name] = dictionary
        self._ids.pop(name, None)
        if name not in self._order:
            self._order.append(name)
        self._media[name] = MediaResolver(path)
        if enabled:
            self.enabled_names.add(name)
        else:
            self.enabled_names.discard(name)

    def remove_dictionary(self, name: str) -> None:
        if name in self.dictionaries:
            self.dictionaries[name].close()
            del self.dictionaries[name]
        self._ids.pop(name, None)
        if name in self._order:
            self._order.remove(name)
        old_media = self._media.pop(name, None)
        if old_media is not None:
            old_media.close()  # its media zip stays open otherwise (Windows: locked)
        self.enabled_names.discard(name)
        self.failed.pop(name, None)
        if self.index_store is not None:
            self.index_store.remove_dictionary(name)
        self._persist_order()

    def set_enabled(self, name: str, enabled: bool) -> None:
        if enabled:
            self.enabled_names.add(name)
        else:
            self.enabled_names.discard(name)
        if self.index_store is not None:
            self.index_store.set_enabled(name, enabled)

    def is_enabled(self, name: str) -> bool:
        if name in self.failed and name not in self.dictionaries and self.index_store is not None:
            row = self.index_store.get_dictionary(name)
            return bool(row and row["enabled"])
        return name in self.enabled_names

    def note_failed(self, name: str, reason: str) -> None:
        """Remember that a dictionary of the list could not be opened."""
        if name not in self.dictionaries:
            self.failed[name] = reason

    def list_rows(self) -> list[dict]:
        """Every dictionary of the list in list order — also the ones that
        could not be opened (``error`` set) — so none ever disappears.

        Keys: name, path, format, word_count, enabled, loaded, error.
        """
        out = []
        rows = self.index_store.list_dictionaries(enabled_only=False) if self.index_store is not None else []
        listed = set()
        for r in rows:
            name = r["name"]
            listed.add(name)
            d = self.dictionaries.get(name)
            loaded = d is not None
            if not loaded and name not in self.failed:
                continue  # still loading
            out.append({
                "name": name, "path": r["path"], "format": d.metadata.format if loaded else r["format"],
                "word_count": d.metadata.word_count if loaded else int(r["word_count"] or 0),
                "enabled": self.is_enabled(name), "loaded": loaded,
                "error": "" if loaded else self.failed.get(name, ""),
            })
        for name in self._order:
            if name not in listed:
                m = self.dictionaries[name].metadata
                out.append({"name": name, "path": str(m.file_path), "format": m.format,
                            "word_count": m.word_count, "enabled": self.is_enabled(name),
                            "loaded": True, "error": ""})
        return out

    def move_dictionary(self, name: str, delta: int) -> None:
        """Move a dictionary up (``delta < 0``) or down in the list."""
        if name not in self._order:
            return
        i = self._order.index(name)
        j = max(0, min(len(self._order) - 1, i + delta))
        if i != j:
            self._order.insert(j, self._order.pop(i))
            self._persist_order()

    def move_before(self, name: str, target: str | None) -> None:
        """Put ``name`` just before ``target`` (``None`` = at the end) — a drag
        and drop in the dictionary bar, the found-in panel or a list."""
        if name not in self._order or name == target:
            return
        order = [n for n in self._order if n != name]
        j = order.index(target) if target in order else len(order)
        order.insert(j, name)
        if order != self._order:
            self._order = order
            self._persist_order()

    def set_order(self, names: list[str]) -> None:
        """Reorder the loaded dictionaries like ``names`` (unknown names are
        ignored, missing ones keep their order after the given ones)."""
        given = [n for n in names if n in self._order]
        order = given + [n for n in self._order if n not in set(given)]
        if order != self._order:
            self._order = order
            self._persist_order()

    def _persist_order(self) -> None:
        """Write the order of the loaded dictionaries to the list.

        Dictionaries that are in the list but not loaded (file missing, failed
        to open) keep their places: they are never dropped or moved.
        """
        if self.index_store is None:
            return
        all_names = [r["name"] for r in self.index_store.list_dictionaries(enabled_only=False)]
        loaded = set(self._order)
        it = iter([n for n in self._order if n in set(all_names)])
        merged = [next(it) if n in loaded else n for n in all_names]
        merged += [n for n in self._order if n not in set(all_names)]
        if merged != all_names:
            self.index_store.set_order(merged)

    def loaded_names(self) -> list[str]:
        """Names in list order."""
        return list(self._order)

    def title(self, name: str) -> str:
        """The name shown for dictionary ``name``: the one given in Yeniden
        adlandır, else its own."""
        reg = getattr(self.index_store, "registry", None)
        if reg is not None:
            for d in reg.items:
                if d["name"] == name:
                    return d.get("title") or name
        return name

    def set_title(self, name: str, title: str) -> None:
        reg = getattr(self.index_store, "registry", None)
        if reg is not None:
            reg.set_title(name, title)

    # ------------------------------------------------------------ languages (0.3.3)

    def _reg_row(self, name: str) -> dict:
        reg = getattr(self.index_store, "registry", None)
        if reg is not None:
            for d in reg.items:
                if d["name"] == name:
                    return d
        return {}

    def langs(self, name: str) -> tuple[str, str] | None:
        """Dictionary ``name``'s pair: set by hand, else its file's languages,
        else the one in its name (``EN`` → ``TR``)."""
        from . import dictident

        d = self.dictionaries.get(name)
        m = d.metadata if d is not None else None
        row = self._reg_row(name)
        return dictident.dict_langs(m.source_language if m else row.get("source_lang", ""),
                                    m.target_language if m else row.get("target_lang", ""), name,
                                    row.get("lang_from", ""), row.get("lang_to", ""))

    def kind(self, name: str) -> str:
        from . import dictident

        return dictident.dict_kind(name, self.langs(name), self._reg_row(name).get("kind", ""))

    def langs_fixed(self, name: str) -> tuple[str, str, str]:
        """What was set by hand: (from, to, kind), "" each when not."""
        row = self._reg_row(name)
        return row.get("lang_from", ""), row.get("lang_to", ""), row.get("kind", "")

    def set_langs(self, name: str, lang_from: str, lang_to: str, kind: str = "") -> None:
        reg = getattr(self.index_store, "registry", None)
        if reg is not None:
            reg.set_langs(name, lang_from, lang_to, kind)

    def view(self, name: str) -> dict:
        """What is set for this dictionary alone (``core.look.VIEW_KEYS``)."""
        return self._reg_row(name).get("view", {})

    def set_view(self, name: str, view: dict) -> None:
        reg = getattr(self.index_store, "registry", None)
        if reg is not None:
            reg.set_view(name, view)

    def set_pair_filter(self, lang_from: str = "", lang_to: str = "", both: bool = False) -> None:
        """Search only the dictionaries of one pair ("" = any; ``both`` lets
        the reverse direction in too). An empty filter searches all again."""
        self.pair_filter = (lang_from.upper(), lang_to.upper(), bool(both))

    def passes_filter(self, name: str) -> bool:
        from . import dictident

        f, t, both = self.pair_filter
        return dictident.pair_matches(self.langs(name), f, t, both)

    def _active(self, name: str) -> bool:
        if name not in self.enabled_names:
            return False
        if not self.in_group(name):
            return False
        return self.pair_filter[:2] == ("", "") or self.passes_filter(name)

    def dict_id(self, name: str) -> str:
        """The dictionary's id in ``dictionaries.json`` (from its path)."""
        from ..storage.registry import path_id

        if name not in self._ids and name in self.dictionaries:
            self._ids[name] = path_id(self.dictionaries[name].metadata.file_path)
        return self._ids.get(name, "")

    def in_group(self, name: str) -> bool:
        return self.group_ids is None or self.dict_id(name) in self.group_ids

    def set_group(self, ids: list[str] | None) -> None:
        """Search only the dictionaries of a group (``None`` = every one)."""
        self.group_ids = None if ids is None else set(ids)

    def pair_counts(self, enabled_only: bool = False) -> dict[tuple[str, str], int]:
        """How many dictionaries each pair has (``("?", "?")`` = unknown)."""
        out: dict[tuple[str, str], int] = {}
        for name in self._order:
            if enabled_only and name not in self.enabled_names:
                continue
            p = self.langs(name) or ("?", "?")
            out[p] = out.get(p, 0) + 1
        return out

    def media(self, name: str) -> MediaResolver | None:
        return self._media.get(name)

    def set_media(self, name: str, resolver) -> None:
        """The media of an extra source (sound folders, online, 0.3.6): any
        object with ``read(name) -> bytes | None``."""
        self._media[name] = resolver

    # ------------------------------------------------------------ lookups

    def search(self, word: str, exact: bool = True, dictionaries: list[str] | None = None,
               max_articles: int | None = None) -> list[DictionaryEntry]:
        if not word.strip():
            return []
        results: list[DictionaryEntry] = []
        for name in self._order:
            if not self._active(name):
                continue
            if dictionaries is not None and name not in dictionaries:
                continue
            if max_articles is not None and len(results) >= max_articles:
                break
            try:
                entries = self.dictionaries[name].lookup(word, exact=exact)
            except Exception as e:  # noqa: BLE001
                print(f"[dictz] lookup failed in {name}: {e}")
                continue
            results.extend(entries)
        if max_articles is not None:
            results = results[:max_articles]
        return results

    def found_in(self, word: str) -> list[str]:
        """Enabled dictionaries that have ``word`` (exact or case-insensitive)."""
        return [name for name in self._order
                if self._active(name) and self.dictionaries[name].lookup(word, exact=True)]

    def hidden_in(self, word: str) -> list[str]:
        """Dictionaries that have ``word`` but are not searched now: switched
        off, or left out by the group or the language filter (0.4.4)."""
        return [n for n in self._order if not self._active(n) and n in self.dictionaries
                and self.dictionaries[n].lookup(word, exact=True)]

    def word_of_day(self, day: int) -> DictionaryEntry | None:
        """The same article all day (0.4.4): a word of the dictionaries that
        are on, chosen by the number of the day; letters only, three to
        eighteen of them (one is enough in Chinese and Japanese)."""
        pool = [self.dictionaries[n] for n in self._order if self._active(n) and self.dictionaries[n].headwords()]
        x = day * 2654435761 % 4294967296
        for _ in range(60 if pool else 0):
            words = pool[x % len(pool)].headwords()
            x = (x * 1103515245 + 12345) % 4294967296
            w = words[(x >> 8) % len(words)]
            least = 1 if any("\u3040" <= c <= "\u9fff" for c in w) else 3
            if least <= len(w) <= 18 and w.isalpha():
                hits = pool[(x >> 4) % len(pool)].lookup(w, exact=True) or self.search(w, max_articles=1)
                if hits:
                    return hits[0]
        return None

    def random_entry(self, dictionary: str | None = None, rng=None) -> DictionaryEntry | None:
        """A random article from one (or any enabled) dictionary."""
        import random

        rng = rng or random
        names = [dictionary] if dictionary else [n for n in self._order if self._active(n)]
        names = [n for n in names if n in self.dictionaries and self.dictionaries[n].headwords()]
        if not names:
            return None
        d = self.dictionaries[rng.choice(names)]
        word = rng.choice(d.headwords())
        hits = d.lookup(word, exact=True)
        return hits[0] if hits else None

    def enabled_snapshot(self) -> list[tuple[str, Dictionary]]:
        """``[(name, dictionary)]`` of the enabled dictionaries in list order —
        what the suggestion thread works on."""
        return [(n, self.dictionaries[n]) for n in self._order
                if self._active(n) and n in self.dictionaries]

    def all_headwords(self) -> list[str]:
        """Headwords of all enabled dictionaries (list order, each dictionary
        sorted, duplicates removed) — the fuzzy candidate list."""
        got = self.candidates.get(self.enabled_snapshot())
        return list(got[0]) if got else []

    def fuzzy(self, word: str, limit: int = _fuzzy.DEFAULT_LIMIT,
              cutoff: float = _fuzzy.DEFAULT_CUTOFF, wait: bool = True) -> list[tuple[str, float]] | None:
        """"Did you mean" candidates for ``word``, best first. With ``wait``
        false: ``None`` when the candidate list is not built yet (the window
        then asks the suggestion thread)."""
        word = word.strip()
        if not word:
            return []
        got = self.candidates.get(self.enabled_snapshot(), wait=wait)
        if got is None:
            return None
        return _fuzzy.extract_prepared(word, got[0], got[1], limit=limit, cutoff=cutoff)

    def wildcard_matches(self, pattern: str, limit: int = 100) -> list[str]:
        """Headwords of the enabled dictionaries matching ``*`` / ``?``."""
        from . import matching

        got = self.candidates.get(self.enabled_snapshot())
        return matching.wildcard_matches(pattern, got[0], got[1], limit) if got else []

    def loose_matches(self, word: str, limit: int = 20) -> list[str]:
        """Headwords equal to ``word`` without case, whitespace and punctuation."""
        from . import matching

        got = self.candidates.get(self.enabled_snapshot())
        return matching.loose_matches(word, got[0], limit) if got else []

    def regex_matches(self, pattern: str, limit: int = 100) -> list[str]:
        """Headwords in which a regular expression is found (0.4.3)."""
        from . import matching

        got = self.candidates.get(self.enabled_snapshot())
        return matching.regex_matches(pattern, got[0], limit) if got else []

    def phrase_parts(self, text: str, forms=None) -> list[str]:
        """The headwords a searched phrase is made of (0.4.3): from the left,
        always the longest run of words (up to five) some dictionary has;
        ``forms(word)`` gives a single word's base forms. A word nothing is
        found for is left out."""
        out = [hit for _part, hit in self.phrase_pieces(text, forms) if hit]
        return list(dict.fromkeys(out))

    def phrase_pieces(self, text: str, forms=None) -> list[tuple[str, str]]:
        """Every piece of the phrase in its order: what is written, the headword
        found for it ("" = none)."""
        words = [w.strip(".,;:!?\"'()[]{}«»“”‘’…،؛؟。、") for w in text.split()]
        words = [w for w in words if w]
        if len(words) < 2:
            return []
        out: list[tuple[str, str]] = []
        i = 0
        while i < len(words):
            for n in range(min(5, len(words) - i), 0, -1):
                part = " ".join(words[i:i + n])
                hit = part if n < len(words) and self.found_in(part) else None
                if hit is None and n == 1 and forms is not None:
                    hit = next((f for f in forms(part) if self.found_in(f)), None)
                if hit is not None:
                    out.append((part, hit))
                    i += n
                    break
            else:
                out.append((words[i], ""))
                i += 1
        return out

    def meaning(self, word: str, limit: int = 90) -> tuple[str, str]:
        """The first dictionary's article of ``word`` in one line: (text, dictionary)."""
        from .htmltext import gist

        for e in self.search(word, exact=True, max_articles=3):
            if text := gist(e.definition, e.headword, limit):
                return text, e.dictionary_id
        return "", ""

    def suggest(self, prefix: str, limit: int = 30, fuzzy_fill_below: int = FUZZY_FILL_BELOW,
                fuzzy_limit: int = _fuzzy.DEFAULT_LIMIT,
                fuzzy_cutoff: float = _fuzzy.DEFAULT_CUTOFF) -> list[Suggestion]:
        """Prefix hits ranked closest-first, filled up with fuzzy matches when
        there are fewer than ``fuzzy_fill_below``."""
        prefix = prefix.strip()
        if not prefix:
            return []
        from . import matching

        rx = matching.regex_of(prefix)
        if rx is not None:
            return [Suggestion(w) for w in self.regex_matches(rx, limit)]
        if matching.has_wildcard(prefix):
            return [Suggestion(w) for w in self.wildcard_matches(prefix, limit)]
        enabled = [n for n in self._order if self._active(n)]
        words: list[str] = []
        if self.index_store is not None:
            words = [w for w, _ in self.index_store.search_headword(prefix, limit=limit, dictionaries=enabled)]
        else:
            seen: set[str] = set()
            for name in enabled:
                for entry in self.dictionaries[name].lookup(prefix, exact=False):
                    if entry.headword not in seen:
                        seen.add(entry.headword)
                        words.append(entry.headword)
                if len(words) >= limit:
                    words = words[:limit]
                    break
        return merge_suggestions(prefix, words, lambda: self.fuzzy(prefix, fuzzy_limit, fuzzy_cutoff) or [],
                                 limit, fuzzy_fill_below)

    def close_all(self) -> None:
        for dictionary in self.dictionaries.values():
            dictionary.close()
        self.dictionaries.clear()
        self.enabled_names.clear()
        self._order.clear()
        self._media.clear()
