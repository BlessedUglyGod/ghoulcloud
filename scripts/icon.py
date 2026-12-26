"""Every size of the pictures: python scripts/icon.py APP.png DISCORD.png
APP is a finished tile with transparent corners. DISCORD fills its square, Discord cuts a circle."""
import sys
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parent.parent
app = Image.open(sys.argv[1]).convert("RGBA")
assert app.width == app.height and app.getpixel((0, 0))[3] == 0, "APP: a square with transparent corners"
place = root / "assets" / "icon"
place.mkdir(parents=True, exist_ok=True)
sizes = [app.resize((n, n), Image.LANCZOS) for n in (16, 24, 32, 48, 64, 128, 256)]
sizes[-1].save(place / "app.ico", append_images=sizes[:-1], sizes=[i.size for i in sizes])
(place / "window.rgba").write_bytes(sizes[4].tobytes())

glass = Image.open(sys.argv[2]).convert("RGB")
n, x, y = min(glass.size) * 0.41, glass.width / 2, glass.height / 2
glass.resize((1024, 1024), Image.LANCZOS, (x - n, y - n, x + n, y + n)).save(root / "discord-icon.png", optimize=True)
