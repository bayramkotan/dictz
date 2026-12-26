"""Tercihler → Ses: a button per sound player that is not installed.

The button runs the system's own installer (``core.audio.install_for``):
``pkexec pacman -S mpv`` / ``apt-get`` / ``dnf`` / ``zypper`` on Linux (the
password is asked in a window), ``winget install …`` on Windows, ``brew
install …`` on macOS. While it runs the button says so; afterwards the
player list is read again. When no installer can run here (no package
manager, only ``sudo``), the command is shown to be copied into a terminal.
The Rust edition has the same row (``gui/prefs_window.rs``).
"""
from __future__ import annotations

import subprocess
import sys

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..core import audio
from ..core.i18n import t
from .threads import SafeThread


class _Run(SafeThread):
    done = Signal(int, str)

    def __init__(self, cmd: list[str]):
        super().__init__()
        self.cmd = cmd

    def run(self) -> None:
        try:
            flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0  # type: ignore[attr-defined]
            p = subprocess.run(self.cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True,
                               errors="replace", creationflags=flags, timeout=1800)
            tail = (p.stderr or p.stdout or "").strip().splitlines()
            self.done.emit(p.returncode, tail[-1] if tail else "")
        except (OSError, subprocess.SubprocessError) as e:
            self.done.emit(-1, str(e))


class PlayerInstall(QWidget):
    """"Not installed" players with an install button each, and which
    player Otomatik uses now."""

    installed = Signal()  # a player was installed: the choice list is read again

    def __init__(self, internal_ok: bool, command: str = "", parent: QWidget | None = None):
        super().__init__(parent)
        self.internal_ok, self.command = internal_ok, command
        self._runs: list[_Run] = []
        self.status = QLabel("")
        self.lay = QVBoxLayout(self)
        self.lay.setContentsMargins(0, 0, 0, 0)
        self.refresh()

    def refresh(self) -> None:
        while self.lay.count():
            item = self.lay.takeAt(0)
            if item.widget():
                item.widget().deleteLater()
            elif item.layout():
                lay = item.layout()
                while lay.count():
                    w = lay.takeAt(0).widget()
                    if w:
                        w.deleteLater()
        now = audio.resolve("auto", self.internal_ok, self.command)
        info = QLabel(t("Otomatik şu an: {player}", player=t(audio.label(now))))
        info.setObjectName("hint")
        self.lay.addWidget(info)
        missing = [p for p, ok in audio.available().items() if not ok]
        if not missing:
            return
        row = QHBoxLayout()
        row.setContentsMargins(0, 0, 0, 0)
        manual: list[str] = []
        for p in missing:
            cmd = audio.install_for(p)
            if not cmd:
                continue
            b = QPushButton(t("{player} kur", player=t(audio.label(p))))
            if cmd[0] == "sudo":  # needs a terminal for the password
                manual.append(" ".join(cmd))
                b.setToolTip(t("Terminalde çalıştırın:") + " " + " ".join(cmd))
                b.clicked.connect(lambda _=False, c=" ".join(cmd): self._copy(c))
            else:
                b.setToolTip(" ".join(cmd))
                b.clicked.connect(lambda _=False, pl=p, c=cmd, btn=b: self._install(pl, c, btn))
            row.addWidget(b)
        row.addStretch(1)
        if row.count() > 1:
            self.lay.addLayout(row)
        self.status = QLabel("")
        self.status.setObjectName("hint")
        self.status.setWordWrap(True)
        self.status.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.lay.addWidget(self.status)
        if manual:
            self.status.setText(t("Terminalde çalıştırın:") + "\n" + "\n".join(manual))

    def _copy(self, cmd: str) -> None:
        QGuiApplication.clipboard().setText(cmd)
        self.status.setText(t("Komut kopyalandı; terminalde çalıştırın:") + " " + cmd)

    def _install(self, player: str, cmd: list[str], button: QPushButton) -> None:
        button.setEnabled(False)
        button.setText(t("{player} kuruluyor…", player=t(audio.label(player))))
        run = _Run(cmd)
        self._runs.append(run)

        def finished(code: int, last: str) -> None:
            self._runs.remove(run)
            if code == 0 and audio.find_program(player):
                self.refresh()
                self.status.setText(t("{player} kuruldu", player=t(audio.label(player))))
                self.installed.emit()
            else:
                button.setEnabled(True)
                button.setText(t("{player} kur", player=t(audio.label(player))))
                self.status.setText(t("{player} kurulamadı", player=t(audio.label(player)))
                                    + (f" ({last})" if last else "") + " — " + " ".join(cmd))

        run.done.connect(finished)
        run.start()
