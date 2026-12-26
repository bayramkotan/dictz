"""Threads that outlive their window safely.

Qt ends the whole program ("QThread: Destroyed while thread is still running")
when a running thread's object goes away — with the window that started it, or at
the end of the program. A :class:`SafeThread` belongs to no window while it
runs: it is kept here until it has finished.
"""
from __future__ import annotations

from PySide6.QtCore import QThread

_running: set[QThread] = set()


class SafeThread(QThread):
    def start(self, *args) -> None:
        self.setParent(None)
        _running.add(self)
        self.finished.connect(self._ended)
        super().start(*args)

    def _ended(self) -> None:
        # ``finished`` comes a moment before the thread is really over
        self.wait(2000)
        _running.discard(self)


def running() -> list[QThread]:
    return list(_running)
