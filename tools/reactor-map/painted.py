"""Hand-painted looking, seamless textures: broad strokes, few details.

Usage: python3 painted.py OUTPUT_DIR
"""

import sys
import zlib
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

from palette import PAINTED

SIZE = 1024


def blur(a, radius):
    """Periodic Gaussian blur."""
    f = np.fft.fftfreq(SIZE)
    g = np.exp(-2 * (np.pi * radius) ** 2 * (f[:, None] ** 2 + f[None] ** 2))
    return np.fft.ifft2(np.fft.fft2(a) * g).real


def strokes(rng, count, length, width, angle=0.0, spread=.35):
    """Overlapping opaque brush strokes, as values centred on zero."""
    im = Image.new("L", (SIZE, SIZE), 128)
    d = ImageDraw.Draw(im)
    for _ in range(count):
        x, y = rng.random(2) * SIZE
        a = angle + rng.normal() * spread + (np.pi / 2) * (rng.random() < .3)
        n = length * rng.uniform(.4, 1.2)
        w = int(width * rng.uniform(.5, 1.3))
        tone = int(np.clip(128 + rng.normal() * 42, 0, 255))
        bend = rng.normal() * .15
        pts = [(x + n * t * np.cos(a + bend * t), y + n * t * np.sin(
            a + bend * t)) for t in np.linspace(-.5, .5, 6)]
        for ox in (-SIZE, 0, SIZE):
            for oy in (-SIZE, 0, SIZE):
                q = [(px + ox, py + oy) for px, py in pts]
                d.line(q, fill=tone, width=w, joint="curve")
                for px, py in (q[0], q[-1]):
                    d.ellipse((px - w / 2, py - w / 2, px + w / 2, py + w / 2),
                              fill=tone)
    return blur((np.asarray(im, float) - 128) / 128, 1.6)


def rects(rng, kind):
    """Large panels as (x, y, w, h) pixels covering the tile."""
    if kind == "tiles":
        n = SIZE // 2
        return [(x, y, n, n) for x in (0, n) for y in (0, n)]
    # Full-height sheets: only vertical seams, no staggered masonry look.
    return [(0, 0, SIZE // 2, SIZE), (SIZE // 2, 0, SIZE // 2, SIZE)]


def panel_layers(rng, kind):
    """Returns (tone, line, light edge, height) for a set of panels."""
    y, x = np.mgrid[0:SIZE, 0:SIZE] + .5
    tone, height = np.zeros((SIZE, SIZE)), np.zeros((SIZE, SIZE))
    line, light = np.zeros((SIZE, SIZE)), np.zeros((SIZE, SIZE))
    wobble = blur(rng.normal(size=(SIZE, SIZE)), 14)
    wobble *= .5 / wobble.std()
    for px, py, w, h in rects(rng, kind):
        dx = (x - px) % SIZE
        dy = (y - py) % SIZE
        inside = (dx < w) & (dy < h)
        edge = np.minimum(np.minimum(dx, w - dx), np.minimum(dy, h - dy))
        edge = edge + wobble
        strength = .03
        # Lighter towards the top, as if lit from above.
        t = rng.normal() * strength
        if kind == "tiles":
            t = t + (.5 - dy / h) * strength * 2
        t = np.broadcast_to(t, dx.shape)
        tone[inside] = t[inside]
        if kind == "panels":
            edge = np.minimum(dx, w - dx) + wobble
        line[inside] = np.clip(1.4 - edge / 3.5, 0, 1)[inside]
        # Painted highlight just inside the top and left borders.
        hl = (dx if kind == "panels" else np.minimum(dx, dy)) + wobble
        hl = np.clip(1 - np.abs(hl - 9) / 4, 0, 1) * (edge > 4) * .7
        light[inside] = hl[inside]
        height[inside] = np.clip(edge / 12, 0, 1)[inside]
    return tone, line, light, height


def paint(name):
    kind, _, base = PAINTED[name]
    rng = np.random.default_rng(zlib.crc32(name.split("@")[0].encode()))
    y, x = np.mgrid[0:SIZE, 0:SIZE] / SIZE
    base = np.array([int(base[i:i + 2], 16) for i in (1, 3, 5)]) / 255

    broad = strokes(rng, 700, 330, 60)
    fine = strokes(rng, 1600, 150, 20)
    tone = broad * .07 + fine * .03
    line, light = np.zeros_like(tone), np.zeros_like(tone)
    height = np.zeros_like(tone)
    color = np.broadcast_to(base, (SIZE, SIZE, 3)).copy()

    if kind in ("panels", "tiles"):
        t, line, light, height = panel_layers(rng, kind)
        tone += t
        if kind == "tiles":
            line, light = line * .75, light * .5
    elif kind == "tread":  # Chunky raised lozenges in alternating directions.
        n = 8
        u, v = x * n, y * n
        flip = (np.floor(u) + np.floor(v)) % 2 > 0
        a, b = u % 1 - .5, v % 1 - .5
        p, q = np.where(flip, a + b, a - b), np.where(flip, a - b, a + b)
        d = np.hypot(p / .52, q / .15)
        height = np.clip((1 - d) * 3, 0, 1)
        lit = np.clip((1.05 - d) * 5, 0, 1)
        light = lit * np.clip(.55 - b * 2.2, 0, 1) * .7
        line = np.clip(1 - np.abs(d - 1.2) / .25, 0, 1) * (b > -.1) * .55
    elif kind == "ribs":  # Corrugated sheet with painted light and shade.
        s = np.sin(x * 2 * np.pi * 6)
        profile = np.clip(s * 2.2, -1, 1)
        height = profile * .5 + .5
        slope = np.cos(x * 2 * np.pi * 6)
        tone += profile * .06
        light = np.clip(slope * 1.6 - .5, 0, 1) * (np.abs(s) < .5) * .45
        line = np.clip(-slope * 1.6 - .5, 0, 1) * (np.abs(s) < .5) * .5
    elif kind == "planks":
        k = np.floor(y * 4)
        tone += (np.array([.08, -.07, .04, -.05])[k.astype(int)])
        e = np.minimum(y * 4 % 1, 1 - y * 4 % 1) * SIZE / 4
        line = np.clip(1.6 - e / 4, 0, 1)
        light = np.clip(1 - np.abs(y * 4 % 1 * SIZE / 4 - 12) / 5, 0, 1) * .7
        height = np.clip(e / 10, 0, 1)
        grain = strokes(rng, 700, 320, 7, spread=.04)
        tone += grain * .12
    elif kind == "hazard":
        w = blur(rng.normal(size=(SIZE, SIZE)), 18)
        s = ((x + y) * 2 + w / w.std() * .004) % 1
        black = np.clip((np.abs(s - .5) - .25) * 60 + .5, 0, 1)[..., None]
        color = color * (1 - black) + np.array([.19, .18, .19]) * black

    # Paint chips: a few bold blotches, mostly along the highlighted edges.
    n = blur(rng.normal(size=(SIZE, SIZE)), 9)
    n = n / n.std() + blur(light, 10) * 1.6
    chips = np.clip((n - 3.1) * 5, 0, 1) * (.5 if kind != "tiles" else .3)

    # Shadows drift towards cool blue and lights towards warm cream.
    tone = np.clip(tone, -.5, .5)[..., None]
    shade = color * np.array([.42, .46, .60])
    warm = 1 - (1 - color) * np.array([.45, .50, .62])
    out = np.where(tone < 0, color + (shade - color) * -tone * 1.7,
                   color + (warm - color) * tone * 1.7)
    out += (warm - out) * (light * .62)[..., None]
    out += (color * np.array([.30, .32, .42]) - out) * (line * .85)[..., None]
    out += (warm * .92 - out) * chips[..., None]

    # The strokes themselves leave a faint relief, for later lighting.
    height = height * .018 + broad * .003
    metres = PAINTED[name][1]
    step = 2 * metres / SIZE
    height = blur(height, 1.5)
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / step
    dy = (np.roll(height, 1, 0) - np.roll(height, -1, 0)) / step
    nrm = np.stack([-dx, -dy, np.ones_like(dx)], 2)
    nrm = nrm / np.linalg.norm(nrm, axis=2, keepdims=True) * .5 + .5
    return [Image.fromarray((np.clip(a, 0, 1) * 255 + .5).astype(np.uint8))
            for a in (out, nrm)]


if __name__ == "__main__":
    target = Path(sys.argv[1])
    for surface in PAINTED:
        albedo, normal = paint(surface)
        albedo.save(target / f"paint_{surface}.jpg", quality=92)
        normal.save(target / f"paint_{surface}_normal.jpg", quality=90)
