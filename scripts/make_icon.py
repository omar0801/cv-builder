"""Build every app icon file from the rendered masters in assets/icon-src/.

The masters are drawn in HTML (assets/icon-src/*.html: a white CV page with a turned-down
corner on the app's purple tile) and rendered
to PNG at their exact size in a browser, for example Edge or Chrome headless:
    msedge --headless=new --default-background-color=00000000 --window-size=1024,1116 \
           --screenshot=tile-1024.png assets/icon-src/tile-1024.html     (then crop to 1024x1024)
- tile-1024.png  full rounded tile (Windows, Linux)
- mac-1024.png   macOS grid: 824 px tile with a soft shadow on a 1024 canvas
- small-64.png   bigger, bolder letters, used for the 16 to 32 px sizes
This script only resizes and packs them, so it needs Pillow and nothing else:
    python scripts/make_icon.py
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "icon-src"
ASSETS = ROOT / "assets"
TAURI = ROOT / "app" / "src-tauri" / "icons"


def size(master: Image.Image, px: int) -> Image.Image:
    return master.resize((px, px), Image.LANCZOS)


def main():
    tile = Image.open(SRC / "tile-1024.png").convert("RGBA")
    mac = Image.open(SRC / "mac-1024.png").convert("RGBA")
    small = Image.open(SRC / "small-64.png").convert("RGBA")
    pick = lambda px: size(small if px <= 32 else tile, px)

    ico_sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [pick(px) for px in ico_sizes]
    TAURI.mkdir(parents=True, exist_ok=True)
    for ico in (ASSETS / "CVBuilder.ico", TAURI / "icon.ico"):
        frames[-1].save(ico, format="ICO", sizes=[(p, p) for p in ico_sizes], append_images=frames[:-1])
    for icns in (ASSETS / "CVBuilder.icns", TAURI / "icon.icns"):
        mac.save(icns, format="ICNS", append_images=[size(mac, p) for p in (16, 32, 64, 128, 256, 512)])
    pick(256).save(ASSETS / "icon.png")
    pick(32).save(ASSETS / "icon-32.png")
    pick(32).save(TAURI / "32x32.png")
    pick(128).save(TAURI / "128x128.png")
    pick(256).save(TAURI / "128x128@2x.png")
    tile.save(TAURI / "icon.png")
    print("Wrote", ASSETS / "CVBuilder.ico", "and the other icon files")


if __name__ == "__main__":
    main()
