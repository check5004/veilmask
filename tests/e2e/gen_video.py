"""Generate test media with fake secrets for the end-to-end test.

Usage: python3 gen_video.py <out-dir>
Writes shot.png (still image) and frames/ for a scrolling "terminal" video.
All values are fake examples.
"""
import os
import sys
from PIL import Image, ImageDraw, ImageFont

out = sys.argv[1]
os.makedirs(os.path.join(out, "frames"), exist_ok=True)


def font(paths, size):
    for p in paths:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    raise SystemExit("font not found: " + ", ".join(paths))


mono = font(["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"], 20)
jp = font(["/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"], 22)
lines = [
    ("# deploy settings", mono),
    ("region = ap-northeast-1", mono),
    ("AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE", mono),
    ("DB_PASSWORD=Hunter2!xyz", mono),
    ("担当: 山田 太郎様  taro.yamada@example.co.jp", jp),
    ("電話 03-1234-5678", jp),
    ("server = 10.20.30.40", mono),
]
img = Image.new("RGB", (900, 420), "white")
d = ImageDraw.Draw(img)
for i, (t, f) in enumerate(lines):
    d.text((30, 30 + i * 50), t, fill="black", font=f)
img.save(os.path.join(out, "shot.png"))

filler = [(f"log line {i}: request ok status=200 elapsed={i * 7}ms", mono) for i in range(30)]
page_lines = filler[:12] + lines + filler[12:]
page = Image.new("RGB", (900, 40 + len(page_lines) * 50), "white")
d = ImageDraw.Draw(page)
for i, (t, f) in enumerate(page_lines):
    d.text((30, 20 + i * 50), t, fill="black", font=f)
positions = [0] * 10 + list(range(0, 1100, 7)) + [1099] * 10
for n, y in enumerate(positions):
    fr = Image.new("RGB", (900, 540), "white")
    hd = ImageDraw.Draw(fr)
    hd.rectangle([0, 0, 900, 40], fill=(40, 40, 60))
    hd.text((10, 10), "Terminal - integration test", fill="white", font=mono)
    fr.paste(page.crop((0, y, 900, y + 500)), (0, 40))
    fr.save(os.path.join(out, "frames", f"f{n:04d}.png"))
