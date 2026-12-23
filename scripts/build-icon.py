"""Generate the multi-size Windows ICO from the approved Vellum (素笺) 1024x1024 master PNG."""
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parents[1]
master = root / "apps/workbench/assets/icon.png"
im = Image.open(master).convert("RGBA")
if im.size != (1024, 1024):
    im = im.resize((1024, 1024), Image.Resampling.LANCZOS)
    im.save(master, "PNG", optimize=True)

im.save(
    root / "assets/huige.ico",
    "ICO",
    sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)],
)
