"""Curved shapes and plants on top of the station's geometry kit."""

import math
import sys
from contextlib import contextmanager
from pathlib import Path

import numpy as np
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).parent.parent / "reactor-map"))
import kit as kitlib  # noqa: E402
import sculpt  # noqa: E402
from surfaces import LEAVES  # noqa: E402

TILE = .3  # Metres; closed curves hold a whole number of tiles.


def rounded_rect(w, h, r, n=6, base=0.0):
    """Closed (x, z) curve, counter-clockwise, standing on `base`."""
    out = []
    for cx, cz, a0 in ((w / 2 - r, r, -90), (w / 2 - r, h - r, 0),
                       (r - w / 2, h - r, 90), (r - w / 2, r, 180)):
        for i in range(n + 1):
            a = math.radians(a0 + 90 * i / n)
            out.append((cx + r * math.cos(a), base + cz + r * math.sin(a)))
    return out + out[:1]


class Shapes(kitlib.Kit):
    def __init__(self, seed=11):
        super().__init__(seed)
        self.area = "garden"
        self.weld = 0
        self.groups = 0
        self.solid = self.shown = True
        # (area, smoothing group, solid, shown) for each island.
        self.tags = []

    def _add(self, co, uv, polys, mat, dens, smooth=False, src=None):
        """`src` holds texture coordinates: in metres, or 0..1 if fitted."""
        if src is None and smooth:
            src = uv
        super()._add(co, uv, polys, mat, dens, smooth, src)
        self.tags.append((self.area, self.weld, self.solid, self.shown))

    @contextmanager
    def smooth(self):
        """Islands added here share normals where their vertices touch."""
        old, self.groups = self.weld, self.groups + 1
        self.weld = self.groups
        yield
        self.weld = old

    @contextmanager
    def hollow(self):
        """Players walk through what is added here."""
        old, self.solid = self.solid, False
        yield
        self.solid = old

    @contextmanager
    def unseen(self):
        """Only stops players, for shapes that are too fine to collide with."""
        old, self.shown = self.shown, False
        yield
        self.shown = old

    def sheet(self, rows, mat, dens=1.0, smooth=True):
        """Grid of points; the normal is (along a row) x (to the next row)."""
        rows = [[Vector(p) for p in row] for row in rows]
        across = [0.0]
        for a, b in zip(rows, rows[1:]):
            across.append(across[-1] + max((q - p).length
                                           for p, q in zip(a, b)))
        along = [0.0]
        for i in range(len(rows[0]) - 1):
            along.append(along[-1] + max((r[i + 1] - r[i]).length
                                         for r in rows))
        fit = 1
        if all((r[0] - r[-1]).length < 1e-3 for r in rows):
            fit = max(round(along[-1] / TILE), 1) * TILE / along[-1]

        def cuts(dist):
            out = [0]
            for i in range(1, len(dist)):
                if dist[i] - dist[out[-1]] > kitlib.MAX_SPAN \
                        and i - 1 > out[-1]:
                    out.append(i - 1)
            return [*out, len(dist) - 1]

        ca, cb = cuts(along), cuts(across)
        with self.smooth():
            for i0, i1 in zip(ca, ca[1:]):
                for j0, j1 in zip(cb, cb[1:]):
                    n = i1 - i0 + 1
                    co = [rows[j][i] for j in range(j0, j1 + 1)
                          for i in range(i0, i1 + 1)]
                    uv = [(along[i] - along[i0], across[j] - across[j0])
                          for j in range(j0, j1 + 1)
                          for i in range(i0, i1 + 1)]
                    src = [(along[i] * fit, across[j])
                           for j in range(j0, j1 + 1)
                           for i in range(i0, i1 + 1)]
                    polys = [(a, a + 1, a + n + 1, a + n)
                             for j in range(j1 - j0) for a in
                             range(j * n, j * n + n - 1)]
                    self._add(co, uv, polys, mat, dens, smooth, src)

    def mesh(self, verts, faces, mat, dens=1.0, front=None):
        """Arbitrary mesh, unwrapped as flat projections along the axes.

        Faces roughly looking along `front` stay in one piece, which keeps
        seams away from the visible side.
        """
        verts, faces = np.asarray(verts, float), np.asarray(faces)
        a = verts[faces[:, 2]] - verts[faces[:, 0]]
        b = verts[faces[:, -1]] - verts[faces[:, 1]]
        n = np.cross(a, b)
        n /= np.maximum(np.linalg.norm(n, axis=1), 1e-12)[:, None]
        axes = np.concatenate([np.eye(3), -np.eye(3)])
        score = n @ axes.T
        if front is not None:
            score[:, np.argmax(axes @ np.array(front, float))] += .45
        label = score.argmax(1)
        edges, near = {}, [[] for _ in faces]
        for i, f in enumerate(faces.tolist()):
            for p, q in zip(f, f[1:] + f[:1]):
                key = (p, q) if p < q else (q, p)
                j = edges.setdefault(key, i)
                if j != i:
                    near[i].append(j)
                    near[j].append(i)
        facing = n @ axes.T

        def chart(i, seen):
            seen.add(i)
            todo, out = [i], [i]
            while todo:
                for j in near[todo.pop()]:
                    if j not in seen and label[j] == label[i]:
                        seen.add(j)
                        todo.append(j)
                        out.append(j)
            return out

        # Small charts waste texels and show seams: merge them into a
        # neighbour whose projection does not fold them over.
        for _ in range(6):
            seen = set()
            for i in range(len(faces)):
                if i in seen:
                    continue
                part = chart(i, seen)
                if len(part) > max(60, len(faces) // 120):
                    continue
                votes = {}
                for j in part:
                    for m in near[j]:
                        if label[m] != label[i]:
                            votes[label[m]] = votes.get(label[m], 0) + 1
                for other, _ in sorted(votes.items(), key=lambda v: -v[1]):
                    if facing[part, other].min() > .03:
                        label[part] = other
                        break

        seen = set()
        charts = [chart(i, seen) for i in range(len(faces))
                  if i not in seen]
        if len(faces) > 2000:
            print(f"  {mat}: {len(faces)} faces, {len(charts)} charts")
        with self.smooth():
            for members in charts:
                f = faces[members]
                used, local = np.unique(f, return_inverse=True)
                axis = axes[label[members[0]]]
                k = int(np.abs(axis).argmax())
                u = np.eye(3)[(k + 1) % 3] * axis[k]
                v = np.eye(3)[(k + 2) % 3]
                co = verts[used]
                src = np.stack([co @ u, co @ v], 1)
                if k == 0:  # Keep the texture upright on every side.
                    src = src * (axis[k], 1)
                elif k == 1:
                    src = np.stack([co[:, 0] * -axis[k], co[:, 2]], 1)
                uv = np.stack([co @ u, co @ v], 1)
                uv -= uv.min(0)
                self._add(co.tolist(), uv.tolist(),
                          [tuple(t) for t in
                           local.reshape(f.shape).tolist()],
                          mat, dens, True, src.tolist())

    def head(self, make, mats, radius, detail, dens=1.3):
        """A fine head to look at, and a coarse one to bump into."""
        for scale, state in ((detail, self.hollow), (1.3, self.unseen)):
            sculpt.DETAIL = scale
            with state():
                for name, (verts, quads) in make().items():
                    self.mesh(verts * radius, quads, mats[name], dens,
                              (0, -1, 0))
        sculpt.DETAIL = 1

    # -- mouldings ---------------------------------------------------------
    def moulding(self, pts, prof, mat, closed=False, caps=True, dens=1.0,
                 mats=None):
        """Sweep a profile of (left offset, height) along a level path.

        Seen along the path, list the profile from the right over the top to
        the left. Each side of it is shaded separately, so edges stay crisp.
        """
        pts = [Vector(p) if len(p) == 3 else Vector((*p, 0)) for p in pts]
        n = len(pts)
        side = []
        for i in range(n):
            if closed:
                a, b = pts[i] - pts[i - 1], pts[(i + 1) % n] - pts[i]
            else:
                a = pts[max(i, 1)] - pts[max(i, 1) - 1]
                b = pts[min(i + 1, n - 1)] - pts[min(i + 1, n - 1) - 1]
            a, b = (Vector((v.x, v.y, 0)).normalized() for v in (a, b))
            d = (a + b).normalized()
            side.append(Vector((-d.y, d.x, 0)) / max(d.dot(a), .5))
        rows = [[p + s * o + Vector((0, 0, z)) for p, s in zip(pts, side)]
                for o, z in prof]
        if closed:
            rows = [r + r[:1] for r in rows]
        for i, (a, b) in enumerate(zip(rows, rows[1:])):
            self.sheet([a, b], (mats or {}).get(i, mat), dens)
        if caps and not closed and len(prof) > 2:
            self.poly([r[0] for r in rows], mat, dens)
            self.poly([r[-1] for r in rows[::-1]], mat, dens)

    def coping(self, pts, width, z, mat, h=.1, **kw):
        """Cap with softened edges that sticks out over a wall."""
        w, b = width / 2, .025
        self.moulding(pts, [(-w + .03, z), (-w, z), (-w, z + h - b),
                            (-w + b, z + h), (w - b, z + h), (w, z + h - b),
                            (w, z), (w - .03, z)], mat, **kw)

    def handrail(self, pts, h=1.0, every=1.6, mat="brass"):
        """Tubes on thin posts along a 3D polyline."""
        pts = [Vector(p) for p in pts]
        up = Vector((0, 0, h))
        self.sweep([p + up for p in pts], .035, mat, 8, .5, caps=True)
        for f in (.35, .68):
            self.sweep([p + up * f for p in pts], .014, mat, 5, .4)
        gone = 0
        for a, b in zip(pts, pts[1:]):
            size = (b - a).length
            while gone <= size + 1e-3:
                p = a.lerp(b, gone / size)
                self.sweep([p, p + up], .022, mat, 6, .4)
                gone += every
            gone -= size

    def porthole(self, c, u, rx, ry, glass, mat="white"):
        """Framed oval window on a wall whose normal is u x up."""
        c, u = Vector(c), Vector(u)
        up = Vector((0, 0, 1))
        n = u.cross(up)

        def oval(grow, out):
            return [c + n * out + u * ((rx + grow) * math.cos(a))
                    + up * ((ry + grow) * math.sin(a))
                    for a in (2 * math.pi * i / 28 for i in range(29))]

        prof = [(.20, 0), (.20, .07), (.16, .11), (.05, .11), (0, .06),
                (0, 0)]
        rows = [oval(*p) for p in prof]
        for a, b in zip(rows, rows[1:]):
            self.sheet([a, b], mat, .8)
        ring = oval(.01, .015)[:-1]
        self._add(ring, [((p - c).dot(u) + rx + .01, p.z - c.z + ry + .01)
                         for p in ring], [(0, i, i + 1) for i in range(1, 27)],
                  glass, .4, False,
                  [(.5 + .5 * (p - c).dot(u) / (rx + .02),
                    .5 + .5 * (p.z - c.z) / (ry + .02)) for p in ring])

    def glow_disc(self, x, y, z, r, mat, n=36):
        """Lamp glass facing down, with its texture fitted to the disc."""
        a = [-2 * math.pi * i / n for i in range(n)]
        self._add([(x + r * math.cos(t), y + r * math.sin(t), z) for t in a],
                  [(r + r * math.cos(t), r + r * math.sin(t)) for t in a],
                  [(0, i, i + 1) for i in range(1, n - 1)], mat, .5, False,
                  [(.5 + .5 * math.cos(t), .5 + .5 * math.sin(t))
                   for t in a])

    def mushroom(self, x, y, z, h=.9, power=26, color=(1, .62, .34)):
        """Low garden lamp: light falls out from under a cap."""
        self.lathe_at((x, y, z), [(.13, 0), (.13, .05), (.045, .09),
                                  (.045, h - .16)], "steel", 14, dens=.6)
        self.lathe_at((x, y, z + h - .17), [(.10, 0), (.13, .03), (.13, .10),
                                            (.05, .11)], "glow_lamp", 14)
        cap = [(.34 * math.cos(t), .17 * math.sin(t))
               for t in (math.pi / 2 * i / 5 for i in range(6))]
        self.lathe_at((x, y, z + h - .07), cap, "white", 20, dens=.8)
        self.glow_disc(x, y, z + h - .068, .335, "white", 20)
        self.lamp((x, y, z + h - .2), .2, power, color, spread=175)

    def bench(self, x, y, z, deg=0, size=2.2, mat="white", seat="orange"):
        with self.at(x, y, z, deg):
            s = size / 2
            for a in (-s + .25, s - .25):
                self.box(a - .09, a + .09, -.2, .2, 0, .38, mat, skip="ud")
            self.coping([(-s, 0), (s, 0)], .52, .36, seat, .11)

    # -- architecture ------------------------------------------------------
    def disc(self, x, y, z, r, mat, n=40, dens=1.0):
        self.poly([(x + r * math.cos(2 * math.pi * i / n),
                    y + r * math.sin(2 * math.pi * i / n), z)
                   for i in range(n)], mat, dens)

    def wall_path(self, pts, thick, z0, z1, mat, top=None):
        """Free-standing wall along a 2D polyline."""
        pts = [Vector(p) for p in pts]
        left, right = [], []
        for i, p in enumerate(pts):
            d = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)])
            d.normalize()
            o = Vector((-d.y, d.x)) * thick / 2
            left.append(p + o)
            right.append(p - o)

        def at(row, z):
            return [(p.x, p.y, z) for p in row]

        self.sheet([at(right, z0), at(right, z1)], mat)
        self.sheet([at(left[::-1], z0), at(left[::-1], z1)], mat)
        self.sheet([at(right, z1), at(left, z1)], top or mat)
        for a, b in ((left[0], right[0]), (right[-1], left[-1])):
            self.quad((*a, z0), (*b, z0), (*b, z1), (*a, z1), mat)
        self.coping([(*p, 0) for p in pts], thick + .14, z1 - .02, "coping")
        self.moulding([(*p, 0) for p in pts],
                      [(-thick / 2 - .035, z0), (-thick / 2 - .035, z0 + .16),
                       (-thick / 2, z0 + .19)], "tile_trim", caps=False)
        self.moulding([(*p, 0) for p in pts],
                      [(thick / 2, z0 + .19), (thick / 2 + .035, z0 + .16),
                       (thick / 2 + .035, z0)], "tile_trim", caps=False)

    def ring(self, outer, inner, y0, y1, mat):
        """Solid frame between two closed (x, z) curves."""
        def at(curve, y):
            return [(x, y, z) for x, z in curve]

        self.sheet([at(outer, y0), at(inner, y0)], mat)
        self.sheet([at(inner, y1), at(outer, y1)], mat)
        self.sheet([at(inner, y0), at(inner, y1)], mat)
        self.sheet([at(outer, y1), at(outer, y0)], mat)

    def tunnel(self, path, w=4.4, h=4.0, r=1.2, mat="tile_rose",
               lamp="glow_pink", color=(1, .55, .5), power=90, collars=True,
               throat=None):
        """Rounded corridor seen from inside, lit by round ceiling lamps.

        `throat` is the colour and width of a plate around the start, which
        fills the mouth of a head.
        """
        pts = [Vector(p) for p in path]
        section = rounded_rect(w, h, r)
        wide = rounded_rect(w + 1.1, h + .75, r + .4, base=-.2)
        frames = []
        for i, p in enumerate(pts):
            d = pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]
            d.z = 0
            d.normalize()
            frames.append((p, d, d.cross(Vector((0, 0, 1)))))

        def place(f, curve, push=0.0):
            p, d, side = f
            return [p + side * x + Vector((0, 0, z)) + d * push
                    for x, z in curve]

        rows = [place(f, section) for f in frames]
        self.sheet(rows, mat)
        if collars:
            a, b = frames[0], frames[-1]
            for f, s in ((a, -1), (b, 1)):
                near, far = place(f, section, .35 * s), place(f, wide, .35 * s)
                back, edge = place(f, section), place(f, wide, -.5 * s)
                order = (lambda *q: q) if s < 0 else (lambda *q: q[::-1])
                self.sheet(order(far, near), "white")
                self.sheet(order(near, back), "white")
                self.sheet(order(edge, far), "white")
                # Fills the corners between the frame and a square opening.
                plate = rounded_rect(w + 2.7, h + 2.35, r + .4, base=-1)
                self.sheet(order(place(f, plate, -.49 * s),
                                 place(f, wide, -.49 * s)), "white")
        if throat:
            skin, out = throat
            plate = rounded_rect(w + 1.1 + 2 * out, h + .75 + 2 * out, r + .4,
                                 base=-.2 - out)
            self.sheet([place(frames[0], plate, -.3),
                        place(frames[0], wide, -.3)], skin)
        total = [0.0]
        for p, q in zip(pts, pts[1:]):
            total.append(total[-1] + (q - p).length)

        def spot(s):
            j = max(k for k in range(len(total) - 1) if total[k] <= s)
            t = (s - total[j]) / (total[j + 1] - total[j])
            d = frames[j][1].lerp(frames[j + 1][1], t).normalized()
            return pts[j].lerp(pts[j + 1], t), d, d.cross(Vector((0, 0, 1)))

        # Slim ribs; their foot stays below the floor.
        slim = rounded_rect(w - .24, h - .10, r - .1, base=-.02)
        ribs = max(1, round(total[-1] / 2.25))
        with self.hollow():
            for i in range(ribs + 1):
                s = min(max(i * total[-1] / ribs, .12), total[-1] - .12)
                f = spot(s)
                near, far = place(f, slim, -.09), place(f, slim, .09)
                self.sheet([near, far], "tile_trim")
                self.sheet([place(f, section, -.09), near], "tile_trim")
                self.sheet([far, place(f, section, .09)], "tile_trim")
        count = max(1, round(total[-1] / 4.5))
        for i in range(count):
            s = (i + .5) * total[-1] / count
            p = spot(s)[0]
            self.lathe_at((p.x, p.y, p.z + h - .2),
                          [(.72, .06), (.72, 0), (.80, 0), (.84, .04),
                           (.84, .1), (.95, .12), (.95, .25)], "white", 32)
            self.glow_disc(p.x, p.y, p.z + h - .15, .73, lamp)
            self.lamp((p.x, p.y, p.z + h - .25), 1.3, power, color)

    def lathe_at(self, at, prof, mat, n=28, flat=None, mats=None, dens=1.0):
        """Lathe at a position; `flat` closes the bottom, facing down."""
        with self.at(*at):
            self.lathe(prof, mat, n, dens, mats=mats)
            if flat:
                r = prof[0][0]
                self.poly([(r * math.cos(-2 * math.pi * i / n),
                            r * math.sin(-2 * math.pi * i / n), .01)
                           for i in range(n)], flat, dens)

    def planter(self, x, y, z, r, h=.7, mat="white", t=.35):
        """Round raised bed filled with soil and low plants."""
        prof = [(r - .05, 0), (r - .05, .1), (r, .12), (r, h - .14),
                (r + .05, h - .12), (r + .05, h - .02), (r + .03, h),
                (r - t, h), (r - t, h - .2)]
        self.lathe_at((x, y, z), prof, mat, 40,
                      mats={0: "coping", 3: "coping", 4: "coping",
                            5: "coping", 6: "coping"})
        self.disc(x, y, z + h - .15, r - t + .02, "soil")
        self.bush(x, y, z + h - .35, r - t - .1, .7, int(26 * r * r))

    # -- plants ------------------------------------------------------------
    def leaf(self, p, n, along, length, width, mat, fold=.16, droop=.14):
        """Pointed leaf folded along its midrib."""
        n = n.normalized()
        a = (along - n * along.dot(n))
        if a.length < 1e-3:
            a = n.orthogonal()
        a.normalize()
        b = n.cross(a) * (width / 2)
        low = p + a * (length * .33) + n * (width * fold)
        high = p + a * (length * .70) + n * (width * fold * .5
                                             - length * droop * .4)
        co = [p, low - b, high - b * .72, p + a * length - n * length * droop,
              high + b * .72, low + b]
        src = [(.5, 0), (.97, .33), (.86, .7), (.5, 1), (.14, .7), (.03, .33)]
        with self.hollow():
            self._add(co, [(u * width, v * length) for u, v in src],
                      [(0, 1, 2, 3), (0, 3, 4, 5)], mat, 1, False, src)

    def tuft(self, x, y, z, h, count=7):
        """A few bent blades of grass."""
        for _ in range(count):
            a = self.rng.uniform(0, 2 * math.pi)
            d = Vector((math.cos(a), math.sin(a), 0))
            s = Vector((-d.y, d.x, 0)) * self.rng.uniform(.012, .022)
            p = Vector((x, y, z)) + d * self.rng.uniform(0, .09)
            size, lean = h * self.rng.uniform(.6, 1.2), self.rng.uniform(.1, .7)
            mid = p + Vector((0, 0, size * .6)) + d * (size * lean * .35)
            top = p + Vector((0, 0, size * (1 - lean * .25))) + d * size * lean
            co = [p - s, p + s, mid + s * .8, top, mid - s * .8]
            src = [(0, 0), (1, 0), (.9, .55), (.5, 1), (.1, .55)]
            with self.hollow():
                self._add(co, [(u * .04, v * size) for u, v in src],
                          [(0, 1, 2, 4), (4, 2, 3)], "blade", 1, False, src)

    def broadleaf(self, x, y, z, size, count=9):
        """Large arching leaves growing from one point."""
        for i in range(count):
            a = i * 2.4 + self.rng.uniform(-.3, .3)
            rise = self.rng.uniform(.7, 1.5)
            length = size * self.rng.uniform(.75, 1.15)
            d = Vector((math.cos(a), math.sin(a), 0))
            s = Vector((-d.y, d.x, 0))
            co, uv, src = [], [], []
            for j in range(8):
                t = j / 7
                mid = Vector((x, y, z)) + d * (length * t * (.35 + .5 * t)) \
                    + Vector((0, 0, length * (rise * t - .95 * rise * t * t
                                              * (.55 + .35 * t))))
                w = length * .20 * math.sin(math.pi * min(
                    max((t - .18) / .82, 0), 1) ** .8) + .012 * (1 - t) + .002
                wave = .05 * length * math.sin(j * 2.1 + i)
                for k, q in ((0, -1), (.5, 0), (1, 1)):
                    co.append(mid + s * (q * w) + Vector(
                        (0, 0, abs(q) * (w * .35 + wave * .3))))
                    uv.append((length * .2 + q * w, length * t))
                    src.append((k, t))
            polys = [(o, o + 3, o + 4, o + 1) for j in range(7)
                     for o in (j * 3, j * 3 + 1)]
            with self.hollow():
                self._add(co, uv, polys, "leaf_broad", .8, True, src)

    def fern(self, x, y, z, size, fronds=8):
        for i in range(fronds):
            a = i * 2.4 + self.rng.uniform(-.3, .3)
            d = Vector((math.cos(a), math.sin(a), 0))
            s = Vector((-d.y, d.x, 0))
            rise = self.rng.uniform(.7, 1.3)

            def spine(t):
                return Vector((x, y, z)) + d * size * t + Vector(
                    (0, 0, size * (rise * t - rise * .95 * t * t)))

            for j in range(2, 15):
                t = j / 15
                p, q = spine(t), spine(t + .03)
                run = (q - p).normalized()
                n = s.cross(run)
                n = -n if n.z < 0 else n
                reach = size * .30 * math.sin(math.pi * (t * .9 + .08)) + .03
                for e in (-1, 1):
                    self.leaf(p, n, s * e + run * .5, reach, size * .075,
                              "leaf_light" if i % 3 else "leaf_mid", .1)

    def lily(self, x, y, z, r, flower=False):
        """Round leaf with a notch, floating on water."""
        a0 = self.rng.uniform(0, 2 * math.pi)
        a = [a0 + .15 + (2 * math.pi - .3) * i / 20 for i in range(21)]
        at = [(0, 0)] + [(math.cos(t), math.sin(t)) for t in a]
        with self.hollow():
            self._add([(x + u * r, y + v * r, z + (.01 if i else 0))
                       for i, (u, v) in enumerate(at)],
                      [(r + u * r, r + v * r) for u, v in at],
                      [(0, i, i + 1) for i in range(1, 21)], "lily", .8, False,
                      [(.5 + u / 2, .5 + v / 2) for u, v in at])
        if flower:
            for ring, count, lift in ((.24, 9, .5), (.18, 7, 1.3), (.1, 5, 3)):
                for i in range(count):
                    t = 2 * math.pi * (i + lift) / count
                    d = Vector((math.cos(t), math.sin(t), lift))
                    n = Vector((-math.cos(t) * lift, -math.sin(t) * lift, 1))
                    self.leaf(Vector((x, y, z + .04)), n, d, ring, ring * .42,
                              "lotus", .3, -.1)

    def jitter(self, s):
        g = self.rng.gauss
        return Vector((g(0, s), g(0, s), g(0, s)))

    def foliage(self, place, count, size=.42, droop=.6, flowers=0.0):
        """Scatter leaves; `place()` returns (point, outward normal)."""
        for _ in range(count):
            spot = place()
            if spot is None:
                continue
            p, n = spot
            s = size * self.rng.uniform(.7, 1.35)
            if self.rng.random() < flowers:
                for _ in range(5):
                    q = p + n * .25 + self.jitter(.09)
                    self.leaf(q, n + self.jitter(.5), self.jitter(1),
                              .2, .15, "flower", .25, -.1)
                continue
            self.leaf(p + n * self.rng.uniform(-.05, .28),
                      n + self.jitter(.38),
                      Vector((0, 0, -droop)) + self.jitter(.7),
                      s, s * .5, self.rng.choice(LEAVES))

    def hedge(self, a, b, z0, z1, holes=(), per=13, flowers=.012,
              clear=(0, 0)):
        """Leafy wall from a to b (2D); it faces right of that direction."""
        a, b = Vector((*a, 0)), Vector((*b, 0))
        u = (b - a).normalized()
        n = u.cross(Vector((0, 0, 1)))
        w, h = (b - a).length, z1 - z0
        self.plane_holes(a + Vector((0, 0, z0)), u, (0, 0, 1), w, h,
                         holes, "hedge", .5)
        edges = sorted([0, w] + [s for q in holes for s in q[:2]])
        for s0, s1 in zip(edges[::2], edges[1::2]):  # Meets uneven ground.
            p, q = a + u * s0, a + u * s1
            p.z = q.z = z0
            low = Vector((0, 0, .5))
            self.quad(p - low, q - low, q, p, "hedge", .5)

        def place():
            s, t = self.rng.uniform(0, w), self.rng.uniform(0, h + .3)
            if any(q[0] - .1 < s < q[1] + .1 and q[2] <= t < q[3] + .2
                   for q in holes):
                return None
            if clear[0] < s < clear[1]:
                return None
            bulge = .3 * (math.sin(s * 1.3) * math.sin(t * 1.7 + s) + 1)
            return a + u * s + Vector((0, 0, z0 + t)) + n * bulge, n

        self.foliage(place, int(w * h * per * 1.25), .31, flowers=flowers)

    def bush(self, x, y, z, r, squash=.8, count=None, flowers=.03, size=.38):
        """Half-buried leafy dome."""
        rows = []
        for j in range(6):
            t = math.pi / 2 * j / 5
            rows.append([(x + .88 * r * math.cos(t) * math.cos(a),
                          y + .88 * r * math.cos(t) * math.sin(a),
                          z + .88 * r * squash * math.sin(t))
                         for a in (2 * math.pi * i / 12 for i in range(13))])
        with self.hollow():
            self.sheet(rows, "hedge", .4)

        def place():
            d = self.jitter(1)
            d.z = abs(d.z)
            d.normalize()
            p = Vector((x + d.x * r, y + d.y * r, z + d.z * r * squash))
            return p, Vector((d.x, d.y, d.z / squash + .2))

        self.foliage(place, count or int(65 * r * r), size * .85, flowers=flowers)

    def crown(self, c, radii, count, size=.5, flowers=0.0):
        """Closed leafy ellipsoid."""
        c = Vector(c)
        rows = []
        for j in range(8):
            t = math.pi * (j / 7 - .5)
            rows.append([c + Vector((
                .85 * radii[0] * math.cos(t) * math.cos(a),
                .85 * radii[1] * math.cos(t) * math.sin(a),
                .85 * radii[2] * math.sin(t)))
                for a in (2 * math.pi * i / 14 for i in range(15))])
        with self.hollow():
            self.sheet(rows, "hedge", .4)

        def place():
            d = self.jitter(1).normalized()
            p = c + Vector([a * b for a, b in zip(d, radii)])
            return p, d

        self.foliage(place, int(count * 1.6), size * .78, flowers=flowers)

    def cypress(self, x, y, z, h, r):
        self.sweep([(x, y, z), (x, y, z + h * .2)], .14, "bark", 7, .5)

        def radius(t):
            return r * (1 - t) ** .8 * min(1, t * 7 + .35)

        rows = [[(x + .8 * radius(t) * math.cos(a),
                  y + .8 * radius(t) * math.sin(a), z + h * (.12 + .88 * t))
                 for a in (2 * math.pi * i / 10 for i in range(11))]
                for t in (0, .1, .3, .6, .85, 1)]
        with self.hollow():
            self.sheet(rows, "hedge", .4)

        def place():
            t = 1 - math.sqrt(self.rng.random())
            a = self.rng.uniform(0, 2 * math.pi)
            n = Vector((math.cos(a), math.sin(a), .25))
            return Vector((x, y, z + h * (.12 + .88 * t))) + n * radius(t), n

        self.foliage(place, int(60 * h * r), .3, droop=-.8)

    def palm(self, x, y, z, h, lean=(0, 0)):
        pts = [(x + lean[0] * t * t, y + lean[1] * t * t, z + h * t)
               for t in (0, .25, .5, .75, 1)]
        self.sweep(pts, .2, "bark", 8, .6)
        top = Vector(pts[-1])
        for i in range(17):
            a = i * 2.4
            rise = self.rng.uniform(-.1, 1.0)
            d = Vector((math.cos(a), math.sin(a), 0))
            side = Vector((-d.y, d.x, 0))
            size = self.rng.uniform(2.3, 3.1)

            def spine(t):
                return top + d * (size * t * (1 - .15 * t)) + Vector(
                    (0, 0, size * (rise * t - (.55 + rise * .7) * t * t)))

            for j in range(1, 13):
                t = j / 12.5
                p = spine(t)
                tangent = (spine(t + .03) - p).normalized()
                n = side.cross(tangent)
                n = -n if n.z < 0 else n
                reach = .95 * math.sin(math.pi * min(t * .85 + .12, 1)) + .15
                mat = self.rng.choice(LEAVES)
                for s in (-1, 1):
                    self.leaf(p, n + side * s * .5,
                              side * s + tangent * .8 - Vector((0, 0, .35)),
                              reach, .17, mat, .05)

    def boulder(self, x, y, z, size, seed):
        """Rock: a sphere cut by random planes, then weathered."""
        for rows, turns, state in ((26, 44, self.hollow), (8, 14, self.unseen)):
            rng = np.random.default_rng(seed)
            lat = np.linspace(-np.pi / 2, np.pi / 2, rows + 1)
            lon = np.linspace(0, 2 * np.pi, turns + 1)[:-1]
            d = np.array([[np.cos(a) * np.cos(b), np.cos(a) * np.sin(b),
                           np.sin(a)] for a in lat for b in lon])
            cuts = rng.normal(size=(13, 3))
            cuts /= np.linalg.norm(cuts, axis=1)[:, None]
            far = rng.uniform(.62, 1, 13)
            near = np.sort(np.where(d @ cuts.T > .05,
                                    far / np.maximum(d @ cuts.T, .05), 1.1), 1)
            # Round the edges between cuts, then add bumps of several sizes.
            gap = near[:, 1] - near[:, 0]
            reach = near[:, 0] - .05 * np.exp(-gap / .05)
            if rows > 8:
                for waves in (3, 6, 12, 22):
                    for _ in range(3):
                        k = rng.normal(size=3)
                        k *= waves / np.linalg.norm(k)
                        reach += .030 / waves ** .8 * np.sin(
                            d @ k * 2 + rng.uniform(0, 7))
            v = d * reach[:, None] * np.array(size) + (x, y, z)
            n = len(lon)
            q = [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n,
                  (j + 1) * n + i) for j in range(rows) for i in range(n)]
            with state():
                self.mesh(v, q, "rock", .8)
