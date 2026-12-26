"""Read aloud with the AI voice (0.3.8) — the window's side of ``core/voices.py``.

Downloading a voice and making the sound run in a thread of their own; the
window is told by signals and plays the WAV with its sound player, so the
volume, the speed of the player and the replay button work as for a
dictionary's own sounds.
"""
from __future__ import annotations

import threading
from pathlib import Path

from PySide6.QtCore import QObject, Signal
from PySide6.QtWidgets import QMessageBox, QWidget

from ..core import voices
from ..core.i18n import t


class Reader(QObject):
    """One reader for the window: the newest request wins."""

    ready = Signal(object, str)      # the WAV (Path), what it says
    failed = Signal(str)             # a message for the status bar
    progress = Signal(str, int, int)  # voice, done, total (bytes; total 0 = unpacking)
    downloaded = Signal(str)         # voice

    def __init__(self, prefs, cache: Path, parent: QObject | None = None):
        super().__init__(parent)
        self.prefs = prefs
        self.cache = cache
        self._serial = 0
        self._downloading: set[str] = set()
        self._cancel = False

    # ------------------------------------------------------------ public
    def voice_of(self, lang: str) -> str:
        return voices.chosen(self.prefs["voice.voices"], lang)

    def say(self, lang: str, text: str, parent: QWidget | None = None, key: str = "",
            limit: int = 300) -> bool:
        """Read ``text`` in ``lang`` (with ``key`` instead of the chosen voice);
        False when it will not be read (switched off, no engine, declined)."""
        text = voices.spoken_text(text, limit)
        if not text:
            return False
        if not voices.available():
            self.failed.emit(t("Yapay zekâ sesi için sherpa-onnx gerekli: pip install sherpa-onnx"))
            return False
        key = key or self.voice_of(lang)
        if not key or key == "off":
            self.failed.emit(t("{lang} için ses kapalı (Tercihler → Sesli okuma)", lang=voices.language_name(lang)))
            return False
        where = voices.folder(self.prefs)
        self._serial += 1
        serial = self._serial
        if voices.installed(key, where) or voices.is_system(key):
            self._start(serial, key, where, text)
            return True
        if key in self._downloading:
            self.failed.emit(t("Ses indiriliyor: {voice}", voice=voices.describe(key)))
            return False
        if self.prefs["voice.ask"] and parent is not None:
            answer = QMessageBox.question(
                parent, t("Sesli okuma"),
                t("{lang} sesi bu bilgisayarda yok. İndirilsin mi?", lang=voices.language_name(lang))
                + f"\n\n{voices.describe(key)}\n\n"
                + t("Bir kez indirilir; sonra internetsiz okur."))
            if answer != QMessageBox.StandardButton.Yes:
                return False
        self.download(key, then=(serial, text))
        return True

    def download(self, key: str, then: tuple[int, str] | None = None) -> None:
        where = voices.folder(self.prefs)
        if key in self._downloading:
            return
        self._downloading.add(key)

        def run() -> None:
            try:
                voices.download(key, where, progress=lambda d, n: self.progress.emit(key, d, n),
                                cancelled=lambda: self._cancel)
            except voices.VoiceError as exc:
                self.failed.emit(t("Ses indirilemedi: {voice} — {error}", voice=key, error=str(exc)))
                return
            finally:
                self._downloading.discard(key)
            self.downloaded.emit(key)
            if then is not None and then[0] == self._serial:
                self._make(then[0], key, where, then[1])

        threading.Thread(target=run, daemon=True, name=f"voice-download-{key}").start()

    def downloading(self, key: str) -> bool:
        return key in self._downloading

    def stop(self) -> None:
        """Stop downloads (the window is closing)."""
        self._cancel = True

    # ------------------------------------------------------------ the thread
    def _start(self, serial: int, key: str, where: Path, text: str) -> None:
        threading.Thread(target=self._make, args=(serial, key, where, text), daemon=True,
                         name="voice-read").start()

    def _make(self, serial: int, key: str, where: Path, text: str) -> None:
        try:
            wav = voices.speak_file(key, where, text, float(self.prefs["voice.speed"]), self.cache)
        except voices.VoiceError as exc:
            self.failed.emit(str(exc))
            return
        except Exception as exc:  # onnxruntime errors
            self.failed.emit(f"{key}: {exc}")
            return
        if serial == self._serial:
            self.ready.emit(wav, text)
