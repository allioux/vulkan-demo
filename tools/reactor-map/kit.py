"""Geometry kit: every surface is an "island" with its own flat UV rectangle.

World space is right-handed, Z-up, in metres (the viewer's convention).
"""

import math
import random
from contextlib import contextmanager

import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from mathutils.geometry import tessellate_polygon

MAX_SPAN = 16.0  # Metres; longer quads are split so they fit in an atlas.


class Island:
    __slots__ = ("co", "uv", "polys", "mat", "dens", "smooth", "src")

    def __init__(self, co, uv, polys, mat, dens, smooth=False, src=None):
        self.co, self.uv, self.polys = co, uv, polys
        self.mat, self.dens, self.smooth, self.src = mat, dens, smooth, src


class Kit:
    def __init__(self, seed=7):
        self.islands = []
        self.lamps = []
        self.m = Matrix.Identity(4)
        self.scale = 1.0
        self.theme = {}
        self.slick = False  # Plain walls instead of varied panelling.
        self.rng = random.Random(seed)

    # -- transform and density state ---------------------------------------
    @contextmanager
    def at(self, x=0, y=0, z=0, deg=0):
        old = self.m
        self.m = old @ Matrix.Translation((x, y, z)) @ Matrix.Rotation(
            math.radians(deg), 4, "Z"
        )
        yield
        self.m = old

    @contextmanager
    def density(self, scale):
        old = self.scale
        self.scale = old * scale
        yield
        self.scale = old

    def _add(self, co, uv, polys, mat, dens, smooth=False, src=None):
        co = [self.m @ Vector(c) for c in co]
        mat = self.theme.get(mat, mat)
        self.islands.append(
            Island(co, uv, polys, mat, dens * self.scale, smooth, src)
        )

    # -- primitives --------------------------------------------------------
    def quad(self, a, b, c, d, mat, dens=1.0, src=None):
        """Normal is (b-a)x(d-a). `src` is (u0,v0,u1,v1) in the decal sheet."""
        a, b, c, d = map(Vector, (a, b, c, d))
        w = max((b - a).length, (c - d).length)
        h = max((d - a).length, (c - b).length)
        if w < 1e-4 or h < 1e-4:
            return
        nu = 1 if src else math.ceil(w / MAX_SPAN)
        nv = 1 if src else math.ceil(h / MAX_SPAN)
        for i in range(nu):
            for j in range(nv):
                def p(u, v):
                    return a.lerp(b, u).lerp(d.lerp(c, u), v)
                u0, u1, v0, v1 = i / nu, (i + 1) / nu, j / nv, (j + 1) / nv
                pts = [p(u0, v0), p(u1, v0), p(u1, v1), p(u0, v1)]
                ww, hh = w / nu, h / nv
                s = None
                if src:
                    s = [(src[0], src[1]), (src[2], src[1]),
                         (src[2], src[3]), (src[0], src[3])]
                self._add(pts, [(0, 0), (ww, 0), (ww, hh), (0, hh)],
                          [(0, 1, 2, 3)], mat, dens, src=s)

    def poly(self, pts, mat, dens=1.0):
        """Planar polygon, counter-clockwise seen from its front."""
        pts = [Vector(p) for p in pts]
        n = Vector()
        for p, q in zip(pts, pts[1:] + pts[:1]):
            n += p.cross(q)
        n.normalize()
        e = max((q - p for p, q in zip(pts, pts[1:] + pts[:1])),
                key=lambda v: v.length).normalized()
        f = n.cross(e)
        uv = [(p.dot(e), p.dot(f)) for p in pts]
        u0, v0 = min(u for u, _ in uv), min(v for _, v in uv)
        uv = [(u - u0, v - v0) for u, v in uv]
        tris = []
        for t in tessellate_polygon([pts]):
            i, j, k = t
            if (pts[j] - pts[i]).cross(pts[k] - pts[i]).dot(n) < 0:
                j, k = k, j
            tris.append((i, j, k))
        self._add(pts, uv, tris, mat, dens)

    def box(self, x0, x1, y0, y1, z0, z1, mat, skip="", top=None, dens=1.0):
        """`skip` lists omitted faces: l r f b d u."""
        q = self.quad
        t = top or mat
        if "u" not in skip:
            q((x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1), t, dens)
        if "d" not in skip:
            q((x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0), mat, dens)
        if "f" not in skip:
            q((x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1), mat, dens)
        if "b" not in skip:
            q((x1, y1, z0), (x0, y1, z0), (x0, y1, z1), (x1, y1, z1), mat, dens)
        if "r" not in skip:
            q((x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1), mat, dens)
        if "l" not in skip:
            q((x0, y1, z0), (x0, y0, z0), (x0, y0, z1), (x0, y1, z1), mat, dens)

    def prism(self, prof, x0, x1, mat, caps=True, skip=(), dens=1.0, mats=None):
        """Extrude a (y, z) profile, counter-clockwise seen from +X, along X."""
        n = len(prof)
        for i in range(n):
            if i in skip:
                continue
            (y0, z0), (y1, z1) = prof[i], prof[(i + 1) % n]
            self.quad((x0, y0, z0), (x0, y1, z1), (x1, y1, z1), (x1, y0, z0),
                      (mats or {}).get(i, mat), dens)
        if caps:
            self.poly([(x1, y, z) for y, z in prof], mat, dens)
            self.poly([(x0, y, z) for y, z in reversed(prof)], mat, dens)

    def beam(self, p0, p1, w, h, mat, caps=False, dens=1.0):
        """Rectangular bar between two points; `h` is along the upward axis."""
        p0, p1 = Vector(p0), Vector(p1)
        d = (p1 - p0).normalized()
        up = Vector((0, 0, 1)) if abs(d.z) < 0.99 else Vector((0, 1, 0))
        s = d.cross(up).normalized() * (w / 2)
        t = s.cross(d).normalized() * (h / 2)
        r = [s - t, s + t, -s + t, -s - t]
        for i in range(4):
            a, b = r[i], r[(i + 1) % 4]
            self.quad(p0 + a, p1 + a, p1 + b, p0 + b, mat, dens)
        if caps:
            self.quad(*(p1 + v for v in reversed(r)), mat, dens)
            self.quad(*(p0 + v for v in r), mat, dens)

    def sweep(self, pts, r, mat, n=10, dens=1.0, bend=0.0, caps=False):
        """Round pipe through points, optionally with rounded corners."""
        pts = [Vector(p) for p in pts]
        if bend:
            out = [pts[0]]
            for a, b, c in zip(pts, pts[1:], pts[2:]):
                u, v = (a - b).normalized(), (c - b).normalized()
                s, e = b + u * bend, b + v * bend
                for k in range(5):
                    t = k / 4
                    out.append(s.lerp(b, t).lerp(b.lerp(e, t), t))
            pts = out + [pts[-1]]
        d0 = (pts[1] - pts[0]).normalized()
        ref = Vector((0, 0, 1)) if abs(d0.z) < 0.9 else Vector((1, 0, 0))
        x = d0.cross(ref).normalized()
        rings, dist, total, prev = [], [], 0.0, d0
        for i, p in enumerate(pts):
            din = (p - pts[i - 1]).normalized() if i else d0
            dout = (pts[i + 1] - p).normalized() if i + 1 < len(pts) else din
            t = (din + dout).normalized()
            x = prev.rotation_difference(t) @ x
            prev = t
            y = t.cross(x)
            rings.append([p + (x * math.cos(a) + y * math.sin(a)) * r
                          for a in (2 * math.pi * k / n for k in range(n + 1))])
            total += (p - pts[i - 1]).length if i else 0
            dist.append(total)
        self._rings(rings, dist, mat, dens, True)
        if caps:
            self.poly(rings[-1][:-1], mat, dens)
            self.poly(list(reversed(rings[0][:-1])), mat, dens)

    def _rings(self, rings, dist, mat, dens, smooth):
        """Unroll consecutive closed rings into islands of bounded length."""
        n = len(rings[0]) - 1
        i = 0
        while i < len(rings) - 1:
            j = i + 1
            while j < len(rings) - 1 and dist[j + 1] - dist[i] <= MAX_SPAN:
                j += 1
            chunk = rings[i:j + 1]
            girth = max(sum((q - p).length for p, q in zip(g, g[1:]))
                        for g in chunk)
            co, uv, polys = [], [], []
            for g, d in zip(chunk, dist[i:j + 1]):
                for k, p in enumerate(g):
                    co.append(p)
                    uv.append((girth * k / n, d - dist[i]))
            for a in range(len(chunk) - 1):
                for k in range(n):
                    o = a * (n + 1) + k
                    polys.append((o, o + 1, o + n + 2, o + n + 1))
            self._add(co, uv, polys, mat, dens, smooth)
            i = j

    def lathe(self, prof, mat, n=24, dens=1.0, smooth=True, mats=None):
        """Revolve (r, z) points around Z; the profile runs bottom to top."""
        for i, ((r0, z0), (r1, z1)) in enumerate(zip(prof, prof[1:])):
            if max(r0, r1) < 1e-4:
                continue
            m = (mats or {}).get(i, mat)
            ang = [2 * math.pi * k / n for k in range(n + 1)]
            a = [Vector((r0 * math.cos(t), r0 * math.sin(t), z0)) for t in ang]
            b = [Vector((r1 * math.cos(t), r1 * math.sin(t), z1)) for t in ang]
            if abs(z1 - z0) < 1e-4 and min(r0, r1) < 1e-4:
                ring = a if r0 > r1 else b
                pts = ring[:-1]
                self.poly(pts if r0 > r1 else list(reversed(pts)), m, dens)
            elif abs(z1 - z0) < 1e-4:
                for k in range(0, n):  # Flat annulus: one island per wedge.
                    self.quad(a[k], a[k + 1], b[k + 1], b[k], m, dens)
            else:
                self._rings([a, b], [0, (a[0] - b[0]).length], m, dens, smooth)

    def plane_holes(self, o, u, v, w, h, holes, mat, dens=1.0):
        """Rectangle o + u*[0,w] + v*[0,h] minus (u0, u1, v0, v1) holes."""
        o, u, v = Vector(o), Vector(u), Vector(v)
        us = sorted({0, w, *(min(max(x, 0), w) for a in holes for x in a[:2])})
        vs = sorted({0, h, *(min(max(x, 0), h) for a in holes for x in a[2:4])})
        for v0, v1 in zip(vs, vs[1:]):
            start = None
            for u0, u1 in [*zip(us, us[1:]), (w, None)]:
                solid = u1 is not None and not any(
                    a[0] <= (u0 + u1) / 2 <= a[1]
                    and a[2] <= (v0 + v1) / 2 <= a[3] for a in holes)
                if solid and start is None:
                    start = u0
                if not solid and start is not None:
                    self.quad(o + u * start + v * v0, o + u * u0 + v * v0,
                              o + u * u0 + v * v1, o + u * start + v * v1,
                              mat, dens)
                    start = None

    def lamp(self, pos, size, power, color, direction=(0, 0, -1), kind="AREA",
             spread=180):
        p = self.m @ Vector(pos)
        d = self.m.to_3x3() @ Vector(direction)
        self.lamps.append((kind, p, size, power, color, d, spread))


# -- post-processing -------------------------------------------------------
def cull_hidden(islands):
    """Drop flat islands completely covered by flush, opposite-facing ones."""
    co, polys, owner = [], [], []
    for i, isl in enumerate(islands):
        base = len(co)
        co.extend(isl.co)
        for p in isl.polys:
            polys.append([base + k for k in p])
            owner.append(i)
    tree = BVHTree.FromPolygons(co, polys)
    keep = []
    for i, isl in enumerate(islands):
        if len(isl.co) != 4:
            keep.append(isl)
            continue
        a, b, c, d = isl.co
        n = (b - a).cross(d - a).normalized()
        hidden = True
        for s in (0.03, 0.27, 0.5, 0.73, 0.97):
            for t in (0.03, 0.27, 0.5, 0.73, 0.97):
                p = a.lerp(b, s).lerp(d.lerp(c, s), t)
                hits = tree.find_nearest_range(p, 0.004)
                if not any(owner[k] != i and m.dot(n) < -0.9
                           for _, m, k, _ in hits):
                    hidden = False
                    break
            if not hidden:
                break
        if not hidden:
            keep.append(isl)
    return keep


def pack(islands, texels_per_metre, size, pad=2):
    """Shelf-pack pixel-aligned islands; edges sit on texel centres.

    Returns per-island (atlas, uv array) and the number of atlases.
    """
    rects = []
    for i, isl in enumerate(islands):
        uv = np.array(isl.uv, dtype=np.float64)
        ext = uv.max(0)
        d = texels_per_metre * isl.dens
        wh = np.maximum(np.ceil(ext * d), 1).astype(int) + 1
        lim = size - 2 * pad
        wh = np.minimum(wh, lim)
        rot = wh[1] > wh[0]
        if rot:
            wh = wh[::-1]
        rects.append((int(wh[1]), int(wh[0]), i, rot, uv, ext))
    rects.sort(key=lambda r: (-r[0], -r[1]))
    shelves, tops, result = [], [], [None] * len(islands)
    area = 0
    for h, w, i, rot, uv, ext in rects:
        H, W = h + 2 * pad, w + 2 * pad
        area += H * W
        spot = None
        for s in shelves:
            if s[3] + W <= size and s[2] >= H:
                spot = s
                break
        if spot is None:
            for k, top in enumerate(tops):
                if top + H <= size:
                    break
            else:
                k = len(tops)
                tops.append(0)
            spot = [k, tops[k], H, 0]
            tops[k] += H
            shelves.append(spot)
        x, y = spot[3] + pad, spot[1] + pad
        spot[3] += W
        if spot[3] + 2 * pad + 2 > size:
            shelves.remove(spot)
        n = uv / np.maximum(ext, 1e-9)
        if rot:
            # Rotate by 90 degrees rather than mirroring.
            n = np.stack([n[:, 1], 1 - n[:, 0]], 1)
        px = np.array([x + 0.5, y + 0.5]) + n * np.array([w - 1, h - 1])
        result[i] = (spot[0], px / size)
    print(f"packed {len(islands)} islands: {len(tops)} atlases, "
          f"{area / size / size:.2f} filled")
    return result, len(tops)
