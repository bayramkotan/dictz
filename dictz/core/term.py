"""Text in a terminal (0.4.5): how wide it is, where it breaks, its colours.

A line is a list of (text, style) spans; ``paint`` turns it into escape codes.
Everything here is pure and the same as ``dictz-rs/src/term.rs`` (golden files
``term_golden.json`` and ``tui_golden.json``).
"""
from __future__ import annotations

import re
import unicodedata
from functools import lru_cache

Line = list[tuple[str, str]]

#: Signs that take no room: combining marks, joiners, direction marks.
_ZERO = ((0x300, 0x36F), (0x483, 0x489), (0x591, 0x5BD), (0x5BF, 0x5BF), (0x5C1, 0x5C2), (0x5C4, 0x5C5),
         (0x610, 0x61A), (0x64B, 0x65F), (0x670, 0x670), (0x6D6, 0x6DC), (0x6DF, 0x6E4), (0x6E7, 0x6E8),
         (0x6EA, 0x6ED), (0x93C, 0x93C), (0x941, 0x948), (0x94D, 0x94D), (0xE31, 0xE31), (0xE34, 0xE3A),
         (0xE47, 0xE4E), (0x1AB0, 0x1AFF), (0x1DC0, 0x1DFF), (0x200B, 0x200F), (0x202A, 0x202E),
         (0x2060, 0x2064), (0x20D0, 0x20F0), (0xFE00, 0xFE0F), (0xFE20, 0xFE2F), (0xFEFF, 0xFEFF),
         (0x1F3FB, 0x1F3FF), (0xE0100, 0xE01EF))
#: Signs that take two places: East Asian and emoji.
_WIDE = ((0x1100, 0x115F), (0x2E80, 0x303E), (0x3041, 0x33FF), (0x3400, 0x4DBF), (0x4E00, 0x9FFF),
         (0xA000, 0xA4CF), (0xAC00, 0xD7A3), (0xF900, 0xFAFF), (0xFE30, 0xFE4F), (0xFF00, 0xFF60),
         (0xFFE0, 0xFFE6), (0x1F300, 0x1F64F), (0x1F680, 0x1F6FF), (0x1F900, 0x1F9FF), (0x20000, 0x3FFFD))

STYLES = {
    "": "", "b": "1", "dim": "2", "head": "1;38;5;75", "word": "1;38;5;215", "pos": "38;5;114", "ipa": "38;5;80",
    "num": "1;38;5;75", "ex": "38;5;247", "sel": "48;5;24;38;5;231;1", "bar": "38;5;240", "key": "1;38;5;215",
    "err": "1;38;5;203", "star": "38;5;220", "ok": "38;5;114",
}

#: Short names of parts of speech at the head of an article or a sense.
_POS = {
    "n", "v", "vt", "vi", "adj", "adv", "prep", "conj", "pron", "interj", "det", "num", "aux", "art", "phr", "abbr",
    "pl", "sing", "is", "f", "sf", "zf", "zm", "ünl", "bağ", "ed", "m", "nt", "s", "subst", "a", "noun", "verb",
    "adjective", "adverb", "preposition", "conjunction", "pronoun", "interjection",
}
_IPA = re.compile(r"/[^/\s][^/]{0,60}/|\[[^\]\s][^\]]{0,60}\]")
_NUM = re.compile(r"(?:\d{1,2}[.)]|[a-z]\)|[IVX]{1,4}\.) ")


def _in(c: int, table) -> bool:
    return any(a <= c <= b for a, b in table)


@lru_cache(maxsize=4096)
def is_letter(ch: str) -> bool:
    """A letter or a mark on one (Hindi vowel signs, Arabic points)."""
    return unicodedata.category(ch)[0] in "LM"


def _word_end(text: str, pos: int) -> int:
    """Where the word starting at ``pos`` ends, with a full stop after it."""
    end = pos
    while end < len(text) and is_letter(text[end]):
        end += 1
    return end + 1 if pos < end < len(text) and text[end] == "." else end


def char_width(ch: str) -> int:
    c = ord(ch)
    if c < 0x300:
        return 1 if c >= 32 and not 0x7F <= c < 0xA0 else 0
    return 0 if _in(c, _ZERO) else 2 if _in(c, _WIDE) else 1


def width(text: str) -> int:
    return sum(map(char_width, text))


def cut(text: str, room: int) -> str:
    """At most ``room`` places; … when something is left out."""
    text = "".join(ch if ord(ch) >= 32 else " " for ch in text)
    if width(text) <= room:
        return text
    if room <= 0:
        return ""
    out, used = "", 0
    for ch in text:
        w = char_width(ch)
        if used + w > room - 1:
            break
        out += ch
        used += w
    return out + "…"


def pad(text: str, room: int) -> str:
    """Exactly ``room`` places."""
    text = cut(text, room)
    return text + " " * (room - width(text))


def line_width(line: Line) -> int:
    return sum(width(t) for t, _ in line)


def fit(line: Line, room: int, style: str = "") -> Line:
    """A line of exactly ``room`` places."""
    out: Line = []
    left = room
    for text, st in line:
        if left <= 0:
            break
        part = cut(text, left)
        out.append((part, st))
        left -= width(part)
        if part != text:
            break
    if left > 0:
        out.append((" " * left, style))
    return out


def wrap(line: Line, room: int, hang: int) -> list[Line]:
    """Break at spaces; the following lines start ``hang`` places in."""
    room = max(room, 8)
    hang = min(hang, room // 2)
    pieces: Line = []
    for text, st in line:
        pieces += [(p, st) for p in re.findall(r" +|[^ ]+", text)]
    out: list[Line] = []
    cur: Line = []
    used = 0
    for text, st in pieces:
        w = width(text)
        if used + w > room:
            if text.startswith(" "):
                out.append(cur)
                cur, used = [(" " * hang, "")] if hang else [], hang
                continue
            if used > hang:
                if cur and not cur[-1][0].strip(" ") and len(cur) > 1:
                    cur.pop()
                out.append(cur)
                cur, used = [(" " * hang, "")] if hang else [], hang
            while used + w > room:  # a word longer than the line (or Chinese, without spaces)
                head = ""
                for ch in text:
                    if used + width(head) + char_width(ch) > room:
                        break
                    head += ch
                if not head:
                    break
                out.append([*cur, (head, st)])
                text = text[len(head):]
                cur, used = [(" " * hang, "")] if hang else [], hang
                w = width(text)
            if not text:
                continue
        elif used == hang and hang and text.startswith(" ") and out and len(cur) <= 1:
            continue  # no space at the head of a continued line
        cur.append((text, st))
        used += w
    if cur or not out:
        out.append(cur)
    return [_joined(x) for x in out]


def _joined(line: Line) -> Line:
    out: Line = []
    for text, st in line:
        if out and out[-1][1] == st:
            out[-1] = (out[-1][0] + text, st)
        else:
            out.append((text, st))
    return out


def dress(text: str) -> Line:
    """One line of an article: sense number, pronunciation, part of speech,
    example in their colours."""
    body = text.lstrip(" ")
    lead = len(text) - len(body)
    if lead >= 4 and not _NUM.match(body):
        return [(text, "ex")]
    out: Line = [(" " * lead, "")] if lead else []
    pos = 0
    if m := _NUM.match(body):
        out.append((m.group(), "num"))
        pos = m.end()
    fresh = True  # still in the head of the line: here a short word names the part of speech
    while pos < len(body):
        if m := _IPA.match(body, pos):
            out.append((m.group(), "ipa"))
            pos = m.end()
            continue
        if (end := _word_end(body, pos)) > pos:
            w = body[pos:end]
            if fresh and w.rstrip(".").lower() in _POS and (w.endswith(".") or len(w) > 3):
                out.append((w, "pos"))
            else:
                fresh = False
                out.append((w, ""))
            pos = end
            continue
        out.append((body[pos], ""))
        pos += 1
    return _joined(out)


_SOUND = re.compile(r"\[♪ [^\]\n]*\]\U0001f50a?")


def short_sounds(text: str) -> str:
    """``[♪ https://…/very/long.mp3]`` → ``♪``: a terminal cannot play the link."""
    return _SOUND.sub("♪", text)


def article(headword: str, text: str, room: int, indent: int = 2) -> list[Line]:
    """An article for ``room`` places: the headword once, everything wrapped."""
    out: list[Line] = []
    lines = short_sounds(text).split("\n")
    first: Line = [(headword, "word")]
    if lines and lines[0].lower().startswith(headword.lower()) and headword:
        rest = lines[0][len(headword):]
        if not rest or not (rest[0].isalnum() or rest[0] in "'’-"):
            body = dress(rest.lstrip(" "))
            if body:
                first += [("  ", ""), *body]
            lines = lines[1:]
    out += wrap(first, room, indent)
    for ln in lines:
        if not ln.strip():
            if out and out[-1]:
                out.append([])
            continue
        lead = len(ln) - len(ln.lstrip(" "))
        m = _NUM.match(ln.lstrip(" "))
        hang = indent + lead + (width(m.group()) if m else 0)
        out += wrap([(" " * indent, ""), *dress(ln)], room, hang)
    while out and not out[-1]:
        out.pop()
    return out


def paint(line: Line, color: bool = True) -> str:
    if not color:
        return "".join(t for t, _ in line).rstrip()
    return "".join(f"\x1b[{STYLES[st]}m{t}\x1b[0m" if STYLES.get(st) else t for t, st in line)
