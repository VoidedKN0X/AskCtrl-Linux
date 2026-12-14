#!/usr/bin/env python3
"""Draws AskCtrl's app icon: a warm-stone speech bubble with a four-pointed spark inside, on the
   dark Ctrl launcher tile.   python3 -I scripts/make-icon.py data/icons/com.vknxworks.AskCtrl.png"""
import sys
from PIL import Image, ImageDraw, ImageFilter
S = 1024
out = sys.argv[1]
top, bot = (0x3A, 0x3C, 0x42), (0x23, 0x24, 0x28)
tile = Image.new('RGBA', (S, S))
d = ImageDraw.Draw(tile)
for y in range(S):
    f = y / (S - 1)
    d.line([(0, y), (S, y)], fill=tuple(round(top[i] + (bot[i] - top[i]) * f) for i in range(3)) + (255,))


def vgrad(a, b, y0, y1):
    g = Image.new('RGBA', (S, S))
    gd = ImageDraw.Draw(g)
    for y in range(S):
        f = min(1, max(0, (y - y0) / (y1 - y0)))
        gd.line([(0, y), (S, y)], fill=tuple(round(a[i] + (b[i] - a[i]) * f) for i in range(3)) + (255,))
    return g


def bubble_mask(dx=0, dy=0):
    m = Image.new('L', (S, S), 0)
    md = ImageDraw.Draw(m)
    md.rounded_rectangle([0.18 * S + dx, 0.20 * S + dy, 0.82 * S + dx, 0.68 * S + dy], radius=int(0.14 * S), fill=255)
    # The tail, bottom left.
    md.polygon([(0.30 * S + dx, 0.62 * S + dy), (0.46 * S + dx, 0.66 * S + dy), (0.27 * S + dx, 0.81 * S + dy)], fill=255)
    return m


shadow = Image.new('RGBA', (S, S), (0, 0, 0, 0))
shadow.paste((0, 0, 0, 140), (0, 0), bubble_mask(10, 26))
tile.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(28)))
body = vgrad((0xF5, 0xF4, 0xF2), (0xD6, 0xD3, 0xD1), 0.20 * S, 0.80 * S)
layer = Image.new('RGBA', (S, S), (0, 0, 0, 0))
layer.paste(body, (0, 0), bubble_mask())
tile.alpha_composite(layer)

# The spark: a four-pointed star in deep warm grey, and a small one beside it.
def spark(cx, cy, r, w, col):
    sd = ImageDraw.Draw(tile)
    pts = []
    import math
    for i in range(8):
        a = i * math.pi / 4 - math.pi / 2
        rr = r if i % 2 == 0 else w
        pts.append((cx + math.cos(a) * rr, cy + math.sin(a) * rr))
    sd.polygon(pts, fill=col)

spark(0.47 * S, 0.44 * S, 0.15 * S, 0.035 * S, (0x44, 0x40, 0x3C, 255))
spark(0.64 * S, 0.33 * S, 0.06 * S, 0.016 * S, (0x78, 0x71, 0x6C, 255))

m = Image.new('L', (S, S), 0)
ImageDraw.Draw(m).rounded_rectangle([0, 0, S - 1, S - 1], radius=58 * 4, fill=255)
tile.putalpha(m)
tile.resize((256, 256), Image.LANCZOS).save(out)
