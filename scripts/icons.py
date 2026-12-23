#!/usr/bin/env python3
"""Converts Lucide SVG icons to one compact file: `name|path data`.
Usage: icons.py <lucide-static/icons> <output>. Lucide is ISC licensed."""
import re, sys, pathlib
import xml.etree.ElementTree as ET

NAMES = """sliders-horizontal music volume volume-1 volume-2 volume-x timer inbox arrow-down-up calendar layout-grid
activity battery battery-low battery-medium battery-full battery-charging clipboard-list bell bell-off play pause
skip-back skip-forward mic mic-off headphones speaker settings x plus minus check pin pin-off trash-2 copy folder
folder-open file search rotate-ccw square flag coffee brain sun moon external-link chevron-left chevron-right
chevron-up chevron-down download zap plug eye-off eye star grip-vertical info shield palette monitor mouse-pointer-click
wrench power app-window link arrow-right-left folder-input cpu memory-stick hard-drive arrow-down arrow-up gauge
triangle-alert terminal clock image keyboard maximize file-text refresh-cw log-out circle""".split()

def num(e, k, d=0.0): return float(e.get(k, d))
def f(v): return f"{v:.3f}".rstrip("0").rstrip(".")

def path(e):
    t = e.tag.split("}")[-1]
    if t == "path":
        d = e.get("d")
        # A leading "m" is absolute in its own path but would be relative once
        # joined; pairs after it are relative lines.
        m = re.match(r"m\s*(-?[\d.]+)[\s,]*(-?\.?[\d.]+)\s*(.*)", d, re.S)
        if m:
            rest = m[3]
            d = f"M{m[1]} {m[2]} " + ("l" + rest if re.match(r"[-\d.]", rest) else rest)
        return d
    if t == "circle" or t == "ellipse":
        x, y = num(e, "cx"), num(e, "cy")
        rx = num(e, "r") or num(e, "rx"); ry = num(e, "r") or num(e, "ry")
        return f"M{f(x-rx)} {f(y)}A{f(rx)} {f(ry)} 0 1 0 {f(x+rx)} {f(y)}A{f(rx)} {f(ry)} 0 1 0 {f(x-rx)} {f(y)}Z"
    if t == "line": return f"M{e.get('x1')} {e.get('y1')}L{e.get('x2')} {e.get('y2')}"
    if t in ("polyline", "polygon"):
        p = re.findall(r"[-\d.]+", e.get("points"))
        return "M" + "L".join(f"{a} {b}" for a, b in zip(p[::2], p[1::2])) + ("Z" if t == "polygon" else "")
    if t == "rect":
        x, y, w, h = (num(e, k) for k in ("x", "y", "width", "height"))
        r = num(e, "rx") or num(e, "ry")
        if not r: return f"M{f(x)} {f(y)}H{f(x+w)}V{f(y+h)}H{f(x)}Z"
        a = f"A{f(r)} {f(r)} 0 0 1 "
        return (f"M{f(x+r)} {f(y)}H{f(x+w-r)}{a}{f(x+w)} {f(y+r)}V{f(y+h-r)}{a}{f(x+w-r)} {f(y+h)}"
                f"H{f(x+r)}{a}{f(x)} {f(y+h-r)}V{f(y+r)}{a}{f(x+r)} {f(y)}Z")
    raise SystemExit(f"unsupported element {t}")

src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
lines = []
for n in sorted(set(NAMES)):
    root = ET.parse(src / f"{n}.svg").getroot()
    lines.append(n + "|" + " ".join(path(e) for e in root))
out.write_text("\n".join(lines) + "\n", newline="\n")
print(len(lines), "icons")
