"""Writes streak.json: what the rules of the days in a row give (Python's
answers; the Rust edition and the phone must give the same)."""
import json
import random
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
from dictz.core.streak import Streak, iso, number  # noqa: E402

D = number("2026-12-01")


def play(name: str, start: dict, steps: list, look: int) -> dict:
    s = Streak.read(start)
    out = []
    for kind, day, answers in steps:
        e = (s.answered if kind == "a" else s.round_over)(day, answers)
        out.append([kind, iso(day), answers, None if e is None else [e.streak, e.badge, int(e.freeze), e.saved]])
    return {"name": name, "file": start, "steps": out, "look": iso(look), "now": s.now(look), "left": s.left(look),
            "done": s.done(look), "squares": [s.day(look - 13 + i, look) for i in range(14)],
            "next": s.next_badge(), "write": s.write()}


def cases() -> list[dict]:
    out = [
        play("empty", {}, [], D),
        play("answers without a round", {}, [("a", D, i) for i in range(1, 12)], D),
        play("a short round does not count", {}, [("r", D, 4), ("r", D, 5), ("r", D, 9)], D + 1),
        play("ten days, a freeze", {}, [("r", D + i, 6) for i in range(10)], D + 9),
        play("a missed day is covered", {}, [("r", D + i, 6) for i in range(7)] + [("r", D + 8, 7)], D + 8),
        play("still covered, not yet played", {}, [("r", D + i, 6) for i in range(7)], D + 8),
        play("two missed, one freeze", {}, [("r", D + i, 6) for i in range(7)] + [("r", D + 9, 7)], D + 9),
        play("an older file", {"streak": 15, "last_day": iso(D - 1), "today": 4}, [("r", D, 6)], D),
        play("an older file, long ago", {"streak": 5, "last_day": iso(D - 9)}, [("r", D, 6)], D),
        play("a clock that was wrong", {}, [("r", D, 6), ("r", D + 1, 6), ("r", D + 900, 6), ("r", D + 2, 6), ("r", D + 3, 6)], D + 3),
        play("a flight to the west", {}, [("r", D, 6), ("r", D + 1, 6), ("r", D, 8), ("r", D + 2, 6)], D + 2),
        play("strange values", {"streak": -3, "best": "x", "freezes": 99, "done_day": "2026-13-45", "days": [1], "did": None}, [("r", D, 6)], D),
    ]
    r = random.Random(7)
    for k in range(20):
        day, steps = D, []
        for _ in range(60):
            day += r.choice((0, 1, 1, 1, 1, 1, 1, 2, 2, 3, 5))
            steps.append((r.choice("ar"), day, r.randrange(1, 24)))
        out.append(play(f"random {k}", {}, steps, day + r.randrange(4)))
    return out


if __name__ == "__main__":
    text = "[\n" + ",\n".join(json.dumps(c) for c in cases()) + "\n]\n"
    (HERE / "streak.json").write_bytes(text.encode())
