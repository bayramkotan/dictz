"""Write the dictz icon SVGs (the letters A and z of Literata Bold baked in
as paths), then render them with make_icons.py:

    cd packaging/icons && python3 icon_svgs.py /path/to/Literata-Bold.ttf

Needs fontTools (Literata: fonts/ of the dictz-mobile repository or Google
Fonts, OFL). The phone app keeps the same file as tool/icon_svgs.py; the
pictures are rendered by make_icons.py."""
from __future__ import annotations

import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

INK = "#1C2A86"  # the "A"
BLUE = "#2F5CF0"  # the "z"
LEFT = "M512,334 C430,292 300,270 168,292 L168,700 C300,680 430,698 512,742 Z"
RIGHT = "M512,334 C594,292 724,270 856,292 L856,700 C724,680 594,698 512,742 Z"
COVER = (
    "M512,382 C430,340 300,318 140,340 L140,752 C300,732 430,750 512,794 "
    "C594,750 724,732 884,752 L884,340 C724,318 594,340 512,382 Z"
)
DEFS = """<defs>
<linearGradient id="bg" x1="0.15" y1="0" x2="0.85" y2="1"><stop offset="0" stop-color="#5B9BFF"/><stop offset="0.5" stop-color="#2F5CF0"/><stop offset="1" stop-color="#2B2DA8"/></linearGradient>
<radialGradient id="hi" cx="0.22" cy="0.1" r="0.75"><stop offset="0" stop-color="#fff" stop-opacity="0.32"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
<linearGradient id="cover" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1A237E"/><stop offset="1" stop-color="#121859"/></linearGradient>
<linearGradient id="pageL" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#FFFFFF"/><stop offset="0.8" stop-color="#F6F8FF"/><stop offset="1" stop-color="#DCE4FF"/></linearGradient>
<linearGradient id="pageR" x1="1" y1="0" x2="0" y2="0"><stop offset="0" stop-color="#FFFFFF"/><stop offset="0.8" stop-color="#F6F8FF"/><stop offset="1" stop-color="#DCE4FF"/></linearGradient>
<linearGradient id="ribbon" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFC53D"/><stop offset="1" stop-color="#F28C00"/></linearGradient>
<filter id="blur" x="-20%" y="-200%" width="140%" height="500%"><feGaussianBlur stdDeviation="22"/></filter>
</defs>"""  # noqa: E501
BG_ROUND = '<rect width="1024" height="1024" rx="228" fill="url(#bg)"/><rect width="1024" height="1024" rx="228" fill="url(#hi)"/>'  # noqa: E501
BG_SQUARE = '<rect width="1024" height="1024" fill="url(#bg)"/><rect width="1024" height="1024" fill="url(#hi)"/>'


class Letters:
    def __init__(self, font: str) -> None:
        f = TTFont(font)
        self.glyphs = f.getGlyphSet()
        self.cmap = f.getBestCmap()

    def path(self, ch: str, x: float, baseline: float, size: float) -> str:
        """The outline of ``ch`` centred on ``x`` (1000 units per em)."""
        g = self.glyphs[self.cmap[ord(ch)]]
        b = BoundsPen(self.glyphs)
        g.draw(b)
        x0, _, x1, _ = b.bounds
        s = size / 1000
        pen = SVGPathPen(self.glyphs)
        g.draw(TransformPen(pen, (s, 0, 0, -s, x - (x0 + x1) / 2 * s, baseline)))
        return pen.getCommands()


def book(lt: Letters, letters: bool = True, mono: bool = False) -> str:
    a, z = lt.path("A", 338, 608, 272), lt.path("z", 686, 608, 272)
    if mono:  # one colour, the letters and the fold cut out (Android themed icons)
        return (
            f'<mask id="cut"><rect width="1024" height="1024" fill="#fff"/><path d="{a}" fill="#000"/>'
            f'<path d="{z}" fill="#000"/><path d="M509,334 H515 V742 H509 Z" fill="#000"/></mask>'
            f'<g fill="#fff" mask="url(#cut)"><path d="{COVER}"/>'
            '<path d="M486,770 H538 V930 L512,904 L486,930 Z"/></g>'
        )
    o = [
        # a soft shadow, the cover, the page edges, the pages, the fold
        '<ellipse cx="512" cy="800" rx="372" ry="46" fill="#0B1250" opacity="0.38" filter="url(#blur)"/>',
        f'<path d="{COVER}" fill="url(#cover)"/>',
    ]
    for dy, col in ((34, "#A9BEFF"), (18, "#D3DEFF")):
        o.append(f'<g transform="translate(0,{dy})"><path d="{LEFT}" fill="{col}"/><path d="{RIGHT}" fill="{col}"/></g>')
    o.append(f'<path d="{LEFT}" fill="url(#pageL)"/><path d="{RIGHT}" fill="url(#pageR)"/>')
    o.append('<path d="M512,334 L512,742" stroke="#B8C7F5" stroke-width="5"/>')
    if letters:
        o.append(f'<path d="{a}" fill="{INK}"/><path d="{z}" fill="{BLUE}"/>')
    # the ribbon bookmark
    o.append('<path d="M484,712 H540 V930 L512,900 L484,930 Z" fill="url(#ribbon)"/>')
    o.append('<path d="M484,712 H540 V735 H484 Z" fill="#B45309" opacity="0.35"/>')
    return "".join(o)


def svg(body: str) -> str:
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
        f"{DEFS}{body}</svg>\n"
    )


def scaled(body: str, s: float) -> str:
    return f'<g transform="translate(512,512) scale({s}) translate(-512,-560)">{body}</g>'


def main() -> None:
    lt = Letters(sys.argv[1])
    files = {
        "dictz-icon.svg": svg(BG_ROUND + scaled(book(lt), 0.95)),
        "dictz-icon-small.svg": svg(BG_ROUND + scaled(book(lt, letters=False), 1.0)),
        "dictz-icon-square.svg": svg(BG_SQUARE + scaled(book(lt), 0.95)),
        # adaptive icons: 108 dp canvas, the safe zone a 66 dp circle
        "dictz-icon-foreground.svg": svg(scaled(book(lt), 0.66)),
        "dictz-icon-background.svg": svg(BG_SQUARE),
        "dictz-icon-monochrome.svg": svg(scaled(book(lt, mono=True), 0.66)),
    }
    for name, text in files.items():
        Path(name).write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
