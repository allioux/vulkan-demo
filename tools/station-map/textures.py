"""Paint the textures of the space station. Needs NumPy, SciPy, Pillow.

    python3 tools/station-map/textures.py target/station-map/textures

The signs, sky, and planets come from `tools/reactor-map/textures.py`, whose
output folder is the second argument.
"""

import sys
from multiprocessing import Pool
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates

HERE = Path(__file__).parent
sys.path[:0] = [str(HERE), str(HERE.parent / "dream-garden-map")]
from surfaces import SURFACES  # noqa: E402

import importlib.util  # noqa: E402

_spec = importlib.util.spec_from_file_location(
    "garden_textures", HERE.parent / "dream-garden-map" / "textures.py")
garden = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(garden)
Canvas, linear, srgb, step = (garden.Canvas, garden.linear, garden.srgb,
                              garden.step)


def brush(c, count, strength, length, width, lean=0.0, spread=.25):
    """Broad overlapping strokes with soft ends, lighter and darker."""
    def draw(_):
        p, a = c.rng.random(2), lean + c.rng.normal(0, spread)
        size = length * c.rng.uniform(.5, 1.3)
        d = np.array([np.cos(a), np.sin(a)]) * size / 2
        n = np.array([-d[1], d[0]]) / size * width * c.rng.uniform(.6, 1.4)
        tone = c.rng.uniform(0, 1)
        bow = n * c.rng.uniform(-.8, .8)
        pts = [p - d * .96 - n, p - bow - n, p + d - n * .7,
               p + d * .95 + n, p - bow + n, p - d + n * .8]
        return pts, np.array([tone, tone, tone])
    rgb, cover = c.strokes(count, draw, 1)
    tone = gaussian_filter(np.where(cover > .5, rgb[..., 0], .5),
                           c.n / 420, mode="wrap")
    c.shade(1 + (tone - .5) * 2 * strength)
    return tone


def paint(c):
    """Hand-painted metal: no grain, only brushwork and drifting colour."""
    brush(c, 90, .10, .55, .050, np.pi / 2)
    brush(c, 70, .07, .30, .030, 0, .5)
    c.shade(.93 + .14 * c.noise(1, 4, 1.8))
    c.tint(.07, c.noise(1, 3, 1.8))
    worn = step(.70, .715, c.warp(c.noise(3, 14, 1.5), .02))
    c.shade(1 + .13 * worn)


def outline(c, d, width, dark=.62, light=.30):
    """A dark painted seam with a bold highlight beside it; `d` in images."""
    c.shade(1 + light * (step(width, width * 1.3, d)
                         * (1 - step(width * 2.3, width * 2.9, d))))
    c.shade(1 - dark * (1 - step(width * .7, width, d)))


def plating(c):
    """Floor plates, two metres across, with cut corners and bolts."""
    i, j = (c.x * 2).astype(int), (c.y * 2).astype(int)
    c.shade(np.array([1.07, .92, .95, 1.05])[i * 2 + j])
    paint(c)
    u, v = np.abs((c.x * 2) % 1 - .5), np.abs((c.y * 2) % 1 - .5)
    d = np.minimum(np.minimum(.5 - u, .5 - v), (.93 - u - v) * .7071) / 2
    outline(c, np.maximum(d, 0), .0042)
    r = np.hypot(u - .385, v - .385) / 2
    c.shade(1 - .5 * (step(.006, .0068, r) * (1 - step(.0095, .0105, r))))
    c.shade(1 + .25 * (1 - step(.0052, .006, r)))


def tread(c, count=8):
    """Raised lozenges in alternating directions, drawn boldly."""
    brush(c, 60, .10, .5, .05, .6)
    u, v = c.x * count, c.y * count
    i = (u.astype(int) + v.astype(int)) % 2
    u, v = u % 1 - .5, v % 1 - .5
    a = np.where(i == 0, 1, -1) * np.pi / 4
    p, q = u * np.cos(a) + v * np.sin(a), -u * np.sin(a) + v * np.cos(a)
    d = np.hypot(p / .44, q / .14)
    low = np.hypot(p / .46, (q + .045) / .16)
    c.shade(1 - .38 * (1 - step(.95, 1.08, low)))
    c.shade(1 + .75 * (1 - step(.94, 1.0, d)))
    c.shade(1 + .22 * (1 - step(.9, 1.0, d)) * step(.0, .03, q))


def grate(c, count=6):
    """Steel bars over darkness."""
    u, v = (c.x * count) % 1, (c.y * count / 2) % 1
    bar = np.maximum(1 - step(.20, .22, np.abs(u - .5)),
                     1 - step(.09, .10, np.abs(v - .5)))
    brush(c, 50, .12, .5, .05, np.pi / 2)
    c.shade(1 + .35 * (step(.30, .32, u) * (1 - step(.39, .41, u))))
    c.mix(1 - bar, "#0a0d11")


def studs(c, count=8):
    brush(c, 50, .12, .5, .06, .4)
    u, v = (c.x * count) % 1 - .5, (c.y * count) % 1 - .5
    c.shade(1 - .4 * (1 - step(.33, .36, np.hypot(u, v + .05))))
    c.shade(1 + .7 * (1 - step(.26, .29, np.hypot(u, v))))


def rings(c, count=8):
    t = (c.y * count) % 1
    c.shade(.45 + .75 * step(.1, .3, t) * (1 - .45 * step(.66, .74, t)))
    c.shade(1 + .5 * (step(.30, .34, t) * (1 - step(.46, .50, t))))


def hazard(c, count=3):
    t = ((c.x + c.y) * count) % 1
    c.mix(step(.24, .255, t) * (1 - step(.745, .76, t)), "#25252b")
    brush(c, 80, .14, .4, .04, np.pi / 4)
    c.mix(.55 * step(.70, .72, c.warp(c.noise(3, 16, 1.4), .02)), "#8d8778")


def fins(c, count=10):
    t = (c.x * count) % 1
    c.shade(.28 + .85 * step(.30, .36, t) * (1 - step(.90, .96, t)))
    c.shade(1 + .45 * (step(.36, .40, t) * (1 - step(.50, .54, t))))
    brush(c, 50, .09, .5, .05, np.pi / 2)


def louvre(c, count=6):
    t = (c.y * count) % 1
    c.shade(.22 + .8 * step(.22, .30, t))
    c.shade(1 + .40 * step(.80, .84, t))
    brush(c, 50, .09, .5, .04, 0)


def corrugated(c, count=8):
    paint(c)
    t = (c.x * count) % 1
    c.shade(1 - .34 * (1 - step(.34, .38, np.abs(t - .5) * 1.0 + .0)))
    c.shade(1 + .32 * (step(.875, .89, t) * (1 - step(.955, .97, t))))
    c.shade(1 - .28 * (step(.15, .165, t) * (1 - step(.21, .225, t))))


RECIPES = {f.__name__: f for f in (
    paint, plating, tread, grate, studs, rings, hazard, fins, louvre,
    corrugated)}


def make(job):
    folder, name = job
    if name in PLANETS:
        planet(folder / f"{name}.jpg", *PLANETS[name])
        return name
    recipe, _, size, colour, _ = SURFACES[name]
    c = Canvas(name, size, colour)
    RECIPES[recipe](c)
    c.px *= np.clip(c.base.mean() / max(c.px.mean(), 1e-6), .8, 1.35)
    save(folder / f"{name}.jpg", c.px, c.rng)
    return name


def save(path, px, rng):
    px = srgb(px) * 255 + rng.random((*px.shape[:2], 1))
    Image.fromarray(np.clip(px, 0, 255).astype(np.uint8)).save(
        path, quality=90, subsampling=0)


def lights(folder):
    """Pictures of the surfaces that shine; 0..1 across each of them."""
    def ramp(v, dark, mid, light):
        v = np.clip(v, 0, 1)[..., None]
        a, b, d = linear(dark), linear(mid), linear(light)
        return np.where(v < .5, a + (b - a) * v * 2, b + (d - b) * (v * 2 - 1))

    c = Canvas("core", 1024, "#ffffff")  # Plasma, streaming upwards.
    flow = c.warp(c.noise(3, 60, 1.2, (2.2, .45)), .03)
    save(folder / "core.jpg", ramp(.30 + .9 * (flow - .25), "#0a6f9c",
                                   "#5fd6f2", "#f2feff"), c.rng)
    c = Canvas("tank", 1024, "#ffffff")  # Rising bubbles.
    v = .26 + .45 * c.noise(2, 20, 1.5)
    for x, y, r in zip(*c.rng.random((2, 130)), c.rng.uniform(.006, .03, 130)):
        d = np.hypot((c.x - x + .5) % 1 - .5, (c.y - y + .5) % 1 - .5) / r
        v = v + .22 * (1 - step(.92, 1, d)) + .3 * (
            step(.74, .8, d) * (1 - step(.94, 1, d)))
    save(folder / "tank.jpg", ramp(v, "#0b4a25", "#39c56b", "#d6ffd8"), c.rng)
    c = Canvas("coolant", 1024, "#ffffff")
    _, edge = c.cells(90)
    v = .30 + .5 * np.exp(-c.warp(edge, .05) / .012) + .5 * (
        c.noise(2, 12) - .5)
    save(folder / "coolant.jpg", ramp(v, "#08401f", "#2fb55f", "#d0ffcf"),
         c.rng)
    c = Canvas("holo", 1024, "#ffffff")  # Coastlines under a grid.
    land = c.noise(2, 60, 1.7)
    v = .16 + .30 * step(.50, .52, land) + .6 * np.exp(
        -((land - .51) / .006) ** 2)
    for axis, count in ((c.x, 24), (c.y, 12)):
        t = (axis * count) % 1
        v += .35 * np.exp(-(np.minimum(t, 1 - t) / .02) ** 2)
    save(folder / "holo.jpg", ramp(v, "#04203a", "#2f9bd0", "#e0fbff"), c.rng)


class Ball:
    """Smooth random values on a sphere, without a seam or pinched poles."""

    def __init__(self, width, seed):
        self.rng = np.random.default_rng(seed)
        lon = np.linspace(0, 2 * np.pi, width, endpoint=False)
        lat = np.linspace(np.pi / 2, -np.pi / 2, width // 2)[:, None]
        self.p = np.stack([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon),
                           np.broadcast_to(np.sin(lat), (width // 2, width))])

    def noise(self, size, octaves, squash=1.0, offset=0.0, decay=.5):
        out, total = 0, 0
        for o in range(octaves):
            grid = self.rng.random((32, 32, 32))
            at = (self.p * np.array([1, 1, squash])[:, None, None] + offset
                  ) * size * 2 ** o + self.rng.uniform(0, 32, (3, 1, 1))
            out = out + decay ** o * map_coordinates(grid, at, order=3,
                                                     mode="grid-wrap")
            total += decay ** o
        out = out / total
        lo, hi = np.percentile(out, (1, 99))
        return np.clip((out - lo) / (hi - lo), 0, 1)


def planet(path, colors, sun, clouds, seed, width=3072):
    """Land, seas, and clouds in flat painted tones, with a night side."""
    b = Ball(width, seed)
    drift = .30 * (np.stack([b.noise(3, 3) for _ in range(3)]) - .5)
    h = b.noise(1.6, 7, 1.3, drift)
    tones = [linear(c) for c in colors]
    px = np.broadcast_to(tones[0], (*h.shape, 3)).copy()
    for edge, tone in zip((.40, .52, .72), tones[1:]):
        px += (tone - px) * step(edge - .008, edge + .008, h)[..., None]
    px *= (.84 + .32 * b.noise(5, 5))[..., None]
    if clouds:
        c = b.noise(1.5, 7, 3.2, drift * 1.5, .55)
        for edge, tone in ((.58, .35), (.66, .35), (.77, .4)):
            m = tone * step(edge - .02, edge + .02, c)
            px += (linear("#efe6dc") - px) * m[..., None]
    sun = np.array(sun) / np.linalg.norm(sun)
    light = np.einsum("i,ijk", sun, b.p)
    day = step(-.10, .30, light) * (.35 + .65 * np.clip(light, 0, 1))
    px = px * (.012 + 1.0 * day[..., None])
    px += linear("#ff8a50") * (.10 * np.exp(-((light - .03) / .09) ** 2)
                              )[..., None]
    save(path, px, b.rng)


PLANETS = {
    "planet": (("#24506e", "#3b7f93", "#b5673c", "#e0a468"),
               (-.80, -.52, .30), .55, 11),
    "moon": (("#4b4453", "#6f6470", "#8e7f80", "#b9a79c"),
             (-.70, -.62, .36), 0, 23),
}


def main():
    folder, old = Path(sys.argv[1]), Path(sys.argv[2])
    folder.mkdir(parents=True, exist_ok=True)
    sheet = Image.open(old / "decals.png").convert("RGB")
    for name in ("sign", "screen"):
        sheet.save(folder / f"{name}.jpg", quality=93, subsampling=0)
    (folder / "sky.jpg").write_bytes((old / "sky.jpg").read_bytes())
    lights(folder)
    names = [*PLANETS] + [n for n, s in SURFACES.items() if s[0] != "picture"]
    with Pool(6) as pool:
        for done in pool.imap_unordered(make, [(folder, n) for n in names]):
            print("painted", done, flush=True)


if __name__ == "__main__":
    main()
