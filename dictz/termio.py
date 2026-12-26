"""Keys and screen of the terminal for ``dct tui`` (0.4.5): Linux, macOS and
Windows without any package. The Rust edition uses crossterm."""
from __future__ import annotations

import os
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager

_SEQ = {
    "[A": "up", "[B": "down", "[C": "right", "[D": "left", "[H": "home", "[F": "end", "[1~": "home", "[4~": "end",
    "[7~": "home", "[8~": "end", "[3~": "delete", "[5~": "pgup", "[6~": "pgdn", "[Z": "backtab", "OA": "up",
    "OB": "down", "OC": "right", "OD": "left", "OH": "home", "OF": "end", "OP": "f1", "[11~": "f1", "[[A": "f1",
}
_CONTROL = {"\r": "enter", "\n": "enter", "\t": "tab", "\x7f": "backspace", "\x08": "backspace", "\x1b": "esc"}
_WINDOWS = {"H": "up", "P": "down", "M": "right", "K": "left", "G": "home", "O": "end", "S": "delete", "I": "pgup",
            "Q": "pgdn", ";": "f1", "\x0f": "backtab"}


def keys(text: str) -> list[str]:
    """What the terminal sent → the names of the keys."""
    out: list[str] = []
    i = 0
    while i < len(text):
        ch = text[i]
        if ch == "\x1b" and i + 1 < len(text):
            for n in (5, 4, 3, 2):
                if (name := _SEQ.get(text[i + 1:i + 1 + n])) is not None:
                    out.append(name)
                    i += 1 + n
                    break
            else:
                if text[i + 1] in "[O":  # an unknown sequence: to its last letter
                    i += 2
                    while i < len(text) and not ("@" <= text[i] <= "~"):
                        i += 1
                    i += 1
                else:
                    out.append("esc")
                    i += 1
            continue
        if ch in _CONTROL:
            out.append(_CONTROL[ch])
        elif ch < " ":
            out.append(f"ctrl-{chr(ord(ch) + 96)}")
        else:
            out.append(ch)
        i += 1
    return out


class _Unix:
    def __enter__(self):
        import termios
        import tty

        self.fd = sys.stdin.fileno()
        self.old = termios.tcgetattr(self.fd)
        tty.setraw(self.fd)
        return self

    def __exit__(self, *exc) -> None:
        import termios

        termios.tcsetattr(self.fd, termios.TCSADRAIN, self.old)

    def read(self, wait: float) -> list[str]:
        import codecs
        import select

        if not select.select([self.fd], [], [], wait)[0]:
            return []
        dec = codecs.getincrementaldecoder("utf-8")("replace")
        text = dec.decode(os.read(self.fd, 1024))
        # the rest of a letter or of a key's sequence that is still on its way
        while (dec.getstate()[0] or text.endswith("\x1b")) and select.select([self.fd], [], [], 0.03)[0]:
            text += dec.decode(os.read(self.fd, 1024))
        return keys(text)


class _Windows:
    def __enter__(self):
        import ctypes

        k = ctypes.windll.kernel32
        self.k, self.out = k, k.GetStdHandle(-11)
        self.mode = ctypes.c_ulong()
        k.GetConsoleMode(self.out, ctypes.byref(self.mode))
        k.SetConsoleMode(self.out, self.mode.value | 0x4)  # ENABLE_VIRTUAL_TERMINAL_PROCESSING
        return self

    def __exit__(self, *exc) -> None:
        self.k.SetConsoleMode(self.out, self.mode.value)

    def read(self, wait: float) -> list[str]:
        import msvcrt

        end = time.monotonic() + wait
        while not msvcrt.kbhit():
            if time.monotonic() >= end:
                return []
            time.sleep(0.01)
        out: list[str] = []
        while msvcrt.kbhit():
            ch = msvcrt.getwch()
            if ch in "\x00\xe0":
                if (name := _WINDOWS.get(msvcrt.getwch())) is not None:
                    out.append(name)
            else:
                if "\ud800" <= ch <= "\udbff":  # the first half of an emoji
                    ch = (ch + msvcrt.getwch()).encode("utf-16", "surrogatepass").decode("utf-16", "replace")
                out += keys(ch)
        return out


@contextmanager
def terminal() -> Iterator[_Unix | _Windows]:
    """The whole screen, keys one by one; everything as before at the end, also
    after an error."""
    t = _Windows() if sys.platform == "win32" else _Unix()
    with t:
        sys.stdout.write("\x1b[?1049h\x1b[2J")
        sys.stdout.flush()
        try:
            yield t
        finally:
            sys.stdout.write("\x1b[0m\x1b[?25h\x1b[?1049l")
            sys.stdout.flush()


def run(screen, color: bool = True) -> None:
    """Draw, read, until the screen is done."""
    from .core.term import paint

    with terminal() as t:
        last: list[str] = []
        size = (0, 0)
        while not screen.done:
            now = os.get_terminal_size()
            if tuple(now) != size:
                size, last = tuple(now), []
            lines, at = screen.frame(*size)
            painted = [paint(x, color) for x in lines]
            out = ["\x1b[?25l"]
            for i, p in enumerate(painted):
                if i >= len(last) or last[i] != p:
                    out.append(f"\x1b[{i + 1};1H{p}\x1b[0m\x1b[K")
            if at >= 0:
                out.append(f"\x1b[1;{at + 1}H\x1b[?25h")
            sys.stdout.write("".join(out))
            sys.stdout.flush()
            last = painted
            got = t.read(0.12 if screen.dirty else 0.5)
            for k in got:
                screen.key(k)
            if not got:
                screen.search()
