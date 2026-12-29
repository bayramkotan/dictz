"""The days in a row (0.4.5): one set of rules for every edition of dictz.

A day counts when a lesson or a round of cards ends (five answers or more), or
after ten answers. A missed day is covered by a freeze: one is earned with
every seventh day of the row, two at most are kept, and a covered day does
not make the row longer. ``dictz-rs/src/streak.rs`` and the phone's
``lib/core/streak.dart`` do the same; ``tests/data/streak.json`` holds the
examples all three are checked with.

Kept in the progress file beside the cards: ``streak``, ``best``,
``freezes``, ``done_day``, ``days`` (day → answers, -1 = covered by a freeze)
and ``did`` (what of today's three tasks is done).
"""
from __future__ import annotations

from dataclasses import dataclass, field
from datetime import date

ROUND, ANSWERS = 5, 10  # answers in a finished round / without one
EVERY, MOST = 7, 2  # a freeze every … days, … at most
BADGES = (3, 7, 30, 100, 365)
KEEP = 400  # days remembered
TASKS = {"review": 5, "looked": 3, "lesson": 1}


def number(day: str) -> int:
    """yyyy-mm-dd as a day number (0 = not a day)."""
    try:
        return date.fromisoformat(day).toordinal()
    except ValueError:
        return 0


def iso(n: int) -> str:
    return date.fromordinal(n).isoformat()


@dataclass
class Event:
    """What a day that was just done brought."""

    streak: int
    badge: int = 0  # 3, 7, 30 … when it was reached for the first time
    freeze: bool = False  # one was earned
    saved: int = 0  # days covered by freezes


@dataclass
class Streak:
    streak: int = 0
    best: int = 0
    freezes: int = 0
    done_day: str = ""
    days: dict[str, int] = field(default_factory=dict)
    did: dict[str, int] = field(default_factory=dict)

    @staticmethod
    def read(m: dict) -> Streak:
        """From a progress file; an older one has only ``streak`` and ``last_day``."""
        def num(k: str) -> int:
            v = m.get(k)
            return max(int(v), 0) if isinstance(v, (int, float)) else 0

        s = Streak(num("streak"), num("best"), min(num("freezes"), MOST), str(m.get("done_day") or ""))
        for name in ("days", "did"):
            raw = m.get(name)
            if isinstance(raw, dict):
                getattr(s, name).update({str(k): int(v) for k, v in raw.items() if isinstance(v, (int, float))})
        last = number(str(m.get("last_day") or ""))
        if not number(s.done_day):
            s.done_day = ""
            if s.streak and last:
                s.done_day = iso(last)
                s.days = {iso(last - i): 1 for i in range(min(s.streak, KEEP))}
                s.freezes = min(s.streak // EVERY, MOST)
            else:
                s.streak = 0
        s.best = max(s.best, s.streak)
        return s

    def write(self) -> dict:
        return {"streak": self.streak, "best": self.best, "freezes": self.freezes, "done_day": self.done_day,
                "days": self.days, "did": self.did}

    # ------------------------------------------------------------ how it stands
    def missed(self, today: int) -> int:
        """Whole days without a lesson since the last one that counts."""
        return max(today - number(self.done_day) - 1, 0) if self.done_day else 0

    def alive(self, today: int) -> bool:
        return self.streak > 0 and self.missed(today) <= self.freezes

    def now(self, today: int) -> int:
        """The days in a row, 0 when the row is broken."""
        return self.streak if self.alive(today) else 0

    def left(self, today: int) -> int:
        """The freezes left; the days missed so far are taken off."""
        return self.freezes - self.missed(today) if self.alive(today) else self.freezes

    def done(self, today: int) -> bool:
        return bool(self.done_day) and iso(today) == self.done_day

    def day(self, n: int, today: int) -> int:
        """A square of the calendar: answers of the day, -1 = covered, 0 = nothing."""
        kept = self.days.get(iso(n), 0)
        last = number(self.done_day)
        return -1 if not kept and self.alive(today) and last < n < today else kept

    def next_badge(self) -> int:
        """The badge to aim for (0 = all are there)."""
        return next((b for b in BADGES if b > self.best), 0)

    # ------------------------------------------------------------ what happens
    def answered(self, today: int, answers: int) -> Event | None:
        """After an answer; ``answers`` = today's, this one included."""
        if self.done(today):
            self.days[self.done_day] = answers
            return None
        return self.mark(today, answers) if answers >= ANSWERS else None

    def round_over(self, today: int, answers: int) -> Event | None:
        """A lesson or a round of cards has ended."""
        return self.mark(today, answers) if answers >= ROUND else None

    def mark(self, today: int, answers: int) -> Event | None:
        last = number(self.done_day)
        if today <= last:
            if last - today > 1:  # the clock was wrong: go on from the right day
                self.days = {d: n for d, n in self.days.items() if number(d) < today}
                self.done_day = iso(today)
                self.days[self.done_day] = max(answers, 1)
            return None
        event = Event(1)
        if self.alive(today):
            event.saved = self.missed(today)
            for n in range(last + 1, today):
                self.days[iso(n)] = -1
            self.freezes -= event.saved
            self.streak += 1
        else:
            self.streak = 1
        event.streak = self.streak
        self.done_day = iso(today)
        self.days[self.done_day] = max(answers, 1)
        self.days = {d: n for d, n in sorted(self.days.items()) if number(d) > today - KEEP}
        if self.streak % EVERY == 0 and self.freezes < MOST:
            self.freezes += 1
            event.freeze = True
        if self.streak > self.best:
            self.best = self.streak
            event.badge = self.streak if self.streak in BADGES else 0
        return event

    # ------------------------------------------------------------ today's tasks
    def tasks(self, due: int, looked: int) -> list[tuple[str, int, int]]:
        """(task, done, of) for today: old words, words looked up, a lesson.
        ``due`` / ``looked``: the words still waiting; a task without words is
        left out."""
        out = []
        for name, most in TASKS.items():
            got = self.did.get(name, 0)
            of = most if name == "lesson" else min(got + (due if name == "review" else looked), most)
            if of:
                out.append((name, min(got, of), of))
        return out
