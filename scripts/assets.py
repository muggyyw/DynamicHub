#!/usr/bin/env python3
"""Renders logo.svg to the ICO files and installer bitmaps. Needs rsvg-convert and Pillow."""
import io, pathlib, subprocess
from PIL import Image
A = pathlib.Path(__file__).parent.parent / "assets"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]

def png(svg, s):
    r = subprocess.run(["rsvg-convert", "-w", str(s), "-h", str(s)], input=svg.encode(), capture_output=True, check=True)
    return Image.open(io.BytesIO(r.stdout)).convert("RGBA")

def ico(svg, name, sizes=SIZES):
    im = [png(svg, s) for s in sizes]
    im[-1].save(A / name, format="ICO", sizes=[(s, s) for s in sizes], append_images=im[:-1])

logo = (A / "logo.svg").read_text()
ico(logo, "app.ico")
import re
mark = re.search(r'<path d="([^"]+)"', logo).group(1)
for name, col in (("tray-light", "#FFFFFF"), ("tray-dark", "#16181C")):
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="10 10.500 44 44"><path fill-rule="evenodd" fill="{col}" '
           f'd="{mark} M25.500 43.500a6.500 6.500 0 1 0 13 0a6.500 6.500 0 1 0-13 0z"/></svg>')
    ico(svg, name + ".ico", [16, 20, 24, 32, 48])

def side(w, h, name, logo_px, pos):
    im = Image.new("RGB", (w, h), "#0B0C0E")
    l = png(logo, logo_px); im.paste(l, pos, l)
    im.save(A / name, format="BMP")
side(164, 314, "installer-side.bmp", 84, (40, 96))
im = Image.new("RGB", (150, 57), "#FFFFFF"); l = png(logo, 45); im.paste(l, (99, 6), l); im.save(A / "installer-head.bmp")
png(logo, 256).save(A / "logo.png")
