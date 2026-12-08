"""Build the horizontal veilmask logo SVGs (mark + wordmark outlined as paths).

Usage: python3 make_logo.py <Inter-Medium.otf> <Inter-Bold.otf> <out-dir>
Inter is SIL OFL 1.1; outlining glyphs into a logo is permitted by the OFL.
Requires: fonttools.
"""
import re
import sys
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
MARK = (HERE.parent / "brand" / "mark.svg").read_text()


def outline(font_path, text, x0, baseline, size, tracking):
    f = TTFont(font_path)
    gs = f.getGlyphSet()
    cmap = f.getBestCmap()
    upm = f["head"].unitsPerEm
    s = size / upm
    pen = SVGPathPen(gs)
    x = x0
    for ch in text:
        name = cmap[ord(ch)]
        g = gs[name]
        g.draw(TransformPen(pen, (s, 0, 0, -s, x, baseline)))
        x += g.width * s + tracking
    d = pen.getCommands()
    d = re.sub(r"(\d+\.\d{2})\d+", r"\1", d)
    return d, x - tracking


def mark_inner(size):
    body = MARK.split("<title>veilmask</title>", 1)[1].rsplit("</svg>", 1)[0]
    return f'<g transform="scale({size / 1024})">{body}</g>'


def build(medium, bold, out_dir, text_color, name):
    h = 256
    size = 196
    baseline = 186
    x = 256 + 56
    d1, x = outline(medium, "veil", x, baseline, size, -3)
    d2, x = outline(bold, "mask", x + 2, baseline, size, -3)
    w = int(round(x + 8))
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">\n'
        f"  <title>veilmask</title>\n"
        f"  {mark_inner(256)}\n"
        f'  <path fill="{text_color}" d="{d1}"/>\n'
        f'  <path fill="{text_color}" d="{d2}"/>\n'
        f"</svg>\n"
    )
    (Path(out_dir) / name).write_text(svg)


if __name__ == "__main__":
    medium, bold, out = sys.argv[1:4]
    build(medium, bold, out, "#0B1E3F", "logo.svg")
    build(medium, bold, out, "#FFFFFF", "logo-dark.svg")
