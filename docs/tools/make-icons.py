"""Build every icon and image of Bavel from one logo file.

    python docs/tools/make-icons.py [source.png]

The logo is a square tile with rounded corners. Without an argument the
script reads crates/bavel/res/bavel.png, which already has transparent
corners. With an argument it first cleans that file: the corners outside the
rounded tile become transparent (the source may have them black), and the
result is saved, 1024 px, as crates/bavel/res/bavel.png, so the repo keeps a
single source.

Outputs (paths relative to the repo root):
  crates/bavel/res/bavel.ico        exe, windows, tray when enabled
  crates/bavel/res/bavel-off.ico    tray when disabled (gray)
  crates/bavel/res/bavel-warn.ico   tray with a warning (orange)
  installer/wizard-*.bmp            Inno Setup wizard images
  docs/assets/bavel-logo.png        README logo

Needs Pillow (pip install pillow).
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
RES = ROOT / "crates" / "bavel" / "res"
MASTER = RES / "bavel.png"

# Corner radius of the tile, as a share of its width (measured: 180 of 1254).
RADIUS = 0.1435
WHITE = (255, 255, 255)
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]


def tile_mask(size: int) -> Image.Image:
    """Alpha of the rounded tile, drawn at 4x and scaled down for smooth edges."""
    big = Image.new("L", (size * 4, size * 4), 0)
    ImageDraw.Draw(big).rounded_rectangle(
        (0, 0, size * 4 - 1, size * 4 - 1), radius=round(size * 4 * RADIUS), fill=255
    )
    return big.resize((size, size), Image.BOX)


def clean(src: Image.Image) -> Image.Image:
    """Make the corners outside the tile transparent.

    Pixels on and outside the arc take the color of the point a few pixels
    inside the arc, along the line to the corner's center. With that, the
    black of the source never leaks into the edge when the icon is scaled
    down."""
    rgb = src.convert("RGB")
    n = rgb.width
    r = n * RADIUS
    inset = r - max(4.0, n / 200)
    px = rgb.load()
    out = rgb.copy()
    po = out.load()
    span = math.ceil(r)
    for cx, xs in ((r, range(span)), (n - r, range(n - span, n))):
        for cy, ys in ((r, range(span)), (n - r, range(n - span, n))):
            for y in ys:
                for x in xs:
                    dx, dy = x + 0.5 - cx, y + 0.5 - cy
                    d = math.hypot(dx, dy)
                    # Only the corner quadrant, and only past the inset arc.
                    if d <= inset or (dx > 0) != (cx > n / 2) or (dy > 0) != (cy > n / 2):
                        continue
                    sx = min(n - 1, max(0, int(cx + dx * inset / d)))
                    sy = min(n - 1, max(0, int(cy + dy * inset / d)))
                    po[x, y] = px[sx, sy]
    out.putalpha(tile_mask(n))
    return out


def gray(im: Image.Image) -> Image.Image:
    """Gray tile, lifted so it does not vanish on a dark taskbar; white stays white."""
    l = im.convert("L").point(lambda v: 60 + v * 195 // 255)
    out = Image.merge("RGB", (l, l, l))
    out.putalpha(im.getchannel("A"))
    return out


def orange(im: Image.Image) -> Image.Image:
    """Turn the hue by 90 degrees: magenta becomes orange, violet becomes red.
    White has no hue and stays white."""
    h, s, v = im.convert("RGB").convert("HSV").split()
    h = h.point(lambda x: (x + 64) % 256)
    out = Image.merge("HSV", (h, s, v)).convert("RGB")
    out.putalpha(im.getchannel("A"))
    return out


def write_ico(im: Image.Image, path: Path) -> None:
    frames = [im.resize((s, s), Image.LANCZOS) for s in ICO_SIZES]
    frames[-1].save(path, format="ICO", sizes=[(s, s) for s in ICO_SIZES], append_images=frames[:-1])


def on_white(im: Image.Image, w: int, h: int, s: int) -> Image.Image:
    """The tile, s px, in the middle of a white w x h image."""
    out = Image.new("RGB", (w, h), WHITE)
    t = im.resize((s, s), Image.LANCZOS)
    out.paste(t, ((w - s) // 2, (h - s) // 2), t)
    return out


def main() -> None:
    if len(sys.argv) > 1:
        src = Image.open(sys.argv[1])
        clean(src).resize((1024, 1024), Image.LANCZOS).save(MASTER, optimize=True)
    im = Image.open(MASTER).convert("RGBA")

    write_ico(im, RES / "bavel.ico")
    write_ico(gray(im), RES / "bavel-off.ico")
    write_ico(orange(im), RES / "bavel-warn.ico")

    inst = ROOT / "installer"
    # Inno Setup sizes for 100%, 150% and 200% scaling; it picks the closest.
    # 24-bit BMP, so the tile sits on the wizard's white.
    for name, (w, h) in {"100": (55, 55), "150": (83, 80), "200": (110, 106)}.items():
        on_white(im, w, h, min(w, h)).save(inst / f"wizard-small-{name}.bmp")
    for name, (w, h) in {"100": (164, 314), "150": (246, 459), "200": (328, 604)}.items():
        on_white(im, w, h, w * 3 // 4).save(inst / f"wizard-large-{name}.bmp")

    assets = ROOT / "docs" / "assets"
    assets.mkdir(exist_ok=True)
    im.resize((128, 128), Image.LANCZOS).save(assets / "bavel-logo.png", optimize=True)


if __name__ == "__main__":
    main()
