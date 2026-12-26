"""Persistent history and favorites, stored in SQLite."""
from __future__ import annotations

import sqlite3
import time
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator

from . import safedb


class HistoryStore:
    SCHEMA = """
    CREATE TABLE IF NOT EXISTS history (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        word        TEXT NOT NULL,
        dictionary  TEXT DEFAULT '',
        looked_up   REAL NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_history_word ON history(word);
    CREATE INDEX IF NOT EXISTS idx_history_time ON history(looked_up DESC);
    CREATE TABLE IF NOT EXISTS favorites (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        word        TEXT NOT NULL UNIQUE,
        note        TEXT DEFAULT '',
        added_at    REAL NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_fav_word ON favorites(word);
    """

    def __init__(self, db_path: Path | str):
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._conn: sqlite3.Connection | None = None

    def _connect(self) -> sqlite3.Connection:
        con = sqlite3.connect(str(self.db_path))
        try:
            con.row_factory = sqlite3.Row
            con.executescript(self.SCHEMA)
            if not any(r["name"] == "folder" for r in con.execute("PRAGMA table_info(favorites)")):
                con.execute("ALTER TABLE favorites ADD COLUMN folder TEXT DEFAULT ''")  # 0.4.4
            con.commit()
        except BaseException:
            con.close()
            raise
        return con

    def open(self, thorough: bool = False) -> None:
        """``thorough``: check the whole file first (after a crash)."""
        if self._conn is not None:
            return
        self._conn, broken = safedb.open_or_renew(self.db_path, self._connect, thorough)
        if broken is not None:
            with self._cursor() as cur:
                cur.executemany("INSERT OR IGNORE INTO favorites (word, note, added_at) VALUES (?, ?, ?)",
                                safedb.rows_left(broken, "SELECT word, note, added_at FROM favorites"))
                cur.executemany("UPDATE favorites SET folder = ? WHERE word = ?",
                                safedb.rows_left(broken, "SELECT folder, word FROM favorites WHERE folder <> ''"))
                cur.executemany("INSERT INTO history (word, dictionary, looked_up) VALUES (?, ?, ?)",
                                safedb.rows_left(broken, "SELECT word, dictionary, looked_up FROM history"))

    def close(self) -> None:
        if self._conn is not None:
            self._conn.close()
            self._conn = None

    @contextmanager
    def _cursor(self) -> Iterator[sqlite3.Cursor]:
        if self._conn is None:
            self.open()
        assert self._conn is not None
        cur = self._conn.cursor()
        try:
            yield cur
            self._conn.commit()
        except Exception:
            self._conn.rollback()
            raise
        finally:
            cur.close()

    def record(self, word: str, dictionary: str = "") -> None:
        if not word:
            return
        with self._cursor() as cur:
            cur.execute(
                "INSERT INTO history (word, dictionary, looked_up) VALUES (?, ?, ?)",
                (word, dictionary, time.time()),
            )

    def recent(self, limit: int = 100) -> list[str]:
        with self._cursor() as cur:
            cur.execute(
                "SELECT word FROM history GROUP BY word ORDER BY MAX(looked_up) DESC LIMIT ?",
                (limit,),
            )
            return [row["word"] for row in cur.fetchall()]

    def remove_history(self, word: str) -> None:
        with self._cursor() as cur:
            cur.execute("DELETE FROM history WHERE word = ?", (word,))

    def count(self) -> int:
        with self._cursor() as cur:
            cur.execute("SELECT COUNT(*) FROM history")
            return cur.fetchone()[0]

    def purge(self, max_entries: int) -> int:
        """Keep only the newest ``max_entries`` lookups. Returns rows deleted."""
        with self._cursor() as cur:
            cur.execute(
                "DELETE FROM history WHERE id NOT IN "
                "(SELECT id FROM history ORDER BY looked_up DESC, id DESC LIMIT ?)",
                (max_entries,),
            )
            return cur.rowcount

    def clear_favorites(self) -> None:
        with self._cursor() as cur:
            cur.execute("DELETE FROM favorites")

    def clear_history(self) -> None:
        with self._cursor() as cur:
            cur.execute("DELETE FROM history")

    def add_favorite(self, word: str, note: str = "") -> None:
        if not word:
            return
        with self._cursor() as cur:
            cur.execute(
                "INSERT OR IGNORE INTO favorites (word, note, added_at) VALUES (?, ?, ?)",
                (word, note, time.time()),
            )

    def remove_favorite(self, word: str) -> None:
        with self._cursor() as cur:
            cur.execute("DELETE FROM favorites WHERE word = ?", (word,))

    def toggle_favorite(self, word: str) -> bool:
        if self.is_favorite(word):
            self.remove_favorite(word)
            return False
        self.add_favorite(word)
        return True

    def is_favorite(self, word: str) -> bool:
        with self._cursor() as cur:
            cur.execute("SELECT 1 FROM favorites WHERE word = ?", (word,))
            return cur.fetchone() is not None

    def favorites(self, limit: int = 500) -> list[str]:
        with self._cursor() as cur:
            cur.execute("SELECT word FROM favorites ORDER BY added_at DESC LIMIT ?", (limit,))
            return [row["word"] for row in cur.fetchall()]

    # ------------------------------------------------------------ folders (0.4.4)
    def folders(self) -> list[tuple[str, int]]:
        """The folders of the favourites with their word counts, by name."""
        with self._cursor() as cur:
            cur.execute("SELECT folder AS f, COUNT(*) AS n FROM favorites WHERE COALESCE(folder, '') <> '' GROUP BY f")
            return sorted(((r["f"], int(r["n"])) for r in cur.fetchall()), key=lambda x: (x[0].lower(), x[0]))

    def favorites_in(self, folder: str, limit: int = 500) -> list[str]:
        with self._cursor() as cur:
            cur.execute("SELECT word FROM favorites WHERE folder = ? ORDER BY added_at DESC LIMIT ?", (folder, limit))
            return [row["word"] for row in cur.fetchall()]

    def folder_of(self, word: str) -> str:
        with self._cursor() as cur:
            cur.execute("SELECT COALESCE(folder, '') AS f FROM favorites WHERE word = ?", (word,))
            row = cur.fetchone()
            return row["f"] if row else ""

    def set_folder(self, word: str, folder: str) -> None:
        """Put a favourite in a folder ("" = none)."""
        with self._cursor() as cur:
            cur.execute("UPDATE favorites SET folder = ? WHERE word = ?", (" ".join(folder.split()), word))

    def rename_folder(self, old: str, new: str) -> None:
        """Rename a folder; ``new`` empty = its words stay, without a folder."""
        with self._cursor() as cur:
            cur.execute("UPDATE favorites SET folder = ? WHERE folder = ?", (" ".join(new.split()), old))

    def set_note(self, word: str, note: str) -> None:
        with self._cursor() as cur:
            cur.execute("UPDATE favorites SET note = ? WHERE word = ?", (note, word))

    def get_note(self, word: str) -> str:
        with self._cursor() as cur:
            cur.execute("SELECT note FROM favorites WHERE word = ?", (word,))
            row = cur.fetchone()
            return row["note"] if row else ""

    # ------------------------------------------------------------ export / import (0.3.6)
    def history_items(self, limit: int = 1_000_000) -> list[dict]:
        """``{word, time, count}`` per word, the last looked-up first."""
        with self._cursor() as cur:
            cur.execute(
                "SELECT word, MAX(looked_up) AS t, COUNT(*) AS n FROM history GROUP BY word "
                "ORDER BY t DESC LIMIT ?", (limit,))
            return [{"word": r["word"], "time": float(r["t"]), "count": int(r["n"])} for r in cur.fetchall()]

    def favorite_items(self, limit: int = 1_000_000) -> list[dict]:
        """``{word, time, note, folder}`` per favourite, the newest first."""
        with self._cursor() as cur:
            cur.execute("SELECT word, note, added_at, COALESCE(folder, '') AS folder FROM favorites "
                        "ORDER BY added_at DESC LIMIT ?", (limit,))
            return [{"word": r["word"], "time": float(r["added_at"]), "note": r["note"] or "",
                     "folder": r["folder"]} for r in cur.fetchall()]

    def import_history(self, records: list[dict]) -> int:
        """Add the words that are not in the history yet. Returns how many."""
        have = {w["word"] for w in self.history_items()}
        now = time.time()
        added = 0
        with self._cursor() as cur:
            for r in reversed(records):
                if r["word"] in have:
                    continue
                t = float(r.get("time") or 0) or now
                for _ in range(max(1, int(r.get("count") or 1))):
                    cur.execute("INSERT INTO history (word, dictionary, looked_up) VALUES (?, '', ?)", (r["word"], t))
                have.add(r["word"])
                added += 1
        return added

    def import_favorites(self, records: list[dict]) -> int:
        """Add the favourites that are not there yet (a note fills an empty one)."""
        now = time.time()
        added = 0
        with self._cursor() as cur:
            for r in reversed(records):
                t = float(r.get("time") or 0) or now
                cur.execute("INSERT OR IGNORE INTO favorites (word, note, added_at, folder) VALUES (?, ?, ?, ?)",
                            (r["word"], r.get("note", ""), t, r.get("folder", "")))
                if cur.rowcount:
                    added += 1
                    continue
                for what in ("note", "folder"):
                    if r.get(what):
                        cur.execute(f"UPDATE favorites SET {what} = ? WHERE word = ? AND COALESCE({what}, '') = ''",
                                    (r[what], r["word"]))
        return added
