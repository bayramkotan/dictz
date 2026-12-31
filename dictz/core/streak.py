"""The days in a row (0.4.5): one set of rules for every edition of dictz.

A day counts when a lesson or a round of cards ends (five answers or more), or
after ten answers. A missed day is covered by a freeze: one is earned with
every seventh day of the row, two at most are kept, and a covered day does
not make the row longer. ``dictz-rs/src/streak.rs`` and the phone's
``lib/core/streak.dart`` do the same; ``tests/data/streak.json`` holds the
examples all three are checked with.

0.4.6 adds what makes a row worth looking at: a flame that grows, whole days
(all of the day's tasks done), a medal for every month, awards in steps, and
a way back: a row of three days or more that broke at most three days ago
(savers aside) comes back with 25 answers on the day of the return.

Kept in the progress file beside the cards: ``streak``, ``best``,
``freezes``, ``done_day``, ``days`` (day → answers, -1 = covered by a freeze),
``did`` (what of today's three tasks is done), ``answers`` / ``total`` (all
answers and days so far), ``whole`` (the whole days), ``wholes`` (how many
there were), ``lost`` / ``lost_day`` (the row that can still come back) and
``known`` (the steps of the awards already celebrated).
"""
from __future__ import annotations

from dataclasses import dataclass, field
from datetime import date

ROUND, ANSWERS = 5, 10  # answers in a finished round / without one
EVERY, MOST = 7, 2  # a freeze every … days, … at most
BADGES = (3, 7, 14, 30, 50, 100, 180, 365, 500, 1000)
FLAMES = (1, 7, 30, 100, 365)  # the days that make the flame grow
MONTH = (10, 15, 20)  # days in a month: bronze, silver, gold
BACK, GRACE = 25, 3  # answers that bring a lost row back, days it waits
KEEP = 400  # days remembered
TASKS = {"review": 5, "looked": 3, "lesson": 1}
AWARDS = {
    "row": BADGES,
    "days": (10, 25, 50, 100, 200, 365, 730),
    "words": (10, 50, 100, 250, 500, 1000),
    "looked": (5, 25, 50, 100, 250),
    "answers": (100, 500, 1000, 2500, 5000, 10000),
    "whole": (1, 5, 10, 25, 50, 100),
}


def flame(days: int) -> int:
    """How big the flame of a row is: 0 (none) to 5."""
    return sum(days >= n for n in FLAMES)


def steps(name: str, value: int) -> tuple[int, int, int]:
    """(step reached, the last goal, the next one or 0) of an award."""
    goals = AWARDS[name]
    n = sum(value >= g for g in goals)
    return n, goals[n - 1] if n else 0, goals[n] if n < len(goals) else 0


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
    back: int = 0  # days of a lost row that came back


@dataclass
class Streak:
    streak: int = 0
    best: int = 0
    freezes: int = 0
    done_day: str = ""
    days: dict[str, int] = field(default_factory=dict)
    did: dict[str, int] = field(default_factory=dict)
    answers: int = 0
    total: int = 0
    whole: list[str] = field(default_factory=list)
    wholes: int = 0
    lost: int = 0
    lost_day: str = ""
    known: dict[str, int] | None = None  # None: a file from before the awards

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
        done = [n for n in s.days.values() if n > 0]
        s.answers = num("answers") if "answers" in m else sum(done)
        s.total = num("total") if "total" in m else max(len(done), s.best)
        raw = m.get("whole")
        s.whole = sorted({d for d in raw if isinstance(d, str) and number(d)}) if isinstance(raw, list) else []
        s.wholes = max(num("wholes"), len(s.whole))
        s.lost, s.lost_day = num("lost"), str(m.get("lost_day") or "")
        if not s.lost or not number(s.lost_day):
            s.lost, s.lost_day = 0, ""
        raw = m.get("known")
        if isinstance(raw, dict):
            s.known = {str(k): int(v) for k, v in raw.items() if isinstance(v, (int, float))}
        return s

    def write(self) -> dict:
        return {"streak": self.streak, "best": self.best, "freezes": self.freezes, "done_day": self.done_day,
                "days": self.days, "did": self.did, "answers": self.answers, "total": self.total,
                "whole": self.whole, "wholes": self.wholes, "lost": self.lost, "lost_day": self.lost_day,
                **({} if self.known is None else {"known": self.known})}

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

    def goal(self, today: int) -> tuple[int, int]:
        """The marks on the way this row is between: (the last one, the next
        one); 0 = the start, or nothing more to come."""
        n = self.now(today)
        return (max((b for b in BADGES if b <= n), default=0), next((b for b in BADGES if b > n), 0))

    def to_saver(self, today: int) -> int:
        """Days until the next saver (0 = the pocket is full)."""
        return EVERY - self.now(today) % EVERY if self.left(today) < MOST else 0

    def month(self, year: int, month: int) -> tuple[int, int, int]:
        """(days done, whole days, medal 0 … 3) of a month."""
        head = f"{year:04d}-{month:02d}-"
        done = sum(n > 0 and d.startswith(head) for d, n in self.days.items())
        return done, sum(d.startswith(head) for d in self.whole), sum(done >= n for n in MONTH)

    def week(self, today: int, back: int = 0) -> list[int]:
        """The answers of a week, Monday first; ``back`` weeks ago."""
        first = today - (today - 1) % 7 - 7 * back
        return [max(self.days.get(iso(first + i), 0), 0) for i in range(7)]

    def rescue(self, today: int) -> int:
        """The days of a broken row that can still come back today (0 = none)."""
        if self.done(today):
            return self.lost
        late = self.missed(today) - self.freezes
        return self.streak if self.streak >= BADGES[0] and 0 < late <= GRACE else 0

    # ------------------------------------------------------------ what happens
    def answered(self, today: int, answers: int) -> Event | None:
        """After an answer; ``answers`` = today's, this one included."""
        self.answers += 1
        if self.done(today):
            self.days[self.done_day] = answers
            return self._come_back(today, answers)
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
                self.whole = [d for d in self.whole if number(d) < today]
                self.lost, self.lost_day = 0, ""
            return None
        event = Event(1)
        self.lost, self.lost_day = self.rescue(today), ""
        if self.alive(today):
            event.saved = self.missed(today)
            for n in range(last + 1, today):
                self.days[iso(n)] = -1
            self.freezes -= event.saved
            self.streak += 1
        else:
            if self.lost:
                self.lost_day = self.done_day
            self.streak = 1
        self.total += 1
        self.done_day = iso(today)
        self.days[self.done_day] = max(answers, 1)
        self.days = {d: n for d, n in sorted(self.days.items()) if number(d) > today - KEEP}
        self.whole = [d for d in self.whole if number(d) > today - KEEP]
        return self._come_back(today, answers) or self._reached(event)

    def _reached(self, event: Event) -> Event:
        event.streak = self.streak
        if self.streak % EVERY == 0 and self.freezes < MOST:
            self.freezes += 1
            event.freeze = True
        if self.streak > self.best:
            event.badge = next((b for b in reversed(BADGES) if self.best < b <= self.streak), 0)
            self.best = self.streak
        return event

    def _come_back(self, today: int, answers: int) -> Event | None:
        """Enough answers on the day of the return: the lost row goes on."""
        if not self.lost or answers < BACK:
            return None
        event = Event(0, back=self.lost)
        for n in range(number(self.lost_day) + 1, today):
            self.days[iso(n)] = -1
        self.streak = self.lost + 1
        self.lost, self.lost_day = 0, ""
        return self._reached(event)

    def fill(self, today: int, due: int, looked: int) -> bool:
        """Is today whole (every task done)? True once, when it has become so."""
        if not self.done(today) or self.done_day in self.whole:
            return False
        if any(k < of for _, k, of in self.tasks(due, looked)):
            return False
        self.whole.append(self.done_day)
        self.wholes += 1
        return True

    def values(self, words: int, looked: int) -> dict[str, int]:
        """What the awards are counted from."""
        return {"row": self.best, "days": self.total, "words": words, "looked": looked,
                "answers": self.answers, "whole": self.wholes}

    def news(self, values: dict[str, int]) -> list[tuple[str, int]]:
        """The awards that have just gone up: (name, the goal reached), once.
        A row older than the awards gets them without a celebration."""
        now = {k: steps(k, v)[0] for k, v in values.items()}
        old = self.known if self.known is not None else {} if self.total <= 1 else now
        out = [(k, steps(k, values[k])[1]) for k, n in now.items() if n > old.get(k, 0)]
        self.known = {k: max(n, old.get(k, 0)) for k, n in now.items()}
        return out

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
