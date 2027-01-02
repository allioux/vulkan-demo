"""Building blocks of the station: bevelled shapes, walls, and props.

Bevels use the pale "edge" paint, which outlines every shape like a brush
would. In local frames, X runs along a wall and Y points into the room.
"""

import math
import sys
from pathlib import Path

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).parent.parent / "reactor-map"))
from cells import CELLS  # noqa: E402
from shapes import Shapes  # noqa: E402
from surfaces import GLOWS  # noqa: E402

X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))
WHITE, CYAN = (.80, .90, 1.0), (.10, .70, 1.0)
AMBER, RED = (1.0, .58, .26), (1.0, .17, .09)
GREEN, BLUE = (.25, 1.0, .32), (.28, .45, 1.0)
# Main lamps are nearly white, so that the paint keeps its own colour.
WARM, MINT, SKY = (1.0, .80, .58), (.78, 1.0, .82), (.62, .76, 1.0)
GLOW = {WARM: "glow_warm", MINT: "glow_mint", SKY: "glow_sky",
        WHITE: "glow_white", CYAN: "glow_cyan", AMBER: "glow_amber",
        RED: "glow_red", GREEN: "glow_green", BLUE: "glow_blue"}


def cell(name):
    x, y, w, h = CELLS[name]
    return ((x + 1) / 1024, 1 - (y + h - 1) / 1024, (x + w - 1) / 1024,
            1 - (y + 1) / 1024)


def rect(x0, x1, y0, y1, cut=0.0):
    """Rectangle with cut corners; `cut` may list bl, br, tr, tl."""
    a, b, c, d = cut if isinstance(cut, tuple) else (cut,) * 4
    pts = [(x0, y0 + a), (x0 + a, y0), (x1 - b, y0), (x1, y0 + b),
           (x1, y1 - c), (x1 - c, y1), (x0 + d, y1), (x0, y1 - d)]
    return [p for i, p in enumerate(pts) if math.dist(p, pts[i - 1]) > 1e-4]


def inset(pts, b):
    """Moves every side of a counter-clockwise polygon inwards by `b`."""
    out = []
    for i, p in enumerate(pts):
        a, c = pts[i - 1], pts[(i + 1) % len(pts)]
        n = []
        for s, e in ((a, p), (p, c)):
            size = math.dist(s, e)
            n.append(((s[1] - e[1]) / size, (e[0] - s[0]) / size))
        f = b / max(1 + n[0][0] * n[1][0] + n[0][1] * n[1][1], .3)
        out.append((p[0] + (n[0][0] + n[1][0]) * f,
                    p[1] + (n[0][1] + n[1][1]) * f))
    return out


class Station(Shapes):
    def paint(self, name):
        self.theme = {s: f"{s}@{name}"
                      for s in ("wall", "wall2", "trim", "edge")}

    def _add(self, co, uv, polys, mat, dens, smooth=False, src=None):
        if smooth and mat in GLOWS:  # Spread the picture over the surface.
            src = src or uv
            w, h = (max(max(p[i] for p in src), 1e-6) for i in (0, 1))
            src = [(u / w, v / h) for u, v in src]
        super()._add(co, uv, polys, mat, dens, smooth, src)

    # -- bevelled shapes ---------------------------------------------------
    def extrude(self, pts, o, u, v, h, mat, side=None, edge="edge", bevel=.03,
                back=False, dens=1.0):
        """Raises a polygon in the plane (u, v) by `h` along u x v."""
        if sum(a[0] * b[1] - b[0] * a[1]
               for a, b in zip(pts, pts[1:] + pts[:1])) < 0:
            pts = pts[::-1]
        o, u, v = Vector(o), Vector(u), Vector(v)
        w = u.cross(v)

        def at(p, t):
            return o + u * p[0] + v * p[1] + w * t
        inner = inset(pts, bevel)
        low = bevel if back else 0
        for i in range(len(pts)):
            a, b, c, d = (pts[i - 1], pts[i], inner[i], inner[i - 1])
            self.quad(at(a, low), at(b, low), at(b, h - bevel),
                      at(a, h - bevel), side or mat, dens)
            self.quad(at(a, h - bevel), at(b, h - bevel), at(c, h), at(d, h),
                      edge, dens * .6)
            if back:
                self.quad(at(b, low), at(a, low), at(d, 0), at(c, 0), edge,
                          dens * .6)
        self.poly([at(p, h) for p in inner], mat, dens)
        if back:
            self.poly([at(p, 0) for p in inner[::-1]], side or mat, dens)

    def relief(self, pts, y, depth, mat, **kw):
        """Plate on a wall; points are (along, height)."""
        self.extrude([(-a, b) for a, b in pts], (0, y, 0), -X, Z, depth, mat,
                     **kw)

    def rib(self, pts, x0, x1, mat, **kw):
        """Polygon in (Y, Z), given thickness along X."""
        self.extrude(pts, (x0, 0, 0), Y, Z, x1 - x0, mat, back=True, **kw)

    def block(self, x0, x1, y0, y1, z0, z1, mat, cut=0.0, back=False, **kw):
        self.extrude(rect(x0, x1, y0, y1, cut), (0, 0, z0), X, Y, z1 - z0,
                     mat, back=back, **kw)

    def hang(self, x0, x1, y0, y1, z0, z1, mat, cut=0.0, **kw):
        """Block below a ceiling at `z1`."""
        self.extrude([(x, -y) for x, y in rect(x0, x1, y0, y1, cut)],
                     (0, 0, z1), X, -Y, z1 - z0, mat, **kw)

    def blocker(self, a, b, h=1.1):
        a, b = Vector(a), Vector(b)
        with self.unseen():
            self.quad(a, b, b + Z * h, a + Z * h, "dark")
            self.quad(b, a, a + Z * h, b + Z * h, "dark")

    # -- small parts -------------------------------------------------------
    def picture(self, x, y, z, w, h, name, mat="sign"):
        self.quad((x + w, y, z), (x, y, z), (x, y, z + h), (x + w, y, z + h),
                  mat, 2, cell(name))

    def sign(self, x, y, z, w, h, name):
        """Board centred on `x`, standing off a wall."""
        self.relief(rect(x - w / 2 - .12, x + w / 2 + .12, z - .12,
                         z + h + .12, .12), y, .12, "dark", bevel=.025)
        self.picture(x - w / 2, y + .125, z, w, h, name)

    def strip(self, x0, x1, z0, z1, y, color, lit=True):
        """Lamp behind a bevelled housing on a wall."""
        m = .07
        self.relief(rect(x0 - m, x1 + m, z0 - m, z1 + m, .05), y, .07, "dark",
                    bevel=.02)
        self.box(x0, x1, y + .07, y + .09, z0, z1,
                 GLOW[color] if lit else "steel", "f", dens=.4)

    def rail(self, a, b, step=1.9):
        """Red guardrail; its ends may differ in height."""
        a, b = Vector(a), Vector(b)
        self.blocker(a, b)
        n = max(1, round((b - a).length / step))
        with self.hollow():
            self.sweep([a + Z * 1.06, b + Z * 1.06], .055, "rail", 10, .8,
                       caps=True)
            for h in (.42, .74):
                self.sweep([a + Z * h, b + Z * h], .02, "steel", 6, .5)
            self.beam(a + Z * .1, b + Z * .1, .03, .17, "dark")
            for i in range(n + 1):
                p = a.lerp(b, i / n)
                self.beam(p, p + Z * 1.03, .05, .09, "dark", dens=.8)
                self.beam(p, p + Z * .12, .13, .17, "steel", dens=.6)

    def stairs(self, width, n, rise=.2, run=.32, rails=(True, True),
               solid=True):
        """Climbs along +Y from the origin; X is centred on the flight."""
        w, top, end = width / 2, n * rise, n * run
        for i in range(n):
            y, z = i * run, i * rise
            self.quad((-w, y, z), (w, y, z), (w, y, z + rise - .05),
                      (-w, y, z + rise - .05), "dark")
            self.quad((-w, y, z + rise - .05), (w, y, z + rise - .05),
                      (w, y + .05, z + rise), (-w, y + .05, z + rise), "edge",
                      .6)
            self.quad((-w, y + .05, z + rise), (w, y + .05, z + rise),
                      (w, y + run, z + rise), (-w, y + run, z + rise), "tread")
        for s in (-1, 1):
            x0, x1 = sorted((s * w, s * (w + .28)))
            low = 0 if solid else top - .55
            prof = [(-.3, 0), (end, low), (end, top + .14), (0, .36),
                    (-.3, .36)]
            if not solid:
                prof.insert(1, (.45, 0))
            self.rib(prof, x0, x1, "trim", bevel=.04)
            with self.hollow():
                for i in range(1, n, 4):  # Markers along the stringer.
                    y, z = (i + .5) * run, (i + .5) * rise + .22
                    a = s * (w - .01)
                    c = [(a, y + .11, z), (a, y - .11, z), (a, y - .11, z + .06),
                         (a, y + .11, z + .06)]
                    self.quad(*(c if s > 0 else (c[1], c[0], c[3], c[2])),
                              "glow_amber", .5)
            if rails[s > 0]:
                self.rail((s * (w + .14), 0, .34),
                          (s * (w + .14), end, top + .12))
        if solid:  # Closed at the back, below the landing.
            self.quad((w, end, 0), (-w, end, 0), (-w, end, top - .05),
                      (w, end, top - .05), "wall2")
            self.extrude(rect(-w + .2, w - .2, .3, top - .8, .3), (0, end, 0),
                         -X, Z, .12, "wall")
        else:
            self.quad((-w, end, top - .5), (w, end, top - .5), (w, .4, 0),
                      (-w, .4, 0), "wall2", .5)

    def slab(self, x0, x1, y0, y1, z, lit=None, top="tread", t=.45):
        """Raised deck with beams, and lamps for the floor below."""
        self.extrude(rect(x0, x1, y0, y1), (0, 0, z - t), X, Y, t, top,
                     side="trim", bevel=.05)
        self.quad((x0, y1, z - t), (x1, y1, z - t), (x1, y0, z - t),
                  (x0, y0, z - t), "wall2", .5)
        along = x1 - x0 > y1 - y0
        size = max(x1 - x0, y1 - y0)
        n = max(int(size // 2.9), 1)
        for i in range(1, n):
            c = (x0 if along else y0) + size * i / n
            if along:
                self.hang(c - .13, c + .13, y0 + .08, y1 - .08, z - t - .26,
                          z - t, "dark", dens=.6)
            else:
                self.hang(x0 + .08, x1 - .08, c - .13, c + .13, z - t - .26,
                          z - t, "dark", dens=.6)
        if not lit:
            return
        for i in range(0, n, 2):
            c = (x0 if along else y0) + size * (i + .5) / n
            x, y = (c, (y0 + y1) / 2) if along else ((x0 + x1) / 2, c)
            a, b = (.75, .16) if along else (.16, .75)
            self.hang(x - a - .1, x + a + .1, y - b - .1, y + b + .1,
                      z - t - .1, z - t, "dark", .08, dens=.5)
            on = i % 4 == 0
            self.box(x - a, x + a, y - b, y + b, z - t - .12, z - t - .1,
                     GLOW[lit] if on else "steel", "u", dens=.4)
            if on:
                self.lamp((x, y, z - t - .2), .5, 42, lit, spread=130)

    def post(self, x, y, z0, z1, s=.34):
        """Square column with a striped foot."""
        self.extrude(rect(x - s, x + s, y - s, y + s, .12), (0, 0, z0), X, Y,
                     z1 - z0, "wall2")
        self.block(x - s - .12, x + s + .12, y - s - .12, y + s + .12, z0,
                   z0 + .55, "trim", .16, side="hazard")
        self.hang(x - s - .15, x + s + .15, y - s - .15, y + s + .15, z1 - .3,
                  z1, "trim", .16)

    def pipe(self, pts, r, mat="pipe", bend=.5, clamps=0.0, n=14):
        """Pipe with collars at regular distances."""
        self.sweep(pts, r, mat, n, .8, bend=bend, caps=True)
        if clamps:
            for a, b in zip(pts, pts[1:]):
                a, b = Vector(a), Vector(b)
                size = (b - a).length
                d = (b - a) / max(size, 1e-6)
                s = clamps / 2
                while s < size - bend:
                    if s > bend:
                        p = a + d * s
                        self.sweep([p - d * .07, p + d * .07], r * 1.22,
                                   "edge", n, .6, caps=True)
                    s += clamps

    # -- walls -------------------------------------------------------------
    def doorway(self, u0, u1, z0, z1, color, label=None):
        """Heavy frame with cut corners around an opening."""
        ring = [(u0 - .75, z0), (u0 - .75, z1 + .15), (u0 - .1, z1 + .8),
                (u1 + .1, z1 + .8), (u1 + .75, z1 + .15), (u1 + .75, z0),
                (u1 - .14, z0), (u1 - .14, z1 - .9), (u1 - .9, z1 - .14),
                (u0 + .9, z1 - .14), (u0 + .14, z1 - .9), (u0 + .14, z0)]
        self.relief(ring, -.1, .68, "trim", bevel=.08)
        for s, a in ((-1, u0), (1, u1)):
            c = a + s * .3
            self.relief(rect(c - .26, c + .26, z0 + .12, z0 + 1.05, .1), .58,
                        .05, "hazard", bevel=.02)
            self.strip(c - .07, c + .07, z0 + 1.3, z1 - .25, .58, color)
        c = (u0 + u1) / 2
        self.relief(rect(c - .8, c + .8, z1 + .12, z1 + .56, .14), .58, .08,
                    "wall2", bevel=.03)
        if label:
            self.sign(c, .05, z1 + 1.1, 2.6, .65, label)
            self.lamp((c, 1.5, z1 + 2.2), .4, 22, WHITE, (0, -1, -.6), spread=90)

    def wall(self, x, y, z, deg, length, h, holes, color, bays=0, plain=False):
        """Wall with openings (u0, u1, z0, z1, label), heights absolute."""
        with self.at(x, y, 0, deg):
            self.plane_holes(
                (length, 0, z), (-1, 0, 0), (0, 0, 1), length, h,
                [(length - a[1], length - a[0], a[2] - z, a[3] - z)
                 for a in holes], "wall2", .7)
            for a in holes:
                if a[4] is not None:
                    self.doorway(*a[:4], color, a[4])
            if plain:
                return
            n = bays or max(1, round(length / 5.75))
            w = length / n
            storeys = max(1, round(h / 4.9))
            sh = h / storeys
            for t in range(storeys):
                with self.density((1, .85, .7, .6)[min(t, 3)]):
                    for i in range(n):
                        self.bay(i, t, i * w + .36, (i + 1) * w - .36,
                                 z + t * sh, sh, holes, color)
            for i in range(n + 1):
                self.buttress(i, min(max(i * w, .36), length - .36), z, h,
                              holes, color)

    def buttress(self, i, u, z, h, holes, color):
        low = z
        for a in sorted(holes, key=lambda a: a[2]) + [None]:
            if a and not a[0] - 1.1 < u < a[1] + 1.1:
                continue
            high = a[2] - .1 if a else z + h
            if high - low > 1.5:
                foot, head = low == z, a is None
                prof = [(0, low), (.82 if foot else .5, low),
                        (.82 if foot else .5, low + .8), (.5, low + 1.25)]
                prof += ([(.5, high - 2.2), (.95, high - 1.1), (.95, high)]
                         if head else [(.5, high)])
                self.rib([*prof, (0, high)], u - .34, u + .34, "trim",
                         bevel=.06)
                self.relief(rect(u - .17, u + .17, low + 1.6,
                                 high - (2.5 if head else .4), .08), .5, .05,
                            "wall2", bevel=.02)
                if i % 2 and high - low > 6:
                    self.strip(u - .05, u + .05, low + 2.4, low + 4.2, .55,
                               color)
            if a:
                low = max(low, a[3] + 2)

    def bay(self, i, t, u0, u1, z, h, holes, color):
        """One wall module between two buttresses, one storey high."""
        def free(z0, z1):
            out, u = [], u0
            for a in sorted(holes):
                if z0 < a[3] + (2 if a[4] else 1) and z1 > a[2] - .1:
                    if a[0] - .8 > u:
                        out.append((u, min(a[0] - .8, u1)))
                    u = max(u, a[1] + .8)
            out.append((u, u1))
            return [(a, b) for a, b in out if b - a > .7]

        seed = (i * 7 + t * 3) % 6
        if t:  # Calm, tall plates above the walkways.
            for a, b in free(z + .35, z + h - .85):
                self.relief(rect(a + .05, b - .05, z + .35, z + h - .85,
                                 .45 if b - a > 2 else .2), 0, .22, "wall",
                            bevel=.05)
                if seed in (1, 4) and b - a > 3:
                    c = (a + b) / 2
                    self.strip(c - .8, c + .8, z + .95, z + 1.1, .22, color,
                               lit=seed == 4 and i % 3 == 0)
            self.cornice(free(z + h - .7, z + h), z + h)
            return
        for a, b in free(z, z + .55):
            if t == 0:
                self.prism([(0, z), (.4, z), (.4, z + .14), (.2, z + .5),
                            (0, z + .5)], a, b, "trim", mats={2: "edge"})
        for a, b in free(z + .6, z + 1.8):
            self.relief(rect(a + .05, b - .05, z + .62, z + 1.75,
                             (0, 0, .22, .22)), 0, .17, "wall")
        for a, b in free(z + 1.8, z + 2.3):  # Services behind the plates.
            with self.hollow():
                for q, r, m in ((1.9, .05, "hose"), (2.03, .065, "copper"),
                                (2.16, .04, "hose")):
                    self.sweep([(a, .1, z + q), (b, .1, z + q)], r, m, 8, .7)
            if seed in (1, 4) and b - a > 2.4:
                c = (a + b) / 2
                self.relief(rect(c - 1.0, c + 1.0, z + 1.83, z + 2.24, .1), 0,
                            .2, "dark")
                self.box(c - .82, c + .82, .2, .22, z + 1.96, z + 2.11,
                         GLOW[color] if seed == 4 else "steel", "f", dens=.4)
        top = z + h - .75
        for a, b in free(z + 2.3, top):
            if b - a > 4 and seed % 2 == 0:
                c = a + (b - a) * (.62 if seed == 2 else .38)
                parts = ((a, c - .04), (c + .04, b))
            else:
                parts = ((a, b),)
            for p, q in parts:
                self.relief(rect(p + .05, q - .05, z + 2.32, top,
                                 (.25, .25, .5, .5) if q - p > 2 else .25), 0,
                            .26, "wall", bevel=.045)
                if q - p < 2.4 and q - p > 1.3:
                    self.relief(rect(p + .32, q - .32, z + 2.7, top - .6, .14),
                                .26, .07, "louvre", bevel=.03)
                elif seed == 3 and q - p > 3.4:
                    c = (p + q) / 2
                    self.relief(rect(c - 1.1, c + 1.1, z + 2.75, top - .5, .3),
                                .26, .09, "wall2", bevel=.04)
        self.cornice(free(z + h - .7, z + h), z + h)

    def cornice(self, spans, z):
        for a, b in spans:
            self.prism([(0, z - .66), (.34, z - .5), (.42, z - .42),
                        (.42, z - .12), (0, z - .12)], a, b, "trim",
                       mats={1: "edge"})

    def room(self, x0, x1, y0, y1, z0, z1, color, s=(), e=(), n=(), w=(),
             floor="floor", pits=(), plain="", bays=(0, 0)):
        """Axis-aligned shell. Openings use world coordinates on each wall."""
        lx, ly, h = x1 - x0, y1 - y0, z1 - z0
        self.plane_holes((x0, y0, z0), (1, 0, 0), (0, 1, 0), lx, ly,
                         [(a - x0, b - x0, c - y0, d - y0)
                          for a, b, c, d in pits], floor)
        self.quad((x0, y1, z1), (x1, y1, z1), (x1, y0, z1), (x0, y0, z1),
                  "wall2", .5)
        for name, at, size, turn, side, count in (
                ("s", (x0, y0), lx, 0, [(a - x0, b - x0, *r)
                                        for a, b, *r in s], bays[0]),
                ("e", (x1, y0), ly, 90, [(a - y0, b - y0, *r)
                                         for a, b, *r in e], bays[1]),
                ("n", (x1, y1), lx, 180, [(x1 - b, x1 - a, *r)
                                          for a, b, *r in n], bays[0]),
                ("w", (x0, y1), ly, 270, [(y1 - b, y1 - a, *r)
                                          for a, b, *r in w], bays[1])):
            self.wall(*at, z0, turn, size, h, side, color, count,
                      name in plain)

    def fill(self, x0, x1, y0, y1, low, high, power, color=WHITE):
        """Faint light from everywhere, so that no corner turns black."""
        c = ((x0 + x1) / 2, (y0 + y1) / 2)
        for dy in (-.25, .25):
            y = c[1] + dy * (y1 - y0)
            size = min(x1 - x0, y1 - y0) * .5
            self.lamp((c[0], y, high), size, power, color)
            self.lamp((c[0], y, (low + high) / 2), size, power * .5, color,
                      (0, 0, 1))

    def vault(self, x0, x1, y0, y1, z, n, color, lamps=(), power=0, drop=3.0,
              open_at=None):
        """Arches over a hall along X, with plates and ducts between them."""
        w, c = (y1 - y0) / n, (x0 + x1) / 2
        for i in range(n + 1):
            y = min(max(y0 + i * w, y0 + .36), y1 - .36)
            arch = [(x0, z - drop - .5), (x0 + .95, z - drop - .5),
                    (x0 + .95, z - drop), (x0 + drop + .4, z - .95),
                    (x1 - drop - .4, z - .95), (x1 - .95, z - drop),
                    (x1 - .95, z - drop - .5), (x1, z - drop - .5), (x1, z),
                    (x0, z)]
            self.extrude(arch, (0, y + .36, 0), X, Z, .72, "trim", bevel=.07,
                         back=True, dens=.8)
        with self.density(.6):
            for i in range(n):
                a, b = y0 + i * w + .36, y0 + (i + 1) * w - .36
                for s in (-1, 1):  # Sloping plates above the walls.
                    x, f = (x0, 1) if s < 0 else (x1, -1)
                    p, q = Vector((x, 0, z - drop)), Vector((x - s * drop, 0, z))
                    size = (q - p).length
                    u, v = Y * f, (q - p) / size
                    e, g = sorted((a * f, b * f))
                    self.quad(p + u * e, p + u * g, q + u * g, q + u * e,
                              "wall2")
                    self.extrude(rect(e + .1, g - .1, .5, size - .35), p, u,
                                 v, .14, "wall", bevel=.05)
                m = (a + b) / 2
                for p, q in ((x0 + drop + .3, c - 2.4), (c + 2.4, x1 - drop - .3)):
                    if open_at and abs(m - open_at) < w:
                        continue
                    self.hang(p, q, a + .25, b - .25, z - .22, z, "wall2", .5,
                              bevel=.05)
                for j, x in enumerate(lamps):
                    self.pendant(x, m, z, color, power,
                                 (i * 3 + j * 5) % 8 in (1, 6))
        for x in (c - 1.5, c + 1.5):
            if open_at is None:
                self.pipe([(x, y0, z - .62), (x, y1, z - .62)], .48, "steel",
                          0, 2.9, 18)

    def pendant(self, x, y, z, color, power, lit):
        """Hooded lamp hanging from a ceiling."""
        for d in (-1, 1):
            self.beam((x + d, y, z), (x + d, y, z - 1.05), .06, .06, "dark")
        self.hang(x - 1.4, x + 1.4, y - .5, y + .5, z - 1.4, z - 1.05, "trim",
                  .25, bevel=.05)
        for d in (-.22, .22):
            self.box(x - 1.1, x + 1.1, y + d - .13, y + d + .13, z - 1.43,
                     z - 1.4, GLOW[color] if lit else "steel", "u", dens=.5)
        if lit and power:
            self.lamp((x, y, z - 1.6), .9, power, color, spread=58)

    def corridor(self, x, y, z, deg, length, color, w=4.0, h=3.6,
                 windows=False, area="link", lit=5):
        """Passage along local +X with leaning walls and a ring every bay."""
        old = self.theme
        self.paint(area)
        with self.at(x, y, z, deg):
            c, sh = w / 2, 2.75 if windows else 2.1
            half = c - .55
            n = max(2, round(length / 2.9))
            s = length / n
            for a, b, m in ((-half, -.5, "floor"), (-.5, .5, "grate"),
                            (.5, half, "floor")):
                self.quad((0, a, 0), (length, a, 0), (length, b, 0), (0, b, 0), m)
            self.quad((0, c - .7, h), (length, c - .7, h), (length, .7 - c, h),
                      (0, .7 - c, h), "wall2", .7)
            path = [(half, 0), (c, .6), (c, sh), (c - .7, h)]
            for sd in (-1, 1):
                def seen(i):
                    return windows and sd > 0 and i % 4 in (1, 2)
                for j, (p, q) in enumerate(zip(path, path[1:])):
                    o = Vector((0, sd * p[0], p[1]))
                    v = Vector((0, sd * (q[0] - p[0]), q[1] - p[1]))
                    size = v.length
                    v /= size
                    u = X * sd
                    for i in range(n):
                        x0, x1 = i * s, (i + 1) * s
                        a, b = sorted((sd * x0, sd * x1))
                        if j == 1 and seen(i):
                            self.window(x0, x1, c, .6, sh)
                            continue
                        self.quad(o + u * a, o + u * b, o + u * b + v * size,
                                  o + u * a + v * size, "wall2")
                        a, b = a + .26, b - .26
                        if j == 1:
                            self.extrude(rect(a, b, .04, .40), o, u, v, .09,
                                         "wall")
                            self.extrude(rect(a, b, .46, .60), o, u, v, .12,
                                         "rail", edge="rail", bevel=.02)
                            self.extrude(rect(a, b, .66, size - .04,
                                              (0, 0, .2, .2)), o, u, v, .09,
                                         "wall")
                        else:
                            self.extrude(rect(a, b, .07, size - .07), o, u, v,
                                         .07, "wall" if j else "trim")
                ring = [(half, 0), (c, .6), (c, sh), (c - .7, h), (0, h),
                        (0, h - .26), (c - .8, h - .26), (c - .26, sh - .1),
                        (c - .26, .72), (half - .24, .14), (half - .24, 0)]
                for i in range(n + 1):
                    t = min(max(i * s, .24), length - .24)
                    self.rib([(sd * a, b) for a, b in ring], t - .22, t + .22,
                             "trim", bevel=.045)
            for t, f in ((0, -1), (length, 1)):
                for sd in (-1, 1):  # Corners between ring and doorway.
                    for pts in ([(half, 0), (c, 0), (c, .6)],
                                [(c, sh), (c, h), (c - .7, h)]):
                        pts = [(t, sd * a, b) for a, b in pts]
                        self.poly(pts if f * sd > 0 else pts[::-1], "trim")
            with self.hollow():
                for a, r, m in ((-.98, .1, "pipe"), (-.74, .06, "copper"),
                                (.9, .13, "steel")):
                    self.sweep([(0, a * c / 2, h - .17),
                                (length, a * c / 2, h - .17)], r, m, 10, .8)
            for i in range(n):
                m = (i + .5) * s
                on = i % lit == 1
                self.hang(m - .95, m + .95, -.3, .3, h - .16, h, "dark", .12)
                self.box(m - .78, m + .78, -.15, .15, h - .18, h - .16,
                         GLOW[color] if on else "steel", "u", dens=.5)
                if on:
                    self.lamp((m, 0, h - .25), .5, 46, color, spread=100)
                elif i % 2:  # Marker lights keep the floor readable.
                    for sd in (-1, 1)[i // 2 % 2:][:1]:
                        self.box(m - .3, m + .3, sd * half - .05,
                                 sd * half + .05, .0, .05, "glow_amber",
                                 "d", dens=.5)
        self.theme = old

    def window(self, x0, x1, y, z0, z1):
        """Opening to space on the +Y side of a passage."""
        a, b, lo, hi = x0 + .22, x1 - .22, z0 + .3, z1 - .1
        o, u, v = (0, y + .6, 0), X, Z
        # The frame is two halves, because it has a hole.
        m = (x0 + x1) / 2
        for f in (-1, 1):
            e, i = (x0, a + .06) if f < 0 else (x1, b - .06)
            half = [(m, z0), (e, z0), (e, z1), (m, z1), (m, hi),
                    (i - f * .3, hi), (i, hi - .3), (i, lo + .3),
                    (i - f * .3, lo), (m, lo)]
            self.extrude(half, o, u, v, .72, "trim", bevel=.05)
        self.beam((m, y + .3, lo), (m, y + .3, hi), .12, .12, "dark")
        self.blocker((b, y + .2, lo), (a, y + .2, lo), hi - lo)

    # -- props -------------------------------------------------------------
    def case(self, s=1.2, mat="case"):
        """Moulded cargo case with straps."""
        h = s / 2
        self.block(-h, h, -h * .8, h * .8, .08, s * .62, mat, .12, back=True,
                   bevel=.05)
        self.block(-h, h, -h * .8, h * .8, s * .64, s * .86, mat, .12,
                   back=True, bevel=.06)
        for a in (-.55 * h, .55 * h):
            self.block(a - .07, a + .07, -h * .8 - .03, h * .8 + .03, .03,
                       s * .86 + .03, "dark", bevel=.02)
        self.block(-.16, .16, h * .8, h * .8 + .05, s * .5, s * .74, "steel",
                   bevel=.015)
        self.picture(-.2, h * .8 + .012, .16, .4, .34 * s, "arrow")

    def container(self, mat, name):
        """6.0 x 2.5 x 2.6 m shipping container along X."""
        self.box(-2.86, 2.86, -1.14, 1.14, .1, 2.5, mat)
        for x in (-2.86, 2.86):
            for y in (-1.11, 1.11):
                self.block(x - .15, x + .15, y - .15, y + .15, 0, 2.6, "trim",
                           .03, bevel=.03)
        for y in (-1.14, 1.14):
            for z in (.02, 2.38):
                self.block(-2.71, 2.71, y - .1, y + .1, z, z + .2, "trim",
                           back=True, bevel=.03)
        for x in (-2.89, 2.89):
            for z in (.02, 2.38):
                self.block(x - .1, x + .1, -.96, .96, z, z + .2, "trim",
                           back=True, bevel=.03)
        for y in (-.62, -.2, .2, .62):
            self.sweep([(2.93, y, .2), (2.93, y, 2.4)], .03, "steel", 8, .6)
        for turn in (0, 180):
            with self.at(deg=turn):
                self.relief(rect(-.68, .68, .72, 1.98, .16), 1.14, .05, "dark",
                            bevel=.02)
                self.picture(-.55, 1.2, .8, 1.1, 1.1, name)

    def canister(self, mat="pipe"):
        self.lathe([(.26, 0), (.31, .05), (.31, .86), (.24, .97), (.12, 1.0),
                    (.12, 1.07), (0, 1.07)], mat, 18, .8)
        for z in (.2, .66):
            self.lathe([(.31, z - .01), (.34, z), (.34, z + .07),
                        (.31, z + .08)], "edge", 18, .6)

    def console(self, screen="screen0"):
        """Operator desk facing +Y."""
        prof = [(.05, 0), (.62, 0), (.72, .62), (1.02, .78), (1.02, .9),
                (.48, 1.06), (.26, 1.82), (.05, 1.82)]
        for x0, x1 in ((-1.1, -.98), (.98, 1.1)):
            self.rib([(0, 0), (.72, 0), (.82, .58), (1.1, .74), (1.1, .97),
                      (.55, 1.13), (.33, 1.92), (0, 1.92)], x0, x1, "trim",
                     bevel=.03)
        self.prism(prof, -.98, .98, "wall2", caps=False)
        a, b = Vector((0, .48, 1.06)), Vector((0, .26, 1.82))
        n = Vector((0, .96, .28)) * .015
        p, q = a.lerp(b, .1) + n, a.lerp(b, .92) + n
        for x in (-.88, .05):
            self.quad(p + X * (x + .83), p + X * x, q + X * x,
                      q + X * (x + .83), "screen", 2, cell(screen))
        for i in range(7):
            x = -.86 + i * .25
            self.quad((x + .2, .92, .935), (x, .92, .935), (x, .62, 1.03),
                      (x + .2, .62, 1.03),
                      "glow_amber" if (i * 5) % 7 == 1 else "dark", .8)

    def chair(self):
        self.lathe([(.3, 0), (.3, .05), (.06, .1), (.06, .45)], "dark", 14, .6)
        self.block(-.28, .28, -.28, .28, .45, .58, "rubber", .08, back=True)
        self.rib([(-.3, .55), (-.2, .55), (-.28, 1.35), (-.38, 1.35)], -.25,
                 .25, "rubber")

    def fan(self, x, z, r, glow="glow_amber", blades=9):
        """Large extractor on a wall, lit from behind."""
        n = 40

        def ring(rad, y):
            return [(x + rad * math.cos(-2 * math.pi * i / n), y,
                     z + rad * math.sin(-2 * math.pi * i / n))
                    for i in range(n + 1)]

        self.sheet([ring(r + .5, 0), ring(r + .5, .5), ring(r + .4, .6),
                    ring(r + .1, .6), ring(r, .5), ring(r, .0)], "trim",
                   smooth=False)
        self.poly(ring(r, .06)[:-1], glow, .4)
        with self.hollow():
            for i in range(blades):
                a = 2 * math.pi * i / blades
                d = Vector((math.cos(a), 0, math.sin(a)))
                t = Vector((-math.sin(a), 0, math.cos(a)))
                o = Vector((x, .3, z))
                p = [o + d * .3 - t * .12 - Y * .1, o + d * .3 + t * .2 + Y * .1,
                     o + d * r + t * r * .30 + Y * .14,
                     o + d * r - t * r * .14 - Y * .14]
                self.quad(*p, "dark")
                self.quad(*p[::-1], "dark")
        self.relief([(x + .42 * math.cos(2 * math.pi * i / 12),
                      z + .42 * math.sin(2 * math.pi * i / 12))
                     for i in range(12)], .1, .5, "trim", bevel=.08)
        for dz in (-.45, .45):
            self.beam((x - r, .55, z + dz * r), (x + r, .55, z + dz * r), .1,
                      .1, "dark")
