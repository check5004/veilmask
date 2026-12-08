"""Build every app icon file from the two masters.

Usage: python3 build_icons.py <icon-master.png> <mark-1024.png> <out-dir>

  icon-master.png  1024x1024 full-bleed artwork (assets/brand/source/icon-master.png)
  mark-1024.png    assets/brand/mark.svg rendered at 1024x1024 (tools/render.cjs)

Sizes up to 48 px come from the vector mark (crisper); larger ones from the master.
Requires: Pillow.
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SMALL_MAX = 48
RADIUS = 0.2237  # corner radius relative to the body size


def rounded_mask(size, body, ss=4):
    m = Image.new("L", (size * ss, size * ss), 0)
    off = (size - body) / 2 * ss
    ImageDraw.Draw(m).rounded_rectangle(
        (off, off, off + body * ss - 1, off + body * ss - 1), radius=body * RADIUS * ss, fill=255
    )
    return m.resize((size, size), Image.LANCZOS)


def squircle(art, body_ratio, shadow=False):
    """Place the full-bleed art in a rounded body on a 1024 transparent canvas."""
    size = 1024
    body = round(size * body_ratio)
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    if shadow:
        sh = rounded_mask(size, body).point(lambda v: v * 0.35)
        sh = sh.filter(ImageFilter.GaussianBlur(14))
        layer = Image.new("RGBA", (size, size), (0, 0, 0, 255))
        layer.putalpha(sh)
        canvas.alpha_composite(layer, (0, 10))
    a = art.convert("RGBA").resize((body, body), Image.LANCZOS)
    full = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    o = (size - body) // 2
    full.paste(a, (o, o))
    full.putalpha(ImageChops.multiply(full.getchannel("A"), rounded_mask(size, body)))
    canvas.alpha_composite(full)
    return canvas


def size_from(big, small, px):
    src = small if px <= SMALL_MAX else big
    return src.resize((px, px), Image.LANCZOS)


def main(master_path, mark_path, out):
    out = Path(out)
    (out / "png").mkdir(parents=True, exist_ok=True)
    master = Image.open(master_path).convert("RGBA")
    # The vector mark already has the same rounded corners, so the mask below is a no-op for it.
    mark = Image.open(mark_path).convert("RGBA")

    # Windows / Linux: almost full-bleed body.
    std_big = squircle(master, 0.9375)
    std_small = squircle(mark, 0.9375)
    # macOS: Apple's grid, 824/1024 body with a soft shadow.
    mac_big = squircle(master, 824 / 1024, shadow=True)
    mac_small = squircle(mark, 824 / 1024, shadow=True)

    std_big.save(out / "veilmask.png", optimize=True)
    for px in (16, 24, 32, 48, 64, 128, 256, 512):
        size_from(std_big, std_small, px).save(out / "png" / f"veilmask-{px}.png", optimize=True)

    ico_sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
    ico_imgs = [size_from(std_big, std_small, px) for px in ico_sizes]
    ico_imgs[-1].save(out / "veilmask.ico", format="ICO", sizes=[(p, p) for p in ico_sizes],
                      append_images=ico_imgs[:-1])

    mac = mac_big.resize((1024, 1024))
    icns_extra = [size_from(mac_big, mac_small, px) for px in (16, 32, 64, 128, 256, 512)]
    mac.save(out / "veilmask.icns", format="ICNS", append_images=icns_extra)
    mac.resize((512, 512), Image.LANCZOS).save(out / "veilmask-macos-512.png", optimize=True)


if __name__ == "__main__":
    main(*sys.argv[1:4])
