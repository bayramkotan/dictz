"""Render the dictz icon for the desktop editions (run when the icon
changes; everything it writes is kept in the repository):

    python3 packaging/icons/make_icons.py     # needs rsvg-convert and Pillow

- dictz/resources/icon.rgba.z and dictz-rs/src/icon.rgba.z — the pixels the
  programs use (window, tray, desktop shortcuts): RGBA images of
  16, 24, 32, 48, 64, 128 and 256 px one after the other, zlib-compressed
  (dictz/core/icon.py, dictz-rs/src/icon.rs; the same bytes in both)
- packaging/icons/dictz.ico (Windows, 16–256; a copy in dictz-rs/ goes into
  the Rust edition's dictz.exe through dictz-rs/build.rs), dictz.icns
  (macOS), dictz-256.png (AppImage)

The design (2026-12-04, his words "ikon çok daha güzel olabilir, çok basit
kalıyor"): an open book on a blue gradient rounded square, "A" on the left
page and "z" on the right (A to z, and the z of dictz), an amber ribbon
bookmark; the same icon as the phone app. Sizes up to 32 px use
dictz-icon-small.svg (no letters, which would only be a smudge there).
"""
from __future__ import annotations

import io
import subprocess
import zlib
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SIZES = (16, 24, 32, 48, 64, 128, 256)


def render(svg: str, size: int) -> Image.Image:
    png = subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size), str(HERE / svg)], check=True, capture_output=True
    ).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def picture(size: int) -> Image.Image:
    return render("dictz-icon-small.svg" if size <= 32 else "dictz-icon.svg", size)


def main() -> None:
    pics = {n: picture(n) for n in SIZES}
    raw = zlib.compress(b"".join(pics[n].tobytes() for n in SIZES), 9)
    for p in (ROOT / "dictz" / "resources" / "icon.rgba.z", ROOT / "dictz-rs" / "src" / "icon.rgba.z"):
        p.write_bytes(raw)
    pics[256].save(HERE / "dictz-256.png", optimize=True)
    pics[256].save(HERE / "dictz.ico", sizes=[(n, n) for n in SIZES], append_images=[pics[n] for n in SIZES])
    (ROOT / "dictz-rs" / "dictz.ico").write_bytes((HERE / "dictz.ico").read_bytes())  # build.rs → dictz.exe
    render("dictz-icon.svg", 1024).save(HERE / "dictz.icns")
    print("ok", len(raw), "bytes")


if __name__ == "__main__":
    main()
