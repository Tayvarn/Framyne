#!/usr/bin/env python3
"""Builds the macOS DMG background (640x432 pt, 1x and @2x) in Framyne's new brand."""
import subprocess
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.misc.transform import Transform

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets/dmg"
FONT = ROOT / "assets/fonts/Outfit.ttf"

NIGHT = "#071521"
SLATE = "#52606D"
BLUE = "#0369C9"


def text_outline(word: str, size: float, weight: float, tracking_em: float, baseline: float, center_x: float) -> str:
    font = instantiateVariableFont(TTFont(FONT), {"wght": weight})
    glyphs = font.getGlyphSet()
    cmap = font.getBestCmap()
    hmtx = font["hmtx"]
    upm = font["head"].unitsPerEm
    scale = size / upm
    tracking = tracking_em * size
    advances = [hmtx[cmap[ord(ch)]][0] * scale for ch in word]
    total = sum(advances) + tracking * (len(word) - 1)
    x = center_x - total / 2
    pen = SVGPathPen(glyphs)
    for ch, adv in zip(word, advances):
        glyphs[cmap[ord(ch)]].draw(TransformPen(pen, Transform(scale, 0, 0, -scale, x, baseline)))
        x += adv + tracking
    return pen.getCommands()


def wordmark_inner() -> tuple[str, float, float]:
    svg = (ROOT / "branding/wordmark-dark.svg").read_text()
    header = svg.split(">", 1)[0]
    vb = header.split('viewBox="', 1)[1].split('"', 1)[0].split()
    w, h = float(vb[2]), float(vb[3])
    inner = svg.split(">", 1)[1].rsplit("</svg>", 1)[0].strip()
    return inner, w, h


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    wm, wm_w, wm_h = wordmark_inner()
    mark_h = 32.0
    mark_scale = mark_h / wm_h
    mark_x, mark_y = 34.0, 20.0

    heading = text_outline("Drag Framyne into Applications.", 23.0, 500, -0.015, 104.0, 320.0)
    caption = text_outline("Once copied, open it from Applications.", 12.0, 400, 0.0, 367.0, 320.0)

    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="864" viewBox="0 0 640 432">
  <defs>
    <linearGradient id="veil" x1="0" y1="0" x2="0" y2="1">
      <stop stop-color="#A9B6C4" stop-opacity="0"/>
      <stop offset=".55" stop-color="#A3B2C2" stop-opacity=".24"/>
      <stop offset="1" stop-color="#D3DCE5" stop-opacity=".42"/>
    </linearGradient>
    <linearGradient id="silk" x1="0" y1="0" x2="1" y2="0">
      <stop stop-color="#CCD7E3"/>
      <stop offset=".5" stop-color="#E2E9F0"/>
      <stop offset="1" stop-color="#BECCDA"/>
    </linearGradient>
  </defs>
  <rect width="640" height="432" fill="#ECF0F5"/>
  <path d="M-60 293C95 220 214 304 362 256S559 191 707 257" stroke="url(#veil)" stroke-width="146" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M-60 306C113 252 223 298 367 272S553 242 707 280" stroke="url(#silk)" stroke-width="86" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M-60 266C113 212 223 258 367 232S553 202 707 240" stroke="#FFFFFF" stroke-width="0.8" fill="none" opacity="0.5" stroke-linecap="round" stroke-linejoin="round"/>
  <g transform="translate({mark_x} {mark_y}) scale({mark_scale:.8f})">
    {wm}
  </g>
  <path d="{heading}" fill="{NIGHT}"/>
  <path d="M270 204Q320 179 370 204M358 190L370 204L351 209" stroke="{BLUE}" stroke-width="2.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="{caption}" fill="{SLATE}"/>
</svg>
'''
    src = OUT / "background.svg"
    src.write_text(svg)
    subprocess.run(["rsvg-convert", "-w", "1280", "-h", "864", str(src), "-o", str(OUT / "background@2x.png")], check=True)
    subprocess.run(["rsvg-convert", "-w", "640", "-h", "432", str(src), "-o", str(OUT / "background.png")], check=True)
    print("wrote assets/dmg background")


if __name__ == "__main__":
    main()
