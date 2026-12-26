"""Read aloud with an AI voice (0.3.8): the same Piper voices as isnady, run on
this computer by sherpa-onnx, offline once a language's voice is downloaded.

A dictionary's word is read in the dictionary's own language — an English
headword with an English voice, a Turkish one with a Turkish voice — whether
or not the dictionary has sound files. The language comes from the
dictionary's pair (``QueryManager.langs``), or, when the pair is not known,
from the word's script.

A voice is a ``vits-piper-<voice>.tar.bz2`` of the sherpa-onnx ``tts-models``
release (the Piper model, its tokens and espeak-ng's pronunciation data,
70–130 MB); it is unpacked into ``<data folder>/voices/<voice>/`` (or the
folder of ``voice.folder``), shared by both editions. The catalog is
``resources/voices.json``; the Rust edition (``dictz-rs/src/voices.rs``) reads
a copy of it and gives the same answers (``tests/data/parity/voices_golden.json``).

No Qt here: the window plays the WAV that :func:`speak_file` writes.
"""
from __future__ import annotations

import contextlib
import json
import re
import shutil
import struct
import tarfile
import threading
import urllib.request
from pathlib import Path

from . import sysvoice

CATALOG_FILE = Path(__file__).resolve().parent.parent / "resources" / "voices.json"
USER_AGENT = "dictz (https://github.com/bayramkotan/dictz)"
ALIASES = {"nb": "no", "nn": "no", "iw": "he", "in": "id", "zh-cn": "zh", "pt-br": "pt"}

_catalog: dict | None = None
_lock = threading.Lock()
_loaded: dict[str, object] = {}  # voice → sherpa_onnx.OfflineTts, loaded once


class VoiceError(Exception):
    """What keeps a word from being read; the message is meant for the reader."""


# ------------------------------------------------------------ the catalog
def catalog() -> dict:
    global _catalog
    if _catalog is None:
        cat = json.loads(CATALOG_FILE.read_text(encoding="utf-8"))
        # the computer's own voices (0.4.4): one for every language
        for lang, (name, hello) in sysvoice.EXTRA.items():
            cat["languages"].setdefault(lang, {"name": name, "hello": hello, "default": "off"})
        for lang in cat["languages"]:
            cat["voices"][sysvoice.PREFIX + lang] = {"lang": lang, "name": "system", "country": "", "quality": "",
                                                     "speakers": 1, "bytes": 0}
        _catalog = cat
    return _catalog


def languages() -> list[str]:
    """Every language with a voice, by code."""
    return sorted(catalog()["languages"])


def language_name(lang: str) -> str:
    """The language's name in itself (Türkçe, English, العربية)."""
    entry = catalog()["languages"].get(lang)
    return entry["name"] if entry else lang


def sample(lang: str) -> str:
    """What Preferences → Read aloud's ▶ says: “Merhaba! Türkçe.”"""
    entry = catalog()["languages"].get(lang)
    return f"{entry['hello']}! {entry['name']}." if entry else lang


def voices_for(lang: str) -> list[str]:
    """The voices of a language, its default first, then by name."""
    keys = sorted((k for k, v in catalog()["voices"].items() if v["lang"] == lang),
                  key=lambda k: (is_system(k), k))
    first = default_voice(lang)
    return ([first] if first in keys else []) + [k for k in keys if k != first]


def is_system(key: str) -> bool:
    """One of the computer's own voices (nothing to download)."""
    return key.startswith(sysvoice.PREFIX)


def default_voice(lang: str) -> str:
    entry = catalog()["languages"].get(lang)
    return entry["default"] if entry else ""


def describe(key: str) -> str:
    """``Ryan · United States · 67 MB`` (``· high`` for the high-quality ones)."""
    v = catalog()["voices"].get(key)
    if v is None:
        return key
    if is_system(key):
        return "the computer's own voice"
    name = catalog().get("names", {}).get(v["name"]) or " ".join(
        w.capitalize() for w in v["name"].replace("_", " ").split())
    parts = [name, v["country"], megabytes(v["bytes"])]
    if v["quality"] == "high":
        parts.append("high")
    if v["speakers"] > 1:
        parts.append(f"{v['speakers']} speakers")
    return " · ".join(parts)


def megabytes(size: int) -> str:
    return f"{max(1, round(size / 1_000_000))} MB"


def archive_url(key: str) -> str:
    return f"{catalog()['repository']}vits-piper-{key}.tar.bz2"


# ------------------------------------------------------------ which language
_ARABIC = re.compile(r"[؀-ۿݐ-ݿﭐ-﷿ﹰ-﻿]")
_PERSIAN = re.compile(r"[پچژگکی]")
_URDU = re.compile(r"[ٹڈڑںےۓھ]")
_CYRILLIC = re.compile(r"[Ѐ-ӿ]")
_UKRAINIAN = re.compile(r"[іїєґІЇЄҐ]")
_KAZAKH = re.compile(r"[әғқңөұүһӘҒҚҢӨҰҮҺ]")
_SERBIAN = re.compile(r"[ђћџљњјЂЋЏЉЊЈ]")
_TURKISH = re.compile(r"[ğışĞİŞ]")


def lang_code(code: str) -> str:
    """A dictionary's language (``EN``, ``tr``, ``nb``) → the code of the voices, "" when none reads it."""
    c = ALIASES.get(code.strip().lower(), code.strip().lower())
    c = ALIASES.get(c, c[:2] if len(c) > 2 and c[2] in "-_" else c)
    return c if c in catalog()["languages"] else ""


_SCRIPTS = (("ko", "\uac00", "\ud7af"), ("he", "\u0590", "\u05ff"), ("el", "\u0370", "\u03ff"),
            ("th", "\u0e00", "\u0e7f"), ("bn", "\u0980", "\u09ff"), ("ta", "\u0b80", "\u0bff"), ("te", "\u0c00", "\u0c7f"))


def guess_lang(word: str) -> str:
    """The language of a word from its letters, for a dictionary whose pair is not known."""
    if _ARABIC.search(word):
        if _URDU.search(word):
            return "ur"
        return "fa" if _PERSIAN.search(word) else "ar"
    if _CYRILLIC.search(word):
        if _UKRAINIAN.search(word):
            return "uk"
        if _KAZAKH.search(word):
            return "kk"
        return "sr" if _SERBIAN.search(word) else "ru"
    if re.search(r"[Ⴀ-ჿ]", word):
        return "ka"
    if re.search(r"[぀-ヿ]", word):
        return "ja"
    if re.search(r"[一-鿿]", word):
        return "zh"
    if re.search(r"[ऀ-ॿ]", word):
        return "hi"
    if re.search(r"[ഀ-ൿ]", word):
        return "ml"
    if _TURKISH.search(word):
        return "tr"
    # read by the computer's own voice, when it is chosen (0.4.4)
    return next((lang for lang, first, last in _SCRIPTS if any(first <= c <= last for c in word)), "")


def text_lang(text: str, langs_of, fallback: str = "") -> str:
    """The language a longer text is read in: by its letters, else the source
    language of the dictionaries that know its first words (``langs_of(word)``
    → their codes), else ``fallback`` (0.4.5)."""
    if lang := guess_lang(text):
        return lang
    votes: dict[str, int] = {}
    words = [w.strip(".,;:!?\"'()[]«»“”‘’…") for w in text.split()]
    for w in [w for w in words if len(w) > 1][:12]:
        for lang in dict.fromkeys(filter(None, map(lang_code, langs_of(w)))):
            votes[lang] = votes.get(lang, 0) + 1
    return max(votes, key=votes.__getitem__) if votes else lang_code(fallback)


def voice_lang(pair: tuple[str, str] | None, word: str) -> str:
    """The language a dictionary's word is read in: the pair's source language
    when a voice reads it, else the word's script; "" = not read."""
    if pair:
        lang = lang_code(pair[0])
        if lang:
            return lang
    return guess_lang(word)


_TIDY = re.compile(r"<[^>]+>|\{[^}]*\}|\[[^\]]*\]|\([^)]*\)|[ـۖ-ۭ‌-‏]")


def lang_for(own: str, pair: tuple[str, str] | None, word: str) -> str:
    """:func:`voice_lang`, or what is set for the dictionary (``dct view
    --voice``): a language, or "off" = not read ("")."""
    if own == "off":
        return ""
    return lang_code(own) or voice_lang(pair, word)


def spoken_text(text: str, limit: int = 300) -> str:
    """The text as a voice should read it: tags, braces, brackets and
    parentheses (DSL marks, grammar notes, transcriptions), tatweel and
    Quranic marks left out; ``|`` and ``/`` read as pauses."""
    text = _TIDY.sub(" ", text)
    text = text.replace("|", ", ").replace("/", ", ").replace("_", " ")
    text = re.sub(r"\s+", " ", text)
    text = re.sub(r"\s+,", ",", text).strip(" ,;")
    return text[:limit].strip()


# ------------------------------------------------------------ the chosen voices
def overrides(lines: list[str]) -> dict[str, str]:
    """``voice.voices`` lines (``en = en_GB-alan-medium``) → {lang: voice}; bad lines are skipped."""
    out: dict[str, str] = {}
    for line in lines:
        lang, sep, key = str(line).partition("=")
        lang, key = lang.strip().lower(), key.strip()
        if not sep or lang not in catalog()["languages"]:
            continue
        if key == "off" or catalog()["voices"].get(key, {}).get("lang") == lang:
            out[lang] = key
    return out


def chosen(lines: list[str], lang: str) -> str:
    """The voice a language reads with ("off" = not read, "" = no voice)."""
    return overrides(lines).get(lang) or default_voice(lang)


def set_choice(lines: list[str], lang: str, key: str) -> list[str]:
    """``voice.voices`` with ``lang``'s voice set (the default one leaves no line)."""
    o = overrides(lines)
    if key == default_voice(lang) or not key:
        o.pop(lang, None)
    else:
        o[lang] = key
    return [f"{k} = {v}" for k, v in sorted(o.items())]


# ------------------------------------------------------------ the files
def folder(prefs=None) -> Path:
    where = str(prefs["voice.folder"]).strip() if prefs is not None else ""
    if where:
        path = Path(where).expanduser()
    else:
        from ..app import user_data_dir

        path = user_data_dir() / "voices"
    path.mkdir(parents=True, exist_ok=True)
    return path


def _model(key: str, where: Path) -> Path:
    return where / key / f"{key}.onnx"


ESPEAK = "espeak-ng-data"


def installed(key: str, where: Path) -> bool:
    if is_system(key):
        return sysvoice.available()
    d = where / key
    m = _model(key, where)
    return m.is_file() and m.stat().st_size > 1_000_000 and (d / "tokens.txt").is_file() \
        and ((where / ESPEAK).is_dir() or (d / ESPEAK).is_dir())


def share_espeak(key: str, where: Path) -> Path:
    """One ``espeak-ng-data`` for every voice, in the voices folder (0.3.9).

    espeak-ng (which turns letters into sounds) is opened once per program
    with the folder of the first voice read; when that voice was deleted, every
    other voice went wrong. Every archive carries the same copy, so the first
    becomes the folder's and the others are dropped (17 MB each)."""
    shared = where / ESPEAK
    own = where / key / ESPEAK
    if own.is_dir():
        if shared.is_dir():
            shutil.rmtree(own, ignore_errors=True)
        else:
            try:
                own.rename(shared)
            except OSError:
                return own
    return shared


def installed_voices(where: Path) -> list[str]:
    return sorted(k for k in catalog()["voices"] if not is_system(k) and installed(k, where))


def size_on_disk(where: Path) -> int:
    return sum(p.stat().st_size for p in where.rglob("*") if p.is_file())


def download(key: str, where: Path, progress=None, cancelled=None, timeout: float = 30) -> None:
    """Download and unpack a voice. ``progress(done, total)`` as it comes,
    ``cancelled()`` → True stops it. Raises :class:`VoiceError`."""
    v = catalog()["voices"].get(key)
    if v is None or is_system(key):
        raise VoiceError(f"{key}: not a voice of dictz")
    part = where / f"{key}.tar.bz2.part"
    try:
        req = urllib.request.Request(archive_url(key), headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(req, timeout=timeout) as r, part.open("wb") as out:
            total = int(r.headers.get("Content-Length") or v["bytes"])
            done = 0
            while True:
                if cancelled is not None and cancelled():
                    raise VoiceError("cancelled")
                block = r.read(1 << 16)
                if not block:
                    break
                out.write(block)
                done += len(block)
                if progress is not None:
                    progress(done, total)
    except OSError as exc:
        part.unlink(missing_ok=True)
        raise VoiceError(str(getattr(exc, "reason", None) or exc)) from None
    except VoiceError:
        part.unlink(missing_ok=True)
        raise
    if done < total or done < 1_000_000:
        part.unlink(missing_ok=True)
        raise VoiceError(f"{key}: the download stopped at {megabytes(done)} of {megabytes(total)}")
    unpack(part, key, where)
    part.unlink(missing_ok=True)


def unpack(archive: Path, key: str, where: Path) -> None:
    """Unpack ``vits-piper-<key>/…`` of a downloaded archive into ``where/<key>/``."""
    tmp = where / f"{key}.unpack"
    shutil.rmtree(tmp, ignore_errors=True)
    tmp.mkdir(parents=True)
    prefix = f"vits-piper-{key}/"
    try:
        with tarfile.open(archive, "r:bz2") as tar:
            for m in tar.getmembers():
                name = m.name.replace("\\", "/")
                if not name.startswith(prefix) or ".." in name.split("/") or not (m.isfile() or m.isdir()):
                    continue
                rel = name[len(prefix):]
                if not rel:
                    continue
                target = tmp / rel
                if m.isdir():
                    target.mkdir(parents=True, exist_ok=True)
                    continue
                target.parent.mkdir(parents=True, exist_ok=True)
                src = tar.extractfile(m)
                if src is not None:
                    with src, target.open("wb") as out:
                        shutil.copyfileobj(src, out, 1 << 16)
    except (OSError, tarfile.TarError, EOFError) as exc:
        shutil.rmtree(tmp, ignore_errors=True)
        raise VoiceError(f"{key}: {exc}") from None
    final = where / key
    if not (tmp / f"{key}.onnx").is_file():
        shutil.rmtree(tmp, ignore_errors=True)
        raise VoiceError(f"{key}: the archive has no {key}.onnx")
    with _lock:
        _loaded.pop(str(final), None)
    shutil.rmtree(final, ignore_errors=True)
    tmp.rename(final)
    share_espeak(key, where)


def remove(key: str, where: Path) -> None:
    if is_system(key):
        return
    with _lock:
        _loaded.pop(str(where / key), None)
    shutil.rmtree(where / key, ignore_errors=True)


# ------------------------------------------------------------ reading
def engine():
    """The sherpa-onnx module, or None (not installed, or onnxruntime does not load here)."""
    from . import crash

    if crash.is_off("voice"):  # it brought the program down last time
        return None
    import sys

    if "sherpa_onnx" in sys.modules:
        return sys.modules["sherpa_onnx"] if hasattr(sys.modules["sherpa_onnx"], "OfflineTts") else None
    try:
        with crash.doing("voice"):
            import sherpa_onnx
    except Exception:
        return None
    return sherpa_onnx if hasattr(sherpa_onnx, "OfflineTts") else None


def available() -> bool:
    return engine() is not None


def _load(key: str, where: Path):
    so = engine()
    if so is None:
        raise VoiceError("sherpa-onnx is not installed (pip install sherpa-onnx)")
    d = where / key
    with _lock:
        tts = _loaded.get(str(d))
        if tts is None:
            if not installed(key, where):
                raise VoiceError(f"{key}: not downloaded")
            espeak = share_espeak(key, where)
            cfg = so.OfflineTtsConfig(model=so.OfflineTtsModelConfig(
                vits=so.OfflineTtsVitsModelConfig(model=str(_model(key, where)), tokens=str(d / "tokens.txt"),
                                                  data_dir=str(espeak)),
                num_threads=2))
            from . import crash

            with crash.doing("voice"):
                tts = so.OfflineTts(cfg)
                tts.generate("a.", sid=0, speed=2.0)  # the first reading, where a bad engine falls over
            _loaded[str(d)] = tts
        return tts


def synthesize(key: str, where: Path, text: str, speed: float = 1.0) -> tuple[int, bytes]:
    """Read ``text``: (sample rate, 16-bit mono PCM)."""
    tts = _load(key, where)
    with _lock:
        audio = tts.generate(text, sid=0, speed=max(0.5, min(2.0, float(speed))))
    if not audio.sample_rate or not len(audio.samples):
        raise VoiceError(f"{key}: no sound came for “{text}”")
    from array import array

    pcm = array("h", (int(max(-1.0, min(1.0, s)) * 32767) for s in audio.samples))
    if pcm.itemsize != 2:  # pragma: no cover
        raise VoiceError("16-bit samples are not available here")
    import sys

    if sys.byteorder == "big":  # pragma: no cover
        pcm.byteswap()
    return int(audio.sample_rate), pcm.tobytes()


def wav_bytes(rate: int, pcm: bytes) -> bytes:
    """A 16-bit mono WAV."""
    return (b"RIFF" + struct.pack("<I", 36 + len(pcm)) + b"WAVEfmt "
            + struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16) + b"data" + struct.pack("<I", len(pcm)) + pcm)


# Silence around a reading (0.3.9): a sound device waking up swallows the first
# tenth of a second, and a single word is gone before it is heard.
LEAD_SECONDS = 0.25
TAIL_SECONDS = 0.35
_ENDS = ".!?…。！？؟।"


def utterance(text: str) -> str:
    """What the voice is given: a word or phrase ends like a sentence (``house`` →
    ``house.``), so the voice says it whole and with a falling tone (0.3.9)."""
    text = text.strip()
    return text if not text or text[-1] in _ENDS else text + "."


def padded(rate: int, pcm: bytes) -> bytes:
    """``pcm`` with :data:`LEAD_SECONDS` of silence before and :data:`TAIL_SECONDS` after."""
    return b"\0\0" * int(rate * LEAD_SECONDS) + pcm + b"\0\0" * int(rate * TAIL_SECONDS)


def cache_name(key: str, speed: float, text: str) -> str:
    """The WAV's name in the media cache (the same text read again is not made
    again; ``2|`` = the padded readings of 0.3.9, not the bare ones of 0.3.8)."""
    from ..storage.registry import fnv1a64

    return f"voice-{fnv1a64(f'2|{key}|{float(speed):.2f}|{text}'.encode()):016x}.wav"


def speak_file(key: str, where: Path, text: str, speed: float, cache: Path) -> Path:
    """The WAV of ``text`` read by voice ``key`` in ``cache`` (made once)."""
    cache.mkdir(parents=True, exist_ok=True)
    target = cache / cache_name(key, speed, text)
    if not target.is_file() and is_system(key):
        tmp = target.with_suffix(".part.wav")
        sysvoice.speak(key[len(sysvoice.PREFIX):], utterance(text), speed, tmp)
        tmp.replace(target)
    if not target.is_file():
        rate, pcm = synthesize(key, where, utterance(text), speed)
        tmp = target.with_suffix(".part")
        tmp.write_bytes(wav_bytes(rate, padded(rate, pcm)))
        tmp.replace(target)
    return target


def warm(key: str, where: Path) -> None:
    """Load a voice ahead (the first reading of a run is quicker)."""
    with contextlib.suppress(Exception):
        _load(key, where)
