"""The dictz icon pixels (no Qt) — the same bytes as the Rust edition's
``icon::app_icon_rgba``.

The picture (an open book with "A" and "z" on a blue gradient, an amber
ribbon) is drawn in ``packaging/icons/dictz-icon.svg`` and rendered by
``packaging/icons/make_icons.py`` into ``resources/icon.rgba.z``: RGBA images
of 16, 24, 32, 48, 64, 128 and 256 px one after the other, zlib-compressed.
"""
from __future__ import annotations

import zlib
from functools import lru_cache
from pathlib import Path

SIZES = (16, 24, 32, 48, 64, 128, 256)


@lru_cache(maxsize=1)
def _all() -> dict[int, bytes]:
    raw = zlib.decompress((Path(__file__).resolve().parent.parent / "resources" / "icon.rgba.z").read_bytes())
    out, at = {}, 0
    for n in SIZES:
        out[n] = raw[at:at + n * n * 4]
        at += n * n * 4
    return out


def app_icon_rgba(n: int = 64) -> bytes:
    """The dictz icon as ``n``×``n`` RGBA pixels: one of the rendered sizes, or
    the next bigger one scaled down (nearest pixel) — the same pixels as the
    Rust edition."""
    pics = _all()
    if n in pics:
        return pics[n]
    src = next((s for s in SIZES if s >= n), SIZES[-1])
    pic = pics[src]
    out = bytearray(n * n * 4)
    for y in range(n):
        sy = y * src // n
        for x in range(n):
            sx = x * src // n
            i, j = (y * n + x) * 4, (sy * src + sx) * 4
            out[i:i + 4] = pic[j:j + 4]
    return bytes(out)
