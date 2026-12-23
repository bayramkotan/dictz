"""Dictionary groups (0.4.3): named sets of dictionaries, one of them active.

Same file and rules as the Rust edition (``dictz-rs/src/groups.rs``):
``groups.json`` in the data folder ::

    {"version": 1, "active": "Tıp", "groups": [{"name": "Tıp", "dictionaries": ["<id>", …]}]}

A dictionary is named by its id in ``dictionaries.json``, so renaming it
changes nothing. ``active`` "" = every dictionary is searched.
"""
from __future__ import annotations

import contextlib
import json
import os
from pathlib import Path

GROUPS_FILE = "groups.json"


class Groups:
    def __init__(self, data_dir: Path | str | None):
        self.path = Path(data_dir) / GROUPS_FILE if data_dir is not None else None
        self.active = ""
        self.items: list[dict] = []
        self.reload()

    def reload(self) -> None:
        self.active, self.items = "", []
        if self.path is None:
            return
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return
        if not isinstance(data, dict):
            return
        for g in data.get("groups") or []:
            name = str(g.get("name") or "").strip() if isinstance(g, dict) else ""
            if name and self.get(name) is None:
                ids = [str(i) for i in g.get("dictionaries") or []]
                self.items.append({"name": name, "dictionaries": list(dict.fromkeys(ids))})
        active = str(data.get("active") or "")
        self.active = active if self.get(active) is not None else ""

    def to_text(self) -> str:
        return json.dumps({"version": 1, "active": self.active, "groups": self.items},
                          ensure_ascii=False, indent=1) + "\n"

    def save(self) -> None:
        if self.path is None:
            return
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_name(f".{self.path.name}.{os.getpid()}.tmp")
        tmp.write_text(self.to_text(), encoding="utf-8")
        with contextlib.suppress(FileNotFoundError):
            os.replace(tmp, self.path)

    def names(self) -> list[str]:
        return [g["name"] for g in self.items]

    def get(self, name: str) -> dict | None:
        return next((g for g in self.items if g["name"] == name), None)

    def find(self, name: str) -> str | None:
        """Exact name, else the same without regard to case."""
        if self.get(name) is not None:
            return name
        return next((n for n in self.names() if n.lower() == name.lower()), None)

    def ids(self, name: str) -> list[str]:
        g = self.get(name)
        return list(g["dictionaries"]) if g else []

    def set(self, name: str, ids: list[str]) -> None:
        """Create the group or replace what is in it."""
        name = name.strip()
        if not name:
            return
        ids = list(dict.fromkeys(ids))
        g = self.get(name)
        if g is None:
            self.items.append({"name": name, "dictionaries": ids})
        else:
            g["dictionaries"] = ids
        self.save()

    def add(self, name: str, ids: list[str]) -> None:
        self.set(name, self.ids(name) + ids)

    def drop(self, name: str, ids: list[str]) -> None:
        if self.get(name) is not None:
            self.set(name, [i for i in self.ids(name) if i not in ids])

    def replace_id(self, old: str, new: str) -> None:
        """A dictionary's file moved: its id changed."""
        hit = False
        for g in self.items:
            if old in g["dictionaries"]:
                g["dictionaries"] = list(dict.fromkeys(new if i == old else i for i in g["dictionaries"]))
                hit = True
        if hit:
            self.save()

    def rename(self, name: str, new: str) -> bool:
        new = new.strip()
        g = self.get(name)
        if g is None or not new or (new != name and self.get(new) is not None):
            return False
        g["name"] = new
        if self.active == name:
            self.active = new
        self.save()
        return True

    def delete(self, name: str) -> None:
        self.items = [g for g in self.items if g["name"] != name]
        if self.active == name:
            self.active = ""
        self.save()

    def set_active(self, name: str) -> None:
        """"" = every dictionary."""
        self.active = name if self.get(name) is not None else ""
        self.save()
