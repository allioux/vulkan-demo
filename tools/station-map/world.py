"""The space station, in metres. Three decks: L0, L1 (spawn), and L2.

                 observation deck
        +-------------- D ---------------+
        |               |                |
     coolant ------- reactor -------- cargo bay
        C       (L0 and L1)  A           B
"""

import math

from parts import (AMBER, BLUE, CYAN, GREEN, MINT, RED, SKY, WARM, WHITE, X, Y,
                   Z, Station, Vector, rect)

L0, L1, L2 = -4.4, 0.6, 5.6  # The demo spawns at (0, -5.5, 2.4), facing +Y.


def circle(r, n, z=None, start=0.0):
    pts = [(r * math.cos(start + 2 * math.pi * i / n),
            r * math.sin(start + 2 * math.pi * i / n)) for i in range(n)]
    return pts if z is None else [(x, y, z) for x, y in pts]


# -- A: reactor hall -------------------------------------------------------
def reactor_hall(k):
    top = 13.6
    k.paint("reactor")
    k.room(-17, 17, -8, 38, L0, top, WHITE, bays=(6, 8),
           e=[(15, 19, L1, L1 + 3.6, "CARGO BAY"), (4.2, 7.8, L0, L0 + 3.4, "")],
           w=[(15, 19, L1, L1 + 3.6, "COOLANT"), (4.2, 7.8, L0, L0 + 3.4, "")],
           n=[(-2.5, 2.5, L1, L1 + 3.8, ""), (-2, 2, L2, L2 + 3.6, "")])
    k.vault(-17, 17, -8, 38, top, 8, WHITE, (-9, 9), 1000, open_at=17)

    k.fill(-17, 17, 0, 38, L0, 11, 45, (.75, .88, 1))

    # Balcony with a sealed airlock behind the player.
    k.slab(-17, 17, -8, 0, L1, RED, top="floor")
    k.lamp((0, -3.2, 8.5), 1.2, 330, WHITE, (0, .12, -1), spread=52)
    airlock(k)
    k.lamp((0, -4, L1 - .8), 1, 170, RED, spread=150)
    for s in (-1, 1):
        k.lamp((s * 9, -4, L1 - .8), 1, 150, AMBER, spread=150)
        a, b = sorted((s * 4.4, s * 12.5))
        k.rail((a, -.12, L1), (b, -.12, L1))
        for x in (4.9, 10.7):
            k.post(s * x, -.7, L0, L1 - .45)
        for x in (7.6, 10.2):
            with k.at(s * x, -6.6, L1):
                k.console("screen0" if x < 9 else "screen3")
        with k.at(s * 8.0, -4.6, L1, 180 + 20 * s):
            k.chair()
        for x, y, z, a, q, m in ((14.3, -5.2, 0, 12, 1.5, "case"),
                                 (13.0, -6.4, 0, 35, 1.1, "case_sand"),
                                 (14.4, -5.3, 1.34, 40, 1.0, "case_sand")):
            with k.at(s * x, y, L1 + z, a * s):
                k.case(q, m)

    with k.at(0, 8, L0, 180):
        k.stairs(8, 25)
    for s in (-1, 1):  # Plinths that carry a lamp beside the staircase.
        k.block(s * 5.2 - .5, s * 5.2 + .5, 7.4, 8.4, L0, L0 + 1.3, "trim",
                .16, bevel=.06)
        k.block(s * 5.2 - .3, s * 5.2 + .3, 7.6, 8.2, L0 + 1.3, L0 + 1.55,
                "glow_amber", .1, edge="dark")
        k.lamp((s * 5.2, 7.9, L0 + 1.9), .4, 40, AMBER, kind="POINT")

    for s in (-1, 1):  # Side walkways, bridges, and flights to L2.
        a, b = sorted((s * 12.5, s * 17))
        k.slab(a, b, 0, 32, L1, AMBER)
        x = s * 12.62
        k.rail((x, 0, L1), (x, 15.4, L1))
        k.rail((x, 18.6, L1), (x, 31.9, L1))
        for y in (3.5, 11.5, 22.5, 30.5):
            k.post(s * 13.1, y, L0, L1 - .45)
        a, b = sorted((s * 7.2, s * 12.5))
        k.slab(a, b, 15.5, 18.5, L1)
        for y in (15.62, 18.38):
            k.rail((s * 7.5, y, L1), (s * 12.5, y, L1))
        with k.at(s * 15.7, 23.6, L1):
            k.stairs(1.8, 25, rails=(s > 0, s < 0), solid=False)
        a, b = sorted((s * 12.5, s * 17))
        k.slab(a, b, 31.6, 38, L2)
        k.rail((s * 12.62, 31.72, L2), (s * 14.5, 31.72, L2))
        k.rail((s * 12.62, 31.72, L2), (s * 12.62, 34.0, L2))
        with k.at(s * 15.9, 14, L0, 90 * s):
            k.console("screen2")
        for i, (dx, dy) in enumerate(((0, 0), (.8, .25), (.25, .85))):
            with k.at(s * (14.4 + dx), 24.4 + dy, L0):
                k.canister(("pipe", "copper", "pipe")[i])
        for y, z, a, q, m in ((28, 0, 8, 1.7, "case"),
                              (28.1, 1.5, 30, 1.1, "case_sand")):
            with k.at(s * 15.0, y, L0 + z, a):
                k.case(q, m)
        for y in (-4, 21):  # Warm pools of light along the edges.
            k.lamp((s * 15, y, L1 + 5.4), .8, 260, WARM, (-s * .25, 0, -1),
                   spread=80)
    k.slab(-17, 17, 32, 38, L1, CYAN)
    k.rail((-12.5, 32.12, L1), (12.5, 32.12, L1))
    k.slab(-12.5, 12.5, 34, 38, L2, CYAN)
    k.rail((-12.6, 34.12, L2), (12.6, 34.12, L2))
    for x in (-6.3, 6.3):
        k.post(x, 34.7, L1, L2 - .45)
        k.post(x, 32.8, L0, L1 - .45)
    with k.at(0, 34, 0, 180):
        k.sign(0, 0, L2 - 1.25, 3.2, .8, "OBSERVATION")
    with k.at(0, 17, 0):
        reactor(k, top)


def airlock(k):
    with k.at(0, -8, L1):
        k.relief([(-4.2, 0), (-4.2, 4.2), (-3.1, 5.3), (3.1, 5.3), (4.2, 4.2),
                  (4.2, 0), (2.9, 0), (2.9, 3.5), (2.1, 4.3), (-2.1, 4.3),
                  (-2.9, 3.5), (-2.9, 0)], 0, 1.1, "trim", bevel=.1)
        for s in (-1, 1):  # Two leaves that meet in a zigzag.
            k.relief([(s * 2.95, .05), (s * 2.95, 4.3), (s * .05, 4.3),
                      (s * .05, 2.9), (s * .55, 2.4), (s * .55, 1.7),
                      (s * .05, 1.2), (s * .05, .05)], 0, .62, "wall",
                     bevel=.06)
            k.relief(rect(min(s * 1.0, s * 2.5), max(s * 1.0, s * 2.5), .5,
                          1.35, .15), .62, .08, "hazard")
            k.relief(rect(min(s * 1.0, s * 2.5), max(s * 1.0, s * 2.5), 2.6,
                          3.7, .2), .62, .08, "wall2")
            k.strip(s * 3.55 - .1, s * 3.55 + .1, .8, 3.6, 1.1, RED)
            k.lamp((s * 3.5, 2.6, 3.2), .5, 45, RED, (-s * .3, -.2, -1))
        k.relief(rect(-.5, .5, 1.55, 2.55, .29), 0, .78, "trim", bevel=.08)
        k.box(-.2, .2, .78, .8, 1.95, 2.15, "glow_red", "f", dens=.4)
        k.sign(0, 1.1, 4.5, 2.2, .55, "AIRLOCK")


def reactor(k, top):
    """Plasma column between a stepped base and a crown in the ceiling."""
    base = [(5.6, 0), (5.6, .35), (5.45, .5), (4.9, .5), (4.75, .65),
            (4.75, 1.0), (4.2, 1.35), (3.6, 1.35), (3.45, 1.5), (3.45, 2.3),
            (2.9, 2.9), (2.3, 2.9), (2.2, 3.0), (2.2, 3.45), (2.05, 3.6),
            (1.25, 3.6)]
    k.lathe([(r, L0 + z) for r, z in base], "trim", 40,
            mats={0: "hazard", 1: "edge", 3: "edge", 4: "wall2", 5: "edge",
                  7: "edge", 8: "fins", 9: "edge", 11: "edge", 13: "edge"})
    lo, hi = L0 + 3.6, 9.8
    k.sheet([[(1.25 * math.cos(a), 1.25 * math.sin(a), z)
              for a in (2 * math.pi * i / 32 for i in range(33))]
             for z in (lo, hi)], "glow_core", .5)
    crown = [(1.25, 9.8), (2.2, 9.8), (2.35, 9.95), (2.35, 10.4), (3.1, 11.0),
             (3.1, 11.5), (3.3, 11.7), (4.6, 12.2), (4.75, 12.4),
             (4.75, top)]
    k.lathe(crown, "trim", 40, mats={1: "edge", 3: "wall2", 4: "fins",
                                     5: "edge", 7: "edge", 8: "wall2"})
    for z in (.9, 3.5, 6.1, 8.5):  # Field coils.
        k.lathe([(1.7, z), (2.1, z), (2.35, z + .16), (2.35, z + .22)],
                "dark", 36, mats={2: "edge"})
        k.lathe([(2.35, z + .22), (2.35, z + .44)], "glow_cyan", 36, .4)
        k.lathe([(2.35, z + .44), (2.35, z + .5), (2.1, z + .66),
                 (1.7, z + .66), (1.7, z)], "dark", 36, mats={0: "edge"})
    for i in range(6):
        with k.at(deg=30 + i * 60):
            k.rib([(-.16, L0 + 3.2), (.16, L0 + 3.2), (.16, 10.2),
                   (-.16, 10.2)], 2.3, 2.62, "wall2")
            k.rib([(-.55, L0 + .4), (.55, L0 + .4), (.34, L0 + 3.7),
                   (-.34, L0 + 3.7)], 2.5, 3.9, "trim", bevel=.08)
            k.box(3.9, 3.93, -.09, .09, L0 + 1.9, L0 + 3.2, "glow_cyan",
                  "l", dens=.4)
    for i in range(6):  # Hoses from the base to sockets in the floor.
        with k.at(deg=i * 60):
            for d in (-.55, 0, .55):
                k.pipe([(4.5, d, L0 + .85), (5.9, d, L0 + .85),
                        (5.9, d, L0 - .1)], .17, "hose" if d else "pipe", .6)
            k.block(5.45, 6.35, -.95, .95, L0, L0 + .14, "trim", .15)
    for i in range(8):  # Ducts that fan out below the ceiling.
        with k.at(deg=22.5 + i * 45):
            k.pipe([(3.0, 0, 11.95), (11.0, 0, 11.95), (11.0, 0, top)], .36,
                   "steel", 1.0, 2.4, 16)
    # Ring walkway.
    n, ri, ro = 32, 4.3, 7.6

    def pt(r, i, z):
        a = 2 * math.pi * i / n
        return Vector((r * math.cos(a), r * math.sin(a), z))
    for i in range(n):
        a, b = i, i + 1
        k.quad(pt(ri, a, L1), pt(ro - .05, a, L1), pt(ro - .05, b, L1),
               pt(ri, b, L1), "tread")
        k.quad(pt(ro - .05, a, L1), pt(ro, a, L1 - .05), pt(ro, b, L1 - .05),
               pt(ro - .05, b, L1), "edge", .6)
        k.quad(pt(ro, a, L1 - .4), pt(ro, b, L1 - .4), pt(ro, b, L1 - .05),
               pt(ro, a, L1 - .05), "hazard")
        k.quad(pt(ri, b, L1 - .4), pt(ri, a, L1 - .4), pt(ri, a, L1),
               pt(ri, b, L1), "trim")
        k.quad(pt(ri, b, L1 - .4), pt(ro, b, L1 - .4), pt(ro, a, L1 - .4),
               pt(ri, a, L1 - .4), "wall2", .6)
        k.rail(pt(ri + .1, a, L1), pt(ri + .1, b, L1), 2)
        # Openings towards both bridges.
        if all(abs(math.sin(math.pi * (i + .5 - c) / n)) > .17
               for c in (0, n / 2)):
            k.rail(pt(ro - .12, a, L1), pt(ro - .12, b, L1), 2)
        if i % 2:
            k.beam(pt(5.9, i + .1, L1 - .44), pt(5.9, i + .9, L1 - .44), .24,
                   .08, "glow_cyan", dens=.4)
    for i in range(4):
        with k.at(deg=45 + i * 90):
            k.rib([(-.42, L0), (.42, L0), (.3, L1 - .4), (-.3, L1 - .4)], 6.2,
                  6.95, "wall2", bevel=.06)
            k.box(6.95, 6.98, -.07, .07, L0 + 1.3, L1 - 1.2, "glow_white",
                  "l", dens=.4)


# -- B: cargo bay ----------------------------------------------------------
def loft(k, sections, mat, n=28, power=3.2, **kw):
    """Hull through rounded cross-sections (x, half width, low, high)."""
    rows = []
    for x, w, lo, hi in sections:
        c, h = (lo + hi) / 2, (hi - lo) / 2
        row = []
        for i in range(n + 1):
            a = 2 * math.pi * i / n
            s, t = math.cos(a), math.sin(a)
            row.append((x, w * math.copysign(abs(s) ** (2 / power), s),
                        c + h * math.copysign(abs(t) ** (2 / power), t)))
        rows.append(row)
    k.sheet(rows, mat, **kw)


def shuttle(k):
    """Freight shuttle with its nose along +X."""
    loft(k, [(-6.62, .02, 2.09, 2.11), (-6.6, .7, 1.6, 2.6), (-6.5, 1.7, 1.0, 3.2), (-5, 2.0, .9, 3.6),
             (1.5, 2.0, .9, 3.6), (3.4, 1.8, .95, 3.3), (5.2, 1.2, 1.1, 2.5),
             (6.3, .5, 1.35, 1.9), (6.4, .02, 1.6, 1.62)], "pale")
    for x0, x1, m in ((-4.6, -4.2, "hazard"), (.7, .95, "wall2")):
        loft(k, [(x0, 2.03, .87, 3.63), (x1, 2.03, .87, 3.63)], m)
    canopy = [(1.5, .02, 3.4, 3.42), (1.8, .7, 2.7, 3.85), (2.6, 1.05, 2.4, 4.0),
              (3.6, 1.0, 2.2, 3.72), (4.6, .74, 2.0, 3.08), (5.3, .02, 2.3, 2.32)]
    loft(k, canopy, "window", power=2.2)
    for x, w, hi in ((1.75, .72, 3.84), (2.62, 1.08, 4.04), (3.6, 1.04, 3.77)):
        loft(k, [(x - .07, w, 2.2, hi), (x + .07, w, 2.2, hi)], "dark",
             power=2.2)
    for s in (-1, 1):  # Portholes.
        for i in range(4):
            with k.at(-2.8 + i * .95, s * 2.0, 2.55, 0 if s > 0 else 180):
                k.relief(circle(.24, 12), -.06, .12, "dark", bevel=.03)
                k.relief(circle(.15, 12), .05, .03, "window", edge="dark",
                         bevel=.01)
    for s in (-1, 1):
        with k.at(-3.6, s * 2.9, 0):
            k.sweep([(-2.6, 0, 2.3), (2.2, 0, 2.3)], .82, "wall2", 22, 1)
            loft(k, [(2.2, .82, 1.48, 3.12), (2.7, .7, 1.6, 3.0),
                     (2.9, .4, 1.9, 2.7), (2.95, .02, 2.29, 2.31)], "edge",
                 power=2)
            k.sweep([(-2.9, 0, 2.3), (-2.5, 0, 2.3)], .92, "dark", 22, 1)
            for rad, mat, x in ((.9, "dark", -2.91), (.62, "glow_blue", -2.93),
                                (.3, "glow_sky", -2.95)):
                k.poly([(x, y, z + 2.3) for y, z in circle(rad, 22)][::-1],
                       mat, .5)
            k.block(-1.2, 1.4, -s * 1.1 - .2, -s * 1.1 + .6, 2.0, 2.5, "trim",
                    back=True)
        for x in (-4.2, 2.6):
            k.beam((x, s * 1.3, 1.1), (x, s * 1.7, .1), .2, .2, "steel")
            k.block(x - .4, x + .4, s * 1.7 - .25, s * 1.7 + .25, 0, .12,
                    "dark", .08)
    k.rib([(-.08, 3.5), (.08, 3.5), (.08, 5.3), (-.08, 5.3)], -6.2, -4.6,
          "rail", edge="rail")


def hull(k):
    """Outside of the station, around the hangar mouth."""
    old = k.theme
    k.paint("link")
    x, y0, z0, w, h = 74.5, -18, -14, 98, 32
    gap = (8.7, 29.3, L0 - .6, L0 + 10.5)
    k.plane_holes((x, y0, z0), (0, 1, 0), (0, 0, 1), w, h,
                  [(gap[0] - y0, gap[1] - y0, gap[2] - z0, gap[3] - z0)],
                  "wall2", .5)
    heights = [z0, -9.5, -4.9, L0 + 5.3, L0 + 10.7, 11.5, 18]
    with k.density(.6):
        for j, (a, b) in enumerate(zip(heights, heights[1:])):
            size = (5.5, 8.2, 6.4)[j % 3]
            y = y0
            i = 0
            while y < y0 + w - 1:
                c = min(y + size, y0 + w)
                spans = [(y, c)]
                if b > gap[2] + .2 and a < gap[3] - .2:
                    spans = [(y, min(c, gap[0] - .1)),
                             (max(y, gap[1] + .1), c)]
                for p, q in spans:
                    if q - p < .9:
                        continue
                    deep = (.35, .6, .25, .45)[(i * 5 + j * 3) % 4]
                    k.extrude(rect(p + .1, q - .1, a + .1, b - .1, .4),
                              (x, 0, 0), Y, Z, deep,
                              "wall" if (i + j) % 3 else "trim", bevel=.08)
                    if (i * 7 + j * 5) % 4 == 1 and q - p > 4:
                        for n in range(3):  # Cabins with a light on.
                            m = p + 1.1 + n * .9
                            k.box(x + deep, x + deep + .02, m, m + .55,
                                  b - 1.5, b - 1.1,
                                  "window" if (i + n) % 3 else "dark", "r",
                                  dens=.6)
                y, i = c, i + 1
    for y in (7.6, 30.4):  # Work lamps over the pad.
        k.block(x + .5, x + 1.5, y - .3, y + .3, 6.9, 7.3, "trim", .08,
                back=True)
        k.box(x + .7, x + 1.4, y - .2, y + .2, 6.87, 6.9, "glow_warm", "u",
              dens=.5)
        k.lamp((x + 1.2, y, 6.7), .7, 420, WARM, (.45, 0, -1), spread=80)
    k.theme = old


def cargo_bay(k):
    top = 9.6
    k.paint("cargo")
    k.room(41, 73, 2, 36, L0, top, WARM, bays=(6, 6),
           w=[(15, 19, L1, L1 + 3.6, "REACTOR 01"),
              (4.2, 7.8, L0, L0 + 3.4, "")],
           n=[(55, 59, L1, L1 + 3.6, "OBSERVATION")],
           e=[(10, 28, L0, L0 + 9, None)])
    k.vault(41, 73, 2, 36, top, 6, WARM, (48.5, 65.5), 1000, drop=2.4)

    k.slab(41, 46, 2, 36, L1, AMBER)
    k.slab(46, 73, 31.5, 36, L1, AMBER)
    k.rail((45.88, 2.1, L1), (45.88, 21.8, L1))
    k.rail((45.88, 26.2, L1), (45.88, 31.4, L1))
    k.rail((45.9, 31.62, L1), (72.9, 31.62, L1))
    with k.at(54, 24, L0, 90):
        k.stairs(4, 25)
    for y in (3.2, 11.5, 20.6, 30.6):
        k.post(45.4, y, L0, L1 - .45)
    for x in (52, 59.5, 66.5):
        k.post(x, 32.1, L0, L1 - .45)

    k.fill(43, 71, 2, 36, L0, 8.4, 40, (1, .88, .74))

    # Hangar mouth, apron, and the shuttle outside.
    for f, y in ((1, 10), (-1, 28)):
        k.extrude([(71.9, y - f * 1.5), (74.8, y - f * 1.5), (74.8, y),
                   (73.6, y + f * .5), (72.6, y + f * .5), (71.9, y)],
                  (0, 0, L0), X, Y, 9.2, "trim", bevel=.08)
        k.box(71.84, 71.9, y - f * .8 - .12, y - f * .8 + .12, L0 + 1.2,
              L0 + 8.2, "glow_blue", "r", dens=.4)
        k.block(71.7, 74.9, min(y - f * 1.6, y + f * .1),
                max(y - f * 1.6, y + f * .1), L0, L0 + .9, "hazard", .1)
    k.rib([(8.5, L0 + 9), (29.5, L0 + 9), (29.5, L0 + 10.6), (8.5, L0 + 10.6)],
          71.9, 74.8, "trim", bevel=.08)
    for i in range(6):
        k.box(71.84, 71.9, 11 + i * 2.8, 13 + i * 2.8, L0 + 9.6, L0 + 9.9,
              "glow_blue", "r", dens=.4)
    k.block(72.4, 74.7, 10, 28, L0 - .3, L0 + .03, "hazard")
    k.block(74.7, 100, 6, 32, L0 - 1.0, L0 - .1, "floor", 2.5, side="trim",
            bevel=.1)
    for i in range(9):
        for y in (9, 29):
            k.block(76 + i * 2.5, 76.5 + i * 2.5, y - .2, y + .2, L0 - .1,
                    L0 + .06, "glow_blue", edge="dark")
    with k.at(87, 19, L0 - .1, 205):
        shuttle(k)
    edge = [(74.95, 8.7), (77.3, 6.35), (97.4, 6.35), (99.65, 8.6),
            (99.65, 29.4), (97.4, 31.65), (77.3, 31.65), (74.95, 29.3)]
    for a, b in zip(edge, edge[1:]):
        a, b = (*a, L0 - .1), (*b, L0 - .1)
        k.rail(a, b, 2.6)
        k.blocker(a, b, 14)  # Nobody jumps into space.
    hull(k)
    k.lamp((88, 10, 8), 3, 1500, WHITE, (-.1, .8, -1), spread=110)
    k.lamp((78, 19, 5), 7, 900, BLUE, (-1, 0, -.35))

    for x, y, z, a, m, t in (
            (64, 6, 0, 0, "white", "01"), (57.4, 6.3, 0, 3, "blue", "02"),
            (61, 6.1, 2.6, -2, "yellow", "03"), (68.6, 10.3, 0, 90, "blue", "04"),
            (62, 26.6, 0, 0, "yellow", "02"), (62.2, 26.5, 2.6, 2, "white", "04"),
            (68.4, 29.3, 0, 0, "blue", "01"), (51.4, 11.8, 0, 90, "white", "03")):
        with k.at(x, y, L0 + z, a):
            k.container(f"box_{m}", t)
    for x, y, z, a, s in (
            (55, 12, 0, 10, 1.5), (56.8, 12.4, 0, -8, 1.5),
            (55.8, 12.2, 1.33, 25, 1.2), (56, 14.2, 0, 4, 1.3),
            (65.5, 21, 0, 20, 1.7), (48.3, 29.4, 0, 5, 1.5),
            (50.0, 29.6, 0, -5, 1.2), (48.6, 29.4, 1.33, 14, 1.1),
            (43, 34, 5, 6, 1.4), (69.5, 34.4, 5, 12, 1.3),
            (71.2, 34.2, 5, 3, 1.1), (43, 4, 5, 20, 1.2),
            (47.9, 14.6, 0, 9, 1.4), (69, 24.5, 0, 40, 1.3)):
        with k.at(x, y, L0 + z, a):
            k.case(s, "case" if (x + y) % 2 < 1 else "case_sand")
    for i, (x, y) in enumerate(((65.8, 23), (66.6, 22.6), (66.4, 23.5),
                                (48, 4.2), (48.8, 3.9), (49.5, 4.5), (71, 6.2),
                                (71.4, 7.1))):
        with k.at(x, y, L0):
            k.canister(("pipe", "copper", "case")[i % 3])
    # Overhead crane.
    for y in (9, 29):
        k.block(46.5, 71.8, y - .22, y + .22, 6.1, 6.7, "trim", back=True)
    for x in (59.1, 60.9):
        k.block(x - .22, x + .22, 8.8, 29.2, 6.72, 7.3, "hazard", back=True)
    k.block(58.7, 61.3, 17, 19.4, 6.9, 7.9, "wall", .25, back=True, bevel=.06)
    with k.hollow():
        for dx in (-.3, .3):
            k.sweep([(60 + dx, 18.2, 3.1), (60 + dx, 18.2, 6.9)], .03,
                    "steel", 8, .6)
    k.block(59.4, 60.6, 17.8, 18.6, 2.4, 3.2, "hazard", .12, back=True)
    k.sweep([(60, 18.2, 2.4), (60, 18.2, 2.0), (60.38, 18.2, 1.7),
             (60, 18.2, 1.35), (59.65, 18.2, 1.65)], .09, "steel", 10,
            caps=True)
    for i, (r, m) in enumerate(((.24, "pipe"), (.17, "copper"), (.13, "pipe"))):
        k.pipe([(46.6, 3.0 + i * .5, 5.4), (70, 3.0 + i * .5, 5.4)], r, m, 0,
               3.1)
    k.lamp((60, 16, 6.6), .8, 700, WARM, (0, .1, -1), spread=70)


# -- C: coolant hall -------------------------------------------------------
def coolant_hall(k):
    top = 9.6
    k.paint("coolant")
    k.room(-69, -41, 2, 36, L0, top, MINT, bays=(5, 6),
           pits=[(-60, -52, 9, 27)],
           e=[(15, 19, L1, L1 + 3.6, "REACTOR 01"),
              (4.2, 7.8, L0, L0 + 3.4, "")],
           n=[(-59, -55, L1, L1 + 3.6, "OBSERVATION")])
    k.vault(-69, -41, 2, 36, top, 6, WARM, (-47.5, -58.5), 650, drop=2.4)

    k.fill(-68, -42, 2, 36, L0, 8.4, 35, (.95, 1, .88))

    # Basin.
    z = L0 - 2.2
    k.quad((-60, 9, z), (-52, 9, z), (-52, 27, z), (-60, 27, z), "coolant", .6,
           (0, 0, .5, 1))
    k.quad((-60, 9, L0), (-52, 9, L0), (-52, 9, z), (-60, 9, z), "fins")
    k.quad((-52, 27, L0), (-60, 27, L0), (-60, 27, z), (-52, 27, z), "fins")
    k.quad((-52, 9, L0), (-52, 27, L0), (-52, 27, z), (-52, 9, z), "fins")
    k.quad((-60, 27, L0), (-60, 9, L0), (-60, 9, z), (-60, 27, z), "fins")
    for a in ((-60.45, -60, 8.55, 27.45), (-52, -51.55, 8.55, 27.45),
              (-60, -52, 8.55, 9), (-60, -52, 27, 27.45)):
        k.block(*a, L0, L0 + .16, "hazard")
    k.slab(-60.9, -51.1, 16.6, 19.4, L0 + .25, t=.25)
    for y in (16.72, 19.28):
        k.rail((-60.5, y, L0 + .25), (-51.5, y, L0 + .25))
    for a, b in ((8.8, 16.6), (19.4, 27.2)):
        for x in (-60.22, -51.78):
            k.rail((x, a, L0 + .16), (x, b, L0 + .16))
    for y in (8.78, 27.22):
        k.rail((-60.2, y, L0 + .16), (-51.8, y, L0 + .16))

    for y in (12.8, 23.2):
        turbine(k, y)
    for y in (6, 18, 30):
        with k.at(-65.8, y, L0):
            tank(k, top - L0)

    k.slab(-46, -41, 2, 36, L1, AMBER)
    k.slab(-69, -46, 31.5, 36, L1, GREEN)
    k.rail((-45.88, 2.1, L1), (-45.88, 12.9, L1))
    k.rail((-45.88, 16.6, L1), (-45.88, 31.4, L1))
    k.rail((-68.9, 31.62, L1), (-45.9, 31.62, L1))
    k.slab(-48.2, -46, 13, 16.5, L1)
    k.rail((-48.08, 13.1, L1), (-48.08, 16.4, L1))
    k.rail((-48.1, 16.38, L1), (-46, 16.38, L1))
    with k.at(-47.1, 5, L0):
        k.stairs(1.8, 25)
    for y in (3.2, 15, 22.5, 30.6):
        k.post(-45.4, y, L0, L1 - .45)
    for x in (-52, -60, -66.5):
        k.post(x, 32.1, L0, L1 - .45)
    for y in (20.5, 23.1):
        with k.at(-42.0, y, L1, 90):
            k.console("screen2")
    with k.at(-44.2, 21.8, L1, -80):
        k.chair()
    for x, y, a, s in ((-49, 30, 8, 1.5), (-50.8, 30.2, -4, 1.2),
                       (-62.5, 3.9, 20, 1.3), (-43, 24, 5, 1.4)):
        with k.at(x, y, L0, a):
            k.case(s)
    for x, y in ((-62.4, 26), (-63.2, 25.4), (-62.3, 25.1), (-54, 4.2),
                 (-54.9, 4)):
        with k.at(x, y, L0):
            k.canister("case_sand")
    for i, r in enumerate((.32, .22, .14)):
        k.pipe([(-68, 3.1 + i * .7, 6), (-42, 3.1 + i * .7, 6)], r,
               ("pipe", "steel", "copper")[i], 0, 2.9)
    k.lamp((-56, 18, L0 - 1.7), 7, 260, GREEN, (0, 0, 1))
    with k.at(-69, 36, 0, 270):  # Extractors on the west wall.
        for u in (12, 24):
            k.fan(u, 6.2, 1.5, "glow_amber")


def turbine(k, y):
    z = L0 + 2.35
    with k.at(0, y, 0):
        k.sweep([(-61.4, 0, z), (-50.6, 0, z)], 1.5, "pale", 32, caps=True)
        for x in (-61.3, -58.6, -55.9, -53.2, -50.7):
            big = x in (-61.3, -50.7)
            w = .34 if big else .16
            loft(k, [(x - w, 1.52, z - 1.52, z + 1.52),
                     (x - w, 1.74, z - 1.74, z + 1.74),
                     (x - w + .08, 1.82, z - 1.82, z + 1.82),
                     (x + w - .08, 1.82, z - 1.82, z + 1.82),
                     (x + w, 1.74, z - 1.74, z + 1.74),
                     (x + w, 1.52, z - 1.52, z + 1.52)],
                 "trim" if big else "dark", 32, 2, smooth=False)
        for x in (-57.25, -54.55):  # Cooling fins and a slit of light.
            k.sweep([(x - .7, 0, z), (x + .7, 0, z)], 1.56, "fins", 32)
            k.block(x - .6, x + .6, -.16, .16, z + 1.5, z + 1.66,
                    "glow_green", edge="dark")
        for x in (-61.3, -50.7):
            k.rib([(-1.7, L0), (1.7, L0), (1.2, L0 + 1.5), (-1.2, L0 + 1.5)],
                  x - .5, x + .5, "wall2", bevel=.07)
        k.pipe([(-61.4, 0, z), (-63.4, 0, z), (-63.4, 0, 7.2), (-69, 0, 7.2)],
               .45, "pipe", 1.0, 2.2, 18)
        k.pipe([(-50.6, 0, z), (-48.9, 0, z), (-48.9, 0, L0)], .34, "copper",
               .7, 1.6, 16)


def tank(k, height):
    k.lathe([(2.0, 0), (2.0, .45), (1.85, .6), (1.7, .6), (1.7, 1.5),
             (1.85, 1.65), (1.85, 1.95), (1.7, 2.1), (1.4, 2.1)], "trim", 32,
            mats={0: "hazard", 1: "edge", 3: "fins", 4: "edge", 6: "edge"})
    k.sheet([[(1.45 * math.cos(a), 1.45 * math.sin(a), z)
              for a in (2 * math.pi * i / 32 for i in range(33))]
             for z in (2.1, 6.3)], "glow_tank", .6)
    k.lathe([(1.4, 6.3), (1.7, 6.3), (1.85, 6.45), (1.85, 6.75), (1.7, 6.9),
             (1.7, 7.5), (.95, 8.4), (.55, 8.5), (.55, height)], "trim", 32,
            mats={1: "edge", 3: "edge", 4: "wall2", 5: "edge", 7: "pipe"})
    for i in range(6):
        with k.at(deg=i * 60):
            k.rib([(-.1, 2.0), (.1, 2.0), (.1, 6.4), (-.1, 6.4)], 1.46, 1.72,
                  "dark", bevel=.025)


# -- D: observation deck ---------------------------------------------------
def observation(k):
    top = 11.0
    k.paint("deck")
    wx = [(-13 + i * 5.2 + .25, -13 + (i + 1) * 5.2 - .25) for i in range(5)]
    k.room(-16, 16, 52, 72, L1, top, SKY, bays=(6, 4),
           s=[(-2.5, 2.5, L1, L1 + 3.8, ""), (-2, 2, L2, L2 + 3.6, "")],
           e=[(66.5, 70.5, L1, L1 + 3.6, "CARGO BAY")],
           w=[(66.5, 70.5, L1, L1 + 3.6, "COOLANT")],
           n=[(a, b, 1.6, 9.6, None) for a, b in wx], plain="n")
    k.vault(-16, 16, 52, 72, top, 4, SKY, (-8, 8), 800, drop=2.2, open_at=62)
    for i in range(6):  # Leaning mullions.
        x = -13 + i * 5.2
        k.rib([(72.6, L1), (70.7, L1), (70.9, 1.9), (71.6, 2.6), (71.6, 8.6),
               (70.6, 9.9), (70.6, top), (72.6, top)], x - .27, x + .27,
              "trim", bevel=.06)
        k.box(x - .05, x + .05, 71.56, 71.6, 3.0, 8.2, "glow_blue", "b",
              dens=.4)
    for a, b in wx:
        k.rib([(72.6, L1), (71.0, L1), (71.0, 1.35), (71.5, 1.6),
               (72.6, 1.6)], a, b, "wall", bevel=.05)
        k.rib([(72.6, 9.6), (71.2, 9.6), (70.9, 9.9), (70.9, top),
               (72.6, top)], a, b, "wall2", bevel=.05)
        k.beam((a, 72.1, 5.6), (b, 72.1, 5.6), .12, .16, "dark")
        k.blocker((b, 72, 1.6), (a, 72, 1.6), 8)
    for a, b in ((-16, -13.27), (13.27, 16)):
        k.block(a, b, 71.3, 72, L1, top, "wall", 0, bevel=.05)

    k.fill(-15, 15, 52, 72, L1, 9.8, 35, (.98, .92, .88))
    for s in (-1, 1):  # Warm pools against the blue of space.
        k.lamp((s * 8.5, 66, L1 + 6.5), .8, 240, WARM, (0, .1, -1), spread=75)
    k.slab(-16, 16, 52, 57, L2, WARM)
    k.rail((-13.1, 56.88, L2), (13.1, 56.88, L2))
    for s in (-1, 1):
        with k.at(s * 14.6, 65, L1, 180):
            k.stairs(2.2, 25, rails=(s < 0, s > 0))
        k.post(s * 8, 56.4, L1, L2 - .45)
        with k.at(s * 9, 53, L2):
            k.console("screen0")
        for i in range(3):
            with k.at(s * (4.4 + i * 2.75), 68.6 - i * .75, L1, 180 - s * 14):
                k.console(f"screen{i}")
            with k.at(s * (4.1 + i * 2.75), 66.5 - i * .75, L1, s * -14):
                k.chair()
        for x, a, q in ((11, 10, 1.3), (12.7, -14, 1.0)):
            with k.at(s * x, 53.6, L1, a):
                k.case(q, "case_sand")

    with k.at(0, 62, L1):  # Holographic plotting table.
        k.lathe([(3.6, 0), (3.6, .1), (3.5, .2), (2.1, .2), (1.6, .75),
                 (2.2, 1.0), (2.3, 1.1), (2.3, 1.2), (2.2, 1.28),
                 (1.9, 1.28)], "trim", 40,
                mats={1: "edge", 2: "rubber", 3: "wall2", 5: "edge", 7: "edge"})
        k.lathe([(1.9, 1.24), (0, 1.24)], "glow_blue", 40, .6)
        r, c = 1.25, 3.0
        k.sheet([[(r * math.cos(t) * math.cos(a), r * math.cos(t) * math.sin(a),
                   c + r * math.sin(t))
                  for a in (2 * math.pi * i / 40 for i in range(41))]
                 for t in (-1.55 + 3.1 * j / 20 for j in range(21))], "holo",
                .5)
        for a in (1.75, 1.95):
            k.lathe([(a, c - .02), (a + .04, c), (a, c + .02), (a - .04, c),
                     (a, c - .02)], "glow_cyan", 56, .5)
        k.lamp((0, 0, c), 1.2, 110, CYAN, kind="POINT")


# -- passages --------------------------------------------------------------
def links(k):
    k.corridor(17, 17, L1, 0, 24, WHITE, area="reactor")
    k.corridor(-17, 17, L1, 180, 24, AMBER, area="coolant")
    k.corridor(17, 6, L0, 0, 24, RED, 3.6, 3.4)
    k.corridor(-17, 6, L0, 180, 24, RED, 3.6, 3.4)
    k.corridor(0, 38, L1, 90, 14, CYAN, 5.0, 3.8, area="reactor", lit=3)
    k.corridor(0, 38, L2, 90, 14, WHITE, 4.0, 3.6, area="deck", lit=3)
    k.corridor(16, 68.5, L1, 0, 38, SKY, windows=True, area="deck", lit=5)
    k.corridor(-54, 68.5, L1, 0, 38, SKY, windows=True, area="deck", lit=5)
    k.corridor(57, 36, L1, 90, 29.5, AMBER, area="cargo")
    k.corridor(-57, 65.5, L1, 270, 29.5, MINT, area="coolant")
    k.paint("link")
    for s in (-1, 1):
        x = s * 57
        hole = (66.5, 70.5, L1, L1 + 3.6, "")
        k.room(x - 3, x + 3, 65.5, 71.5, L1, L1 + 5, AMBER, bays=(1, 1),
               s=[(x - 2, x + 2, L1, L1 + 3.6, "")],
               w=[hole] if s > 0 else [], e=[hole] if s < 0 else [],
               n=[(x - 1.8, x + 1.8, 1.5, 4.4, None)], plain="n")
        with k.at(x, 71.5, 0, 180):
            for f in (-1, 1):
                k.relief([(0, 1.1), (f * 2.3, 1.1), (f * 2.3, 4.8), (0, 4.8),
                          (0, 4.35), (f * 1.4, 4.35), (f * 1.8, 3.95),
                          (f * 1.8, 1.95), (f * 1.4, 1.55), (0, 1.55)], -.4,
                         .65, "trim", bevel=.05)
        k.blocker((x + 1.8, 71.6, 1.5), (x - 1.8, 71.6, 1.5), 3)
        k.pendant(x, 68.5, L1 + 5.4, WHITE, 120, True)
        with k.at(x + s * 2.1, 70.3, L1, 15):
            k.case(1.2)


def build():
    k = Station()
    for part in (reactor_hall, cargo_bay, coolant_hall, observation, links):
        part(k)
        print(f"{part.__name__}: {len(k.islands)} islands so far", flush=True)
    return k


# Light of the sky, and how much the contrast of the lamps is kept.
NIGHT, NIGHT_POWER, CONTRAST = (.55, .68, 1), .03, .93

# Surfaces whose brightest point stays below each of these share lightmaps with
# a smaller range. Dark walls would be blotchy in 8 bits otherwise.
LIGHT_GROUPS = (.10, .45)

# Pictures around the station: centre, radius, seen from inside.
BACKDROP = [("sky", (0, 30, 0), 700, True),
            ("planet", (150, 560, 40), 210, False),
            ("moon", (560, 110, 12), 85, False)]

# Camera and target of each preview.
VIEWS = {
    "spawn": ((0, -5.5, 2.4), (0, 17, 3.2)),
    "side": ((-14.5, 4, 2.4), (8, 24, 2)),
    "floor": ((10, 9, -2.7), (-4, 22, 1)),
    "up": ((0, 33, 2.3), (0, 15, 9)),
    "cargo": ((43.5, 7, 2.3), (68, 24, 0)),
    "cargo_floor": ((58, 21, -2.7), (74, 17, .5)),
    "coolant": ((-44, 30, 2.3), (-62, 12, -1)),
    "coolant_floor": ((-50.5, 6, -2.7), (-66, 20, 1)),
    "deck": ((-9, 58, 2.3), (6, 72, 4.5)),
    "mezzanine": ((0, 53.5, 7.3), (0, 72, 4)),
    "link": ((19, 17, 2.3), (41, 17, 2)),
    "tunnel": ((20, 6, -2.7), (41, 6, -2.8)),
    "pad": ((79, 9, -2.7), (90, 20, -1)),
    "pad_back": ((98, 27, -2.7), (78, 18, 0)),
    "windows": ((20, 68, 2.3), (50, 69.5, 2.2)),
}

# Sound, position, and the distances at which it is loudest and silent.
SOUNDS = [
    ("ventilation", None, None),
    ("reactor", (0, 17, 4), (4, 40)),
    ("turbine", (-56, 12.8, -2.1), (2, 26)),
    ("turbine", (-56, 23.2, -2.1), (2, 26)),
    ("bubbles", (-64, 18, -1), (3, 28)),
    ("cargo", (57, 19, 3), (10, 45)),
    ("console", (0, 62, 1.8), (1, 14)),
]
