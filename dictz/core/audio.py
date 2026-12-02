"""Sound playback choices, shared by both editions (``dictz-rs/src/audioplay.rs``).

The setting ``audio.player`` picks who plays a dictionary's sounds:

* ``auto`` — the player that sounds best: ``audio.command`` when one is
  typed (like GoldenDict's "external program" field); else mpv or FFplay
  when installed (on every system: they resample with libswresample and
  slow a sound down without lowering its pitch); on Linux then VLC /
  MPlayer; then the built-in player; then any external player; else the
  system's
* ``internal`` — Qt Multimedia (Python) / rodio (Rust) in the program
* ``ffplay``, ``mpv``, ``vlc``, ``mplayer`` — that program, if installed
* ``system`` — the system's default program for the file
* ``command`` — ``audio.command``, ``{file}`` is the sound file

The end of a word used to be cut off: players stop the device when the
data ends, before its buffer has been heard. Every sound the built-in
players get therefore ends with :data:`TAIL_MS` of silence
(:func:`pad_wav`), and the Rust player waits for the buffer to drain.
``audio.speed`` (0.5–1.5) slows a sound down to hear it better — without
lowering its pitch (a slowed-down, deeper voice was one reason sounds were
"muffled"). ``audio.volume`` goes up to :data:`MAX_VOLUME` % for quiet
sound packs; above 100 % every player is told to amplify.
"""
from __future__ import annotations

import io
import os
import shutil
import sys
import wave
from pathlib import Path

PLAYERS: tuple[tuple[str, str], ...] = (
    ("auto", "Otomatik"),
    ("internal", "Dahili oynatıcı"),
    ("mpv", "mpv"),
    ("ffplay", "FFplay (FFmpeg)"),
    ("vlc", "VLC"),
    ("mplayer", "MPlayer"),
    ("system", "Sistemin oynatıcısı"),
    ("command", "Özel komut"),
)
EXTERNAL = ("mpv", "ffplay", "vlc", "mplayer")
# the players ``auto`` takes before the built-in one on every system
BEST = ("mpv", "ffplay")
TAIL_MS = 350
MAX_VOLUME = 200

# where Windows / macOS install them when they are not on PATH
_KNOWN_PATHS = {
    "vlc": [r"C:\Program Files\VideoLAN\VLC\vlc.exe", r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe",
            "/Applications/VLC.app/Contents/MacOS/VLC"],
    "mpv": [r"C:\Program Files\mpv\mpv.exe", "/Applications/mpv.app/Contents/MacOS/mpv",
            "/opt/homebrew/bin/mpv", "/usr/local/bin/mpv"],
    "ffplay": ["/opt/homebrew/bin/ffplay", "/usr/local/bin/ffplay"],
    "mplayer": ["/opt/homebrew/bin/mplayer", "/usr/local/bin/mplayer"],
}


def _winget_links() -> list[str]:
    """winget puts portable programs (mpv, FFmpeg) here; it is on PATH only
    for programs started after the install."""
    base = os.environ.get("LOCALAPPDATA", "")
    return [os.path.join(base, "Microsoft", "WinGet", "Links")] if base else []


def find_program(name: str) -> str | None:
    """The path of an external player, or ``None`` when it is not installed."""
    exe = "cvlc" if name == "vlc" and sys.platform.startswith("linux") and shutil.which("cvlc") else name
    found = shutil.which(exe)
    if found:
        return found
    for p in _KNOWN_PATHS.get(name, []):
        if os.path.isfile(p):
            return p
    if sys.platform == "win32":
        for d in _winget_links():
            p = os.path.join(d, name + ".exe")
            if os.path.isfile(p):
                return p
    return None


# ------------------------------------------------------------------ install
# package per player and package manager (FFplay comes with FFmpeg)
_PACKAGES = {
    "pacman": {"mpv": "mpv", "ffplay": "ffmpeg", "vlc": "vlc", "mplayer": "mplayer"},
    "apt-get": {"mpv": "mpv", "ffplay": "ffmpeg", "vlc": "vlc", "mplayer": "mplayer"},
    "dnf": {"mpv": "mpv", "ffplay": "ffmpeg", "vlc": "vlc", "mplayer": "mplayer"},
    "zypper": {"mpv": "mpv", "ffplay": "ffmpeg", "vlc": "vlc", "mplayer": "MPlayer"},
    "winget": {"mpv": "shinchiro.mpv", "ffplay": "Gyan.FFmpeg", "vlc": "VideoLAN.VLC"},
    "brew": {"mpv": "mpv", "ffplay": "ffmpeg", "vlc": "--cask vlc", "mplayer": "mplayer"},
}
LINUX_MANAGERS = ("pacman", "apt-get", "dnf", "zypper")


def system_name() -> str:
    """``linux``, ``windows`` or ``macos`` (same words as Rust's ``std::env::consts::OS``)."""
    if sys.platform == "win32":
        return "windows"
    return "macos" if sys.platform == "darwin" else "linux"


def install_command(player: str, system: str, tools: list[str] | tuple[str, ...]) -> list[str]:
    """The command that installs ``player`` on ``system`` with the tools
    found there (``tools``: pkexec, sudo, pacman, apt-get, dnf, zypper, winget,
    brew); ``[]`` when there is none. Linux asks for the password through
    ``pkexec`` (a window), else ``sudo`` (run in a terminal). Same in Rust."""
    if system == "windows":
        pkg = _PACKAGES["winget"].get(player) if "winget" in tools else None
        return ["winget", "install", "--id", pkg, "--exact", "--silent", "--accept-package-agreements",
                "--accept-source-agreements", "--disable-interactivity"] if pkg else []
    if system == "macos":
        pkg = _PACKAGES["brew"].get(player) if "brew" in tools else None
        return ["brew", "install", *pkg.split()] if pkg else []
    mgr = next((m for m in LINUX_MANAGERS if m in tools), None)
    pkg = _PACKAGES[mgr].get(player) if mgr else None
    root = next((r for r in ("pkexec", "sudo") if r in tools), None)
    if not pkg or not root:
        return []
    args = {"pacman": ["-S", "--needed", "--noconfirm"], "apt-get": ["install", "-y"],
            "dnf": ["install", "-y"], "zypper": ["--non-interactive", "install"]}[mgr]
    return [root, mgr, *args, pkg]


def install_tools() -> list[str]:
    """The tools of :func:`install_command` found on this computer."""
    names = ("pkexec", "sudo", *LINUX_MANAGERS) if system_name() == "linux" else \
        ("winget",) if system_name() == "windows" else ("brew",)
    found = [n for n in names if shutil.which(n)]
    if system_name() == "macos" and "brew" not in found and any(
            os.path.isfile(p) for p in ("/opt/homebrew/bin/brew", "/usr/local/bin/brew")):
        found.append("brew")
    return found


def install_for(player: str) -> list[str]:
    """:func:`install_command` for this computer; on macOS ``brew`` by its
    full path when it is not on PATH (programs started from the Dock)."""
    cmd = install_command(player, system_name(), install_tools())
    if cmd and cmd[0] == "brew" and not shutil.which("brew"):
        cmd[0] = next(p for p in ("/opt/homebrew/bin/brew", "/usr/local/bin/brew") if os.path.isfile(p))
    return cmd


def split_command(s: str) -> list[str]:
    """A command line split at spaces; "…" and '…' group (quotes removed).
    No backslash escapes, so Windows paths stay as they are. Same in Rust."""
    out: list[str] = []
    cur, have, quote = [], False, ""
    for c in s:
        if quote:
            if c == quote:
                quote = ""
            else:
                cur.append(c)
        elif c.isspace():
            if have:
                out.append("".join(cur))
                cur, have = [], False
        elif c in "\"'":
            quote, have = c, True
        else:
            cur.append(c)
            have = True
    if have:
        out.append("".join(cur))
    return out


def player_command(player: str, program: str, file: str, volume: int, speed: float,
                   custom: str = "") -> list[str]:
    """The command line that plays ``file`` with ``player`` (found at
    ``program``) at ``volume`` (0–:data:`MAX_VOLUME`) and ``speed`` (0.5–1.5),
    keeping the pitch. Same in Rust."""
    v = max(0, min(MAX_VOLUME, int(volume)))
    s = f"{max(0.5, min(1.5, float(speed))):g}"
    if player == "mpv":
        loud = [f"--volume-max={MAX_VOLUME}"] if v > 100 else []
        return [program, "--no-video", "--really-quiet", *loud, f"--volume={v}", f"--speed={s}", file]
    if player == "ffplay":
        boost = f"volume={v / 100:g}," if v > 100 else ""
        return [program, "-nodisp", "-autoexit", "-loglevel", "quiet", "-volume", str(min(v, 100)),
                "-af", f"{boost}atempo={s},apad=pad_dur={TAIL_MS / 1000:g}", file]
    if player == "vlc":
        return [program, "-I", "dummy", "--play-and-exit", "--no-video", f"--rate={s}",
                f"--gain={v / 100:.2f}", file]
    if player == "mplayer":
        loud = ["-softvol", "-softvol-max", str(MAX_VOLUME), "-volume", str(v // 2)] if v > 100 else ["-volume", str(v)]
        return [program, "-really-quiet", "-novideo", *loud, "-af", "scaletempo", "-speed", s, file]
    if player == "command":
        parts = split_command(custom)
        if not parts:
            return []
        if not any("{file}" in p for p in parts):
            parts.append("{file}")
        return [p.replace("{file}", file).replace("{volume}", str(v)).replace("{speed}", s) for p in parts]
    return []


def pad_wav(data: bytes, ms: int = TAIL_MS) -> bytes | None:
    """A PCM WAV with ``ms`` of silence added at the end (``None`` when
    ``data`` is not a WAV the ``wave`` module reads)."""
    try:
        with wave.open(io.BytesIO(data), "rb") as r:
            params = r.getparams()
            frames = r.readframes(r.getnframes())
    except (wave.Error, EOFError, ValueError):
        return None
    silence_byte = b"\x80" if params.sampwidth == 1 else b"\x00"  # 8-bit WAV is unsigned
    n = int(params.framerate * ms / 1000)
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(params.nchannels)
        w.setsampwidth(params.sampwidth)
        w.setframerate(params.framerate)
        w.writeframes(frames + silence_byte * (n * params.nchannels * params.sampwidth))
    return out.getvalue()


def pcm_to_wav(pcm: bytes, rate: int, channels: int, sampwidth: int = 2, ms: int = TAIL_MS) -> bytes:
    """Decoded samples as a WAV, with ``ms`` of silence at the end."""
    n = int(rate * ms / 1000) * channels * sampwidth
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(sampwidth)
        w.setframerate(rate)
        w.writeframes(pcm + (b"\x80" if sampwidth == 1 else b"\x00") * n)
    return out.getvalue()


def prefers_external() -> bool:
    """On Linux ``auto`` takes VLC / MPlayer too before the built-in player."""
    return sys.platform.startswith("linux")


def resolve(player: str, internal_ok: bool, command: str = "", prefer_external: bool | None = None) -> str:
    """The player that really plays (see the module text): ``auto`` →
    the typed command, else mpv / FFplay, else (Linux) VLC / MPlayer, else
    the built-in player, else any external one, else the system's; an
    external player that is not installed → ``system``; ``command`` without
    a command → ``auto``."""
    if prefer_external is None:
        prefer_external = prefers_external()
    if player == "auto":
        if command.strip():
            return "command"
        installed = [p for p in EXTERNAL if find_program(p)]
        best = next((p for p in installed if p in BEST), None)
        if best:
            return best
        if prefer_external and installed:
            return installed[0]
        if internal_ok:
            return "internal"
        return installed[0] if installed else "system"
    if player == "internal" and not internal_ok:
        return resolve("auto", False, "", prefer_external)
    if player == "command" and not command.strip():
        return resolve("auto", internal_ok, "", prefer_external)
    if player in EXTERNAL and not find_program(player):
        return "system"
    return player


def label(player: str) -> str:
    """The (Turkish) name of a player choice; translate with ``t()``."""
    return dict(PLAYERS).get(player, player)


def gain_wav(data: bytes, volume: int) -> bytes:
    """A PCM WAV (as :func:`pad_wav` writes it) with its samples multiplied
    by ``volume`` / 100, clipped; for the built-in player above 100 %, whose
    output cannot go louder (the Rust player amplifies in ``audiodsp``)."""
    import array

    f = max(0, min(MAX_VOLUME, int(volume))) / 100
    if f == 1.0:
        return data
    try:
        with wave.open(io.BytesIO(data), "rb") as r:
            params = r.getparams()
            frames = r.readframes(r.getnframes())
    except (wave.Error, EOFError, ValueError):
        return data
    w = params.sampwidth
    if w == 1:
        out = bytes(max(0, min(255, round((b - 128) * f) + 128)) for b in frames)
    elif w in (2, 4):
        a = array.array("h" if w == 2 else "i")
        a.frombytes(frames[: len(frames) - len(frames) % w])
        if sys.byteorder == "big":
            a.byteswap()
        hi = (1 << (8 * w - 1)) - 1
        a = array.array(a.typecode, (max(-hi - 1, min(hi, round(x * f))) for x in a))
        if sys.byteorder == "big":
            a.byteswap()
        out = a.tobytes()
    else:
        return data
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wr:
        wr.setnchannels(params.nchannels)
        wr.setsampwidth(w)
        wr.setframerate(params.framerate)
        wr.writeframes(out)
    return buf.getvalue()


def available() -> dict[str, bool]:
    """Which external players are installed (shown next to the choice)."""
    return {p: find_program(p) is not None for p in EXTERNAL}


def cache_file(cache: Path, key: str, suffix: str) -> Path:
    import hashlib

    return cache / (hashlib.sha1(key.encode()).hexdigest()[:16] + suffix)
