"""Paint the repeating textures of the dream garden. Needs NumPy, SciPy, Pillow.

    python3 tools/dream-garden-map/textures.py target/dream-garden-map/textures [NAME...]

Every image wraps around in both directions, except those that hold one leaf.
Shading is limited to soft creases, because the lightmap brings the light.
"""

import sys
import zlib
from multiprocessing import Pool
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.spatial import cKDTree

from surfaces import SURFACES


def linear(h):
    c = np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])
    return np.where(c < .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)


def srgb(a):
    a = np.clip(a, 0, 1)
    return np.where(a <= .0031308, a * 12.92, 1.055 * a ** (1 / 2.4) - .055)


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


class Canvas:
    """A wrapping square image in linear light, with its random numbers."""

    def __init__(self, name, size, colour):
        self.n, self.rng = size, np.random.default_rng(zlib.crc32(name.encode()))
        self.y, self.x = (np.mgrid[0:size, 0:size] + .5) / size
        self.base = linear(colour)
        self.px = np.ones((size, size, 3)) * self.base

    def noise(self, low, high=None, slope=1.6, stretch=(1, 1)):
        """Smooth noise in 0..1 with `low`..`high` waves per image."""
        high = high or low * 8
        f = np.fft.fftfreq(self.n) * self.n
        k = np.hypot(f[:, None] * stretch[1], f[None] * stretch[0])
        with np.errstate(divide="ignore"):
            gain = np.where((k >= low * .7) & (k <= high), k ** -slope, 0)
        v = np.fft.ifft2(np.fft.fft2(self.rng.normal(size=k.shape)) * gain).real
        v = (v - v.mean()) / v.std()
        return np.clip(v * .22 + .5, 0, 1)

    def warp(self, a, amount, low=3):
        """Shift a wrapping image by smooth noise; `amount` is in images."""
        d = [(self.noise(low) - .5) * amount * self.n * 2 for _ in range(2)]
        at = [np.arange(self.n)[:, None] + d[0], np.arange(self.n)[None] + d[1]]
        return map_coordinates(a, at, order=1, mode="grid-wrap")

    def cells(self, count, jitter=True):
        """Wrapping Voronoi cells: (index, edge distance in images)."""
        p = self.rng.random((count, 2))
        for _ in range(3 if jitter else 0):  # Spread the points out.
            tree = cKDTree(p, boxsize=1)
            _, near = tree.query(p, 2)
            d = p - p[near[:, 1]]
            d -= np.round(d)
            p = (p + d * .25) % 1
        _, i = cKDTree(p, boxsize=1).query(
            np.stack([self.x, self.y], -1).reshape(-1, 2), 2)
        at = np.stack([self.x, self.y], -1).reshape(-1, 2)
        a, b = p[i[:, 0]], p[i[:, 1]]
        to = b - a
        to -= np.round(to)
        rel = at - a
        rel -= np.round(rel)
        edge = (np.linalg.norm(to, axis=1) / 2
                - (rel * to).sum(1) / np.linalg.norm(to, axis=1))
        return (i[:, 0].reshape(self.n, self.n),
                edge.reshape(self.n, self.n))

    def mix(self, mask, colour):
        colour = linear(colour) if isinstance(colour, str) else colour
        self.px += (colour - self.px) * np.asarray(mask)[..., None]

    def shade(self, factor):
        self.px *= np.asarray(factor)[..., None]

    def tint(self, amount, field):
        """Shift between a warmer and a cooler version of the colour."""
        t = (field - .5)[..., None] * 2 * amount
        self.px *= 1 + t * np.array([1, .1, -.9])

    def relief(self, height, depth=1.0, soft=2):
        """Darken creases and lighten raised edges."""
        low = gaussian_filter(height, soft * self.n / 256, mode="wrap")
        self.shade(np.clip(1 + (height - low) * depth, .35, 1.5))

    def strokes(self, count, draw, over=2):
        """Draw shapes on a larger wrapping canvas; returns RGB and cover."""
        n = self.n * over
        im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
        pen = ImageDraw.Draw(im)
        for i in range(count):
            pts, colour = draw(i / count)
            pts = np.asarray(pts)
            fill = tuple(int(c) for c in srgb(np.asarray(colour)) * 255) \
                + (255,)
            lo, hi = np.floor(pts.min(0)), np.floor(pts.max(0))
            for dx in range(int(lo[0]), int(hi[0]) + 1):
                for dy in range(int(lo[1]), int(hi[1]) + 1):
                    pen.polygon([tuple(p) for p in (pts - (dx, dy)) * n],
                                fill=fill)
        a = np.asarray(im.resize((self.n, self.n), Image.LANCZOS), float) / 255
        rgb = np.where(a[..., :3] <= .04045, a[..., :3] / 12.92,
                       ((a[..., :3] + .055) / 1.055) ** 2.4)
        return rgb, a[..., 3]


# -- recipes ---------------------------------------------------------------
def glaze(c):
    """Lacquered sculpture: cloudy pigment and faint speckles."""
    c.tint(.10, c.noise(1, 6))
    c.shade(.84 + .32 * c.noise(2, 24, 1.3))
    idx, edge = c.cells(420)
    crack = (1 - step(0, .0012, c.warp(edge, .006))) * step(
        .5, .75, c.noise(2, 6))
    c.shade(1 - .22 * crack)
    c.shade(1 + .10 * (c.noise(90, 400, .4) - .5))


def creases(c):
    lines = c.noise(6, 160, 1.1, (.35, 2.2))
    c.shade(.86 + .24 * step(.2, .8, lines))
    c.tint(.10, c.noise(2, 8))


def papillae(c):
    idx, edge = c.cells(1500)
    c.shade(.62 + .5 * step(0, .011, edge))
    c.shade(.85 + .3 * c.noise(2, 12))


def grass(c):
    c.px[:] = c.base * .16

    def blade(t):
        x, y = c.rng.random(2)
        a = c.rng.normal(-np.pi / 2, .75)
        size, bend = c.rng.uniform(.022, .060), c.rng.normal(0, .5)
        w = c.rng.uniform(.0012, .0027)
        pts, side = [], []
        for s in np.linspace(0, 1, 5):
            b = a + bend * s
            x0 = x + np.cos(b) * size * s
            y0 = y + np.sin(b) * size * s
            k = w * (1 - s) ** .7
            pts.append((x0 - np.sin(b) * k, y0 + np.cos(b) * k))
            side.append((x0 + np.sin(b) * k, y0 - np.cos(b) * k))
        tone = (.28 + .95 * t ** 1.4) * c.rng.uniform(.75, 1.25)
        hue = np.array([c.rng.uniform(.75, 1.5), 1, c.rng.uniform(.6, 1.1)])
        return pts + side[::-1], np.clip(c.base * tone * hue * 1.25, 0, 1)

    rgb, cover = c.strokes(15000, blade)
    c.mix(cover, rgb)
    c.shade(.72 + .56 * c.noise(2, 9))
    c.tint(.12, c.noise(1, 5))


def leaf_shape(c, size, slim=.30):
    x, y, a = *c.rng.random(2), c.rng.uniform(0, 2 * np.pi)
    d = np.array([np.cos(a), np.sin(a)])
    s = np.array([-d[1], d[0]])
    t = np.linspace(0, 1, 7)
    w = size * slim * np.sin(np.pi * t ** .8)
    spine = np.array([x, y]) + d * (t * size)[:, None]
    return spine, s * w[:, None]


def thicket(c):
    c.px[:] = c.base * .08
    last = {}

    def leaf(t):  # Each leaf is drawn as a dark and a light half.
        if "half" in last:
            spine, w, tone = last.pop("half")
            return np.concatenate([spine, (spine - w)[::-1]]), tone * .72
        spine, w = leaf_shape(c, c.rng.uniform(.035, .075))
        tone = c.base * (.25 + 1.5 * t ** 1.8) * c.rng.uniform(.8, 1.25)
        tone = tone * (c.rng.uniform(.8, 1.5), 1, .9)
        last["half"] = spine, w, tone
        return np.concatenate([spine, (spine + w)[::-1]]), tone

    rgb, cover = c.strokes(5200, leaf)
    c.mix(cover, rgb)


def flagstones(c, joint):
    idx, edge = c.cells(34)
    edge = c.warp(edge, .006, 8)
    tone = c.rng.uniform(.74, 1.16, 64)[idx]
    c.shade(tone)
    c.tint(.10, c.rng.random(64)[idx])
    c.shade(.80 + .4 * c.noise(6, 200, 1.2))
    c.shade(1 - .35 * step(.62, .8, c.noise(40, 300, .8)))
    c.shade(.72 + .28 * step(.004, .022, edge))
    c.shade(1 + .18 * np.exp(-((edge - .011) / .004) ** 2))
    gap = 1 - step(.0035, .007, edge)
    c.mix(gap, linear(joint) * (.5 + c.noise(40, 300, .8)[..., None]))
    moss = gap * step(.55, .7, c.noise(3, 20))
    c.mix(moss * .8, "#33502a")


def stone(c):
    c.shade(.78 + .44 * c.noise(3, 200, 1.25))
    c.tint(.06, c.noise(2, 9))
    c.shade(1 - .3 * step(.66, .8, c.noise(50, 400, .7)))
    c.shade(1 + .2 * step(.70, .8, c.noise(60, 400, .6)))


def rock(c):
    h = c.noise(2, 300, 1.45)
    idx, edge = c.cells(26)
    crack = 1 - step(0, .006, c.warp(edge, .05))
    crack *= step(.35, .6, c.noise(2, 8))
    c.shade(.55 + .85 * h)
    c.relief(h, 2.2)
    c.shade(1 - .6 * crack)
    c.tint(.12, c.noise(2, 12))
    lichen = step(.64, .72, c.noise(5, 120, 1.1)) * .55
    c.mix(lichen, linear("#9aa08a") * (.6 + .8 * c.noise(30, 300, .8)
                                       [..., None]))
    moss = step(.60, .74, c.noise(2, 90, 1.2)) * .75
    c.mix(moss, linear("#2f4a26") * (.4 + 1.1 * c.noise(60, 400, .5)
                                     [..., None]))


def soil(c):
    idx, edge = c.cells(1100)
    c.shade(c.rng.uniform(.45, 1.7, 1100)[idx] * (.35 + .65 * step(
        0, .012, edge)))
    c.shade(.7 + .6 * c.noise(3, 20))


def terrazzo(c, chips, soft=False):
    c.shade(.92 + .16 * c.noise(2, 30))
    for count, far in ((230, .012), (900, .0065), (2600, .0035)):
        idx, edge = c.cells(count)
        pick = c.rng.random(count)
        keep = pick < (.55 if soft else .34)
        cut = far * c.rng.uniform(.35, 1, count)[idx]
        cover = keep[idx] * step(cut, cut + .0018, edge)
        colour = np.array([linear(h) for h in chips])[
            (pick * 997).astype(int) % len(chips)][idx]
        colour = colour * c.rng.uniform(.8, 1.15, count)[idx][..., None]
        c.mix(cover * (.30 if soft else .88), colour)
    c.shade(.96 + .08 * c.noise(60, 400, .5))


def brushed(c):
    c.shade(.78 + .44 * c.noise(3, 120, .7, (6, .5)))
    c.shade(.9 + .2 * c.noise(2, 8))


def bark(c):
    h = 1 - np.abs(c.noise(3, 120, 1.15, (.55, 2.4)) * 2 - 1)
    c.shade(.35 + .95 * (1 - h ** 3))
    c.shade(.75 + .5 * c.noise(20, 250, .9))
    c.tint(.10, c.noise(2, 10))


def palm_bark(c):
    v = (c.y * 7 + .25 * (c.noise(2, 8) - .5)) % 1
    c.shade(.45 + .7 * step(0, .5, v) * (1 - .5 * step(.85, 1, v)))
    c.shade(.65 + .7 * c.noise(12, 250, .8, (.4, 3)))


def pale_bark(c):
    flow = c.noise(2, 60, 1.35, (.4, 2.2))
    c.shade(.74 + .4 * step(.2, .8, flow))
    c.relief(flow, .9)
    scar = step(.72, .78, c.noise(6, 90, 1, (2.4, .5)))
    c.shade(1 - .22 * scar)
    c.tint(.05, c.noise(2, 9))


def plaster(c):
    """Hand-trowelled: overlapping arcs, pores, and faint stains."""
    h = c.warp(c.noise(4, 90, 1.5), .03)
    c.shade(.90 + .2 * c.noise(1, 7))
    c.relief(h, .55, 3)
    c.shade(1 - .22 * step(.74, .82, c.noise(90, 420, .5)))
    c.tint(.035, c.noise(2, 9))
    c.shade(.97 + .06 * c.noise(100, 450, .3))


def grooves(c, gx, gy, width):
    """Distance based masks for a regular grid: (groove, bright edge)."""
    d = np.full(c.x.shape, 1.)
    for axis, count in ((c.x, gx), (c.y, gy)):
        if count:
            t = (axis * count) % 1
            d = np.minimum(d, np.minimum(t, 1 - t) / count)
    return 1 - step(width * .6, width, d), np.exp(
        -((d - width * 1.9) / (width * .7)) ** 2), d


def panels(c, grid, pores=False):
    gx, gy = grid
    index = (c.x * gx).astype(int) * 7 + (c.y * gy).astype(int) * 3
    c.shade(c.rng.uniform(.9, 1.1, 64)[index])
    c.shade(.88 + .24 * c.noise(1, 20))
    if not pores:
        streak = c.noise(5, 120, 1.0, (.5, 5))
        c.shade(1 - .16 * step(.55, .85, streak))
    c.shade(.96 + .08 * c.noise(80, 420, .4))
    groove, edge, d = grooves(c, gx, gy, .0045)
    c.shade(1 - .16 * np.exp(-d / .012))
    if pores:
        n = 72
        r = np.hypot((c.x * n) % 1 - .5, (c.y * n) % 1 - .5)
        c.shade(1 - .45 * (1 - step(.16, .28, r)) * step(.018, .02, d))
    c.shade(1 + .22 * edge)
    c.shade(1 - .72 * groove)
    for sx in (-1, 1):  # Fixings near the corners.
        for sy in (-1, 1):
            r = np.hypot((c.x - sx * .022 / gx * 2 + .5) * gx % 1 - .5,
                         ((c.y - sy * .022 / gy * 2 + .5) * gy % 1 - .5)
                         * gx / gy) / gx
            c.shade(1 - .5 * np.exp(-((r - .0062) / .0016) ** 2))
            c.shade(1 + .15 * (1 - step(.0045, .006, r)))


def ribs(c, count):
    t = (c.x * count) % 1
    c.shade(c.rng.uniform(.9, 1.1, count)[(c.x * count).astype(int)])
    c.shade(.55 + .55 * step(.0, .16, t) * (1 - .5 * step(.80, 1, t)))
    c.shade(1 + .22 * np.exp(-((t - .17) / .035) ** 2))
    c.shade(.84 + .32 * c.noise(3, 200, 1.1, (.5, 6)))


def blocks(c):
    rows, cols = 8, 4
    row = (c.y * rows).astype(int)
    x = (c.x * cols + (row % 2) * .5) % cols
    index = row * cols + x.astype(int)
    c.shade(c.rng.uniform(.82, 1.15, 64)[index])
    c.tint(.05, c.rng.random(64)[index])
    u, v = x % 1, (c.y * rows) % 1
    d = np.minimum(np.minimum(u, 1 - u) / cols, np.minimum(v, 1 - v) / rows)
    d = c.warp(d, .0025, 20)
    c.shade(.82 + .36 * c.noise(4, 220, 1.2))
    c.shade(1 - .3 * step(.68, .8, c.noise(40, 350, .7)))
    c.shade(1 + .22 * np.exp(-((d - .0062) / .002) ** 2))
    c.shade(1 - .6 * (1 - step(.0018, .0045, d)))


def tiles(c, grout, count=8):
    i, j = (c.x * count).astype(int), (c.y * count).astype(int)
    index = i * count + j
    u, v = (c.x * count) % 1 - .5, (c.y * count) % 1 - .5
    # Rounded corners: distance to the rim of each tile, in tiles.
    half, r = .478, .05
    qx, qy = np.abs(u) - half + r, np.abs(v) - half + r
    d = -(np.hypot(np.maximum(qx, 0), np.maximum(qy, 0))
          + np.minimum(np.maximum(qx, qy), 0) - r)
    c.shade(c.rng.uniform(.80, 1.16, count * count)[index])
    c.tint(.07, c.rng.random(count * count)[index])
    lean = c.rng.normal(0, .11, (2, count * count))[:, index]
    c.shade(1 + lean[0] * u * 2 + lean[1] * v * 2)  # No two sit quite flat.
    c.shade(.86 + .28 * c.noise(5, 90, 1.3))
    c.shade(1 - .28 * np.exp(-np.maximum(d, 0) / .022))
    c.shade(1 + .34 * np.exp(-((d - .055) / .016) ** 2)
            * (.35 + .65 * step(-.1, .1, v - u * .3)))
    c.shade(1 - .12 * step(.70, .78, c.noise(70, 400, .6)))
    gap = 1 - step(-.006, .006, d)
    c.mix(gap, linear(grout) * (.72 + .5 * c.noise(4, 300, .9)[..., None]))


def water(c):
    """Bright wavy lines, as light makes them on the floor of a pool."""
    total = 0
    for count, width in ((26, .030), (60, .016)):
        idx, edge = c.cells(count)
        edge = c.warp(edge, .035)
        total = total + np.exp(-edge / width) * (1.1 if count < 40 else .6)
    c.shade(.62 + .5 * c.noise(1, 6))
    c.px += np.array([.10, .30, .55])[None, None] * (
        step(.55, 1.5, total)[..., None] * .75)


def leaf(c, veins=7):
    """Base at the bottom, tip at the top, midrib in the middle."""
    u, v = np.abs(c.x - .5) * 2, 1 - c.y
    c.shade(.62 + .5 * v)
    c.shade(np.where(c.x < .5, .82, 1.12))  # Reads as a fold.
    t = (v * veins - u * 1.5) % 1
    line = np.exp(-(np.minimum(t, 1 - t) / .09) ** 2)
    c.shade(1 - .22 * step(.1, .5, t) * (1 - step(.5, .9, t)))
    c.px += c.base * (line * (1 - u * .6) * .45)[..., None]
    rib = np.exp(-(u / (.05 * (1.2 - v))) ** 2)
    c.mix(rib * .75, np.minimum(c.base * 2.4 + .03, 1))
    c.shade(.85 + .3 * c.noise(4, 60, 1.1))
    c.shade(1 - .25 * step(.8, 1, u))


def pad(c):
    """Lily pad: veins spread from the middle."""
    x, y = c.x - .5, c.y - .5
    r, a = np.hypot(x, y) * 2, np.arctan2(y, x) / (2 * np.pi)
    t = (a * 18) % 1
    c.px += c.base * (np.exp(-(np.minimum(t, 1 - t) * r / .035) ** 2)
                      * (1 - r * .7) * .8)[..., None]
    c.shade(.75 + .5 * c.noise(3, 60, 1.1))
    c.mix(step(.86, 1, r) * .5, "#a2553a")


def blade(c):
    c.shade(.35 + 1.1 * (1 - c.y))
    c.shade(.8 + .4 * c.noise(6, 60, .8, (.3, 8)))
    c.px += c.base * (.5 * np.exp(-((c.x - .5) / .07) ** 2))[..., None]


def petal(c):
    v = 1 - c.y
    c.mix((1 - step(0, .45, v)) * .8, np.minimum(c.base * (1, .35, .6), 1))
    c.mix(step(.5, 1, v) * .45, "#fff0f4")
    c.shade(.85 + .25 * c.noise(5, 50, .8, (.3, 6)))


RECIPES = {f.__name__: f for f in (
    glaze, creases, papillae, grass, thicket, flagstones, stone, rock, soil,
    terrazzo, brushed, bark, palm_bark, pale_bark, plaster, panels, ribs,
    blocks, tiles, water, leaf, pad, blade, petal)}


def paint(job):
    folder, name = job
    recipe, _, size, colour, options = SURFACES[name]
    c = Canvas(name, size, colour)
    RECIPES[recipe](c, **{k: v for k, v in options.items() if k != "fit"})
    c.px *= np.clip(c.base.mean() / max(c.px.mean(), 1e-6), .8, 1.35)
    px = srgb(c.px) * 255 + c.rng.random((size, size, 1))
    Image.fromarray(np.clip(px, 0, 255).astype(np.uint8)).save(
        folder / f"{name}.jpg", quality=90, subsampling=0)
    return name


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    with Pool(6) as pool:
        for done in pool.imap_unordered(
                paint, [(out, n) for n in sys.argv[2:] or SURFACES]):
            print("painted", done, flush=True)
