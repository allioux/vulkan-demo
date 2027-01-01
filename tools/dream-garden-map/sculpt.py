"""Giant heads, modelled as smoothly blended distance fields.

Heads are about one unit in radius, centred on the origin. They look towards
-Y, with X to the viewer's right and Z up. Each function returns
{part: (vertices, quads)}; every mouth is an opening through the whole head.
"""

import numpy as np

STEP = .022
DETAIL = 1.0  # Multiplies every step; lower is finer.


def smin(a, b, k):
    h = np.clip(.5 + .5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)


def smax(a, b, k):
    return -smin(-a, -b, k)


def ellipsoid(p, c, r):
    q = [(a - b) / s for a, b, s in zip(p, c, r)]
    k0 = np.sqrt(sum(a * a for a in q))
    k1 = np.sqrt(sum((a / s) ** 2 for a, s in zip(q, r)))
    return k0 * (k0 - 1) / np.maximum(k1, 1e-6)


def superellipsoid(p, r, e):
    k = sum(np.abs(a / s) ** e for a, s in zip(p, r)) ** (1 / e)
    return (k - 1) * min(r)


def capsule(p, a, b, ra, rb):
    """Round cone between two points."""
    d = [v - u for u, v in zip(a, b)]
    t = sum((q - u) * v for q, u, v in zip(p, a, d)) / sum(v * v for v in d)
    t = np.clip(t, 0, 1)
    near = sum((q - u - t * v) ** 2 for q, u, v in zip(p, a, d))
    return np.sqrt(near) - ra - (rb - ra) * t


def beads(p, points):
    """Union of (x, y, z, r) spheres: a dense chain reads as a smooth tube."""
    out = None
    for x, y, z, r in points:
        d = np.sqrt((p[0] - x) ** 2 + (p[1] - y) ** 2 + (p[2] - z) ** 2) - r
        out = d if out is None else smin(out, d, .012)
    return out


def grid(lo, hi, step=STEP):
    step *= DETAIL
    axes = [np.arange(a, b + step, step, np.float32) for a, b in zip(lo, hi)]
    return np.meshgrid(*axes, indexing="ij")


def surface(f, p):
    """Surface nets: one vertex per cell that the surface crosses."""
    f = f.copy()
    f[:, -1] = np.maximum(f[:, -1], 1e-3)  # Closes the back of a head.
    step = p[0][1, 0, 0] - p[0][0, 0, 0]
    low = np.array([a[0, 0, 0] for a in p])
    inside = f < 0
    shape = tuple(n - 1 for n in f.shape)
    total, count = np.zeros((*shape, 3), np.float32), np.zeros(shape, np.int32)
    for axis in range(3):
        u, v = [a for a in range(3) if a != axis]
        for i in (0, 1):
            for j in (0, 1):
                start = [slice(None, -1)] * 3
                start[u] = slice(i, f.shape[u] - 1 + i)
                start[v] = slice(j, f.shape[v] - 1 + j)
                end = list(start)
                end[axis] = slice(1, None)
                a, b = f[tuple(start)], f[tuple(end)]
                cross = inside[tuple(start)] != inside[tuple(end)]
                t = np.where(cross, a / np.where(cross, a - b, 1), 0)
                offset = np.zeros((*shape, 3), np.float32)
                offset[..., axis], offset[..., u], offset[..., v] = t, i, j
                total += offset * cross[..., None]
                count += cross
    cells = np.argwhere(count > 0)
    index = np.full(shape, -1)
    index[tuple(cells.T)] = np.arange(len(cells))
    verts = low + (cells + total[tuple(cells.T)]
                   / count[tuple(cells.T)][:, None]) * step
    quads = []
    for axis in range(3):
        u, v = (axis + 1) % 3, (axis + 2) % 3
        sel = [slice(1, -1)] * 3
        sel[axis] = slice(None, -1)
        nxt = list(sel)
        nxt[axis] = slice(1, None)
        a, b = inside[tuple(sel)], inside[tuple(nxt)]
        for cross, flip in ((a & ~b, False), (~a & b, True)):
            c = np.argwhere(cross)
            c[:, u] += 1
            c[:, v] += 1
            ring = []
            for du, dv in ((-1, -1), (0, -1), (0, 0), (-1, 0)):
                e = c.copy()
                e[:, u] += du
                e[:, v] += dv
                ring.append(index[tuple(e.T)])
            quads.append(np.stack(ring[::-1] if flip else ring, 1))
    return verts, np.concatenate(quads)


def mouth_hole(p, cz, w, h):
    return (np.sqrt((p[0] / w) ** 2 + ((p[2] - cz) / h) ** 2) - 1) * min(w, h)


def lips(front, cz, w, h, r, bow=.03, out=.05):
    """Lips around an elliptic mouth; `front(x, z)` is the depth there."""
    pts = []
    for t in np.linspace(0, 2 * np.pi, 110, endpoint=False):
        x, s = w * np.cos(t), np.sin(t)
        z = cz + h * s
        if s > 0:  # Cupid's bow.
            z += bow * (np.exp(-((abs(x) - .09) / .06) ** 2)
                        - .7 * np.exp(-(x / .04) ** 2))
        fat = r * (.45 + .55 * abs(s) ** .7) * (1.15 if s < 0 else 1)
        pts.append((x, front(x, z) - out * (.4 + .6 * abs(s)), z, fat))
    a = np.array(pts)
    lo, hi = a[:, :3].min(0) - r * 1.6, a[:, :3].max(0) + r * 1.6
    p = grid(lo, hi, STEP * .8)
    return surface(beads(p, pts), p)


def ball(c, r, step=STEP * .7):
    p = grid([v - s * 1.15 for v, s in zip(c, r)],
             [v + s * 1.15 for v, s in zip(c, r)], step)
    return surface(ellipsoid(p, c, r), p)


def lids(d, p, c, r, top, bottom, k=.03):
    """Eyelids: a shell around the eyeball, open between two heights."""
    shell = ellipsoid(p, c, [s + .028 for s in r])
    gap = np.maximum(p[2] - top, bottom - p[2])
    return smin(d, smax(shell, -gap, .012), k)


def moon():
    """Serene round face."""
    def front(x, z):
        return -.8 * np.sqrt(max(1 - x * x - z * z, .01))

    p = grid((-1.05, -1.2, -1.05), (1.05, .3, 1.05))
    d = ellipsoid(p, (0, 0, 0), (1, .8, 1))
    for s in (-1, 1):
        d = smin(d, capsule(p, (s * .14, front(.14, .37) + .02, .37),
                            (s * .56, front(.56, .38) + .03, .38),
                            .06, .05), .14)
        d = smin(d, ellipsoid(p, (s * .44, front(.44, -.14) + .15, -.14),
                              (.24, .2, .22)), .16)
    d = smin(d, ellipsoid(p, (0, front(0, -.42) + .08, -.42),
                          (.36, .15, .24)), .12)
    d = smin(d, ellipsoid(p, (0, front(0, -.78) + .08, -.78),
                          (.22, .17, .15)), .14)
    eyes = []
    for s in (-1, 1):
        c, r = (s * .36, front(.36, .19) + .09, .19), (.15, .13, .12)
        d = smax(d, -ellipsoid(p, (c[0], c[1] - .1, c[2]), (.18, .12, .10)),
                 .07)
        d = lids(d, p, c, r, .235, .15)
        eyes.append(ball(c, r))
    tip = front(0, -.05) - .17
    d = smin(d, capsule(p, (0, front(0, .36) + .01, .36), (0, tip, -.05),
                        .045, .075), .07)
    for s in (-1, 1):
        d = smin(d, ellipsoid(p, (s * .085, tip + .07, -.085),
                              (.055, .07, .05)), .035)
        d = smax(d, -ellipsoid(p, (s * .05, tip + .03, -.135),
                               (.028, .05, .03)), .015)
    d = smax(d, -mouth_hole(p, -.42, .27, .145), .03)
    return {"skin": surface(d, p), "eye": join(eyes),
            "lips": lips(front, -.42, .29, .16, .062)}


def stern():
    """Furious face, shouting, with round staring eyes."""
    size, e = (.8, .75, 1.06), 2.5

    def front(x, z):
        return -size[1] * max(1 - abs(x / size[0]) ** e
                              - abs(z / size[2]) ** e, .01) ** (1 / e)

    p = grid((-.95, -1.25, -1.15), (.95, .3, 1.15))
    d = superellipsoid(p, size, e)
    crease = np.exp(-((p[2] - .66) / .12) ** 2) * np.exp(-(p[0] / .35) ** 2)
    d = d + .014 * np.sin((p[2] - .1 * np.abs(p[0])) * 62) * crease
    eyes, pupils = [], []
    for s in (-1, 1):
        c = (s * .33, front(.33, .17) + .05, .17)
        d = smax(d, -ellipsoid(p, (c[0], c[1] - .1, c[2]), (.22, .14, .16)),
                 .08)
        d = smin(d, capsule(p, (s * .09, front(.09, .29) - .03, .29),
                            (s * .56, front(.56, .47), .47), .085, .06), .06)
        d = lids(d, p, c, (.15, .15, .15), .285, .055)
        d = smin(d, capsule(p, (s * .17, front(.17, -.06) - .01, -.06),
                            (s * .40, front(.40, -.5) + .02, -.5),
                            .05, .035), .06)
        d = smin(d, ellipsoid(p, (s * .5, front(.5, -.08) + .1, -.08),
                              (.17, .16, .11)), .09)
        eyes.append(ball(c, (.15, .15, .15)))
        pupils.append(ball((c[0], c[1] - .105, c[2]), (.06, .058, .06),
                           .01))
    d = smin(d, capsule(p, (-.04, front(0, .4) - .01, .4),
                        (-.045, front(0, .26) - .02, .26), .03, .03), .03)
    d = smin(d, capsule(p, (.04, front(0, .4) - .01, .4),
                        (.045, front(0, .26) - .02, .26), .03, .03), .03)
    tip = front(0, -.1) - .2
    d = smin(d, capsule(p, (0, front(0, .28) - .01, .28), (0, tip, -.1),
                        .06, .1), .06)
    for s in (-1, 1):
        d = smin(d, ellipsoid(p, (s * .125, tip + .1, -.13),
                              (.075, .09, .065)), .035)
        d = smax(d, -ellipsoid(p, (s * .065, tip + .04, -.2),
                               (.035, .06, .035)), .015)
    d = smin(d, ellipsoid(p, (0, front(0, -.5) + .06, -.5),
                          (.38, .14, .33)), .1)
    d = smin(d, ellipsoid(p, (0, front(0, -.92) + .02, -.92),
                          (.26, .16, .13)), .1)
    d = smax(d, -mouth_hole(p, -.52, .25, .235), .03)
    return {"skin": surface(d, p), "eye": join(eyes), "pupil": join(pupils),
            "lips": lips(front, -.52, .27, .25, .05, bow=.045)}


def sleepy():
    """Tall drowsy head whose tongue is a ramp."""
    size, e = (.74, .7, 1.12), 3

    def front(x, z):
        return -size[1] * max(1 - abs(x / size[0]) ** e
                              - abs(z / size[2]) ** e, .01) ** (1 / e)

    p = grid((-.95, -1.2, -1.2), (.95, .3, 1.25))
    d = superellipsoid(p, size, e)
    eyes, pupils = [], []
    for s in (-1, 1):
        c, r = (s * .31, front(.31, .35) + .05, .35), (.15, .12, .11)
        d = smax(d, -ellipsoid(p, (c[0], c[1] - .08, c[2]), (.19, .1, .12)),
                 .06)
        d = smin(d, capsule(p, (s * .1, front(.1, .53) + .02, .5),
                            (s * .5, front(.5, .6) + .02, .62),
                            .06, .05), .1)
        d = lids(d, p, c, r, .36, .27)
        eyes.append(ball(c, r))
        pupils.append(ball((c[0], c[1] - .112, c[2] - .02),
                           (.022, .016, .022), .006))
    tip = front(0, .17) - .12
    d = smin(d, capsule(p, (0, front(0, .42) + .01, .42), (0, tip, .17),
                        .04, .06), .06)
    for s in (-1, 1):
        d = smin(d, ellipsoid(p, (s * .065, tip + .05, .15),
                              (.045, .06, .04)), .03)
    d = smax(d, -mouth_hole(p, -.47, .36, .48), .04)
    q = grid((-.5, -1.75, -1.35), (.5, .2, -.7), STEP * .9)
    t = capsule((q[0] * .42, q[1], q[2]), (0, 0, -.97), (0, -1.0, -1.0),
                .07, .07)
    t = smin(t, capsule((q[0] * .5, q[1], q[2]), (0, -1.0, -1.0),
                        (0, -1.45, -1.17), .07, .06), .1)
    return {"skin": surface(d, p), "eye": join(eyes), "pupil": join(pupils),
            "lips": lips(front, -.47, .38, .5, .06, bow=.02, out=.02),
            "tongue": surface(t, q)}


def join(parts):
    verts, quads, n = [], [], 0
    for v, q in parts:
        verts.append(v)
        quads.append(q + n)
        n += len(v)
    return np.concatenate(verts), np.concatenate(quads)
