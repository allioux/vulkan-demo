"""Layout of Dream Garden. World space is Z-up, in metres.

         tower (0, 84)
  hall ----+----------+
   |       |tunnel    |
 stern   moon head   arches
 head      |          |
  maze --- garden --- sleepy head
"""

import math

from mathutils import Vector

import sculpt
from shapes import Shapes, rounded_rect

WARM, WHITE = (1, .80, .62), (1, .93, .88)
ORANGE, ROSE = (1, .30, .08), (1, .45, .5)
BLUE, VIOLET = (.25, .42, 1), (.6, .5, 1)

AREAS = ("garden", "arches", "maze", "hall", "tower", "links")


def smoothstep(a, b, x):
    t = min(max((x - a) / (b - a), 0), 1)
    return t * t * (3 - 2 * t)


def stairs(k, width, n, run, rise, mat, side="white"):
    """Steps along +Y from the local origin, with low side walls."""
    w = width / 2
    for i in range(n):
        y, z = i * run, i * rise
        top, lip = z + rise, y - .035
        k.quad((-w, y, z), (w, y, z), (w, y, top - .05), (-w, y, top - .05),
               mat)
        k.quad((-w, lip, top - .05), (w, lip, top - .05), (w, lip, top - .012),
               (-w, lip, top - .012), "coping")
        k.quad((-w, lip, top - .012), (w, lip, top - .012),
               (w, lip + .012, top), (-w, lip + .012, top), "coping")
        k.quad((-w, y, top - .05), (w, y, top - .05), (w, lip, top - .05),
               (-w, lip, top - .05), mat)
        k.quad((-w, lip + .012, top), (w, lip + .012, top), (w, y + run, top),
               (-w, y + run, top), mat)
    length, height = n * run, n * rise
    for s in (-1, 1):
        a, b = sorted((s * w, s * (w + .35)))
        prof = [(0, -.6), (length, -.6), (length, height + .5), (0, .5)]
        k.prism(prof, a, b, side)
        cap = [(-.05, .46), (length + .05, height + .46 + .05 * rise / run),
               (length + .05, height + .58), (-.05, .58)]
        k.prism(cap, a - .05, b + .05, "coping")


def garden(k):
    k.area = "garden"

    def height(x, y):
        hill = 4.3 * smoothstep(17, 31, y)
        side = 3.0 * smoothstep(13, 25, abs(x)) * smoothstep(-4, 12, y) * .7
        h = max(hill, side) + .12 * math.sin(x * .9) * math.sin(y * .7)
        corridor = smoothstep(4.6, 2.9, abs(x))
        steps = min(max((y - 20) / 10.4, 0), 1) * 4.3 - .35
        h = h * (1 - corridor) + min(h, steps) * corridor
        flat = max(smoothstep(11, 8, math.hypot(x, y - 8)),
                   smoothstep(4, 2, abs(y - 10)))  # Pools and side paths.
        return h * (1 - flat) - .02

    xs = [-26 + i for i in range(53)]
    k.sheet([[(x, y, height(x, y)) for x in xs] for y in range(-14, 47)],
            "ground", .5)

    def pool(x, y, r):
        k.lathe_at((x, y, 0), [
            (r + .9, -.1), (r + .9, .16), (r + .86, .23), (r + .78, .26),
            (r + .06, .26), (r, .22), (r, .14), (r + .03, .13),
            (r + .03, -.1)], "coping", 72, mats={6: "tile_blue",
                                                 7: "tile_blue"})
        k.disc(x, y, .05, r + .03, "water", 72)

    pool(0, 3.6, 4.6)
    pool(0, 14.2, 3.6)
    for x, y, r, bloom in ((-3.3, 4.9, .42, 1), (-2.6, 5.6, .30, 0),
                           (-3.6, 3.9, .34, 0), (-2.7, 4.3, .24, 0),
                           (3.1, 1.6, .40, 0), (2.5, 1.0, .28, 1),
                           (3.5, 2.5, .26, 0), (-2.3, 15.6, .38, 1),
                           (-1.6, 16.3, .28, 0), (-2.6, 14.7, .24, 0),
                           (2.5, 13.2, .36, 0), (2.0, 12.5, .24, 1)):
        k.lily(x, y, .06, r, bloom)
    # Spawn terrace and paths around the pools.
    k.disc(0, -7, .55, 4.2, "path", 48)
    k.lathe_at((0, -7, 0), [(4.75, -.1), (4.75, .24), (4.72, .27), (4.24, .28),
                            (4.24, .52), (4.20, .56), (4.0, .565)], "coping",
               64)
    for s in (-1, 1):
        k.quad((s * 15.5 - 9.5, 8.6, .06), (s * 15.5 + 9.5, 8.6, .06),
               (s * 15.5 + 9.5, 11.4, .06), (s * 15.5 - 9.5, 11.4, .06),
               "path")
        for y in (8.5, 11.5):
            k.moulding([(s * 15.5 - 9.5, y), (s * 15.5 + 9.5, y)],
                       [(-.11, -.1), (-.11, .10), (-.08, .13), (.08, .13),
                        (.11, .10), (.11, -.1)], "coping")
    with k.at(0, 20, 0):
        stairs(k, 5.2, 16, .65, 4.3 / 16, "path", "path")
    k.box(-3.6, 3.6, 30.4, 37.5, 3.6, 4.3, "path")

    with k.at(0, 46.5, 11.5):
        k.head(sculpt.moon, {"skin": "coral", "eye": "eye_pale",
                             "lips": "lips"}, 13, .6)
    # Violet building folded behind the head.
    for a, b in (((-40, 34), (-5, 62)), ((-5, 62), (37, 47.7))):
        facade(k, a, b, 50)

    k.hedge((-26, -14), (-26, 46), 0, 8, holes=((21.6, 26.4, -.2, 4.2),))
    k.hedge((26, 46), (26, -14), 0, 8, holes=((33.6, 38.4, -.2, 5.3),),
            clear=(33, 39))
    k.hedge((26, -14), (-26, -14), 0, 8)
    for a, b in ((-26, -9), (9, 26)):  # Beside the head.
        k.hedge((a, 46), (b, 46), 3.7, 8.4)

    rng = k.rng
    for x, y, h, lean in (
            (-8.5, 21, 8.5, (1, 0)), (8.8, 20.5, 8, (-.8, 0)),
            (-12, 27, 9.5, (.5, -1)), (12.5, 27, 9, (-.6, -1)),
            (-16.5, 16, 7.5, (1, 0)), (17, 17.5, 8, (-1, .3)),
            (-20, -6, 8, (1.4, 0)), (20.5, -4, 7.5, (-1.5, 0)),
            (-10.5, -11, 7, (.7, 1)), (11, -11, 7.5, (-.8, 1))):
        k.palm(x, y, height(x, y) - .2, h, lean)
    for i, (x, y, s) in enumerate((
            (-7.3, 24.5, 1.9), (7.6, 24.6, 2.3), (-10.2, 17, 1.6),
            (10.6, 15.6, 1.4), (-15, 23, 2.6), (15.4, 23.5, 2.4),
            (-8.3, 5, 1.1), (8.6, 1, 1.0), (-22, 4, 1.8), (22.4, 3, 1.7),
            (-6.5, 30.5, 2.2), (6.8, 30.8, 2.0))):
        k.boulder(x, y, height(x, y) + .2, (s, s * .9, s * .85), i)

    def free(x, y):
        return not (abs(x) < 3.4 and y > 18.5
                    or math.hypot(x, y - 3.6) < 5.9
                    or math.hypot(x, y - 14.2) < 4.9
                    or math.hypot(x, y + 7) < 4.9
                    or 8.2 < y < 11.8 and abs(x) > 5)

    for x, y in ((-5.6, -3.6), (5.6, -3.6), (-6.4, 7.6), (6.4, 7.6),
                 (-5.3, 12.2), (5.3, 12.2), (-14, 12.4), (14, 12.4),
                 (-20.5, 7.7), (20.5, 7.7), (-3.6, 20.2), (3.6, 20.2),
                 (-3.6, 26, ), (3.6, 26)):
        k.mushroom(x, y, height(x, y) - .03)
    k.bench(-7.6, 7.3, .0, 0)
    k.bench(7.6, 12.9, .0, 180)
    for x, y, size in ((-6.2, 1.4, 1.5), (6.3, 5.2, 1.4), (-5.4, 16.8, 1.7),
                       (5.6, 17.4, 1.8), (-4.6, 22.6, 1.6), (4.7, 23.4, 1.7),
                       (-4.9, 29, 2.0), (5.1, 28.6, 2.1), (-9.4, 13.6, 1.6),
                       (9.6, 7.2, 1.5), (-5.2, -9.8, 1.5), (5.4, -9.6, 1.6),
                       (-13, 20.5, 2.1), (13.2, 20, 2.2), (-17, 1, 1.8),
                       (17.2, -1.5, 1.9), (-23, 13.5, 2), (22.5, 19, 2.2)):
        k.broadleaf(x, y, height(x, y) - .05, size)
    for x, y, size in ((-5.9, 6.3, .8), (6.1, 2.4, .8), (-4.9, 11.6, .7),
                       (4.7, 17.3, .8), (-4.2, 18.9, .8), (4.3, 19.2, .7),
                       (-4.3, 24.4, .8), (4.4, 21.6, .9), (-4.9, -4.1, .8),
                       (4.9, -10.9, .8), (-8, 1, .9), (8.4, 9.9 - 2, .8),
                       (-12, 7.2, .9), (12, 13, .9), (-18, 13, .9),
                       (18.3, 7, .9), (-4.5, 27.8, .9), (4.5, 30, .9)):
        k.fern(x, y, height(x, y) - .03, size)
    for _ in range(95):
        x, y = rng.uniform(-24.5, 24.5), rng.uniform(-12.5, 35)
        r = rng.uniform(.6, 1.5)
        if all(free(x + a * r, y + b * r) for a, b in
               ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1))):
            k.bush(x, y, height(x, y) - .1, r, .75, flowers=.05)

    def cover():
        x, y = rng.uniform(-26, 26), rng.uniform(-14, 36)
        if not free(x, y):
            return None
        return Vector((x, y, height(x, y))), Vector((0, 0, 1))

    k.foliage(cover, 9000, .26, droop=-.5, flowers=.006)
    for _ in range(9000):
        x, y = rng.uniform(-25, 25), rng.uniform(-13, 31)
        if free(x, y):
            k.tuft(x, y, height(x, y) - .02, rng.uniform(.14, .34), 4)

    # A single hard key from the upper left, like studio light.
    k.lamp((-21, 6, 30), 1.0, 10500, WARM, (21, 32, -18), spread=75)
    k.lamp((16, -12, 24), 2.5, 1900, (.8, .85, 1), (-15, 20, -24), spread=100)
    k.lamp((0, 44, 33), 4, 3200, BLUE, (0, 12, -6), spread=150)
    k.lamp((0, 38, 7), .6, 60, ORANGE, (0, 1, 0))
    k.lamp((0, 4, 17), 5, 1100, BLUE, (0, -18, -12), spread=140)
    for x in (-22, -15.5, -7.5, 7.5, 15.5, 22):  # Along the south hedge.
        k.mushroom(x, -12.3, height(x, -12.3) - .03, .8, 40)


def facade(k, a, b, height, pitch=3.5, size=2.2):
    """Flat violet wall with a grid of recessed black windows."""
    a, b = Vector((*a, 0)), Vector((*b, 0))
    u, w = (b - a).normalized(), (b - a).length
    n = u.cross(Vector((0, 0, 1)))
    holes = []
    for i in range(int(w / pitch)):
        for j in range(int(height / pitch)):
            s, t = i * pitch + .9, j * pitch + 1
            holes.append((s, s + size, t, t + size))
    if a.y > b.y:  # The tunnel behind the head passes through here.
        holes = [h for h in holes if h[1] < 2 or h[0] > 8.6 or h[2] > 6.5]
        holes.append((2.2, 8.4, 0, 6.5))
    k.plane_holes(a, u, (0, 0, 1), w, height, holes, "facade", .5)
    up = Vector((0, 0, 1))
    for s0, s1, t0, t1 in holes:
        if t0 == 0:
            continue  # The tunnel.
        c = [a + u * s + up * t for s, t in
             ((s0, t0), (s1, t0), (s1, t1), (s0, t1))]
        d = [p - n * .45 for p in c]
        lit = k.rng.random() < .09
        k.quad(*d, "window_lit" if lit else "window_dark", .3, (0, 0, 1, 1))
        m, e = u * ((s0 + s1) / 2), .05
        k.quad(a + m + up * t0 - n * .4 - u * e, a + m + up * t0 - n * .4
               + u * e, a + m + up * t1 - n * .4 + u * e,
               a + m + up * t1 - n * .4 - u * e, "steel", .3)
        mid = up * (t0 + (t1 - t0) * .68)
        k.quad(a + u * s0 + mid - n * .39 - up * e, a + u * s1 + mid - n * .39
               - up * e, a + u * s1 + mid - n * .39 + up * e,
               a + u * s0 + mid - n * .39 + up * e, "steel", .3)
        p = [a + u * (s0 - .1) + up * t0, a + u * (s1 + .1) + up * t0]
        out, low = n * .22, up * .16  # Window sill.
        k.quad(p[0] - low + out, p[1] - low + out, p[1] + out, p[0] + out,
               "facade", .3)
        k.quad(p[0] + out, p[1] + out, p[1] - n * .1, p[0] - n * .1, "facade",
               .3)
        k.quad(p[0] - low, p[1] - low, p[1] - low + out, p[0] - low + out,
               "facade", .3)
        for i in range(4):
            j = (i + 1) % 4
            k.quad(c[i], c[j], d[j], d[i], "facade", .5)


def sleepy_gate(k):
    """The garden's east exit is a drowsy head; its tongue is the ramp."""
    k.area = "garden"
    with k.at(29, 10, 5.1, -90):
        k.head(sculpt.sleepy, {"skin": "pink", "eye": "eye_violet",
                                 "pupil": "eye_pale", "lips": "lips",
                                 "tongue": "tongue"}, 5, .8)
    k.sheet([[(x, y, -.02) for x in (26, 31)] for y in (4, 16)], "ground", .5)
    for i, (x, y, s) in enumerate(((25, 4.6, 1.8), (25, 15.2, 2.0),
                                   (23.5, 16.4, 1.2))):
        k.boulder(x, y, .5, (s, s, s * 1.2), 40 + i)
    for x, y, size in ((23.6, 7.4, 1.5), (23.8, 12.9, 1.6), (26.2, 6.4, 1.8),
                       (26.4, 13.8, 1.7)):
        k.broadleaf(x, y, .5, size)
    k.lamp((12, 2, 11), .6, 1300, WHITE, (14, 8, -5), spread=80)
    k.lamp((30, 10, 4.2), .8, 60, ROSE)


def arches(k):
    """Rows of tiled rings over a canal: the long sightline."""
    k.area = "arches"
    x0, x1, y0, y1 = 38, 52, 2, 70
    for a, b in ((x0, 43.2), (46.8, x1)):
        k.quad((a, y0, 0), (b, y0, 0), (b, y1, 0), (a, y1, 0), "tile_rose")
    k.quad((43.2, y0, -.9), (43.2, y1, -.9), (43.2, y1, 0), (43.2, y0, 0),
           "tile_blue")
    k.quad((46.8, y1, -.9), (46.8, y0, -.9), (46.8, y0, 0), (46.8, y1, 0),
           "tile_blue")
    k.quad((43.2, y0, -.35), (46.8, y0, -.35), (46.8, y1, -.35),
           (43.2, y1, -.35), "water")
    for x, s in ((43.2, -1), (46.8, 1)):  # Kerbs and a darker border.
        k.moulding([(x + s * .13, 6.1), (x + s * .13, 65.9)],
                   [(-.16, -.02), (-.16, .06), (-.13, .09), (.13, .09),
                    (.16, .06), (.16, -.02)], "coping")
        k.quad((x + min(s * .3, s * .9), y0, .006),
               (x + max(s * .3, s * .9), y0, .006),
               (x + max(s * .3, s * .9), y1, .006),
               (x + min(s * .3, s * .9), y1, .006), "tile_trim")
    for a, b in ((y0, 6.1), (65.9, y1)):  # Crossings at both ends.
        k.box(43.2, 46.8, a, b, -.5, .02, "tile_rose", skip="d")
    k.hedge((x0, y0), (x0, y1), 0, 9, holes=((5.6, 10.4, -.2, 4.3),), per=10)
    k.hedge((x1, y1), (x1, y0), 0, 9, per=10)
    k.hedge((x1, y0), (x0, y0), 0, 9, per=10)
    k.plane_holes((x0, y1, 0), (1, 0, 0), (0, 0, 1), x1 - x0, 9,
                  ((4.6, 9.4, -.2, 4.2),), "white")
    outer = rounded_rect(10.6, 12.4, 4.6, 18, -1.6)
    inner = rounded_rect(8.0, 9.8, 3.5, 18, -.3)
    proud = (rounded_rect(10.76, 12.48, 4.68, 18, -1.6),
             rounded_rect(10.28, 12.24, 4.44, 18, -1.6))
    bead = (rounded_rect(8.32, 9.96, 3.66, 18, -.3),
            rounded_rect(7.90, 9.75, 3.45, 18, -.3))
    for i in range(6):
        y = 9 + i * 10.4
        with k.at(45, y):
            k.ring(outer, inner, -.8, .8, "tile_rose")
            with k.hollow():
                for e in (-1, 1):
                    for a, b in (proud, bead):
                        k.ring(a, b, *sorted((e * .76, e * .90)), "tile_trim")

        def over(y=y):  # Ivy that grew over the top.
            t = k.rng.gauss(math.pi / 2, .33)
            r = 4.55
            x = (.7 if math.cos(t) > 0 else -.7) + r * math.cos(t)
            z = 6.25 + r * math.sin(t)
            d = k.rng.uniform(-.95, .95)
            fall = k.rng.random() ** 3 * 1.7 if abs(d) > .8 else 0
            return (Vector((45 + x, y + d, z + .05 - fall)),
                    Vector((math.cos(t), d * (1.5 if fall else .3),
                            math.sin(t))))

        k.foliage(over, 620, .26, droop=.9, flowers=.02)
        k.lamp((45, y + 4.6, 11), 1.6, 620, (1, .72, .68), (0, .5, -1),
               spread=150)
        for s in (-1, 1):
            px = 45 + s * 5.4
            k.planter(px, y + 5.2, 0, 1.35, .75, "tile_rose")
            k.bench(45 + s * 3.25, y + 5.2, 0, 90)
            k.mushroom(45 + s * 6.3, y + 2.4, 0, .8, 30, (1, .5, .5))
            k.sweep([(px, y + 5.2, .5), (px + s * .15, y + 5.1, 2.4),
                     (px - s * .1, y + 5.3, 4.2)], .11, "bark", 7, .5)
            k.crown((px, y + 5.2, 5.1), (1.5, 1.5, 1.6), 230, .42)
    # Blue skylights floating in the dark.
    for i in range(7):
        y = 6 + i * 10
        for s in (-1, 1):
            for a in range(3):
                for b in range(3):
                    cx, cy = 45 + s * 4.5 + (a - 1) * 1.15, y + (b - 1) * 1.15
                    k.quad((cx - .5, cy + .5, 15), (cx + .5, cy + .5, 15),
                           (cx + .5, cy - .5, 15), (cx - .5, cy - .5, 15),
                           "glow_blue", .3, (0, 0, 1, 1))
            cx = 45 + s * 4.5
            for e in range(4):
                o = (e - 1.5) * 1.15
                k.beam((cx + o, y - 1.8, 14.97), (cx + o, y + 1.8, 14.97),
                       .12, .2, "steel", dens=.3)
                k.beam((cx - 1.8, y + o, 14.97), (cx + 1.8, y + o, 14.97),
                       .12, .18, "steel", dens=.3)
    k.lamp((45, 20, 14.5), 8, 700, BLUE)
    k.lamp((45, 52, 14.5), 8, 700, BLUE)


def maze(k):
    """Sunken white labyrinth below glowing balconies."""
    k.area = "maze"
    x0, x1, y0, y1 = -74, -34, -14, 30
    px0, px1, py0, py1, d = -69, -39, -9, 20, -3
    k.plane_holes((x0, y0, 0), (1, 0, 0), (0, 1, 0), x1 - x0, y1 - y0,
                  ((px0 - x0, px1 - x0, py0 - y0, py1 - y0),), "terrazzo")
    k.quad((px0, py0, d), (px1, py0, d), (px1, py1, d), (px0, py1, d),
           "tile_green")
    for a, b in (((px0, py1), (px0, py0)), ((px0, py0), (px1, py0)),
                 ((px1, py0), (px1, py1)), ((px1, py1), (px0, py1))):
        # These face into the pit.
        k.quad((*b, d), (*a, d), (*a, 0), (*b, 0), "white")
    for row in range(5):
        y = -5 + row * 4.9
        for part in range(3):
            a = -67 + part * 10 + (row % 2) * 2.5
            pts = [(a + t * .7, y + 1.5 * math.sin((a + t * .7) * .55
                                                   + row * 1.9))
                   for t in range(11)]
            k.wall_path(pts, .55, d, d + 2.3, "white")
            # Glowing half shells on the walls.
            ex, ey = pts[5]
            a, b = Vector(pts[4]), Vector(pts[6])
            u = (b - a).normalized()
            n = Vector((u.y, -u.x))
            p = Vector((ex, ey)) + n * .28
            shell = [[(p.x + n.x * r * math.sin(t) + u.x * r * math.cos(t),
                       p.y + n.y * r * math.sin(t) + u.y * r * math.cos(t), z)
                      for t in (math.pi * i / 12 for i in range(13))]
                     for r, z in ((.10, d + 1.35), (.30, d + 1.6),
                                  (.32, d + 1.64))]
            shell = [row[::-1] for row in shell]
            k.sheet(shell, "white")
            k.sheet([shell[2], [(q[0] * .5 + p.x * .5, q[1] * .5 + p.y * .5,
                                 q[2] - .03) for q in shell[2]]],
                    "glow_lamp")
            k.lamp((p.x + n.x * .2, p.y + n.y * .2, d + 1.75), .35, 34, ORANGE,
                   (n.x, n.y, .8))
    spots = [(-64, -2.5, 1.9), (-55, -3, 1.6), (-45, -2, 2.0), (-60, 3, 1.5),
             (-49.5, 2.6, 1.7), (-66, 7.4, 1.6), (-55.5, 7.2, 1.5),
             (-43, 7.8, 1.9), (-61, 12.5, 1.9), (-47, 12.8, 1.8)]
    for x, y, r in spots:
        k.planter(x, y, d, r, 1.3)
        k.cypress(x, y, d + 1, k.rng.uniform(5, 7.5), 1.15)
    # Steps down from the garden side and from the west.
    with k.at(-45.2, 10, d, -90):
        stairs(k, 4, 12, .52, .25, "terrazzo")
    with k.at(-62.8, 10, d, 90):
        stairs(k, 4, 12, .52, .25, "terrazzo")
    # Two storeys of bands, neon and round windows on three sides.
    for a, b, holes in (((x0, y0), (x0, y1), ()),
                        ((x1, y0), (x0, y0), ()),
                        ((x1, y1), (x1, y0), ((17.6, 22.4, 0, 4.2),))):
        balcony(k, a, b, holes)
    k.lathe_at((-70.5, -10.5, 0), [(1.6, 0), (1.6, 17), (1.3, 18.2),
                                   (.6, 18.9), (0, 19)], "white", 24)
    for z in range(2, 16, 2):
        k.lathe_at((-70.5, -10.5, z), [(1.63, 0), (1.63, 1.3)], "pupil", 24,
                   dens=.5)
        k.lathe_at((-70.5, -10.5, z - .12), [(1.6, 0), (1.72, .04), (1.72, .1),
                                             (1.6, .14)], "coping", 24)
    # North side: rocks and plants around the stern head.
    k.hedge((x0, y1), (x1, y1), 0, 10,
            holes=((12.6, 27.4, -.2, 10.2),))
    # Niche behind the head, closed around the tunnel.
    k.quad((-61.4, y1, 0), (-46.6, y1, 0), (-46.6, 39.8, 0), (-61.4, 39.8, 0),
           "terrazzo")
    k.hedge((-61.4, y1), (-61.4, 39.8), 0, 10)
    k.hedge((-46.6, 39.8), (-46.6, y1), 0, 10)
    k.hedge((-61.4, 39.8), (-46.6, 39.8), 0, 10, holes=((4.6, 10.2, -.2, 5),))
    with k.at(-54, 37, 7.4):
        k.head(sculpt.stern, {"skin": "lilac", "eye": "eye_fire",
                              "pupil": "pupil", "lips": "mauve"}, 9.5, .65)
    with k.at(-54, 14.5, d):
        stairs(k, 4.4, 12, .46, .25, "red_step", "red_step")
    k.quad((-56.2, 20, .04), (-51.8, 20, .04), (-51.8, 31, .04),
           (-56.2, 31, .04), "red_step")
    for i, (x, y, s) in enumerate((
            (-63.5, 29, 3.2), (-44.6, 29.2, 3.4), (-66.5, 27.5, 2.2),
            (-41, 27.6, 2.4), (-60.5, 27.4, 1.6), (-47.6, 27.3, 1.7))):
        k.boulder(x, y, .6, (s, s * .8, s * 1.15), 60 + i)
        k.bush(x + 1.2, y - 1.9, 0, 1.3)
    for x in (-69.5, -62, -46, -38.5):
        k.bush(x, 24.5, 0, 1.5)
        k.broadleaf(x + 1.9, 24.2, 0, 1.5)
        k.mushroom(x - 1.8, 22.2, 0, .9, 30, ORANGE)
    for x, y, deg in ((-71.5, 2, 90), (-71.5, 14, 90), (-36.6, 0, -90),
                      (-36.6, 16.5, -90), (-61, -11.6, 0), (-47, -11.6, 0)):
        k.bench(x, y, 0, deg, 2.6)
    for x, y in ((-72, 8, ), (-72, -4), (-36.3, 5), (-66, -12), (-54, -12),
                 (-42, -12)):
        k.planter(x, y, 0, .75, .7)
        k.fern(x, y, .6, .9, 9)
    k.lamp((-66, 8, 19), .8, 2700, (.86, .84, 1), (12, 22, -10), spread=75)
    k.lamp((-54, 26, .8), 1.5, 160, ORANGE, (0, .7, 1), spread=150)
    k.lamp((-54, 2, 22), 4, 2100, (1, .78, .8), (0, 0, -1), spread=120)


def balcony(k, a, b, holes):
    a, b = Vector((*a, 0)), Vector((*b, 0))
    u, w = (b - a).normalized(), (b - a).length
    n = u.cross(Vector((0, 0, 1)))
    up = Vector((0, 0, 1))
    k.plane_holes(a, u, up, w, 11, holes, "plum", .6)

    def strip(z0, z1, out, mat, gap=None):
        spans = [(0, w)]
        if gap:
            spans = [(0, gap[0]), (gap[1], w)]
        for s0, s1 in spans:
            k.quad(a + u * s0 + up * z0 + n * out, a + u * s1 + up * z0
                   + n * out, a + u * s1 + up * z1 + n * out,
                   a + u * s0 + up * z1 + n * out, mat)

    def slab(z0, z1, out, mat):
        strip(z0, z1, out, mat)
        line = [a + up * z0 + n * out, b + up * z0 + n * out]
        for z in (.0, .38, .76, 1.08):  # Fluted front with a coping.
            k.moulding(line, [(-.0, z), (-.09, z + .03), (-.09, z + .11),
                              (0, z + .14)],
                       "coping" if z > 1 else mat, caps=False, dens=.8)
        k.quad(a + up * z1 + n * out, b + up * z1 + n * out, b + up * z1,
               a + up * z1, mat)
        k.quad(a + up * z0, b + up * z0, b + up * z0 + n * out,
               a + up * z0 + n * out, mat)

    for z in (4.6, 9.4):
        slab(z, z + 1.2, 1.6, "white")
        strip(z - .32, z - .12, .08, "glow_orange")
        strip(z + 1.3, z + 1.5, .08, "glow_orange")
        k.handrail([a + up * (z + 1.2) + n * 1.42, b + up * (z + 1.2)
                    + n * 1.42], .9, 2)
        for i in range(int(w / 3.2)):  # Plants spilling over the edge.
            s = i * 3.2 + k.rng.uniform(.6, 2.6)
            at = a + u * s + up * (z + 1.1) + n * 1.25
            k.bush(at.x, at.y, at.z, .55, .8, 46, .06)
        for i in range(int(w / 8)):
            c = a + u * (i * 8 + 4) + up * (z - .5) + n * .9
            k.lamp(c, .8, 70, ORANGE, (0, 0, -1), spread=170)
    for z in (1.6, 7.4):
        for i in range(int(w / 4.4)):
            s = (i + .5) * 4.4
            if any(h[0] - 1 < s < h[1] + 1 and z < h[3] for h in holes):
                continue
            c = a + u * s + up * z + n * .05
            k.porthole(c, u, 1.15 if z > 4 else .8, .6 if z > 4 else .8,
                       "glow_amber" if (i * 7) % 3 else "window_dark")


def hall(k):
    """Orange discs above and below, white trunks between."""
    k.area = "hall"
    x0, x1, y0, y1, top = -74, -34, 48, 92, 9
    k.quad((x0, y0, 0), (x1, y0, 0), (x1, y1, 0), (x0, y1, 0), "terrazzo")
    k.quad((x0, y1, top), (x1, y1, top), (x1, y0, top), (x0, y0, top),
           "ceiling")
    for a, b, holes in (((x0, y0), (x0, y1), ()),
                        ((x0, y1), (x1, y1), ()),
                        ((x1, y1), (x1, y0), ((5.6, 10.4, -.2, 4.2),)),
                        ((x1, y0), (x0, y0), ((17.6, 22.4, -.2, 4.2),))):
        a, b = Vector((*a, 0)), Vector((*b, 0))
        u, w = (b - a).normalized(), (b - a).length
        for z0, z1, mat in ((0, 4.2, "dark_green"), (4.2, 9, "sage")):
            part = [(h[0], h[1], h[2] - z0, h[3] - z0) for h in holes]
            k.plane_holes(a + Vector((0, 0, z0)), u, (0, 0, 1), w, z1 - z0,
                          part, mat, .6)
    rng = k.rng
    line = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    k.moulding(line, [(.01, 9), (.22, 8.96), (.22, 8.8), (.12, 8.72),
                      (.12, 8.6), (.01, 8.55)], "white", closed=True)
    for gap in (((x0, y1), (x0, y0), (-56.6, y0)),
                ((-51.4, y0), (x1, y0), (x1, 81.4)),
                ((x1, 86.6), (x1, y1), (x0, y1))):
        k.moulding(gap, [(.01, 4.38), (.09, 4.34), (.09, 4.12), (.05, 4.08),
                         (.01, 4.08)], "brass", dens=.6)
        k.moulding(gap, [(.01, .30), (.05, .28), (.08, .24), (.08, 0)],
                   "coping")
    for i in range(9):  # Fins break up the long walls.
        y = y0 + 2.5 + i * 4.9
        if abs(y - 84) > 3:
            k.box(x1 - .2, x1, y - .1, y + .1, 4.38, 8.6, "white", skip="rud")
        k.box(x0, x0 + .2, y - .1, y + .1, 4.38, 8.6, "white", skip="lud")
    for i in range(8):
        x = x0 + 2.5 + i * 5
        k.box(x - .1, x + .1, y1 - .2, y1, 4.38, 8.6, "white", skip="bud")
        k.box(x - .1, x + .1, y0, y0 + .2, 4.38, 8.6, "white", skip="fud")
    for x, y, r in ((-65, 57, 4), (-54, 62, 3.4), (-43, 56, 3.8),
                    (-60, 70, 4.2), (-46, 69, 4.0), (-67, 80, 3.6),
                    (-54, 80, 4.4), (-41, 78, 2.8)):
        k.disc(x, y, .016, r, "poured", 64)
        k.lathe_at((x, y, 0), [(r + .09, 0), (r + .07, .022), (r, .022),
                               (r - .01, .01)], "brass", 64, dens=.6)
    for i in range(4):
        for j in range(5):
            x, y = -69 + i * 10, 52.5 + j * 9 - (i % 2) * 1.5
            k.lathe_at((x, y, top - .62), [
                (2.36, .08), (2.36, 0), (2.50, 0), (2.56, .05), (2.56, .2),
                (2.74, .26), (2.95, .44), (2.95, .52), (3.12, .55),
                (3.12, .63)], "white", 48, mats={4: "glow_orange"}, dens=.7)
            k.glow_disc(x, y, top - .56, 2.37, "glow_amber", 48)
            k.lamp((x, y, top - .6), 4, 150, (1, .66, .46), spread=160)
    for x in (-64, -44):
        for y in (64, 76):
            k.lathe_at((x, y, 0), [
                (.95, 0), (.95, .22), (.90, .28), (.74, .32), (.70, .42),
                (.65, .48), (.65, 8.1), (.70, 8.16), (.70, 8.3), (.80, 8.4),
                (1.15, 8.85), (1.15, top)], "pink_wall", 40,
                mats={0: "coping", 1: "coping", 2: "coping", 7: "brass"})
            for a in range(4):
                t = math.pi / 2 * a + math.pi / 4
                k.bench(x + 1.7 * math.cos(t), y + 1.7 * math.sin(t), 0,
                        math.degrees(t) + 90, 1.6, "white", "orange")
    for x, y in ((-70, 64), (-59, 53.5), (-49, 62), (-38.5, 63.5),
                 (-71, 74), (-55, 72.5), (-38, 71), (-61, 86), (-47, 86)):
        k.planter(x, y, 0, 2.1, .6)
        bend = rng.uniform(-.3, .3)
        rows = []
        phase = rng.uniform(0, 6)
        for t in (i / 2.5 for i in range(21)):
            z = .4 + t * .5
            r = .3 + .42 * math.exp(-t * 1.1) + .22 * smoothstep(6, 8, t)
            rows.append([(x + bend * math.sin(t * .6) + g * math.cos(a),
                          y + g * math.sin(a), z)
                         for a, g in (
                (a, r * (1 + .10 * math.sin(4 * a + t * .5 + phase)
                         + .055 * math.sin(9 * a - t * .7)
                         + .03 * math.sin(17 * a + t)))
                for a in (2 * math.pi * s / 44 for s in range(45)))])
        k.sheet(rows, "trunk")
        for s in range(5):
            a = 2 * math.pi * s / 5
            k.sweep([(x, y, 4), (x + .8 * math.cos(a), y + .8 * math.sin(a),
                                 5.4)], .14, "trunk", 9)
            k.sweep([(x + .5 * math.cos(a), y + .5 * math.sin(a), 4.9),
                     (x + 1.5 * math.cos(a + .4), y + 1.5 * math.sin(a + .4),
                      6.3)], .06, "trunk", 7)
        for s in range(6):
            a = 1.05 * s + phase
            k.fern(x + 1.45 * math.cos(a), y + 1.45 * math.sin(a), .4, .6, 6)
        k.crown((x, y, 6.2), (2.3, 2.3, 1.7), 900, .42)
    # Rose arch on the far wall, echoing the corridors.
    for r, mat, off in ((3.2, "pink_wall", .06), (2.6, "glow_pink", .1),
                        (2.3, "pink_wall", .14)):
        pts = [(-54 - r, y1 - off, .02), (-54 + r, y1 - off, .02)]
        pts += [(-54 + r * math.cos(t), y1 - off,
                 2 + r * math.sin(t)) for t in
                (math.pi * i / 20 for i in range(21))]
        k.poly(pts, mat)


def tower(k):
    """Tall shaft ringed with glowing alcoves; a ramp climbs inside."""
    k.area = "tower"
    cx, cy, r, n = 0, 84, 16, 48
    with k.at(cx, cy):
        k.disc(0, 0, 0, r, "tile_blue", 48)

        def ring(z0, z1, r0, r1, mat, doors=False):
            def at(i, rr, z):
                a = 2 * math.pi * i / n
                return (rr * math.cos(a), rr * math.sin(a), z)
            runs = [(0, n)]
            if doors:  # Openings towards +X, -X, and -Y.
                runs = [(1, 23), (25, 35), (37, 47)]
            for i0, i1 in runs:
                k.sheet([[at(i, r1, z1) for i in range(i0, i1 + 1)],
                         [at(i, r0, z0) for i in range(i0, i1 + 1)]],
                        mat, .7)

        ring(0, 4.2, r, r, "tower_low", True)
        ring(4.2, 20, r, r, "tower_low")
        ring(20, 46, r, r, "tower_high")
        ring(46, 62, r, 9, "tower_high")
        k.disc_down(0, 0, 62, 9.1, "pupil")

        def cornice(z, mat, rr=r, deep=.28, wall=True):
            prof = [(0, z), (deep * .5, z + .05), (deep, z + .18),
                    (deep, z + .34), (deep * .8, z + .4), (0, z + .42)]
            for (d0, z0), (d1, z1) in zip(prof, prof[1:]):
                k.sheet([[(q * math.cos(a), q * math.sin(a), h) for a in
                          (2 * math.pi * i / 96 for i in range(97))]
                         for q, h in ((rr - d1, z1), (rr - d0, z0))], mat, .7)

        for z in (23.4, 27.5, 31.6, 35.7, 39.8, 43.9):
            cornice(z, "coping")

        def climb(deg):  # Height of the ramp, in turns from its foot.
            return (deg + 76) / 360 * 2 * math.pi * 14.6 * .24

        last = 470
        angles = [-76 + 6 * i for i in range((last + 76) // 6 + 1)]

        def rail(rr, dz):
            return [(rr * math.cos(math.radians(a)),
                     rr * math.sin(math.radians(a)), climb(a) + dz)
                    for a in angles]

        inner, outer = 13.3, 15.98
        k.sheet([rail(inner, 0)[::-1], rail(outer, 0)[::-1]], "terrazzo")
        k.sheet([rail(outer, -.5)[::-1], rail(inner, -.5)[::-1]], "white")
        k.sheet([rail(inner, -.5)[::-1], rail(inner, .55)[::-1]], "white")
        k.sheet([rail(inner + .25, 0), rail(inner + .25, .55)], "white")
        k.sheet([rail(inner, .55)[::-1], rail(inner + .25, .55)[::-1]],
                "white")
        k.sheet([rail(inner - .02, .06)[::-1], rail(inner - .02, .2)[::-1]],
                "glow_orange")
        k.sheet([rail(inner - .05, .55)[::-1], rail(inner - .05, .62)[::-1]],
                "coping")
        k.sheet([rail(inner - .05, .62)[::-1], rail(inner + .3, .62)[::-1]],
                "coping")
        k.sheet([rail(inner + .3, .62)[::-1], rail(inner + .3, .55)[::-1]],
                "coping")
        with k.hollow():
            k.handrail([Vector(p) for p in rail(inner + .12, .62)], .5, 1.5)
        for level in range(10):
            z = 5.4 + level * 4.1
            for i in range(24):
                deg = i * 15 + 7.5
                near = [climb(d) for d in (deg - 360, deg, deg + 360)
                        if -84 <= d <= last + 8]
                if any(-3.2 < z - c < 3.1 for c in near) and z < 20:
                    continue
                with k.at(deg=deg + 90):
                    alcove(k, r - .06, z)
            if level % 2 == 0:
                k.lamp((0, 0, z + 4), 7, 420, ORANGE, (0, 0, -1),
                       spread=170)
        # Zigzag ridges on the floor, clear of the three entrances.
        rng = k.rng
        beds = [(-7, 5), (6, 7), (-4, -6), (7.5, -5), (0, 10.5), (-10, -3),
                (1.5, 1.5)]
        for i in range(-5, 6):
            for j in range(-5, 6):
                x, y = i * 2.3, j * 2.3
                if math.hypot(x, y) > 12 or abs(x) < 1.6 and y < -3 \
                        or abs(y) < 1.6 and abs(x) > 5 \
                        or any(math.hypot(x - a, y - b) < 2.6
                               for a, b in beds):
                    continue
                if rng.random() < .5:
                    ends, top = ((x - 1.3, y), (x + 1.3, y)), .55
                else:
                    ends, top = ((x, y - 1.3), (x, y + 1.3)), .551
                k.moulding(ends, [(-.22, 0), (-.22, .08), (-.19, .10),
                                  (-.19, top - .06), (-.24, top - .04),
                                  (-.24, top), (.24, top), (.24, top - .04),
                                  (.19, top - .06), (.19, .10), (.22, .08),
                                  (.22, 0)], "orange")
                a, b = (Vector((*e, top)) for e in ends)
                k.foliage(lambda: (a.lerp(b, rng.random()) + Vector(
                    (rng.gauss(0, .07), rng.gauss(0, .07),
                     rng.uniform(0, .16))), Vector(
                    (rng.gauss(0, .5), rng.gauss(0, .5), 1))), 60, .17,
                    droop=-.3, flowers=.02)
        for x, y in beds:
            k.planter(x, y, 0, 1.3, .6)
            k.cypress(x, y, .4, rng.uniform(7, 11), 1.1)
        k.lamp((0, -4, 40), 1.5, 9000, (.72, .8, 1), (0, .12, -1), spread=80)


def alcove(k, r, z, w=1.5, h=2.3):
    """Arched glowing niche on a wall at local y = -r, facing the centre."""
    curve = [(-w / 2, z), (w / 2, z)]
    curve += [(w / 2 * math.cos(t), z + h - w / 2 + w / 2 * math.sin(t))
              for t in (math.pi * i / 8 for i in range(9))]
    k._add([(-x, r * -1, q) for x, q in curve],
           [(x + w / 2, q - z) for x, q in curve],
           [(0, j, j + 1) for j in range(1, len(curve) - 1)], "glow_alcove",
           .7, False, [(.5 + x / w, (q - z) / h) for x, q in curve])
    hood = curve[2:]
    # Raised frame and a rounded sill below the opening.
    wide = [(x * 1.14, z + (q - z) * 1.05) for x, q in curve[1:] + curve[:1]]
    slim = curve[1:] + curve[:1]
    with k.hollow():
        k.sheet([[(x, -r + .10, q) for x, q in slim],
                 [(x, -r + .10, q) for x, q in wide]], "coping", .6)
        k.sheet([[(x, -r + .10, q) for x, q in wide],
                 [(x, -r - .05, q) for x, q in wide]], "coping", .6)
        k.sheet([[(x, -r, q) for x, q in slim],
                 [(x, -r + .10, q) for x, q in slim]], "coping", .6)
        bowl = [[(-w * .62 * c * math.cos(t), -r + .38 * c * math.sin(t),
                  z + dz) for t in (math.pi * i / 12 for i in range(13))]
                for c, dz in ((.05, -.42), (.45, -.34), (.8, -.18), (1, 0),
                              (1, .05))]
        bowl = [row[::-1] for row in bowl]
        k.sheet(bowl, "tower_low", .6)
        k.sheet([bowl[-1], [(p[0], -r, p[2]) for p in bowl[-1]]],
                "coping", .6)
    with k.hollow():  # Hood; only its inside can be seen from below.
        k.sheet([[(x, -r, q) for x, q in hood],
                 [(x, -r + .7 * math.sin(math.pi * i / 8) + .12, q)
                  for i, (x, q) in enumerate(hood)]], "tower_low")
        # Its top shows from the ramp.
        k.sheet([[(x * 1.03, -r + .73 * math.sin(math.pi * i / 8) + .12,
                   q + .03) for i, (x, q) in enumerate(hood)],
                 [(x * 1.03, -r, q + .03) for x, q in hood]], "tower_low")


def links(k):
    k.area = "links"
    k.tunnel([(0, 49.6, 4.3), (0, 51, 4.3), (0, 65, 0), (0, 68.4, 0)],
             throat=("coral", 2.5))
    k.tunnel([(-15.6, 84, 0), (-34, 84, 0)], mat="tile_blue_pale",
             color=(.7, .75, 1), lamp="glow_white")
    bend = [(38 + 7 * math.sin(t), 77 + 7 * math.cos(t), 0)
            for t in (math.pi / 2 * i / 8 for i in range(9))]
    k.tunnel([(15.6, 84, 0), *bend, (45, 70, 0)], mat="tile_amber",
             color=(1, .55, .25), lamp="glow_amber")
    k.tunnel([(30.2, 10, .2), (38, 10, 0)], throat=("pink", .6))
    k.tunnel([(-26, 10, 0), (-34, 10, 0)], mat="tile_amber",
             color=(1, .55, .25), lamp="glow_amber")
    k.tunnel([(-54, 39.3, .2), (-54, 48, 0)], mat="tile_red",
             color=(1, .3, .2), lamp="glow_orange", throat=("lilac", 1))


def build():
    k = World()
    for part in (garden, sleepy_gate, arches, maze, hall, tower, links):
        part(k)
        print(f"{part.__name__}: {len(k.islands)} islands so far", flush=True)
    return k


class World(Shapes):
    def disc_down(self, x, y, z, r, mat, n=36):
        self.poly([(x + r * math.cos(-2 * math.pi * i / n),
                    y + r * math.sin(-2 * math.pi * i / n), z)
                   for i in range(n)], mat, .5)


# Light of the sky, and how much the contrast of the lamps is kept.
NIGHT, NIGHT_POWER, CONTRAST = (.62, .66, 1), .08, .6

# Camera and target of each preview.
VIEWS = {
    "spawn": ((0, -5.5, 2.4), (0, 1.5, 1.5)),
    "garden": ((0, -9, 3.5), (0, 30, 9)),
    "moon": ((-6, 20, 7), (1, 40, 10)),
    "sleepy": ((12, 6, 3), (27, 10.5, 5)),
    "arches": ((45, 3.5, 2.6), (45, 40, 4)),
    "maze": ((-42, -8, 4), (-60, 20, 1)),
    "stern": ((-54, 5, 1.5), (-54, 36, 7)),
    "hall": ((-70, 52, 2), (-45, 80, 3)),
    "tower": ((3, 71, 2), (-3, 90, 12)),
    "shaft": ((0, 84, 2), (.5, 85, 40)),
    "tunnel": ((0, 50, 5.5), (0, 66, 2)),
    "pool": ((-7.6, -1.5, 1.7), (1.5, 6, .3)),
    "stairs": ((1.2, 17.5, 1.9), (-2.5, 27, 3)),
    "canal": ((40.5, 15, 1.7), (47, 25, 1.5)),
    "pit": ((-58, 2, -1.3), (-48, 12, -1)),
    "trunk": ((-62, 60, 1.7), (-58.5, 53, 2.6)),
    "ramp": ((13, 84, 2.5), (-9, 96, 8)),
    "outside": ((40, -110, 120), (-5, 40, 0)),
}

# Sound, position, and the distances at which it is loudest and silent.
SOUNDS = [
    ("night", None, None),
    ("crickets", (-20, 18, 2), (3, 24)),
    ("crickets", (19, -7, 1.5), (3, 22)),
    ("pool", (0, 8, .4), (3, 20)),
    ("pool", (45, 20, 0), (3, 22)),
    ("pool", (45, 52, 0), (3, 22)),
    ("choir", (0, 40, 8), (5, 32)),
    ("snore", (28, 10, 3), (2, 17)),
    ("murmur", (-54, 35, 4), (4, 24)),
    ("theremin", (-54, 2, 5), (6, 32)),
    ("glass", (45, 36, 7), (8, 38)),
    ("organ", (-54, 70, 5), (10, 34)),
    ("spiral", (0, 84, 16), (8, 36)),
]
