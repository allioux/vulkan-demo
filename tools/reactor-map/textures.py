"""Original procedural textures: panel seams, decal sheet, sky, planets.

Usage: python3 textures.py OUTPUT_DIR
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

from cells import CELLS

FONT = "/usr/share/fonts/google-noto/NotoSans-CondensedBlack.ttf"


def fbm(shape, base, octaves, rng, wrap=True):
    """Value noise, periodic horizontally (and vertically if square)."""
    h, w = shape
    out, amp = np.zeros(shape), 1.0
    for o in range(octaves):
        ny, nx = base[0] * 2**o, base[1] * 2**o
        g = rng.random((ny + 1, nx))
        if wrap:
            g[-1] = g[0]
        g = np.concatenate([g, g[:, :1]], 1)
        y = np.arange(h) * ny / h
        x = np.arange(w) * nx / w
        yi, xi = y.astype(int), x.astype(int)
        fy, fx = y - yi, x - xi
        fy = (fy * fy * (3 - 2 * fy))[:, None]
        fx = (fx * fx * (3 - 2 * fx))[None]
        a = g[yi][:, xi] * (1 - fx) + g[yi][:, xi + 1] * fx
        b = g[yi + 1][:, xi] * (1 - fx) + g[yi + 1][:, xi + 1] * fx
        out += amp * (a * (1 - fy) + b * fy)
        amp *= 0.5
    return out / (2 - 2 ** (1 - octaves))


def panels(rng, size=1024):
    """Tileable greebled panels. R: height, G: tone, B: seam mask."""
    height = Image.new("L", (size, size), 150)
    tone = Image.new("L", (size, size), 128)
    seam = Image.new("L", (size, size), 0)
    dh, dt, ds = map(ImageDraw.Draw, (height, tone, seam))

    def split(x, y, w, h, depth):
        if depth and max(w, h) > 128 and (depth > 3 or rng.random() < 0.8):
            f = rng.choice([0.25, 0.5, 0.5, 0.75])
            if w * rng.uniform(0.7, 1.4) > h:
                a = int(w * f) // 32 * 32 or 32
                split(x, y, a, h, depth - 1)
                split(x + a, y, w - a, h, depth - 1)
            else:
                a = int(h * f) // 32 * 32 or 32
                split(x, y, w, a, depth - 1)
                split(x, y + a, w, h - a, depth - 1)
            return
        r = (x, y, x + w - 1, y + h - 1)
        dh.rectangle(r, fill=int(rng.integers(130, 185)))
        dt.rectangle(r, fill=int(rng.integers(95, 165)))
        dh.rectangle(r, outline=20, width=4)
        ds.rectangle(r, outline=255, width=4)
        if min(w, h) >= 96:
            for cx in (x + 16, x + w - 17):
                for cy in (y + 16, y + h - 17):
                    dh.ellipse((cx - 5, cy - 5, cx + 5, cy + 5), fill=225)
                    ds.ellipse((cx - 7, cy - 7, cx + 7, cy + 7), outline=130)
        kind = rng.random()
        if min(w, h) >= 128 and kind < 0.22:  # Louvre vent.
            for k in range(y + 36, y + h - 40, 16):
                dh.rectangle((x + 32, k, x + w - 33, k + 8), fill=30)
                ds.rectangle((x + 32, k, x + w - 33, k + 8), fill=230)
        elif min(w, h) >= 128 and kind < 0.5:  # Inset plate.
            q = (x + 30, y + 30, x + w - 31, y + h - 31)
            dh.rectangle(q, fill=95, outline=40, width=3)
            dt.rectangle(q, fill=int(rng.integers(80, 150)))
            ds.rectangle(q, outline=170, width=3)

    split(0, 0, size, size, 7)
    return Image.merge("RGB", (height.filter(ImageFilter.GaussianBlur(1)),
                               tone, seam))


def decals(rng):
    im = Image.new("RGB", (1024, 1024), (10, 11, 13))
    d = ImageDraw.Draw(im)
    for name, (x, y, w, h) in CELLS.items():
        box = (x + 3, y + 3, x + w - 4, y + h - 4)
        if name.startswith("screen"):
            k = int(name[-1])
            c = [(40, 220, 255), (255, 150, 30), (70, 255, 110),
                 (255, 60, 40)][k]
            dim = tuple(v // 5 for v in c)
            d.rectangle(box, fill=tuple(v // 14 for v in c), outline=c, width=3)
            d.rectangle((x + 12, y + 12, x + w - 13, y + 30), fill=dim)
            d.text((x + 16, y + 10), ["CORE TEMP", "MANIFEST", "FLOW", "ALERT"]
                   [k], font=ImageFont.truetype(FONT, 16), fill=c)
            if k in (0, 2):
                for gx in range(x + 20, x + w - 20, 24):
                    d.line((gx, y + 40, gx, y + h - 16), fill=dim)
                pts = [(x + 16 + i * 4, y + 105 + 40 * np.sin(i * 0.23 + k)
                        * np.cos(i * 0.09)) for i in range(56)]
                d.line(pts, fill=c, width=4)
            else:
                for r in range(8):
                    n = int(rng.integers(50, w - 70))
                    d.rectangle((x + 16, y + 42 + r * 17, x + 16 + n,
                                 y + 51 + r * 17), fill=c if r % 3 else dim)
                    d.rectangle((x + w - 40, y + 42 + r * 17, x + w - 18,
                                 y + 51 + r * 17), fill=dim)
        elif name == "biohazard" or name == "arrow":
            d.rectangle(box, fill=(196, 140, 20))
            cx, cy = x + w / 2, y + h / 2
            if name == "arrow":
                d.polygon([(cx, cy - 70), (cx + 65, cy), (cx + 26, cy),
                           (cx + 26, cy + 70), (cx - 26, cy + 70),
                           (cx - 26, cy), (cx - 65, cy)], fill=(15, 15, 15))
            else:  # Radiation trefoil.
                for a in (30, 150, 270):
                    d.pieslice((cx - 78, cy - 78, cx + 78, cy + 78), a, a + 60,
                               fill=(15, 15, 15))
                d.ellipse((cx - 24, cy - 24, cx + 24, cy + 24),
                          fill=(196, 140, 20))
                d.ellipse((cx - 14, cy - 14, cx + 14, cy + 14),
                          fill=(15, 15, 15))
        else:
            text = name
            warn = name in ("RESTRICTED", "AIRLOCK")
            bg = (150, 24, 14) if warn else (18, 22, 27)
            fg = (235, 225, 205)
            if h == 256:
                bg, fg = (30, 33, 37), (215, 140, 30)
            d.rectangle(box, fill=bg, outline=fg, width=5)
            size = h
            while True:
                f = ImageFont.truetype(FONT, size)
                b = d.textbbox((0, 0), text, font=f)
                if b[2] - b[0] < w - 44 and b[3] - b[1] < h - 40:
                    break
                size -= 2
            d.text((x + (w - b[0] - b[2]) / 2, y + (h - b[1] - b[3]) / 2),
                   text, font=f, fill=fg)
    return im


def to_image(a):
    return Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8))


def sky(rng, w=4096, h=2048):
    lat = (np.arange(h) + 0.5) / h
    n = fbm((h, w), (4, 8), 6, rng)
    m = fbm((h, w), (3, 6), 6, rng)
    band = np.exp(-(((lat[:, None] - 0.5 + 0.12 * np.sin(
        np.arange(w) * 2 * np.pi / w)[None]) / 0.16) ** 2))
    neb = np.clip(n - 0.42, 0, 1) * 2.2 * (0.25 + band)
    img = np.stack([neb * (0.10 + 0.30 * m), neb * 0.17,
                    neb * (0.42 - 0.12 * m)], 2) + [0.004, 0.006, 0.012]
    count = 9000
    ys = (np.arccos(1 - 2 * rng.random(count)) / np.pi * h).astype(int) % h
    xs = rng.integers(0, w, count)
    b = rng.random(count) ** 5
    tint = np.stack([0.8 + 0.2 * rng.random(count), np.full(count, 0.9),
                     0.8 + 0.2 * rng.random(count)], 1)
    for y, x, s, t in zip(ys, xs, b, tint):
        img[y, x] += t * (0.25 + s)
        if s > 0.35:
            for dy, dx in ((0, 1), (1, 0), (0, -1), (-1, 0)):
                img[(y + dy) % h, (x + dx) % w] += t * s * 0.45
    return to_image(np.clip(img, 0, 1) ** (1 / 1.6))


def planet(rng, light, low, high, cloud, w=2048, h=1024):
    lat = np.pi * (0.5 - (np.arange(h) + 0.5) / h)[:, None]
    lon = (2 * np.pi * (np.arange(w) + 0.5) / w)[None]
    nrm = np.stack([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon),
                    np.broadcast_to(np.sin(lat), (h, w))], 2)
    t = fbm((h, w), (4, 8), 7, rng)
    c = fbm((h, w), (8, 6), 7, rng)
    t = np.clip((t - 0.42) * 5, 0, 1)[..., None]
    col = np.array(low) * (1 - t) + np.array(high) * t
    a = np.clip((c - 0.5) * 4, 0, 1)[..., None] * cloud
    col = col * (1 - a) + a
    light = np.array(light) / np.linalg.norm(light)
    lit = np.clip(nrm @ light + 0.05, 0, 1)[..., None]
    return to_image((col * lit) ** (1 / 2.2))


if __name__ == "__main__":
    out = Path(sys.argv[1])
    rng = np.random.default_rng(11)
    panels(rng).save(out / "panels.png")
    decals(rng).save(out / "decals.png")
    sky(rng).save(out / "sky.jpg", quality=88)
    planet(rng, (0.75, -0.75, 0.35), (0.05, 0.13, 0.26), (0.30, 0.17, 0.09),
           0.85).save(out / "planet.jpg", quality=90)
    planet(rng, (-0.55, -0.9, 0.3), (0.26, 0.13, 0.08), (0.45, 0.30, 0.20),
           0.12, 1024, 512).save(out / "moon.jpg", quality=90)
