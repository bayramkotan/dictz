"""A look into a dictionary before it is installed (0.4.5): it is downloaded
into a folder of its own, a few articles are read, the folder goes away. The
same as ``dictz-rs/src/center/preview.rs``."""
from __future__ import annotations

import shutil
from collections.abc import Callable
from pathlib import Path

from .install import Installer, InstallError
from .sources import center_dir

#: Bigger downloads are not fetched for a look (the command line can, ``--yes``).
MOST = 60 * 1024 * 1024


def samples(words: list[str], limit: int) -> list[str]:
    """``limit`` headwords spread over the list, words before signs and numbers."""
    good = [w for w in words if len(w) > 2 and w[0].isalpha()] or words
    n = len(good)
    if n <= limit:
        return list(dict.fromkeys(good))
    return list(dict.fromkeys(good[n * (i + 1) // (limit + 1)] for i in range(limit)))


def preview(installer: Installer, entry: dict, word: str = "", limit: int = 3,
            progress: Callable[[str, int, int], None] | None = None,
            cancelled: Callable[[], bool] | None = None) -> dict:
    """``{"name", "words", "articles": [[headword, article], …]}``; with
    ``word`` the articles of that word."""
    from ..core.query_manager import QueryManager

    if entry.get("supported") is False:
        raise InstallError(f"{entry['name']}: dictz cannot open this format yet")
    root = center_dir(installer.data_dir) / "preview"
    shutil.rmtree(root, ignore_errors=True)
    book = None
    try:
        inst = Installer(root, installer.sources, installer.http, root / "d", installer.verify, False)
        rec = inst.install(entry, progress, cancelled)
        book = QueryManager.open_file(Path(rec["files"][0]))
        words = sorted(book.headwords())
        picked = [word] if word else samples(words, limit)
        articles = []
        for w in picked:
            articles += [[e.headword, e.definition] for e in book.lookup(w, exact=True)[:1 if not word else limit]]
        return {"name": book.metadata.name or entry["name"], "words": len(words), "articles": articles}
    finally:
        if book is not None:
            book.close()
        shutil.rmtree(root, ignore_errors=True)
