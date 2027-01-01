#!/usr/bin/env python3
"""Builds the Framyne brand SVGs from the Outfit wordmark and the window-cursor mark.

Outputs branding/wordmark-dark.svg (for light backgrounds), branding/wordmark-light.svg
(for dark backgrounds), branding/mark.svg, branding/icon-rounded.svg and the square
assets/icons/app-icon.svg.
"""
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.misc.transform import Transform

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "branding"
FONT = ROOT / "assets/fonts/Outfit.ttf"

BLUE = "#0369C9"
NIGHT = "#071521"
WHITE = "#FFFFFF"
RADIUS = 236  # 23% of 1024

# The Framyne mark on its 48-unit grid: an open window frame with a cursor arrow.
MARK_BODY = (
    '<path d="M22 41H14a8 8 0 0 1-8-8V14a8 8 0 0 1 8-8h20a8 8 0 0 1 8 8v8" '
    'fill="none" stroke="{ink}" stroke-width="5" stroke-linecap="round"/>'
    '<path d="M25 25l18 7-8 3-3 8z" fill="{ink}" stroke="{ink}" '
    'stroke-width="3" stroke-linejoin="round"/>'
)


def mark_group(ink: str) -> str:
    return MARK_BODY.format(ink=ink)


def text_path(word: str, size: float, x: float, baseline: float, tracking_em: float = -0.025) -> tuple[str, float]:
    font = instantiateVariableFont(TTFont(FONT), {"wght": 500})
    glyph_set = font.getGlyphSet()
    cmap = font.getBestCmap()
    hmtx = font["hmtx"]
    upm = font["head"].unitsPerEm
    scale = size / upm
    tracking = tracking_em * size
    pen = SVGPathPen(glyph_set)
    cursor = x
    for ch in word:
        gname = cmap[ord(ch)]
        glyph_set[gname].draw(TransformPen(pen, Transform(scale, 0, 0, -scale, cursor, baseline)))
        cursor += hmtx[gname][0] * scale + tracking
    return pen.getCommands(), cursor


def wordmark(mark_ink: str, text_ink: str) -> str:
    size = 132.0
    mark_size = 148.0
    mark_x, mark_y = 12.0, 26.0
    text_x = 200.0
    baseline = 144.0
    d, end_x = text_path("Framyne", size, text_x, baseline)
    width = int(end_x + 24)
    scale = mark_size / 48.0
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 200" width="{width}" height="200" role="img" aria-label="Framyne">\n'
        f'  <g transform="translate({mark_x} {mark_y}) scale({scale})">{mark_group(mark_ink)}</g>\n'
        f'  <path d="{d}" fill="{text_ink}"/>\n'
        f'</svg>\n'
    )


def app_icon(rounded: bool) -> str:
    rect = (
        f'<rect width="1024" height="1024" rx="{RADIUS}" fill="{BLUE}"/>'
        if rounded
        else f'<rect width="1024" height="1024" fill="{BLUE}"/>'
    )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024" role="img" aria-label="Framyne">\n'
        f'  {rect}\n'
        f'  <g transform="translate(194 194) scale(13.25)">{mark_group(WHITE)}</g>\n'
        '</svg>\n'
    )


def main() -> None:
    (BRAND / "wordmark-dark.svg").write_text(wordmark(BLUE, NIGHT))
    (BRAND / "wordmark-light.svg").write_text(wordmark(WHITE, WHITE))
    mark = (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="48" height="48" role="img" aria-label="Framyne">\n'
        f'  {mark_group(BLUE)}\n'
        '</svg>\n'
    )
    (BRAND / "mark.svg").write_text(mark)
    (BRAND / "icon-rounded.svg").write_text(app_icon(True))
    (ROOT / "assets/icons/app-icon.svg").write_text(app_icon(False))
    print("wrote wordmark and icon SVGs")


if __name__ == "__main__":
    main()
