"""Build, light and bake Dream Garden. See README.md for usage."""

import argparse
import json
import math
import os
import struct
import sys
import time
import zlib
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).parent))
import world  # noqa: E402
from shapes import kitlib  # noqa: E402
from surfaces import GLOWS, SMALL, SURFACES, fitted  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("--work", type=Path, required=True)
ap.add_argument("--textures", type=Path, required=True,
                help="folder written by textures.py")
ap.add_argument("--output", type=Path, help="map with lightmaps")
ap.add_argument("--collision", type=Path, nargs="+",
                help="only replace the collision shape of finished maps")
ap.add_argument("--preview", nargs="*", help="render named views, no baking")
ap.add_argument("--atlas", type=int, default=4096)
ap.add_argument("--texels", type=float, default=14,
                help="lightmap texels per metre")
ap.add_argument("--samples", type=int, default=64)
ap.add_argument("--exposure", type=float, default=1.7)
ap.add_argument("--reuse", action="store_true", help="reuse finished passes")
args = ap.parse_args(sys.argv[sys.argv.index("--") + 1:])
args.work.mkdir(parents=True, exist_ok=True)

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


def log(*a):
    print(f"[{time.strftime('%H:%M:%S')}]", *a, flush=True)


def hex_linear(h):
    return linear(np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]))


# -- scene -----------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
prefs = bpy.context.preferences.addons["cycles"].preferences
for backend in ("OPTIX", "CUDA", "HIP"):
    try:
        prefs.compute_device_type = backend
        prefs.get_devices()
        gpus = [d for d in prefs.devices if d.type == backend]
    except TypeError:
        continue
    if gpus:
        for d in prefs.devices:
            d.use = d.type == backend
        scene.cycles.device = "GPU"
        log("device", backend, gpus[0].name)
        break
sky = bpy.data.worlds.new("night")
scene.world = sky
sky.use_nodes = True
sky.node_tree.nodes["Background"].inputs[0].default_value = (.62, .66, 1, 1)
sky.node_tree.nodes["Background"].inputs[1].default_value = .08
cy = scene.cycles
cy.max_bounces = cy.diffuse_bounces = 3
cy.sample_clamp_indirect = 3
cy.sample_clamp_direct = 30
cy.use_light_tree = True
cy.use_adaptive_sampling = False

k = world.build()
def add_collision(path):
    """Store what stops a player as an invisible mesh, at the file's end."""
    co, tri = [], []
    for isl, (_, _, solid, _) in zip(k.islands, k.tags):
        if solid:
            for p in isl.polys:
                tri += [(len(co) + p[0], len(co) + p[j], len(co) + p[j + 1])
                        for j in range(1, len(p) - 1)]
            co += [tuple(c) for c in isl.co]
    co = np.round(np.array(co), 3)
    co, weld = np.unique(co, axis=0, return_inverse=True)
    tri = weld.ravel()[np.array(tri)]
    a, b, c = tri.T
    tri = tri[(a != b) & (b != c) & (a != c)]
    co = np.stack([co[:, 0], co[:, 2], -co[:, 1]], 1).astype(np.float32)

    data = path.read_bytes()
    head = struct.unpack("<I", data[12:16])[0]
    g = json.loads(data[20:20 + head])
    blob = data[28 + head:]
    old = next((i for i, n in enumerate(g["nodes"])
                if n.get("extras", {}).get("collision")), None)
    if old is not None:  # It was added last, so it can simply be cut off.
        assert old == len(g["nodes"]) - 1
        g["nodes"].pop()
        g["meshes"].pop()
        del g["accessors"][-2:]
        blob = blob[:g["bufferViews"][-2]["byteOffset"]]
        del g["bufferViews"][-2:]
    blob += b"\0" * (-len(blob) % 4)
    views, accessors = g["bufferViews"], g["accessors"]
    for a, target, kind, ctype in ((co, 34962, "VEC3", 5126),
                                   (tri.astype(np.uint32).ravel(), 34963,
                                    "SCALAR", 5125)):
        views.append({"buffer": 0, "byteOffset": len(blob),
                      "byteLength": a.nbytes, "target": target})
        accessors.append({"bufferView": len(views) - 1, "count": len(a),
                          "componentType": ctype, "type": kind})
        blob += a.tobytes()
    accessors[-2].update(min=co.min(0).tolist(), max=co.max(0).tolist())
    g["meshes"].append({"name": "collision", "primitives": [{
        "attributes": {"POSITION": len(accessors) - 2},
        "indices": len(accessors) - 1}]})
    g["nodes"].append({"name": "collision", "mesh": len(g["meshes"]) - 1,
                       "extras": {"collision": True}})
    g["scenes"][0]["nodes"] = list(range(len(g["nodes"])))
    g["buffers"][0]["byteLength"] = len(blob)
    text = json.dumps(g, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    path.write_bytes(
        struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob))
        + struct.pack("<I4s", len(text), b"JSON") + text
        + struct.pack("<I4s", len(blob), b"BIN\0") + blob)
    log(f"{path.name}: {len(tri)} collision triangles")


if args.collision:
    for path in args.collision:
        add_collision(path)
    sys.stdout.flush()
    os._exit(0)
SHOWN = .95  # Brightest lamp on screen, before the tone curve.
TILED = {}  # Mean linear colour of each texture.


def texture_image(name):
    path = args.textures / f"{name}.jpg"
    im = bpy.data.images.load(str(path), check_existing=True)
    if name not in TILED:
        px = np.empty(im.size[0] * im.size[1] * 4, np.float32)
        im.pixels.foreach_get(px)
        TILED[name] = tuple(linear(px.reshape(-1, 4)[:, :3]).mean(0).tolist())
    return im


def linear(a):
    return np.where(a < .04045, a / 12.92, ((a + .055) / 1.055) ** 2.4)


def material(name, target=None, textured=False):
    """Plain average colours are enough for bounced light."""
    mat = bpy.data.materials.new(name)
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    if name in GLOWS:
        color, power, _ = GLOWS[name]
        sh = t.nodes.new("ShaderNodeEmission")
        sh.inputs[0].default_value = (*color, 1)
        # Seen directly, a lamp is dimmer than the light it casts, so that it
        # keeps its colour.
        ray = t.nodes.new("ShaderNodeLightPath")
        mix = t.nodes.new("ShaderNodeMapRange")
        mix.inputs["To Min"].default_value = power
        mix.inputs["To Max"].default_value = min(power, SHOWN)
        t.links.new(ray.outputs["Is Camera Ray"], mix.inputs["Value"])
        t.links.new(mix.outputs[0], sh.inputs[1])
    else:
        im = texture_image(name)
        sh = t.nodes.new("ShaderNodeBsdfPrincipled")
        # Matte on purpose: baked highlights would not follow the player.
        sh.inputs["Roughness"].default_value = 1
        sh.inputs["Specular IOR Level"].default_value = 0
        colors = [sh.inputs["Base Color"]]
        if name == "water":
            sh.inputs["Emission Strength"].default_value = WATER_GLOW
            colors.append(sh.inputs["Emission Color"])
        for socket in colors:
            socket.default_value = (*TILED[name], 1)
        if textured:
            tex = t.nodes.new("ShaderNodeTexImage")
            tex.image = im
            at = t.nodes.new("ShaderNodeUVMap")
            at.uv_map = "tile"
            t.links.new(at.outputs[0], tex.inputs[0])
            for socket in colors:
                t.links.new(tex.outputs[0], socket)
    t.links.new(sh.outputs[0], out.inputs[0])
    if target:
        im = t.nodes.new("ShaderNodeTexImage")
        im.image = target
        at = t.nodes.new("ShaderNodeUVMap")
        at.uv_map = "bake"
        t.links.new(at.outputs[0], im.inputs[0])
        t.nodes.active = im
    return mat


def texture_uv(isl):
    """Texture coordinates; flat surfaces share a grid in world space."""
    if fitted(isl.mat):
        return np.array(isl.src or [(.5, .5)] * len(isl.co), float)
    if isl.src:
        uv = np.array(isl.src, float)
    else:
        co = np.array([tuple(c) for c in isl.co])
        a, b, c = co[list(isl.polys[0][:3])]
        n = np.cross(b - a, c - a)
        n /= max(np.linalg.norm(n), 1e-12)
        if abs(n[2]) > .999:
            uv = co[:, :2]
        else:  # Upright: along the surface, then towards the top.
            u = np.cross((0, 0, 1), n)
            u /= np.linalg.norm(u)
            uv = np.stack([co @ u, co @ np.cross(n, u)], 1)
    return uv / SURFACES[isl.mat][1]


def welded_normals(co, tris, smooth, group):
    """Vertex normals shared across islands of one smoothing group."""
    face = np.cross(co[tris[:, 1]] - co[tris[:, 0]],
                    co[tris[:, 2]] - co[tris[:, 0]])
    key = np.concatenate([np.round(co * 500).astype(np.int64),
                          group[:, None]], 1)
    _, weld = np.unique(key, axis=0, return_inverse=True)
    weld = weld.ravel()
    total = np.zeros((weld.max() + 1, 3))
    for c in range(3):
        np.add.at(total, weld[tris[:, c]], face)
    nrm = total[weld]
    flat = np.zeros_like(co)
    for c in range(3):
        np.add.at(flat, tris[:, c], face)
    nrm = np.where(smooth[:, None], nrm, flat)
    return nrm / np.maximum(np.linalg.norm(nrm, axis=1), 1e-12)[:, None]


class Page:
    """Geometry sharing one lightmap, or none; islands share no vertices."""

    def __init__(self, name, members, size=0, cell=0):
        self.name, self.members, self.size, self.cell = (
            name, members, size, cell)
        co, tri, bake, tile, slots, verts = [], [], [], [], [], []
        smooth, group, names = [], [], {}
        for n, (isl, g, px) in enumerate(members):
            o = len(co)
            co.extend(tuple(c) for c in isl.co)
            bake.extend(px if px is not None else isl.uv)
            tile.extend(texture_uv(isl))
            smooth += [isl.smooth] * len(isl.co)
            group += [g or -n - 1] * len(isl.co)
            slot = names.setdefault(isl.mat, len(names))
            verts += [slot] * len(isl.co)
            for p in isl.polys:
                for j in range(1, len(p) - 1):
                    tri.append((o + p[0], o + p[j], o + p[j + 1]))
                    slots.append(slot)
        self.co, self.tri = np.array(co), np.array(tri)
        self.uv, self.tile = np.array(bake, float), np.array(tile)
        self.names, self.slots = list(names), np.array(slots)
        self.verts = np.array(verts)
        nrm = welded_normals(self.co, self.tri, np.array(smooth),
                             np.array(group))
        me = bpy.data.meshes.new(name)
        me.from_pydata(co, [], tri)
        loops = self.tri.ravel()
        for layer, data in (("bake", self.uv), ("tile", self.tile)):
            me.uv_layers.new(name=layer).uv.foreach_set(
                "vector", data[loops].astype(np.float32).ravel())
        for _ in names:
            me.materials.append(None)
        me.polygons.foreach_set("material_index", slots)
        me.polygons.foreach_set("use_smooth", np.ones(len(tri), bool))
        me.normals_split_custom_set_from_vertices(nrm.tolist())
        self.ob = bpy.data.objects.new(me.name, me)
        scene.collection.objects.link(self.ob)

    def assign(self, cache, target=None, textured=False):
        for slot, name in enumerate(self.names):
            if name not in cache:
                cache[name] = material(name, target, textured)
            self.ob.data.materials[slot] = cache[name]


CELL = 4  # Texels per side for each leaf: constant down to mip level 1.
WATER_GLOW = .3


def split_pages():
    lit, small, own = [], [], []
    for isl, (_, g, _, shown) in zip(k.islands, k.tags):
        if shown:
            (own if isl.mat in GLOWS else small if isl.mat in SMALL
             else lit).append((isl, g))
    placed, count = kitlib.pack([i for i, _ in lit], args.texels, args.atlas)
    groups = [[] for _ in range(count)]
    for (isl, g), (index, px) in zip(lit, placed):
        groups[index].append((isl, g, px))
    out = [Page(f"page{i}", m, args.atlas) for i, m in enumerate(groups)]
    size = 512
    while (size // CELL) ** 2 < len(small):
        size *= 2
    row = size // CELL
    out.append(Page("leaves", [
        (isl, g, (np.array(isl.src) + (i % row, i // row)) / row)
        for i, (isl, g) in enumerate(small)], size, CELL))
    log(len(small), "leaves,", len(lit), "other islands")
    return out, Page("glow", [(isl, g, None) for isl, g in own])


def soften(size, power):
    """Large, slightly dimmer lamps blur the edges of shadows."""
    if power >= 600:
        size = max(size, min(size * 6, 6))
    elif size < 2:
        size *= 1.7
    return size, power * .7 if power >= 1000 else power


pages, glow = split_pages()
log("triangles", [len(m.tri) for m in (*pages, glow)])
for i, (kind, p, size, power, color, d, spread) in enumerate(k.lamps):
    la = bpy.data.lights.new(f"lamp{i}", kind)
    size, power = soften(size, power)
    la.energy, la.color = power, color
    la.size, la.spread = size, math.radians(spread)
    la.shape = "DISK"
    ob = bpy.data.objects.new(la.name, la)
    ob.location = p
    ob.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(ob)
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
scene.collection.objects.link(cam)
scene.camera = cam


def preview(names):
    """Path-traced views with the tone curve of the demo's shader."""
    shared = {}
    for m in (*pages, glow):
        m.assign(shared, textured=True)
    cam.data.sensor_fit, cam.data.angle = "VERTICAL", math.radians(55)
    cam.data.clip_end = 2000
    w, h = 800, 450
    scene.render.resolution_x, scene.render.resolution_y = w, h
    scene.view_settings.view_transform = "Raw"
    scene.render.image_settings.file_format = "OPEN_EXR"
    cy.samples, cy.use_denoising = args.samples, True
    for name in names or VIEWS:
        eye, target = map(Vector, VIEWS[name])
        cam.location = eye
        cam.rotation_euler = (target - eye).to_track_quat("-Z", "Y").to_euler()
        path = args.work / f"view_{name}.exr"
        scene.render.filepath = str(path)
        bpy.ops.render.render(write_still=True)
        im = bpy.data.images.load(str(path))
        im.colorspace_settings.name = "Non-Color"
        px = np.empty(w * h * 4, np.float32)
        im.pixels.foreach_get(px)
        bpy.data.images.remove(im)
        path.unlink()
        px = px.reshape(h, w, 4)[..., :3] * args.exposure
        (args.work / f"view_{name}.png").write_bytes(
            png(to_bytes(srgb(curve(px)))))
        log("rendered", name)


# -- baking ----------------------------------------------------------------
def pixels(im):
    w, h = im.size
    px = np.empty(w * h * 4, np.float32)
    im.pixels.foreach_get(px)
    return px.reshape(h, w, 4)[..., :3]


def float_image(name, size, data=None):
    im = bpy.data.images.new(name, size, size, float_buffer=True)
    im.colorspace_settings.name = "Non-Color"
    if data is not None:
        rgba = np.ones((size, size, 4), np.float32)
        rgba[..., :3] = data
        im.pixels.foreach_set(rgba.ravel())
        im.update()
    return im


def bake(page):
    """Light arriving at each texel; -1 where nothing was drawn."""
    path = args.work / f"{page.name}.npy"
    if args.reuse and path.exists():
        return np.load(path).astype(np.float32)
    im = float_image("target", page.size,
                     np.full((page.size, page.size, 3), -1, np.float32))
    shared = {}
    for other in (*pages, glow):
        if other is not page:
            other.assign(shared)
        other.ob.select_set(other is page)
    page.assign({}, im)
    bpy.context.view_layer.objects.active = page.ob
    cy.samples = args.samples
    bk = scene.render.bake
    bk.margin, bk.use_clear = 0, False
    bpy.ops.object.bake(type="DIFFUSE", pass_filter={"DIRECT", "INDIRECT"},
                        uv_layer="bake")
    px = pixels(im).copy()
    np.save(path, px.astype(np.float16))
    bpy.data.images.remove(im)
    for mat in list(bpy.data.materials):
        if not mat.users:
            bpy.data.materials.remove(mat)
    log("baked", page.name)
    return px


def extend(data, steps):
    """Grow the drawn texels outwards into the gaps."""
    data = data.copy()
    for _ in range(steps):
        known = data[..., 0] >= 0
        total, count = np.zeros_like(data), np.zeros(known.shape, np.float32)
        for axis in (0, 1):
            for d in (-1, 1):
                near = np.roll(known, d, axis)
                total += np.roll(data, d, axis) * near[..., None]
                count += near
        new = ~known & (count > 0)
        data[new] = total[new] / count[new][:, None]
    return data


def denoise(data):
    """OpenImageDenoise through the compositor."""
    size = data.shape[0]
    sc = bpy.data.scenes.new("denoise")
    noisy = float_image("noisy", size, data)
    tree = bpy.data.node_groups.new("denoise", "CompositorNodeTree")
    tree.interface.new_socket("Image", in_out="OUTPUT",
                              socket_type="NodeSocketColor")
    sc.compositing_node_group = tree
    dn = tree.nodes.new("CompositorNodeDenoise")
    out = tree.nodes.new("NodeGroupOutput")
    src = tree.nodes.new("CompositorNodeImage")
    src.image = noisy
    tree.links.new(src.outputs[0], dn.inputs["Image"])
    tree.links.new(dn.outputs[0], out.inputs[0])
    sc.render.resolution_x = sc.render.resolution_y = size
    sc.render.resolution_percentage = 100
    sc.view_settings.view_transform = "Raw"
    sc.camera = cam
    sc.render.image_settings.file_format = "OPEN_EXR"
    sc.render.image_settings.color_depth = "16"
    path = args.work / "denoised.exr"
    sc.render.filepath = str(path)
    bpy.ops.render.render(write_still=True, scene=sc.name)
    res = bpy.data.images.load(str(path))
    res.colorspace_settings.name = "Non-Color"
    px = pixels(res).copy()
    for im in (res, noisy):
        bpy.data.images.remove(im)
    bpy.data.node_groups.remove(tree)
    bpy.data.scenes.remove(sc)
    path.unlink()
    return np.maximum(px, 0)


def restore_thin(clean, raw, members, limit=10):
    """Narrow strips: the denoiser mixes their atlas neighbours into them."""
    size = len(clean)
    for isl, _, px in members:
        x0, y0 = np.floor(px.min(0) * size + 1e-6).astype(int)
        x1, y1 = np.floor(px.max(0) * size + 1e-6).astype(int) + 1
        if min(x1 - x0, y1 - y0) > limit:
            continue
        a = raw[y0:y1, x0:x1]
        known = a[..., 0] >= 0
        if not known.any():
            continue
        a = np.where(known[..., None], a, a[known].mean(0))
        for axis in (0, 1):  # Blur along the strip, and a little across.
            reach = min(6 if a.shape[axis] > limit else 1, a.shape[axis] - 1)
            if reach:
                wide = np.pad(a, [(reach, reach) if i == axis else (0, 0)
                                  for i in range(3)], "edge")
                total = np.cumsum(np.insert(wide, 0, 0, axis), axis)
                n = 2 * reach + 1
                a = (np.take(total, range(n, total.shape[axis]), axis)
                     - np.take(total, range(total.shape[axis] - n), axis)) / n
        clean[y0 - 2:y1 + 2, x0 - 2:x1 + 2] = np.pad(
            a, ((2, 2), (2, 2), (0, 0)), "edge")
    return clean


LIGHT_LIMIT = 5  # Light approaches this value close to a lamp.
AMBIENT = .02
CONTRAST = .6  # Below 1, dark areas are lifted and bright ones calmed...
MIDDLE = .5  # ...around this light, which stays the same.
LIGHT_SCALE = (LIGHT_LIMIT + WATER_GLOW) * args.exposure + AMBIENT


def finish_light(page):
    """Smooth one page; exposure and ambient light are included."""
    cache = args.work / f"clean_{page.name}.npy"
    if args.reuse and cache.exists():
        lm = np.load(cache).astype(np.float32)
    else:
        raw = bake(page)
        if page.cell:  # One colour for each leaf.
            n, c = page.size // page.cell, page.cell
            cells = raw.reshape(n, c, n, c, 3)
            known = cells[..., :1] >= 0
            total = (cells * known).sum((1, 3))
            lm = total / np.maximum(known.sum((1, 3)), 1)
            lm = np.repeat(np.repeat(lm, c, 0), c, 1)
        else:
            full = np.maximum(extend(raw, 4), 0)
            lm = restore_thin(denoise(full), raw, page.members)
        np.save(cache, lm.astype(np.float16))
    lm = lm / (1 + lm.max(-1, keepdims=True) / LIGHT_LIMIT)
    lm *= (np.maximum(lm.max(-1, keepdims=True), 1e-4) / MIDDLE) ** (CONTRAST - 1)
    lm = lm * args.exposure + AMBIENT
    if "water" in page.names:  # It also shines by itself.
        for isl, _, px in page.members:
            if isl.mat == "water":
                x0, y0 = np.floor(px.min(0) * page.size).astype(int) - 2
                x1, y1 = np.floor(px.max(0) * page.size).astype(int) + 3
                lm[y0:y1, x0:x1] += WATER_GLOW * args.exposure
    return lm


def srgb(a):
    a = np.clip(a, 0, 1)
    return np.where(a <= .0031308, a * 12.92, 1.055 * a ** (1 / 2.4) - .055)


def curve(x):
    """Same curve as crates/demo/shaders/lightmapped.frag, linear."""
    x = x + np.maximum(x.max(-1, keepdims=True) - 1.5, 0) * .06
    x = x * .72
    peak = np.maximum(x.max(-1, keepdims=True), 1e-5)
    x = x * np.clip((peak / .18) ** .3, .4, 1.15)
    return np.clip(x * (2.51 * x + .03) / (x * (2.43 * x + .59) + .14), 0, 1)


def to_bytes(a, dither=.5):
    """Bottom row first to 8-bit, top row first."""
    return np.flipud(np.clip(np.floor(a * 255 + dither), 0, 255)
                     .astype(np.uint8))


def png(rgb):
    """Lossless 8-bit RGB PNG with the usual per-row filter choice."""
    h, w = rgb.shape[:2]
    x = np.zeros((h + 1, w * 3 + 3), np.int16)
    x[1:, 3:] = rgb.reshape(h, -1)
    rows = []
    for y in range(1, h + 1):
        cur, a, b, c = x[y, 3:], x[y, :-3], x[y - 1, 3:], x[y - 1, :-3]
        pa, pb, pc = np.abs(b - c), np.abs(a - c), np.abs(a + b - 2 * c)
        paeth = np.where((pa <= pb) & (pa <= pc), a, np.where(pb <= pc, b, c))
        tried = np.stack([cur, cur - a, cur - b, cur - (a + b) // 2,
                          cur - paeth]).astype(np.uint8)
        best = int(np.abs(tried.view(np.int8).astype(np.int32)).sum(1).argmin())
        rows.append(bytes([best]) + tried[best].tobytes())

    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
            + chunk(b"IEND", b""))


def glow_image(shape, size=256):
    """Brightness across a lamp, 0..1, bottom row first."""
    y, x = (np.mgrid[0:size, 0:size] + .5) / size
    r = np.hypot(x - .5, y - .5) * 2
    rng = np.random.default_rng(3)
    if shape == "disc":  # A hot middle behind frosted glass.
        return .34 + .66 * np.exp(-(r / .62) ** 2)
    if shape == "alcove":  # Lit from a lamp hidden at the bottom.
        side = 1 - .45 * (np.abs(x - .5) * 2) ** 2.5
        return side * (.16 + .84 * np.exp(-((y - .05) / .52) ** 2))
    if shape == "panel":
        d = np.minimum(np.minimum(x, 1 - x), np.minimum(y, 1 - y))
        return .45 + .55 * np.clip(d / .22, 0, 1)
    assert shape == "window"  # Blinds, a little askew.
    slat = (y * 22 + .25 * np.sin(x * 9)) % 1
    drop = np.clip((y - .30) * 40, 0, 1)
    v = (.55 + .45 * np.clip(slat * 3, 0, 1)) * drop * .6
    v += (1 - drop) * (.55 + .45 * y)
    v *= .8 + .4 * np.exp(-((x - .35) ** 2 + (y - .6) ** 2) / .1)
    return np.clip(v + rng.normal(0, .012, v.shape), 0, 1)


def glow_color(color, power):
    return curve(np.asarray(color, float) * min(power, SHOWN))


def jpeg(rgb, name):
    im = bpy.data.images.new(name, rgb.shape[1], rgb.shape[0])
    rgba = np.ones((*rgb.shape[:2], 4), np.float32)
    rgba[..., :3] = rgb
    im.pixels.foreach_set(rgba.ravel())
    path = args.work / f"{name}.jpg"
    im.filepath_raw, im.file_format = str(path), "JPEG"
    im.save(quality=90)
    bpy.data.images.remove(im)
    return path.read_bytes()


# -- backdrop --------------------------------------------------------------
def star_sky(w=4096, h=2048):
    """Black sky with big four-pointed stars, as on a painted film set."""
    rng = np.random.default_rng(5)
    px = np.zeros((h, w, 3), np.float32)
    px[:] = np.array([.004, .004, .012])
    yy, xx = np.mgrid[-90:91, -90:91].astype(np.float32)

    def stamp(u, v, size, tint):
        r = np.hypot(xx, yy) / size
        cross = np.exp(-np.abs(xx) / (size * .22)) * np.exp(
            -np.abs(yy) / (size * 3.2)) + np.exp(
            -np.abs(yy) / (size * .22)) * np.exp(-np.abs(xx) / (size * 3.2))
        glow = np.exp(-r * r * 3) * 2 + .25 * np.exp(-r * 1.2) + cross
        glow *= np.clip(1 - np.hypot(xx, yy) / 90, 0, 1)
        x, y = int(u * w), int(np.clip(v, .06, .94) * h)
        cols = (np.arange(-90, 91) + x) % w
        px[y - 90:y + 91][:, cols] += glow[..., None] * np.array(tint)

    for _ in range(110):
        stamp(rng.random(), .5 + .44 * rng.random(), rng.uniform(4, 11),
              (.72, .76, 1) if rng.random() < .8 else (1, .7, .95))
    for _ in range(1500):
        stamp(rng.random(), rng.random(), rng.uniform(.7, 1.6),
              np.array((.5, .55, .8)) * rng.uniform(.3, 1))
    return srgb(px)


def planet(dark, light, bands, w=1024, h=512, seed=0):
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0:h, 0:w] / np.array([h, w])[:, None, None]
    f = np.zeros((h, w))
    for i in range(1, 7):
        for _ in range(3):
            a = rng.integers(0, 3 * i + 1)
            f += np.sin(2 * np.pi * (a * u) + rng.random() * 7
                        + (i * 3) * bands * v) / i
    f = (np.tanh(f * .8) + 1) / 2
    col = hex_linear(dark) * (1 - f[..., None]) \
        + hex_linear(light) * f[..., None]
    grain = np.random.default_rng(seed + 9).normal(0, .05, (h, w, 1))
    col = col * (1 + grain)
    lon = u * 2 * np.pi
    shade = np.clip(np.cos(lon - 4.0) * np.sin(v * np.pi) * .75 + .4, .03, 1)
    return srgb(col * shade[..., None] * 1.3)


PLANETS = [  # centre, radius, dark, light, banding, ring
    ((-150, 420, 260), 42, "#8c1f12", "#f26a35", 3, True),
    ((210, 330, 330), 34, "#1c2a6b", "#8fb0e8", 1, False),
    ((330, -120, 240), 30, "#0e5a34", "#4fd08a", 1, False),
    ((-380, 60, 250), 46, "#5a2a7a", "#d79be0", 3, True),
    ((-60, -400, 280), 38, "#8a1524", "#ef5a5a", 1, False),
]


def sphere(centre, radius, seg, inward):
    rings = seg // 2
    lat, lon = np.meshgrid(np.linspace(-np.pi / 2, np.pi / 2, rings + 1),
                           np.linspace(0, 2 * np.pi, seg + 1), indexing="ij")
    p = np.stack([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon),
                  np.sin(lat)], -1).reshape(-1, 3) * radius + centre
    t = np.stack([lon / (2 * np.pi), lat / np.pi + .5], -1).reshape(-1, 2)
    i = (np.arange(rings)[:, None] * (seg + 1) + np.arange(seg)).ravel()
    a, b, c, d = i, i + 1, i + seg + 2, i + seg + 1
    tri = np.concatenate([np.stack([a, b, c], 1), np.stack([a, c, d], 1)])
    return p, t, tri[:, ::-1] if inward else tri


def planet_ring(centre, radius, seg=64):
    a = np.linspace(0, 2 * np.pi, seg + 1)
    x = np.array([.94, .1, .33]) / np.linalg.norm([.94, .1, .33])
    y = np.cross([-.3, -.25, .9], x)
    y /= np.linalg.norm(y)
    p = [np.array(centre) + (np.cos(a)[:, None] * x + np.sin(a)[:, None] * y)
         * radius * s for s in (1.45, 2.0)]
    t = np.full((2 * (seg + 1), 2), (.55, .5))
    i = np.arange(seg)
    o = seg + 1
    tri = np.concatenate([np.stack([i, i + o, i + o + 1], 1),
                          np.stack([i, i + o + 1, i + 1], 1)])
    return np.concatenate(p), t, tri


# -- export ----------------------------------------------------------------
class Glb:
    def __init__(self):
        self.blob, self.views, self.accessors = bytearray(), [], []
        self.g = {
            "asset": {"version": "2.0", "generator": "tools/dream-garden-map"},
            "extensionsUsed": ["KHR_materials_unlit"], "scene": 0,
            "scenes": [{"nodes": []}], "nodes": [], "meshes": [],
            "materials": [], "textures": [], "images": [],
            # The lightmap's padding only covers mip levels 0 and 1.
            "samplers": [{"magFilter": 9729, "minFilter": 9987,
                          "wrapS": 33071, "wrapT": 33071,
                          "extras": {"maxMipLevel": 1}},
                         {"magFilter": 9729, "minFilter": 9987,
                          "wrapS": 10497, "wrapT": 10497},
                         {"magFilter": 9729, "minFilter": 9987,
                          "wrapS": 33071, "wrapT": 33071}]}

    def view(self, data, target=None):
        self.blob.extend(b"\0" * (-len(self.blob) % 4))
        v = {"buffer": 0, "byteOffset": len(self.blob),
             "byteLength": len(data)}
        if target:
            v["target"] = target
        self.blob.extend(data)
        self.views.append(v)
        return len(self.views) - 1

    def accessor(self, a, kind, target, bounds=False):
        a = np.ascontiguousarray(a)
        acc = {"bufferView": self.view(a.tobytes(), target),
               "componentType": {"f": 5126, "I": 5125, "H": 5123}[
                   a.dtype.char.replace("L", "I")],
               "count": len(a), "type": kind}
        if a.dtype == np.uint16:
            acc["normalized"] = True
        if bounds:
            acc["min"], acc["max"] = a.min(0).tolist(), a.max(0).tolist()
        self.accessors.append(acc)
        return len(self.accessors) - 1

    def texture(self, data, name, sampler):
        g = self.g
        kind = "image/png" if data[:4] == b"\x89PNG" else "image/jpeg"
        g["images"].append({"mimeType": kind, "name": name,
                            "bufferView": self.view(data)})
        g["textures"].append({"sampler": sampler,
                              "source": len(g["images"]) - 1})
        return len(g["textures"]) - 1

    def material(self, name, texture=None, factor=None, lightmap=None):
        pbr = {"metallicFactor": 0}
        if texture is not None:
            pbr["baseColorTexture"] = {"index": texture}
        if factor is not None:
            pbr["baseColorFactor"] = [*map(float, factor), 1]
        m = {"name": name, "pbrMetallicRoughness": pbr,
             "extensions": {"KHR_materials_unlit": {}}}
        if lightmap is not None:
            m["extras"] = {"lightmap": {
                "version": 1, "texture": lightmap, "texCoord": 1,
                "scale": LIGHT_SCALE, "encoding": "srgb8-scaled-linear"}}
        self.g["materials"].append(m)
        return len(self.g["materials"]) - 1

    def mesh(self, name, material, co, tex, tri, light=None):
        g = self.g
        co = np.asarray(co, np.float32)

        def uv(a):
            a = np.array(a, np.float32)
            a[:, 1] = 1 - a[:, 1]
            # Half the size where the range allows it.
            if len(a) > 50000 and a.min() >= 0 and a.max() <= 1:
                a = np.round(a * 65535).astype(np.uint16)
            return self.accessor(a, "VEC2", 34962)

        attributes = {
            "POSITION": self.accessor(np.stack(
                [co[:, 0], co[:, 2], -co[:, 1]], 1), "VEC3", 34962, True),
            "TEXCOORD_0": uv(tex)}
        if light is not None:
            attributes["TEXCOORD_1"] = uv(light)
        g["meshes"].append({"name": name, "primitives": [{
            "attributes": attributes, "material": material,
            "indices": self.accessor(np.asarray(tri, np.uint32).ravel(),
                                     "SCALAR", 34963)}]})
        g["nodes"].append({"name": name, "mesh": len(g["meshes"]) - 1})

    def write(self, path):
        g, blob = self.g, self.blob
        for i, (sound, at, reach) in enumerate(world.SOUNDS):
            node = {"name": f"sound{i}", "extras": {"sound": sound}}
            if at:
                node["translation"] = [at[0], at[2], -at[1]]
                node["extras"]["sound_range"] = list(reach)
            g["nodes"].append(node)
        g["scenes"][0]["nodes"] = list(range(len(g["nodes"])))
        blob.extend(b"\0" * (-len(blob) % 4))
        g.update(bufferViews=self.views, accessors=self.accessors,
                 buffers=[{"byteLength": len(blob)}])
        head = json.dumps(g, separators=(",", ":")).encode()
        head += b" " * (-len(head) % 4)
        size = 12 + 8 + len(head) + 8 + len(blob)
        with open(path, "wb") as f:
            f.write(struct.pack("<4sII", b"glTF", 2, size))
            f.write(struct.pack("<I4s", len(head), b"JSON") + head)
            f.write(struct.pack("<I4s", len(blob), b"BIN\0") + blob)
        add_collision(path)
        log(f"wrote {path}: {path.stat().st_size / 1e6:.1f} MB")


def part(page, slot):
    """Vertices and triangles of one surface of a page."""
    used = page.verts == slot
    new = np.cumsum(used) - 1
    return used, new[page.tri[page.slots == slot]]


def export(path):
    glb = Glb()
    rng = np.random.default_rng(1)
    base = {}
    for page in pages:
        lm = finish_light(page)
        assert lm.max() < LIGHT_SCALE, lm.max()
        # Noise hides banding, except on leaves, which hold one colour each.
        dither = .5 if page.cell else rng.random(lm.shape[:2])[..., None]
        light = glb.texture(png(to_bytes(srgb(lm / LIGHT_SCALE), dither)),
                            f"light_{page.name}", 0)
        uv = page.uv
        if page.cell:
            n = page.size // page.cell
            cells = np.arange(len(page.members))
            at = (np.stack([cells % n, cells // n], 1) + .5) / n
            uv = np.repeat(at, [len(m[0].co) for m in page.members], 0)
        for slot, name in enumerate(page.names):
            if name not in base:
                base[name] = glb.texture(
                    (args.textures / f"{name}.jpg").read_bytes(), name,
                    2 if fitted(name) else 1)
            used, tri = part(page, slot)
            glb.mesh(f"{name}.{page.name}",
                     glb.material(f"{name}.{page.name}", base[name],
                                  lightmap=light),
                     page.co[used], page.tile[used], tri, uv[used])
        log("finished", page.name, f"light up to {lm.max():.2f}")
    for slot, name in enumerate(glow.names):
        color, power, shape = GLOWS[name]
        if shape:
            image = glow_color(np.array(color) * glow_image(shape)[..., None],
                               power)
            mat = glb.material(name, glb.texture(
                png(to_bytes(srgb(image))), name, 2))
        else:
            mat = glb.material(name, factor=glow_color(color, power))
        used, tri = part(glow, slot)
        glb.mesh(name, mat, glow.co[used], glow.tile[used], tri)

    def backdrop(name, image, shape):
        glb.mesh(name, glb.material(name, glb.texture(
            jpeg(image, name), name, 0)), *shape)

    backdrop("sky", star_sky(), sphere(np.array((0, 30, 0)), 700, 48, True))
    for i, (c, r, dark, light, bands, ring) in enumerate(PLANETS):
        p, t, tri = sphere(np.array(c), r, 64, False)
        if ring:
            p2, t2, tri2 = planet_ring(c, r)
            tri = np.concatenate([tri, tri2 + len(p)])
            p, t = np.concatenate([p, p2]), np.concatenate([t, t2])
        backdrop(f"planet{i}", planet(dark, light, bands, seed=i), (p, t, tri))
    glb.write(path)


if args.preview is not None:
    preview(args.preview)
if args.output:
    export(args.output)
sys.stdout.flush()
os._exit(0)
