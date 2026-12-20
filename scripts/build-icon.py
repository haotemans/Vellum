"""Render the approved 57-color ring SVG into the 1024x1024 PNG icon for NSH."""
from pathlib import Path
from PIL import Image, ImageDraw
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parents[1]
svg = ET.parse(root / "assets/huige.svg").getroot()
colors = [node.attrib["fill"] for node in svg]
assert len(colors) == 7
s = 8
im = Image.new("RGBA", (128 * s, 128 * s))
d = ImageDraw.Draw(im)


def box(*coords):
    return tuple(v * s for v in coords)


d.rounded_rectangle(box(0, 0, 128, 128), radius=22 * s, fill=colors[0])
d.rounded_rectangle(box(20, 20, 108, 108), radius=22 * s, fill=colors[1])
for (start, end), color in zip([(180, 270), (270, 360), (0, 90), (90, 180)], colors[2:6]):
    d.pieslice(box(30, 30, 98, 98), start, end, fill=color)
d.ellipse(box(48, 48, 80, 80), fill=colors[6])

nsh_icon = root / "apps/workbench/assets/icon.png"
nsh_icon.parent.mkdir(parents=True, exist_ok=True)
im.save(nsh_icon)
im.save(root / "assets/huige.ico", sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
