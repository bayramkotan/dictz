"""Anki (0.3.6): a word and its article become a new card through the
AnkiConnect add-on (Anki → Tools → Add-ons → code 2055492159), like
GoldenDict's "Send word to Anki". Same request as ``dictz-rs/src/anki.rs``.
"""
from __future__ import annotations

import base64
import html
import json
import re


def note_back(text: str) -> str:
    """The article text as the card's back (HTML: escaped, lines kept)."""
    return html.escape(text.strip()).replace("\n", "<br>")


def sound_name(front: str, file: str) -> str:
    """A name of its own in Anki's media folder: ``dictz_apple.mp3``."""
    word = re.sub(r"[^\w-]+", "_", front.lower()).strip("_")[:60] or "word"
    return f"dictz_{word}.{file.rsplit('.', 1)[-1].lower()}"


def note_request(prefs, front: str, back_html: str, sound: tuple[str, bytes] | None = None) -> dict:
    """``sound``: (file name, data) of the pronunciation, played on the back (0.4.4)."""
    tags = [t for t in str(prefs["anki.tags"]).replace(",", " ").split() if t]
    back = str(prefs["anki.back_field"]) or "Back"
    audio = {"audio": [{"filename": sound_name(front, sound[0]), "data": base64.b64encode(sound[1]).decode(),
                        "fields": [back]}]} if sound else {}
    return {
        "action": "addNote",
        "version": 6,
        "params": {"note": {
            "deckName": str(prefs["anki.deck"]) or "Default",
            "modelName": str(prefs["anki.model"]) or "Basic",
            "fields": {str(prefs["anki.front_field"]) or "Front": front,
                       back: back_html},
            "options": {"allowDuplicate": bool(prefs["anki.allow_duplicates"]),
                        "duplicateScope": "deck"},
            "tags": tags,
            **audio,
        }},
    }


def answer_error(text: str) -> str | None:
    """AnkiConnect's error (``None`` = the card was added)."""
    try:
        data = json.loads(text)
    except ValueError:
        return text.strip()[:200] or "?"
    if isinstance(data, dict) and data.get("error"):
        return str(data["error"])
    return None


def add_note(prefs, front: str, back_html: str, sound: tuple[str, bytes] | None = None, timeout: float = 6.0) -> str | None:
    """Send the card; ``None`` when it was added, else why not."""
    import urllib.request

    body = json.dumps(note_request(prefs, front, back_html, sound)).encode()
    url = str(prefs["anki.url"]).strip() or "http://127.0.0.1:8765"
    try:
        req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=timeout) as r:  # noqa: S310 — the user's AnkiConnect address
            return answer_error(r.read().decode("utf-8", "replace"))
    except OSError as exc:
        return f"AnkiConnect: {exc}"
