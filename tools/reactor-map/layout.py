"""Reactor station layout.

Three decks: L0 (floor), L1 (catwalks, spawn) and L2 (upper gallery).

                 observation deck
        +-------------- D ---------------+
        |               |                |
     coolant ------- reactor -------- cargo bay
        C       (L0 and L1)  A           B
"""

import math

from cells import CELLS
from kit import Kit

L0, L1, L2 = -4.4, 0.6, 5.6
SPAWN = (0.0, -5.5, 2.4)  # Fixed by the viewer; looks towards +Y.

WHITE = (0.80, 0.90, 1.0)
CYAN = (0.10, 0.75, 1.0)
AMBER = (1.0, 0.50, 0.14)
RED = (1.0, 0.09, 0.04)
GREEN = (0.25, 1.0, 0.30)
BLUE = (0.25, 0.45, 1.0)
GLOW = {WHITE: "glow_white", CYAN: "glow_cyan", AMBER: "glow_amber",
        RED: "glow_red", GREEN: "glow_green", BLUE: "glow_blue"}


def cell(name):
    x, y, w, h = CELLS[name]
    return (x + 1) / 1024, 1 - (y + h - 1) / 1024, (x + w - 1) / 1024, \
        1 - (y + 1) / 1024


# -- small parts (local frame: X along the wall, Y into the room) ----------
def decal(k, x, y, z, w, h, name, mat="sign", dens=2.2):
    k.quad((x + w, y, z), (x, y, z), (x, y, z + h), (x + w, y, z + h), mat,
           dens, cell(name))


def sign(k, x, y, z, w, h, name):
    k.box(x - .06, x + w + .06, y, y + .08, z - .06, z + h + .06, "dark", "f")
    decal(k, x, y + .085, z, w, h, name)


def strip(k, x0, x1, y0, y1, z0, z1, color, skip="f"):
    """Wall-mounted light: a glowing bar between two dark end caps."""
    k.box(x0, x1, y0, y1, z0, z1, GLOW[color], skip, dens=.4)
    if x1 - x0 > z1 - z0:
        for a in (x0 - .1, x1):
            k.box(a, a + .1, y0, y1 + .05, z0 - .05, z1 + .05, "dark", "f")
    else:
        for a in (z0 - .1, z1):
            k.box(x0 - .05, x1 + .05, y0, y1 + .05, a, a + .1, "dark", "f")


def rail(k, p0, p1, step=2.0):
    """Handrail with posts; endpoints may differ in height."""
    (x0, y0, z0), (x1, y1, z1) = p0, p1
    n = max(1, round(math.dist(p0, p1) / step))
    for i in range(n + 1):
        t = i / n
        x, y, z = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, z0 + (z1 - z0) * t
        k.box(x - .04, x + .04, y - .04, y + .04, z, z + 1.04, "dark", "du")
    for h, w, m in ((1.08, .09, "rail"), (.72, .04, "steel"),
                    (.38, .04, "steel")):
        k.beam((x0, y0, z0 + h), (x1, y1, z1 + h), w, w, m, caps=h > 1)
    k.beam((x0, y0, z0 + .08), (x1, y1, z1 + .08), .03, .16, "dark")


def stairs(k, width, n, rise=.2, run=.32, rails=(True, True), solid=True):
    """Climbs along +Y from the origin; X is centred on the flight."""
    w = width / 2
    for i in range(n):
        y, z = i * run, i * rise
        k.quad((-w, y, z), (w, y, z), (w, y, z + rise), (-w, y, z + rise),
               "dark")
        k.quad((-w, y, z + rise), (w, y, z + rise), (w, y + .07, z + rise),
               (-w, y + .07, z + rise), "hazard")
        k.quad((-w, y + .07, z + rise), (w, y + .07, z + rise),
               (w, y + run, z + rise), (-w, y + run, z + rise), "tread")
    top, end = n * rise, n * run
    for s in (-1, 1):
        x0, x1 = sorted((s * w, s * (w + .22)))
        prof = [(-.25, 0), (.35, 0), (end, top - .45), (end, top + .12),
                (0, .32), (-.25, .32)]
        if solid:
            prof = [(-.25, 0), (end, 0), (end, top + .12), (0, .32),
                    (-.25, .32)]
        k.prism(prof, x0, x1, "trim")
        # Marker lights along the stringer.
        for i in range(2, n, 5):
            y, z = i * run, i * rise
            a = s * (w - .012)
            c = [(a, y + .24, z + .27), (a, y, z + .27), (a, y, z + .36),
                 (a, y + .24, z + .36)]
            if s < 0:
                c = [c[1], c[0], c[3], c[2]]
            k.quad(*c, "glow_amber", .5)
        if rails[s > 0]:
            rail(k, (s * (w + .11), 0, .3), (s * (w + .11), end, top + .1))
    if not solid:
        k.quad((-w, end, top - .45), (w, end, top - .45), (w, .35, 0),
               (-w, .35, 0), "wall_dark", .5)


def slab(k, x0, x1, y0, y1, z, under="wall_dark", top="tread", t=.4, lit=None):
    """Raised deck with a girder edge and optional light strips below."""
    k.box(x0, x1, y0, y1, z - t, z, "trim", "du")
    k.quad((x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z), top)
    k.quad((x0, y1, z - t), (x1, y1, z - t), (x1, y0, z - t), (x0, y0, z - t),
           under, .5)
    lx, ly = x1 - x0, y1 - y0
    n = int(max(lx, ly) // 3)
    for i in range(1, n):  # Cross beams.
        if lx > ly:
            x = x0 + lx * i / n
            k.box(x - .1, x + .1, y0 + .1, y1 - .1, z - t - .25, z - t, "dark",
                  "u", dens=.6)
        else:
            y = y0 + ly * i / n
            k.box(x0 + .1, x1 - .1, y - .1, y + .1, z - t - .25, z - t, "dark",
                  "u", dens=.6)
    if lit:
        for i in range(0, n, 2):
            c = (i + .5) / n
            if lx > ly:
                x, y = x0 + lx * c, (y0 + y1) / 2
                a = (x - .7, x + .7, y - .1, y + .1)
            else:
                x, y = (x0 + x1) / 2, y0 + ly * c
                a = (x - .1, x + .1, y - .7, y + .7)
            on = not k.slick or i % 6 == 0
            k.box(*a, z - t - .08, z - t, GLOW[lit] if on else "black", "u",
                  dens=.4)


def crate(k, s=1.2, mat="crate"):
    h = s / 2
    k.box(-h + .05, h - .05, -h + .05, h - .05, .05, s - .05, mat)
    e = .11
    for a in (-h, h - e):
        for b in (-h, h - e):
            k.box(a, a + e, b, b + e, 0, s, "dark")
            k.box(-h + e, h - e, a, a + e, *((0, e) if b < 0 else (s - e, s)),
                  "dark")
            k.box(a, a + e, -h + e, h - e, *((0, e) if b < 0 else (s - e, s)),
                  "dark")
    decal(k, -.25, h - .045, s / 2 - .25, .5, .5, "arrow", dens=1.5)


def container(k, mat, name=None):
    """6.0 x 2.5 x 2.6 m shipping container along X."""
    k.box(-2.95, 2.95, -1.2, 1.2, .06, 2.55, mat)
    for x in (-3, 2.82):
        for y in (-1.25, 1.07):
            k.box(x, x + .18, y, y + .18, 0, 2.6, "dark")
    for y in (-1.25, 1.1):
        for z in (0, 2.45):
            k.box(-2.82, 2.82, y, y + .15, z, z + .15, "dark")
    for x in (-3, 2.85):
        for z in (0, 2.45):
            k.box(x, x + .15, -1.07, 1.07, z, z + .15, "dark")
    for y in (-.55, -.2, .2, .55):
        k.box(2.95, 3.0, y - .025, y + .025, .2, 2.4, "steel", "l")
    if name:
        decal(k, -1.0, 1.215, .8, 1, 1, name, dens=1.2)
        with k.at(deg=180):
            decal(k, -1.0, 1.215, .8, 1, 1, name, dens=1.2)


def barrel(k, mat="orange"):
    k.lathe([(.3, 0), (.3, .28), (.33, .3), (.33, .34), (.3, .36), (.3, .62),
             (.33, .64), (.33, .68), (.3, .7), (.3, .95), (.27, .95),
             (.27, .92), (0, .92)], mat, 14)


def console(k, screen="screen0"):
    """Operator desk facing +Y."""
    k.prism([(0, 0), (.8, 0), (.8, .75), (.95, .85), (.95, .92), (.35, 1.1),
             (.2, 1.75), (0, 1.75)], -.9, .9, "trim", mats={6: "dark"})
    a, b = (.35, 1.1), (.2, 1.75)
    def on(t, o=.01):
        return a[0] + (b[0] - a[0]) * t + o, a[1] + (b[1] - a[1]) * t
    (y0, z0), (y1, z1) = on(.1), on(.92)
    for x in (-.82, .04):
        k.quad((x + .78, y0, z0), (x, y0, z0), (x, y1, z1), (x + .78, y1, z1),
               "screen", 2, cell(screen))
    k.quad((.8, .9, .945), (-.8, .9, .945), (-.8, .45, 1.08), (.8, .45, 1.08),
           GLOW[CYAN] if screen == "screen0" else GLOW[AMBER], .3)
    k.box(-.86, .86, .82, .9, .0, .12, "dark", "d")


def pipes(k, pts, radii=(.12, .09, .06), gap=.32, axis=2, mats=None):
    """Bundle of parallel pipes, offset along one axis."""
    mats = mats or ("pipe", "rust", "steel")
    for i, r in enumerate(radii):
        off = [0, 0, 0]
        off[axis] = i * gap
        q = [tuple(c + o for c, o in zip(p, off)) for p in pts]
        k.sweep(q, r, mats[i % len(mats)], 8, bend=.35, dens=.8)


# -- walls -----------------------------------------------------------------
def frame(k, u0, u1, z0, z1, color, label=None):
    """Bulkhead frame around a doorway, in wall-local coordinates."""
    k.box(u0 - .55, u0, 0, .5, z0, z1 + .55, "trim", "f")
    k.box(u1, u1 + .55, 0, .5, z0, z1 + .55, "trim", "f")
    k.box(u0, u1, 0, .5, z1, z1 + .55, "trim", "flr")
    for a in (u0 - .5, u1 + .2):
        k.box(a, a + .3, .5, .54, z0 + .3, z0 + 1.5, "hazard", "f")
        k.box(a + .08, a + .22, .5, .56, z0 + 1.8, z1 - .1, GLOW[color], "f",
              dens=.4)
    c = (u0 + u1) / 2
    k.box(c - 1.1, c + 1.1, .5, .62, z1 + .08, z1 + .5, "hazard", "f")
    if label:
        sign(k, c - 1.2, .02, z1 + .85, 2.4, .6, label)
        k.lamp((c, 1.2, z1 + 1.7), .5, 18, WHITE, (0, -1, -.7))


def bay(k, x, w, h, z, color, tier):
    """One decorated wall bay, `w` wide, starting at local x."""
    r = k.rng
    kind = r.choice(["plates", "plates", "vent", "light", "pipes", "machine"]
                    if tier < 2 else ["plates", "plates", "light", "vent"])
    lo, hi = z + .75, z + h - .75
    if kind == "plates":
        m = z + h * r.choice([.4, .5, .62])
        k.box(x + .2, x + w - .2, 0, .09, lo, m - .06, "wall_dark", "f")
        c = x + w * r.choice([.35, .5, .65])
        k.box(x + .2, c - .05, 0, .12, m + .06, hi, "wall", "f")
        k.box(c + .05, x + w - .2, 0, .07, m + .06, hi, "trim", "f")
        if r.random() < .5:
            k.box(c + .2, c + .5, .07, .2, m + .3, m + .7, "dark", "f")
            k.box(c + .27, c + .43, .2, .21, m + .52, m + .6, GLOW[color], "f",
                  dens=.6)
    elif kind == "vent":
        k.box(x + .3, x + w - .3, 0, .16, z + 1, z + 1.12, "trim", "f")
        k.box(x + .3, x + w - .3, 0, .16, z + 2.6, z + 2.72, "trim", "f")
        for s in (x + .3, x + w - .42):
            k.box(s, s + .12, 0, .16, z + 1.12, z + 2.6, "trim", "f")
        k.quad((x + w - .42, .01, z + 1.12), (x + .42, .01, z + 1.12),
               (x + .42, .01, z + 2.6), (x + w - .42, .01, z + 2.6), "black",
               .4)
        for i in range(8):
            v = z + 1.2 + i * .175
            k.quad((x + w - .42, .14, v), (x + .42, .14, v),
                   (x + .42, .03, v + .13), (x + w - .42, .03, v + .13),
                   "steel")
        k.box(x + .3, x + w - .3, 0, .1, z + 2.95, hi, "wall_dark", "f")
    elif kind == "light":
        c = x + w / 2
        k.box(x + .2, c - .45, 0, .14, lo, hi, "wall_dark", "f")
        k.box(c + .45, x + w - .2, 0, .14, lo, hi, "wall_dark", "f")
        strip(k, c - .12, c + .12, 0, .1, z + 1.1, z + h - 1.1, color)
    elif kind == "pipes":
        k.box(x + .2, x + w - .2, 0, .06, lo, hi, "wall_dark", "f")
        for i in range(r.randint(3, 5)):
            q = x + .5 + i * .6
            rad = r.choice([.08, .12, .17])
            k.sweep([(q, .24, z + .1), (q, .24, z + h - .1)], rad,
                    r.choice(["pipe", "rust", "steel"]), 8, .8)
            for v in (z + 1.3, z + h - 1.5):
                k.box(q - rad - .05, q + rad + .05, 0, .26 + rad, v, v + .12,
                      "dark", "f")
    else:
        k.box(x + .4, x + w - .4, 0, .3, z + .6, z + 2.9, "trim", "f")
        k.box(x + .55, x + 1.5, .3, .42, z + .8, z + 1.5, "dark", "f")
        k.box(x + w - 1.35, x + w - .55, .3, .38, z + .8, z + 1.2, "orange",
              "f")
        s = r.choice(["screen0", "screen1", "screen2", "screen3"])
        k.box(x + .65, x + 1.85, .3, .36, z + 1.75, z + 2.65, "dark", "f")
        decal(k, x + .72, .365, z + 1.8, 1.06, .8, s, "screen")
        for i in range(4):
            k.box(x + w - 1.3 + i * .2, x + w - 1.18 + i * .2, .3, .33,
                  z + 2.1, z + 2.2, GLOW[r.choice([GREEN, AMBER, RED])], "f")
        k.box(x + .3, x + w - .3, 0, .1, z + 3.1, hi, "wall", "f")


def slick_wall(k, length, z, h, holes, color):
    """Continuous horizontal bands and a few slim ribs, in wall coordinates."""
    def band(z0, z1, depth, mat, margin=.55, **kw):
        cuts = sorted((a[0] - margin, a[1] + margin) for a in holes
                      if z0 < a[3] + margin and z1 > a[2] - margin)
        u = 0
        for a, b in [*cuts, (length, length)]:
            if a - u > .05:
                k.box(u, min(a, length), 0, depth, z0, z1, mat, "f", **kw)
            u = max(u, b)

    tiers = max(1, round(h / 5))
    th = h / tiers
    band(z, z + 1.1, .12, "wall_dark")
    band(z + 1.1, z + 1.2, .14, "trim")
    for t in range(1, tiers + 1):
        top = z + t * th
        with k.density(.7 if t > 1 else 1):
            band(top - .75, top - .15, .22, "trim")
            if t < 3:  # Recess-lit line under the trim.
                band(top - .87, top - .75, .12, "dark", dens=.4)
    n = max(1, round(length / 8.5))
    # Most of the strip is dead; short lit pieces leave the rest in shadow.
    for i in range(n):
        u = (i + .5) * length / n
        t = i % 2 + 1
        clear = all(u + 2 < a[0] or u - 2 > a[1] for a in holes)
        if i % 3 == 1 and t <= tiers and clear:
            top = z + t * th
            k.box(u - 1.2, u + 1.2, .12, .16, top - .86, top - .76,
                  GLOW[color], "f", dens=.4)
    for i in range(n + 1):
        u = min(max(i * length / n, .2), length - .2)
        # Ribs stop at doorways and resume above them.
        z0 = z
        for a in sorted(holes, key=lambda a: a[2]):
            if a[0] - .8 < u < a[1] + .8:
                if a[2] - z0 > 1:
                    k.box(u - .2, u + .2, 0, .32, z0, a[2] - .1, "wall_dark",
                          "f")
                z0 = max(z0, a[3] + 1.6)
        if z + h - z0 > 1:
            k.box(u - .2, u + .2, 0, .32, z0, z + h, "wall_dark", "fu")


def wall(k, x, y, z, deg, length, h, holes, color, tier=5.0, plain=False):
    """Wall with doorways [(u0, u1, z0, z1, label)], heights absolute."""
    with k.at(x, y, 0, deg):
        k.plane_holes((length, 0, z), (-1, 0, 0), (0, 0, 1), length, h,
                      [(length - a[1], length - a[0], a[2] - z, a[3] - z)
                       for a in holes], "wall", .8)
        for a in holes:
            if a[4] is not None:
                frame(k, a[0], a[1], a[2], a[3], color, a[4] or None)
        if plain:
            return
        if k.slick:
            slick_wall(k, length, z, h, holes, color)
            return
        n = max(1, round(length / 4))
        w = length / n
        tiers = max(1, round(h / tier))
        th = h / tiers

        def clash(u0, u1, z0, z1):
            return any(u0 < a[1] + .6 and u1 > a[0] - .6 and z0 < a[3] + .7
                       and z1 > a[2] - .1 for a in holes)

        for t in range(tiers):
            zt = z + t * th
            with k.density((1, .8, .6, .5)[min(t, 3)]):
                for i in range(n):
                    u = i * w
                    if not clash(u, u + w, zt, zt + th):
                        k.prism([(0, zt), (.24, zt), (.24, zt + .3),
                                 (.05, zt + .55), (0, zt + .55)], u, u + w,
                                "trim", caps=False, skip=(4,))
                        k.box(u, u + w, 0, .2, zt + th - .5, zt + th - .12,
                              "trim", "f")
                        bay(k, u + .2, w - .4, th, zt, color, t)
                for i in range(n + 1):
                    u = min(max(i * w, .22), length - .22)
                    if clash(u - .22, u + .22, zt, zt + th):
                        continue
                    k.prism([(0, zt), (.55, zt), (.55, zt + .9), (.34, zt + 1.3),
                             (.34, zt + th - 1), (.6, zt + th - .5),
                             (.6, zt + th), (0, zt + th)], u - .22, u + .22,
                            "wall_dark", skip=(7,))


def room(k, x0, x1, y0, y1, z0, z1, color, s=(), e=(), n=(), w=(),
         floor="floor", pits=(), ceiling=(), plain=""):
    """Axis-aligned shell. Openings use world coordinates along each wall."""
    lx, ly, h = x1 - x0, y1 - y0, z1 - z0
    k.plane_holes((x0, y0, z0), (1, 0, 0), (0, 1, 0), lx, ly,
                  [(a - x0, b - x0, c - y0, d - y0) for a, b, c, d in pits],
                  floor)
    k.plane_holes((x0, y1, z1), (1, 0, 0), (0, -1, 0), lx, ly,
                  [(a - x0, b - x0, y1 - d, y1 - c) for a, b, c, d in ceiling],
                  "wall_dark", .5)
    wall(k, x0, y0, z0, 0, lx, h, [(a - x0, b - x0, c, d, t)
                                   for a, b, c, d, t in s], color,
         plain="s" in plain)
    wall(k, x1, y0, z0, 90, ly, h, [(a - y0, b - y0, c, d, t)
                                    for a, b, c, d, t in e], color,
         plain="e" in plain)
    wall(k, x1, y1, z0, 180, lx, h, [(x1 - b, x1 - a, c, d, t)
                                     for a, b, c, d, t in n], color,
         plain="n" in plain)
    wall(k, x0, y1, z0, 270, ly, h, [(y1 - b, y1 - a, c, d, t)
                                     for a, b, c, d, t in w], color,
         plain="w" in plain)


def corridor(k, x, y, z, deg, length, color, w=4.0, h=3.6, windows=False):
    """Octagonal passage along local +X, centred on local Y = 0."""
    with k.at(x, y, z, deg):
        c = w / 2
        n = max(2, round(length / 3))
        s = length / n
        k.box(0, length, -c, c, -.02, 0, "floor", "dlrfb")
        k.quad((0, c, h), (length, c, h), (length, -c, h), (0, -c, h),
               "wall_dark", .6)
        holes = []
        if windows:
            holes = [(i * s + .45, (i + 1) * s - .45, 1.0, 2.6)
                     for i in range(n) if i % 4 in (1, 2)]
        k.plane_holes((0, -c, 0), (0, 0, 1), (1, 0, 0), h, length, [],
                      "wall", .8)
        # The +Y side faces outwards to space when windows are enabled.
        k.plane_holes((0, c, 0), (1, 0, 0), (0, 0, 1), length, h, holes,
                      "wall", .8)
        for a, b, lo, hi in holes:
            for q in ((a, a + .08), (b - .08, b)):
                k.box(*q, c - .1, c + .5, lo, hi, "trim")
            for q in ((lo - .1, lo + .05), (hi - .05, hi + .1)):
                k.box(a, b, c - .12, c + .5, *q, "trim")
        for sd in (-1, 1):  # Bevelled corners.
            b = [(sd * c, 0), (sd * c, .55), (sd * (c - .45), 0)]
            t = [(sd * c, h), (sd * c, h - .7), (sd * (c - .7), h)]
            if sd < 0:
                b.reverse()
            else:
                t.reverse()
            k.prism(b, 0, length, "wall_dark" if k.slick else "trim")
            k.prism(t, 0, length, "wall_dark")
        k.box(0, length, -.45, .45, 0, .03, "grate", "dlr")
        for i in range(n + 1):
            if k.slick and i % 2 and i < n:
                continue
            u = min(max(i * s, .2), length - .2)
            o = [(-c, .0), (-c + .6, 0), (-c + .22, .6), (-c + .22, h - .8),
                 (-c + .85, h - .2), (0, h - .2), (0, h), (-c, h)]
            k.prism(o, u - .18, u + .18, "dark", skip=(5, 6, 7))
            k.prism([(-a, b) for a, b in reversed(o)], u - .18, u + .18,
                    "dark", skip=(0, 1, 7))
        if k.slick:
            k.box(0, length, -.3, .3, h - .1, h, "dark", "ulr")
            # One lamp in four works, so corridors alternate light and dark.
            for i in range(n):
                u = (i + .5) * s
                lit = i % 4 == 1
                k.box(u - 1.1, u + 1.1, -.12, .12, h - .13, h - .1,
                      GLOW[color] if lit else "black", "u", dens=.4)
                if lit:
                    k.lamp((u, 0, h - .2), .5, 55, color, spread=110)
            k.box(0, length, -c, -c + .03, 1.0, 1.1, "rail", "flr")
            if not windows:
                k.box(0, length, c - .03, c, 1.0, 1.1, "rail", "blr")
            k.sweep([(0, -c + .42, h - .62), (length, -c + .42, h - .62)],
                    .12, "pipe", 10, .8)
            return
        for i in range(n):
            u = (i + .5) * s
            lit = k.rng.random() < .85 or i in (0, n - 1)
            k.box(u - .8, u + .8, -.3, .3, h - .1, h, "dark", "u")
            k.box(u - .7, u + .7, -.2, .2, h - .13, h - .1,
                  GLOW[color] if lit else "black", "u", dens=.4)
            for sd in (-1, 1):
                if windows and sd > 0 and i % 4 in (1, 2):
                    continue
                with k.at(u, sd * c, 0, 0 if sd < 0 else 180):
                    q = k.rng.random()
                    if q < .4:
                        k.box(-.95, .95, 0, .08, .75, 2.6, "wall_dark", "f")
                    elif q < .6:
                        k.box(-.95, .95, 0, .05, .75, 2.6, "trim", "f")
                        decal(k, -.5, .06, 1.35, 1.0, .75,
                              f"screen{k.rng.randrange(4)}", "screen")
                    elif q < .8:
                        k.box(-.95, .95, 0, .1, .75, 1.5, "orange", "f")
                        k.box(-.95, .95, 0, .1, 1.6, 2.6, "wall_dark", "f")
                    else:
                        for j in range(5):
                            k.box(-.9, .9, 0, .12, .8 + j * .36,
                                  1.02 + j * .36, "steel", "f")
        k.sweep([(0, -c + .42, h - .62), (length, -c + .42, h - .62)], .1,
                "pipe", 8, .8)
        k.sweep([(0, -c + .62, h - .42), (length, -c + .62, h - .42)], .06,
                "rust", 6, .8)
        k.sweep([(0, c - .45, h - .58), (length, c - .45, h - .58)], .13,
                "steel", 8, .8)


def ceiling_grid(k, x0, x1, y0, y1, z, color, step=6.0, lamp=0, drop=1.1):
    """Trusses along X with hanging light panels between them."""
    with k.density(.6):
        n = round((y1 - y0) / step)
        for i in range(1, n):
            y = y0 + (y1 - y0) * i / n
            if k.slick:
                k.box(x0, x1, y - .22, y + .22, z - .8, z, "wall_dark", "ulr")
                continue
            k.box(x0, x1, y - .2, y + .2, z - .25, z, "trim", "ulr")
            k.box(x0, x1, y - .2, y + .2, z - drop, z - drop + .2, "trim",
                  "lr")
            m = round((x1 - x0) / 2)
            for j in range(m):
                a = x0 + (x1 - x0) * j / m
                b = x0 + (x1 - x0) * (j + 1) / m
                za, zb = z - .25, z - drop + .2
                if j % 2:
                    za, zb = zb, za
                k.beam((a, y, za), (b, y, zb), .12, .12, "dark")
        cols = max(1, round((x1 - x0) / 9))
        for i in range(n):
            y = y0 + (y1 - y0) * (i + .5) / n
            for j in range(cols):
                x = x0 + (x1 - x0) * (j + .5) / cols
                lit = not k.slick or (i * 3 + j * 5) % 7 == 1
                k.box(x - 1.3, x + 1.3, y - .5, y + .5, z - .45, z - .1,
                      "dark")
                for d in (-.27, .27):
                    k.box(x - 1.15, x + 1.15, y + d - .15, y + d + .15,
                          z - .48, z - .45,
                          GLOW[color] if lit else "black", "u", dens=.4)
                if k.slick:
                    if lit and lamp:  # A narrow pool of light on the floor.
                        k.lamp((x, y, z - .6), .8, lamp * 8, color,
                               spread=62)
                elif lamp:
                    k.lamp((x, y, z - .6), 2.0, lamp, color)
                for d in (-1.1, 1.1):
                    k.box(x + d - .04, x + d + .04, y - .04, y + .04, z - .1,
                          z, "steel", "ud")


# -- areas -----------------------------------------------------------------
def reactor_hall(k):
    ce, co = 13.6, WHITE
    room(k, -17, 17, -8, 38, L0, ce, co,
         e=[(15, 19, L1, L1 + 3.6, "CARGO BAY"), (4.2, 7.8, L0, L0 + 3.4, "")],
         w=[(15, 19, L1, L1 + 3.6, "COOLANT"), (4.2, 7.8, L0, L0 + 3.4, "")],
         n=[(-2.5, 2.5, L1, L1 + 3.8, ""),
            (-2, 2, L2, L2 + 3.6, "")])
    ceiling_grid(k, -17, 17, -8, 38, ce, WHITE, 5.75, lamp=45)

    # Spawn balcony with a sealed airlock behind the player.
    slab(k, -17, 17, -8, 0, L1, top="deck", lit=RED)
    with k.at(0, -8, L1):
        k.box(-3.4, 3.4, 0, .7, 0, 5.0, "trim", "fd")
        k.box(-2.6, 2.6, .7, .8, .1, 4.2, "wall_dark", "f")
        for s in (-1, 1):
            a, b = sorted((s * .06, s * 2.4))
            k.box(a, b, .8, .95, .2, 2.0, "hazard", "f")
            k.box(a, b, .8, .95, 2.15, 4.05, "orange", "f")
            strip(k, s * 3.0 - .1, s * 3.0 + .1, .7, .8, .6, 3.6, RED)
        sign(k, -1.2, .72, 4.32, 2.4, .6, "AIRLOCK")
    for s in (-1, 1):
        a, b = sorted((s * 4.3, s * 12.5))
        rail(k, (a, -.1, L1), (b, -.1, L1))
        for x in (4.6, 10.5, 16):
            k.box(s * x - .35, s * x + .35, -.9, -.2, L0, L1 - .4,
                  "wall_dark", "ud")
            k.box(s * x - .45, s * x + .45, -1, -.1, L0, L0 + .6, "hazard",
                  "d")
        with k.at(s * 8.5, -6.6, L1):
            console(k, "screen0")
        with k.at(s * 11, -6.6, L1):
            console(k, "screen3")
        with k.at(s * 14.6, -5.6, L1, 12 * s):
            crate(k)
        with k.at(s * 13.3, -6.6, L1, 33):
            crate(k, .9)
        with k.at(s * 14.7, -5.7, L1 + 1.2, 40):
            crate(k, .8)

    # Grand staircase, with its foot at y = 8.
    with k.at(0, 8, L0, 180):
        stairs(k, 8, 25)

    # Side catwalks and far gallery.
    for s in (-1, 1):
        a, b = sorted((s * 12.5, s * 17))
        slab(k, a, b, 0, 32, L1, lit=AMBER)
        x = s * 12.6
        rail(k, (x, 0, L1), (x, 15.4, L1))
        rail(k, (x, 18.6, L1), (x, 31.9, L1))
        for y in (3, 11.5, 22.5, 31):
            k.box(x - .3 + s * .4, x + .3 + s * .4, y - .3, y + .3, L0,
                  L1 - .4, "wall_dark", "ud")
            k.box(x - .4 + s * .4, x + .4 + s * .4, y - .4, y + .4, L0,
                  L0 + .5, "hazard", "d")
        # Bridge to the reactor ring.
        a, b = sorted((s * 7.3, s * 12.5))
        slab(k, a, b, 15.5, 18.5, L1 - .01)
        for y in (15.6, 18.4):
            rail(k, (s * 7.4, y, L1), (s * 12.5, y, L1))
        # Flight up to L2 along the wall.
        with k.at(s * 15.7, 23.6, L1):
            stairs(k, 1.8, 25, rails=(s > 0, s < 0), solid=False)
        a, b = sorted((s * 12.5, s * 17))
        slab(k, a, b, 31.6, 38, L2, t=.35)
        rail(k, (s * 12.6, 31.7, L2), (s * 14.5, 31.7, L2))
        rail(k, (s * 12.6, 31.7, L2), (s * 12.6, 34.0, L2))
        for x in (13, ):
            k.box(s * x - .2, s * x + .2, 31.9, 32.3, L1, L2 - .35, "dark",
                  "ud")
        # Wall-hugging lower props.
        with k.at(s * 15.2, 14, L0, 90 * s):
            console(k, "screen2")
        for i, (dx, dy) in enumerate(((0, 0), (.8, .2), (.3, .8))):
            with k.at(s * (14.3 + dx), 24 + dy, L0):
                barrel(k, ("orange", "pipe", "orange")[i])
        with k.at(s * 14.6, 28, L0, 8):
            crate(k, 1.6)
        with k.at(s * 14.7, 28.1, L0 + 1.6, 30):
            crate(k, 1.0)
        for y in (-4, 21):
            k.lamp((s * 15, y, L1 + 4), 1, 220, AMBER, (-s * .4, 0, -1))
    slab(k, -17, 17, 32, 38, L1, lit=CYAN)
    rail(k, (-12.5, 32.1, L1), (12.5, 32.1, L1))
    slab(k, -12.5, 12.5, 34, 38, L2, t=.35, lit=CYAN)
    rail(k, (-12.6, 34.1, L2), (12.6, 34.1, L2))
    for x in (-6.3, 6.3):
        k.box(x - .3, x + .3, 34.3, 34.9, L1, L2 - .35, "wall_dark", "ud")
        k.box(x - .3, x + .3, 32.5, 33.1, L0, L1 - .4, "wall_dark", "ud")

    with k.at(0, 34, 0, 180):
        sign(k, -1.6, 0, L2 - 1.05, 3.2, .8, "OBSERVATION")

    reactor(k)


def reactor(k):
    with k.at(0, 17, 0):
        # Pedestal, core column and crown.
        k.lathe([(5.4, L0), (5.4, L0 + .5), (4.9, L0 + .8), (4.0, L0 + .8),
                 (3.7, L0 + 2.2), (2.6, L0 + 3.0), (2.2, L0 + 3.0),
                 (2.2, L0 + 3.4), (1.3, L0 + 3.4)], "trim", 32,
                mats={0: "hazard", 3: "wall_dark", 4: "orange"})
        k.lathe([(1.3, L0 + 3.4), (1.3, 9.6)], "core", 24, dens=.5)
        k.lathe([(1.3, 9.6), (2.4, 9.6), (2.4, 10.1), (3.6, 11.2),
                 (3.6, 12.2), (4.4, 12.6), (4.4, 13.6)], "trim", 32,
                dens=.7, mats={2: "orange", 3: "wall_dark"})
        for z, r in ((1.0, 2.1), (3.6, 2.3), (6.2, 2.3), (8.4, 2.1)):
            k.lathe([(1.55, z), (r, z), (r + .15, z + .2), (r + .15, z + .5),
                     (r, z + .7), (1.55, z + .7), (1.55, z)], "dark", 24,
                    mats={2: "glow_cyan"})
        for i in range(8):
            with k.at(deg=22.5 + i * 45):
                k.box(2.05, 2.45, -.16, .16, L0 + 3, 9.6, "wall_dark", "ud")
                k.box(2.4, 3.0, -.3, .3, L0 + 2.6, L0 + 3.4, "steel")
                k.beam((4.2, 0, L0 + .8), (2.4, 0, L0 + 3.1), .3, .3, "dark")
                k.sweep([(4.7, .5, L0 + .7), (4.7, .5, L0 + 1.7),
                         (6.6, .5, L0 + 1.7), (6.6, .5, L0)], .14,
                        "pipe" if i % 2 else "rust", 8, bend=.35)
                k.box(5.42, 5.46, -.5, .5, L0 + .15, L0 + .35, "glow_cyan",
                      "l")
        # Ring platform.
        n, ri, ro = 24, 4.4, 7.5
        def pt(r, i, z):
            t = 2 * math.pi * i / n
            return r * math.cos(t), r * math.sin(t), z
        for i in range(n):
            q = [pt(ri, i, L1), pt(ro, i, L1), pt(ro, i + 1, L1),
                 pt(ri, i + 1, L1)]
            k.poly(q, "tread")
            lo = [(x, y, z - .4) for x, y, z in q]
            k.poly(lo[::-1], "wall_dark", .6)
            k.quad(lo[1], lo[2], q[2], q[1], "hazard")
            k.quad(lo[3], lo[0], q[0], q[3], "trim")
            rail(k, pt(ri + .1, i, L1), pt(ri + .1, i + 1, L1))
            if i not in (0, 23, 11, 12):
                rail(k, pt(ro - .1, i, L1), pt(ro - .1, i + 1, L1))
            if i % 2:
                a, b = pt(5.7, i + .15, L1 - .45), pt(5.7, i + .85, L1 - .45)
                k.beam(a, b, .2, .08, "glow_cyan", dens=.4)
        for i in range(4):
            with k.at(deg=45 + i * 90):
                k.box(6.2, 6.9, -.35, .35, L0, L1 - .4, "wall_dark", "ud")
                k.box(6.1, 7.0, -.45, .45, L0, L0 + .6, "hazard", "d")
                strip_z = (L0 + 1.6, L1 - 1.4)
                k.box(6.9, 6.95, -.08, .08, *strip_z, "glow_white", "l",
                      dens=.4)


def cargo_bay(k):
    ce = 9.6
    room(k, 41, 73, 2, 36, L0, ce, AMBER,
         w=[(15, 19, L1, L1 + 3.6, "REACTOR 01"),
            (4.2, 7.8, L0, L0 + 3.4, "")],
         n=[(55, 59, L1, L1 + 3.6, "OBSERVATION")],
         e=[(10, 28, L0, L0 + 9, None)])
    ceiling_grid(k, 41, 73, 2, 36, ce, AMBER, 5.7, lamp=75)

    slab(k, 41, 46, 2, 36, L1, lit=AMBER)
    slab(k, 46, 73, 31.5, 36, L1, lit=AMBER)
    rail(k, (45.9, 2.1, L1), (45.9, 21.8, L1))
    rail(k, (45.9, 26.2, L1), (45.9, 31.4, L1))
    rail(k, (45.9, 31.6, L1), (72.9, 31.6, L1))
    with k.at(54, 24, L0, 90):
        stairs(k, 4, 25)
    for y in (3, 11.5, 20.8, 30.5):
        k.box(45.1, 45.7, y - .3, y + .3, L0, L1 - .4, "wall_dark", "ud")
        k.box(45.0, 45.8, y - .4, y + .4, L0, L0 + .6, "hazard", "d")
    for x in (52, 59.5, 66.5):
        k.box(x - .3, x + .3, 31.8, 32.4, L0, L1 - .4, "wall_dark", "ud")
        k.box(x - .4, x + .4, 31.7, 32.5, L0, L0 + .6, "hazard", "d")

    # Hangar mouth, open to space.
    k.box(72.4, 74.6, 8.6, 10, L0, L0 + 10.2, "trim", "d")
    k.box(72.4, 74.6, 28, 29.4, L0, L0 + 10.2, "trim", "d")
    k.box(72.4, 74.6, 10, 28, L0 + 9, L0 + 10.2, "trim", "fb")
    k.box(72.3, 74.7, 10, 28, L0 - .3, L0 + .03, "hazard", "fbd")
    k.box(74.6, 82, 8.6, 29.4, L0 - .8, L0 - .1, "trim", top="deck")
    for y in (8.9, 28.5):
        k.box(72.3, 72.4, y, y + .6, L0 + .4, L0 + 2.4, "hazard", "r")
        k.box(72.32, 72.4, y + .15, y + .45, L0 + 2.8, L0 + 8.6, "glow_blue",
              "r", dens=.4)
    for i in range(6):
        k.box(72.32, 72.4, 11 + i * 2.8, 13 + i * 2.8, L0 + 9.45, L0 + 9.75,
              "glow_blue", "r", dens=.4)
    for i in range(7):  # Landing lights on the apron.
        for y in (9, 28.8):
            k.box(75 + i, 75.3 + i, y, y + .3, L0 - .1, L0, "glow_blue", "d")
    k.lamp((76, 19, 3), 10, 900, BLUE, (-1, 0, -.35))

    # Cargo.
    for x, y, z, a, m, t in (
            (64, 6, 0, 0, "cont_red", "01"), (57.4, 6.3, 0, 3, "cont_blue", "02"),
            (61, 6.1, 2.6, -2, "cont_yellow", "03"),
            (68.6, 10.3, 0, 90, "cont_blue", "04"),
            (62, 26.6, 0, 0, "cont_yellow", "02"),
            (62.2, 26.5, 2.6, 2, "cont_red", "04"),
            (68.4, 29.3, 0, 0, "cont_blue", "01"),
            (51.4, 11.8, 0, 90, "cont_red", "03")):
        with k.at(x, y, L0 + z, a):
            container(k, m, t)
    for x, y, z, a, s in (
            (55, 12, 0, 10, 1.4), (56.7, 12.4, 0, -8, 1.4), (55.8, 12.2, 1.4, 25, 1.2),
            (56, 14, 0, 4, 1.2), (65.5, 21, 0, 20, 1.6), (48.3, 29.6, 0, 5, 1.4),
            (49.9, 29.8, 0, -5, 1.2), (48.6, 29.6, 1.4, 14, 1),
            (43, 34, 5, 6, 1.4), (69.5, 34.4, 5, 12, 1.3), (70.9, 34.2, 5, 3, 1.1),
            (43, 4, 5, 20, 1.2), (47.6, 13.6, 0, 9, 1.4), (69, 24.5, 0, 40, 1.2)):
        with k.at(x, y, L0 + z, a):
            crate(k, s)
    for x, y in ((65.8, 23), (66.5, 22.6), (66.4, 23.4), (48, 4), (48.8, 3.7),
                 (49.5, 4.3), (71, 6), (71.4, 6.9)):
        with k.at(x, y, L0):
            barrel(k, k.rng.choice(["orange", "pipe", "rust"]))
    # Overhead crane.
    for y in (9, 29):
        k.box(46.5, 72.4, y - .25, y + .25, 6.6, 7.2, "orange", "lr")
        for x in (50, 58, 66):
            k.box(x - .1, x + .1, y - .1, y + .1, 7.2, 9.6, "dark", "ud")
    for x in (59.2, 60.8):
        k.box(x - .2, x + .2, 9, 29, 7.2, 7.8, "hazard")
    k.box(58.8, 61.2, 17, 19.4, 7.3, 8.4, "trim")
    for dx in (-.3, .3):
        k.box(60 + dx - .03, 60 + dx + .03, 18.17, 18.23, 3.2, 7.3, "dark",
              "ud")
    k.box(59.4, 60.6, 17.8, 18.6, 2.6, 3.2, "orange")
    k.sweep([(60, 18.2, 2.6), (60, 18.2, 2.1), (60.35, 18.2, 1.8),
             (60, 18.2, 1.5), (59.7, 18.2, 1.75)], .08, "steel", 8, caps=True)
    pipes(k, [(46.6, 2.6, 5), (72, 2.6, 5)])


def coolant_hall(k):
    ce = 9.6
    pits = [(-60, -52, 9, 27)]
    room(k, -69, -41, 2, 36, L0, ce, GREEN,
         e=[(15, 19, L1, L1 + 3.6, "REACTOR 01"),
            (4.2, 7.8, L0, L0 + 3.4, "")],
         n=[(-59, -55, L1, L1 + 3.6, "OBSERVATION")], pits=pits)
    ceiling_grid(k, -69, -41, 2, 36, ce, WHITE, 5.7, lamp=40)

    # Glowing coolant basin and its crossings.
    z = L0 - 2.2
    k.quad((-60, 9, z), (-52, 9, z), (-52, 27, z), (-60, 27, z), "coolant", .6)
    k.quad((-60, 9, L0), (-52, 9, L0), (-52, 9, z), (-60, 9, z), "rust")
    k.quad((-52, 27, L0), (-60, 27, L0), (-60, 27, z), (-52, 27, z), "rust")
    k.quad((-52, 9, L0), (-52, 27, L0), (-52, 27, z), (-52, 9, z), "rust")
    k.quad((-60, 27, L0), (-60, 9, L0), (-60, 9, z), (-60, 27, z), "rust")
    k.box(-60.35, -60, 8.65, 27.35, L0, L0 + .12, "hazard", "d")
    k.box(-52, -51.65, 8.65, 27.35, L0, L0 + .12, "hazard", "d")
    k.box(-60, -52, 8.65, 9, L0, L0 + .12, "hazard", "dlr")
    k.box(-60, -52, 27, 27.35, L0, L0 + .12, "hazard", "dlr")
    slab(k, -60.6, -51.4, 16.6, 19.4, L0 + .25, t=.25)
    for y in (16.7, 19.3):
        rail(k, (-60.5, y, L0 + .25), (-51.5, y, L0 + .25))
    for a, b in ((8.8, 16.7), (19.3, 27.2)):
        for x in (-60.2, -51.8):
            rail(k, (x, a, L0 + .1), (x, b, L0 + .1))
    for y in (8.8, 27.2):
        rail(k, (-60.2, y, L0 + .1), (-51.8, y, L0 + .1))

    # Turbines spanning the basin.
    for y in (12.8, 23.2):
        k.sweep([(-61.6, y, L0 + 2.3), (-50.4, y, L0 + 2.3)], 1.55, "wall",
                24, caps=True)
        for x in (-61.2, -58.4, -55.9, -53.4, -51.0):
            k.sweep([(x - .22, y, L0 + 2.3), (x + .22, y, L0 + 2.3)], 1.78,
                    "orange" if x in (-61.2, -51.0) else "dark", 24, caps=True)
        for x in (-61.2, -51.0):
            k.box(x - .5, x + .5, y - 1.5, y + 1.5, L0, L0 + 1.2, "trim", "d")
        for x in (-57.2, -54.7):
            k.box(x - .5, x + .5, y - .12, y + .12, L0 + 3.83, L0 + 3.92,
                  "glow_green", dens=.5)
        k.sweep([(-61.6, y, L0 + 2.3), (-64, y, L0 + 2.3), (-64, y, 7.5),
                 (-69, y, 7.5)], .45, "pipe", 14, bend=1.0)
        k.sweep([(-50.4, y, L0 + 2.3), (-48.6, y, L0 + 2.3), (-48.6, y, L0)],
                .35, "rust", 12, bend=.7)

    # Coolant tanks along the west wall.
    for y in (6, 18, 30):
        with k.at(-66, y, L0):
            k.lathe([(1.9, 0), (1.9, .5), (1.65, .7), (1.65, 1.6), (1.75, 1.6),
                     (1.75, 1.9), (1.65, 1.9)], "trim", 24,
                    mats={0: "hazard"})
            k.lathe([(1.5, 1.9), (1.5, 6.2)], "glow_tank", 24, dens=.6)
            k.lathe([(1.65, 6.2), (1.75, 6.2), (1.75, 6.5), (1.65, 6.5),
                     (1.65, 7.4), (.9, 8.4), (.5, 8.4), (.5, 14)], "trim", 24)
            for i in range(6):
                with k.at(deg=i * 60):
                    k.box(1.5, 1.72, -.09, .09, 1.9, 6.2, "dark", "ud")

    slab(k, -46, -41, 2, 36, L1, lit=AMBER)
    slab(k, -69, -46, 31.5, 36, L1, lit=GREEN)
    rail(k, (-45.9, 2.1, L1), (-45.9, 12.9, L1))
    rail(k, (-45.9, 16.6, L1), (-45.9, 31.4, L1))
    rail(k, (-68.9, 31.6, L1), (-45.9, 31.6, L1))
    # The flight runs along the catwalk edge, clear of the turbines, with room
    # to step on between its foot and the south wall.
    slab(k, -48.2, -46, 13, 16.5, L1)
    rail(k, (-48.1, 13.1, L1), (-48.1, 16.4, L1))
    rail(k, (-48.1, 16.4, L1), (-46, 16.4, L1))
    with k.at(-47.1, 5, L0):
        stairs(k, 1.8, 25)
    for y in (3, 15, 22.5, 30.5):
        k.box(-45.7, -45.1, y - .3, y + .3, L0, L1 - .4, "wall_dark", "ud")
        k.box(-45.8, -45, y - .4, y + .4, L0, L0 + .6, "hazard", "d")
    for x in (-52, -60, -66):
        k.box(x - .3, x + .3, 31.8, 32.4, L0, L1 - .4, "wall_dark", "ud")
    for y in (20.5, 22.8):
        with k.at(-42.2, y, L1, 90):
            console(k, "screen2")
    for x, y, a, s in ((-49, 30, 8, 1.4), (-50.6, 30.2, -4, 1.2),
                       (-63.5, 4, 20, 1.3), (-43, 24, 5, 1.3)):
        with k.at(x, y, L0, a):
            crate(k, s)
    for x, y in ((-63, 26), (-63.6, 25.4), (-62.8, 25.2), (-54, 4), (-54.8, 3.8)):
        with k.at(x, y, L0):
            barrel(k, "orange")
    pipes(k, [(-68, 2.7, 6), (-42, 2.7, 6)], (.3, .2, .12), .6)
    k.lamp((-56, 18, L0 - 1.8), 7, 350, GREEN, (0, 0, 1))


def observation(k):
    ce = 11.0
    wx = [(-13 + i * 5.2 + .25, -13 + (i + 1) * 5.2 - .25) for i in range(5)]
    room(k, -16, 16, 52, 72, L1, ce, BLUE,
         s=[(-2.5, 2.5, L1, L1 + 3.8, ""), (-2, 2, L2, L2 + 3.6, "")],
         e=[(66.5, 70.5, L1, L1 + 3.6, "CARGO BAY")],
         w=[(66.5, 70.5, L1, L1 + 3.6, "COOLANT")],
         n=[(a, b, 1.6, 9.6, None) for a, b in wx], floor="deck", plain="n")
    ceiling_grid(k, -16, 16, 52, 72, ce, BLUE, 5, lamp=30, drop=.9)
    # Window mullions.
    for i in range(6):
        x = -13 + i * 5.2
        k.box(x - .25, x + .25, 71.3, 72.6, L1, ce, "trim", "ud")
        k.box(x - .06, x + .06, 71.25, 71.3, 2.2, 9, "glow_blue", "b", dens=.4)
    k.box(-13.25, 13.25, 71.2, 72.6, L1, 1.6, "trim", "d", top="dark")
    k.box(-13.25, 13.25, 71.3, 72.6, 9.6, 10.2, "trim")
    k.box(-13, 13, 71.8, 72.1, 5.5, 5.7, "dark", "lr")
    for a, b in ((-16, -13.25), (13.25, 16)):
        k.box(a + .3, b - .2, 71.85, 72, 1.4, 10, "wall_dark", "b")

    # Mezzanine and its two flights.
    slab(k, -16, 16, 52, 57, L2, lit=WHITE, top="tread")
    rail(k, (-13.1, 56.9, L2), (13.1, 56.9, L2))
    for s in (-1, 1):
        with k.at(s * 14.6, 65, L1, 180):
            stairs(k, 2.3, 25, rails=(s < 0, s > 0))
        k.box(s * 8 - .3, s * 8 + .3, 56.1, 56.7, L1, L2 - .4, "wall_dark",
              "ud")
        with k.at(s * 9, 53, L2):
            console(k, "screen0")
        for i in range(3):
            with k.at(s * (4.2 + i * 2.6), 68.3 - i * .7, L1, 180 - s * 14):
                console(k, ("screen0", "screen1", "screen2")[i])
        with k.at(s * 11, 53.4, L1, 10):
            crate(k, 1.2)
        with k.at(s * 12.4, 53.3, L1, -14):
            crate(k, .9)

    # Holographic plotting table.
    with k.at(0, 62, L1):
        k.lathe([(3.4, 0), (3.4, .18), (2.0, .18), (1.7, .7), (2.2, .95),
                 (2.2, 1.1), (1.9, 1.1)], "trim", 32, mats={0: "hazard"})
        k.lathe([(1.9, 1.08), (0, 1.08)], "glow_blue", 32, dens=.6)
        r = .95
        pr = [(r * math.sin(t), 2.5 - r * math.cos(t))
              for t in (math.pi * i / 12 for i in range(13))]
        pr[0], pr[-1] = (0.01, pr[0][1]), (0.01, pr[-1][1])
        k.lathe(pr, "holo", 24)
        for z, rr in ((2.5, 1.45), (2.5, 1.62)):
            k.lathe([(rr, z - .015), (rr + .03, z), (rr, z + .015),
                     (rr - .03, z), (rr, z - .015)], "glow_cyan", 48, dens=.5)
        k.lamp((0, 0, 2.5), 1, 60, CYAN, kind="POINT")


def links(k):
    # Reactor hall to the side halls: L1 passages and L0 service tunnels.
    corridor(k, 17, 17, L1, 0, 24, WHITE)
    corridor(k, -17, 17, L1, 180, 24, AMBER)
    corridor(k, 17, 6, L0, 0, 24, RED, 3.6, 3.4)
    corridor(k, -17, 6, L0, 180, 24, RED, 3.6, 3.4)
    # Reactor hall to the observation deck, on two levels.
    corridor(k, 0, 38, L1, 90, 14, CYAN, 5.0, 3.8)
    corridor(k, 0, 38, L2, 90, 14, WHITE, 4.0, 3.6)
    # Outer loop through two corner junctions.
    corridor(k, 16, 68.5, L1, 0, 38, BLUE, windows=True)
    corridor(k, -54, 68.5, L1, 0, 38, BLUE, windows=True)
    corridor(k, 57, 36, L1, 90, 29.5, AMBER)
    corridor(k, -57, 65.5, L1, 270, 29.5, GREEN)
    for s in (-1, 1):
        x = s * 57
        hole = (66.5, 70.5, L1, L1 + 3.6, "")
        room(k, x - 3, x + 3, 65.5, 71.5, L1, L1 + 5, AMBER,
             s=[(x - 2, x + 2, L1, L1 + 3.6, "")],
             w=[hole] if s > 0 else [], e=[hole] if s < 0 else [],
             n=[(x - 1.8, x + 1.8, 1.5, 4.4, None)], plain="n", floor="deck")
        for q in ((x - 1.95, x - 1.8), (x + 1.8, x + 1.95), (x - .06, x + .06)):
            k.box(*q, 71.35, 71.9, 1.4, 4.5, "trim")
        for q in ((1.35, 1.5), (4.4, 4.55)):
            k.box(x - 1.95, x + 1.95, 71.35, 71.9, *q, "trim")
        k.box(x - 1, x + 1, 68, 69, L1 + 4.85, L1 + 5, "glow_white", "u",
              dens=.4)
        with k.at(x + s * 2, 70.4, L1, 15):
            crate(k, 1.1)


def build(theme=None):
    """`theme` maps an area name to its surface overrides."""
    k = Kit()
    k.slick = theme is not None
    for area, make in (("reactor", reactor_hall), ("cargo", cargo_bay),
                       ("coolant", coolant_hall),
                       ("observation", observation), ("links", links)):
        k.theme = theme(area) if theme else {}
        make(k)
    return k
