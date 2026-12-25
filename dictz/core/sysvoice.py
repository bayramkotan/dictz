"""The computer's own voices (0.4.4): espeak-ng on Linux, ``say`` on macOS,
the installed Windows voices. For the languages the AI voices do not read
(Hebrew, Japanese, Korean, Tamil …), or instead of an AI voice.

Same commands as the Rust edition (``dictz-rs/src/sysvoice.rs``;
``tests/data/parity/sysvoice_golden.json``). In ``voices.py`` they are voices
called ``system-<language>`` with nothing to download.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

PREFIX = "system-"
#: languages without an AI voice: name, what ▶ says. Off until chosen.
EXTRA = {
    "az": ("Azərbaycanca", "Salam"),
    "bg": ("Български", "Здравей"),
    "bn": ("বাংলা", "নমস্কার"),
    "el": ("Ελληνικά", "Γεια σου"),
    "et": ("Eesti", "Tere"),
    "he": ("עברית", "שלום"),
    "hr": ("Hrvatski", "Bok"),
    "ja": ("日本語", "こんにちは"),
    "ko": ("한국어", "안녕하세요"),
    "ku": ("Kurdî", "Silav"),
    "ky": ("Кыргызча", "Салам"),
    "lt": ("Lietuvių", "Labas"),
    "ms": ("Bahasa Melayu", "Helo"),
    "sq": ("Shqip", "Përshëndetje"),
    "ta": ("தமிழ்", "வணக்கம்"),
    "te": ("తెలుగు", "నమస్కారం"),
    "th": ("ไทย", "สวัสดี"),
    "tk": ("Türkmençe", "Salam"),
    "uz": ("Oʻzbekcha", "Salom"),
}
#: what espeak-ng calls a language otherwise
ESPEAK_NAMES = {"zh": "cmn", "no": "nb"}

# the words come through the environment: nothing in them can be a command
WINDOWS_SCRIPT = (
    "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Speech; "
    "$s=New-Object System.Speech.Synthesis.SpeechSynthesizer; "
    "$v=$s.GetInstalledVoices() | Where-Object { $_.Enabled -and "
    "$_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq $env:DICTZ_LANG } | Select-Object -First 1; "
    "if (-not $v) { exit 3 }; $s.SelectVoice($v.VoiceInfo.Name); $s.Rate=[int]$env:DICTZ_RATE; "
    "$s.SetOutputToWaveFile($env:DICTZ_OUT); $s.Speak($env:DICTZ_TEXT); $s.Dispose()"
)


def system() -> str:
    return {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")


def program() -> str | None:
    """The program that reads, or None."""
    names = {"windows": ("powershell", "pwsh"), "macos": ("say",)}.get(system(), ("espeak-ng", "espeak"))
    return next((p for p in map(shutil.which, names) if p), None)


def available() -> bool:
    return program() is not None


def mac_voice(listing: str, lang: str) -> str:
    """The first voice of ``lang`` in the answer of ``say -v ?``
    (``Yelda   tr_TR    # Merhaba``), "" = none."""
    for line in listing.splitlines():
        head = line.split("#", 1)[0].rstrip()
        name, _, code = head.rpartition(" ")
        if name.strip() and code[:2].lower() == lang and code[2:3] in ("", "_", "-"):
            return name.strip()
    return ""


def command(where: str, prog: str, lang: str, text: str, speed: float, out: str,
            voice: str = "") -> tuple[list[str], dict[str, str]]:
    """What is run to write ``text`` into the WAV ``out``, and its environment."""
    speed = max(0.5, min(2.0, float(speed)))
    if where == "windows":
        return ([prog, "-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT],
                {"DICTZ_LANG": lang, "DICTZ_TEXT": text, "DICTZ_OUT": out, "DICTZ_RATE": str(int((speed - 1) * 10))})
    if where == "macos":
        return [prog, "-v", voice, "-r", str(int(175 * speed)), "-o", out, "--file-format=WAVE",
                "--data-format=LEI16@22050", "--", text], {}
    return [prog, "-v", ESPEAK_NAMES.get(lang, lang), "-s", str(int(160 * speed)), "-w", out, "--", text], {}


def _run(args: list[str], env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(args, env={**os.environ, **(env or {})}, stdin=subprocess.DEVNULL, capture_output=True,
                          timeout=60, check=False, creationflags=0x08000000 if os.name == "nt" else 0)


def speak(lang: str, text: str, speed: float, out: Path) -> None:
    """Write ``text`` read by the computer's voice into ``out``."""
    from .voices import VoiceError

    prog, where = program(), system()
    if prog is None:
        raise VoiceError("no voice program on this computer (Linux: install espeak-ng)")
    voice = ""
    try:
        if where == "macos":
            voice = mac_voice(_run([prog, "-v", "?"]).stdout.decode("utf-8", "replace"), lang)
            if not voice:
                raise VoiceError(f"this computer has no voice for {lang}")
        args, env = command(where, prog, lang, text, speed, str(out), voice)
        r = _run(args, env)
    except (OSError, subprocess.SubprocessError) as e:
        raise VoiceError(f"{prog}: {e}") from e
    if r.returncode != 0 or not out.is_file() or out.stat().st_size <= 44:
        out.unlink(missing_ok=True)
        said = r.stderr.decode("utf-8", "replace").strip().splitlines()
        raise VoiceError(f"this computer has no voice for {lang}" + (f" ({said[0]})" if said and r.returncode != 3 else ""))
