"""Build, light and bake the reactor map. See README.md for usage."""

import argparse
import json
import math
import os
import struct
import sys
import time
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).parent))
import emitters  # noqa: E402
import kit as kitlib  # noqa: E402
import layout  # noqa: E402
import palette  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("--textures", type=Path, required=True)
ap.add_argument("--work", type=Path, required=True)
ap.add_argument("--output", type=Path, help="map with baked lighting")
ap.add_argument("--unlit", type=Path, help="map with separate PBR textures")
ap.add_argument("--tiled", type=Path,
                help="unlit map with sharp repeating textures; no baking")
ap.add_argument("--style", choices=("photo", "painted"), default="photo",
                help="painted needs the output of painted.py")
ap.add_argument("--preview", nargs="*", help="render named views, no baking")
ap.add_argument("--atlas", type=int, default=4096)
ap.add_argument("--texels", type=float, default=45, help="texels per metre")
ap.add_argument("--samples", type=int, default=48)
ap.add_argument("--exposure", type=float, default=1.3)
ap.add_argument("--reuse", action="store_true", help="reuse finished passes")
args = ap.parse_args(sys.argv[sys.argv.index("--") + 1:])
PAINTED = args.style == "painted"
args.work.mkdir(parents=True, exist_ok=True)

# name: (image, metres per repeat, mean albedo, saturation kept, panels, wear)
SURFACES = {
    "wall": ("blue_metal_plate", 6, (.25, .265, .285), .2, .75, .8),
    "wall_dark": ("metal_plate_02", 6, (.14, .15, .17), .3, .5, .8),
    "trim": ("blue_metal_plate", 3, (.26, .27, .29), .15, .35, 1),
    "dark": ("green_metal_rust", 2, (.10, .105, .115), .1, 0, 1),
    "steel": ("green_metal_rust", 2, (.42, .43, .45), .1, 0, .5),
    "floor": ("metal_plate_02", 6, (.20, .197, .195), .35, .8, .2),
    "deck": ("blue_metal_plate", 6, (.20, .21, .23), .2, .8, .2),
    "tread": ("metal_plate", 1.6, (.22, .215, .21), .25, .15, .3),
    "grate": ("metal_plate", 1.2, (.13, .13, .13), .1, 0, .3),
    "orange": ("green_metal_rust", 2, (.52, .19, .04), .15, .25, 1),
    "rail": ("green_metal_rust", 2, (.52, .19, .04), .15, .25, 1),
    "pipe": ("rusty_painted_metal", 3, (.30, .33, .35), .3, 0, .4),
    "rust": ("rusty_painted_metal", 3, (.33, .15, .08), .8, 0, .4),
    "crate": ("container_side", 1.6, (.24, .25, .20), .2, .35, .6),
    "cont_red": ("container_side", 2.4, (.40, .08, .05), 0, 0, 1),
    "cont_blue": ("container_side", 2.4, (.06, .15, .28), 0, 0, 1),
    "cont_yellow": ("container_side", 2.4, (.50, .30, .05), 0, 0, 1),
    "hazard": (None, 1, None, 0, 0, .8),
}
LIGHTS = {
    "glow_white": ((.62, .80, 1.0), 12), "glow_cyan": ((.08, .62, 1.0), 14),
    "glow_amber": ((1.0, .42, .10), 16), "glow_red": ((1.0, .05, .02), 14),
    "glow_green": ((.16, 1.0, .22), 9), "glow_blue": ((.26, .48, 1.0), 14),
    "core": ((.08, .55, 1.0), 11), "coolant": ((.10, .85, .16), 2.2),
    "glow_tank": ((.12, .85, .22), 1.5), "holo": ((.10, .55, 1.0), 2.5),
    "black": ((.01, .01, .012), 1),
}
VIEWS = {
    "spawn": (layout.SPAWN, (0, 1.5, 1.5)),
    "hall_floor": ((-11, 4, -2.6), (4, 20, 1)),
    "hall_top": ((14.5, 35, 7.4), (-4, 10, -1)),
    "hall_side": ((-15, 6, 2.4), (6, 22, 1)),
    "cargo": ((43.5, 7, 2.4), (64, 22, -1)),
    "cargo_floor": ((58, 16, -2.7), (72, 20, -1)),
    "coolant": ((-43.5, 32.5, 2.4), (-60, 14, -2)),
    "coolant_floor": ((-49.5, 6, -2.6), (-60, 20, -2)),
    "coolant_stairs": ((-52.5, 3.2, -2.4), (-46, 11, -1.8)),
    "deck": ((-7, 55, 7.4), (3, 70, 3.5)),
    "deck_floor": ((8, 58, 2.4), (-3, 72, 4)),
    "corr_white": ((18.5, 17, 2.4), (40, 17, 2.2)),
    "corr_red": ((18.5, 6, -2.6), (40, 6, -2.8)),
    "corr_blue": ((18, 68, 2.4), (52, 69.5, 2.2)),
    "outside": ((130, -90, 110), (0, 30, 0)),
}


def log(*a):
    print(f"[{time.strftime('%H:%M:%S')}]", *a, flush=True)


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
scene.world = bpy.data.worlds.new("space")
scene.view_settings.view_transform = "Standard"
cy = scene.cycles
# Fewer bounces keep the shadows of the painted style deep.
cy.max_bounces = cy.diffuse_bounces = 2 if PAINTED else 6
cy.sample_clamp_indirect = 4
cy.use_light_tree = True
cy.use_adaptive_sampling = False

k = layout.build(palette.theme if PAINTED else None)
if PAINTED:
    # Paler lamps let the painted colours show; red stays pure.
    def pale(color, amount=.32):
        return tuple(c + (1 - c) * amount for c in color)

    for name in ("amber", "green", "blue"):
        color, power = LIGHTS[f"glow_{name}"]
        LIGHTS[f"glow_{name}"] = (pale(color), power)
    k.lamps = [(kind, p, size, power,
                color if color == layout.RED else pale(color), d, spread)
               for kind, p, size, power, color, d, spread in k.lamps]
total = len(k.islands)
islands = kitlib.cull_hidden(k.islands)
log(f"{total} islands, {len(islands)} after hidden-surface removal")
placed, n_atlas = kitlib.pack(islands, args.texels, args.atlas)


def image(path, color=True):
    im = bpy.data.images.load(str(path), check_existing=True)
    im.colorspace_settings.name = "sRGB" if color else "Non-Color"
    return im


def mean_linear(im):
    px = np.empty(len(im.pixels), np.float32)
    im.pixels.foreach_get(px)
    c = px.reshape(-1, 4)[:, :3].mean(0)
    return np.where(c < .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)


class Nodes:
    """Tiny shader-graph helper: each call returns the first output."""

    def __init__(self, name):
        self.mat = bpy.data.materials.new(name)
        self.t = self.mat.node_tree
        self.t.nodes.clear()

    def new(self, kind, inputs=(), out=0, **props):
        n = self.t.nodes.new("ShaderNode" + kind)
        for a, b in props.items():
            setattr(n, a, b)
        items = inputs.items() if isinstance(inputs, dict) else \
            enumerate(inputs)
        for key, v in items:
            if v is None:
                continue
            if isinstance(v, bpy.types.NodeSocket):
                self.t.links.new(v, n.inputs[key])
            else:
                n.inputs[key].default_value = v
        return n.outputs[out] if n.outputs else None

    def math(self, op, *v, clamp=False):
        return self.new("Math", v, operation=op, use_clamp=clamp)

    def mul(self, a, b):
        return self.new("VectorMath", (a, b), operation="MULTIPLY")

    def mix(self, f, a, b):
        return self.new("MixRGB", (f, a, b))

    def output(self, shader):
        self.new("OutputMaterial", (shader,))
        return self.mat


def uv(n, name):
    return n.new("UVMap", uv_map=name)


def surface_graph(n, name):
    """Returns (albedo, normal) sockets for a painted-metal surface."""
    img, scale, tint, sat, panel, wear = SURFACES[name]
    pos = n.new("NewGeometry")
    nrm = n.new("NewGeometry", out=1)

    def box(im, metres):
        v = n.new("VectorMath", {0: pos, "Scale": 1 / metres},
                  operation="SCALE")
        return n.new("TexImage", (v,), image=im, projection="BOX",
                     projection_blend=.1)

    height = None
    if img is None:  # Hazard stripes at 45 degrees in every plane.
        x, y, z = (n.new("SeparateXYZ", (pos,), out=i) for i in range(3))
        s = n.math("ADD", n.math("ADD", x, y), z)
        s = n.math("FRACT", n.math("MULTIPLY", s, 1.9))
        s = n.math("GREATER_THAN", s, .5)
        col = n.mix(s, (.035, .035, .04, 1), (.62, .36, .03, 1))
        tex = None
    else:
        im = image(args.textures / f"{img}_Diffuse.jpg")
        mean = mean_linear(im)
        lum = float(mean @ [.2126, .7152, .0722])
        target = np.array(tint)
        gain = target / (lum * (1 - sat) + mean * sat)
        tex = box(im, scale)
        grey = n.new("RGBToBW", (tex,))
        col = n.mix(sat, grey, tex)
        col = n.mul(col, tuple(float(g) for g in gain))
        height = n.math("MULTIPLY", grey, .012 / lum * .35)
    if panel:
        p = box(image(args.textures / "panels.png", False), 6)
        h, tone, seam = (n.new("SeparateColor", (p,), out=i) for i in range(3))
        t = n.math("ADD", n.math("MULTIPLY", tone, 1.5 * panel),
                   1 - .75 * panel)
        t = n.math("MULTIPLY", t, n.math(
            "SUBTRACT", 1, n.math("MULTIPLY", seam, .62 * panel)))
        col = n.mul(col, t)
        h = n.math("MULTIPLY", h, .05 * panel)
        height = n.math("ADD", h, height) if height else h
    # Grime gathers in occluded corners, broken up by noise.
    noise = n.new("TexNoise", {"Vector": pos, "Scale": 1.3, "Detail": 6})
    ao = n.new("AmbientOcclusion", {"Distance": .7}, out=1, samples=8)
    dirt = n.math("MULTIPLY", n.math("SUBTRACT", 1, ao),
                  n.math("ADD", noise, .55), clamp=True)
    col = n.mix(n.math("MULTIPLY", dirt, .8), col, (.022, .018, .014, 1))
    blotch = n.math("ADD", n.math("MULTIPLY", noise, .7), .65)
    col = n.mul(col, blotch)
    # Paint chipped off along edges, found by comparing bevelled normals.
    if wear:
        b = n.new("Bevel", {"Radius": .03}, samples=6)
        d = n.new("VectorMath", (b, nrm), operation="DOT_PRODUCT", out=1)
        e = n.math("MULTIPLY", n.math("SUBTRACT", .985, d), 9, clamp=True)
        fine = n.new("TexNoise", {"Vector": pos, "Scale": 9, "Detail": 4})
        e = n.math("MULTIPLY", e, n.math(
            "MULTIPLY", n.math("SUBTRACT", fine, .38), 5 * wear, clamp=True))
        e = n.math("MULTIPLY", e, ao)
        col = n.mix(n.math("MULTIPLY", e, .75), col, (.50, .50, .50, 1))
    normal = None
    if height:
        normal = n.new("Bump", {"Strength": .55, "Distance": 1,
                                "Height": height})
    return col, normal


def painted_graph(n, name):
    """Repeating painted texture plus a soft highlight along edges."""
    def tile(kind, color):
        return n.new("TexImage", (uv(n, "tile"),),
                     image=image(args.textures / f"paint_{name}{kind}.jpg",
                                 color))

    col = tile("", True)
    normal = n.new("NormalMap", {"Color": tile("_normal", False)},
                   uv_map="tile")
    b = n.new("Bevel", {"Radius": .035}, samples=6)
    d = n.new("VectorMath", (b, n.new("NewGeometry", out=1)),
              operation="DOT_PRODUCT", out=1)
    ao = n.new("AmbientOcclusion", {"Distance": .2}, out=1, samples=6)
    e = n.math("MULTIPLY", n.math("SUBTRACT", .985, d), 8, clamp=True)
    e = n.math("MULTIPLY", n.math("MULTIPLY", e, ao), .4)
    return n.mix(e, col, (.80, .76, .66, 1)), normal


def make_material(name, mode, target=None, albedo=None):
    """mode: "full" (preview), "albedo" or "light"; target: bake image."""
    n = Nodes(f"{name}.{mode}")
    if name in LIGHTS:
        color, power = LIGHTS[name]
        out = n.new("Emission", ((*color, 1), power))
    elif name in ("screen", "sign"):
        col = n.new("TexImage", (uv(n, "src"),), extension="EXTEND",
                    image=image(args.textures / "decals.png"))
        if name == "screen":
            out = n.new("Emission", (col, 2.6))
        else:
            if mode == "light":
                col = n.new("TexImage", (uv(n, "bake"),), image=albedo)
            out = n.new("BsdfDiffuse", (col,))
    else:
        col, normal = (painted_graph if PAINTED else surface_graph)(n, name)
        if mode == "light":
            col = n.new("TexImage", (uv(n, "bake"),), image=albedo)
        out = n.new("BsdfDiffuse", {"Color": col, "Normal": normal})
    mat = n.output(out)
    if target:
        t = n.t.nodes.new("ShaderNodeTexImage")
        t.image = target
        n.t.links.new(uv(n, "bake"), t.inputs[0])
        n.t.nodes.active = t
    return mat


def metric_uv(isl):
    """UVs in metres; axis-aligned surfaces share one world-space grid."""
    co = np.array([tuple(c) for c in isl.co])
    if not isl.smooth:
        a, b, c = co[list(isl.polys[0][:3])]
        n = np.cross(b - a, c - a)
        n /= max(np.linalg.norm(n), 1e-12)
        axis = int(np.abs(n).argmax())
        if abs(n[axis]) > .999:
            s = np.sign(n[axis])
            if axis == 2:
                return np.stack([co[:, 0] * s, co[:, 1]], 1)
            u = co[:, 1] * s if axis == 0 else -co[:, 0] * s
            return np.stack([u, co[:, 2]], 1)
    return np.array(isl.uv, float)


def make_mesh(index):
    """Join all islands of one atlas; no vertices are shared between them."""
    co, faces, buv, suv, mats, smooth, names = [], [], [], [], [], [], {}
    tuv = []
    for isl, (atlas, px) in zip(islands, placed):
        if atlas != index:
            continue
        o = len(co)
        co.extend(isl.co)
        slot = names.setdefault(isl.mat, len(names))
        tile = None
        if PAINTED and isl.mat in palette.PAINTED:
            tile = metric_uv(isl) / palette.PAINTED[isl.mat][1]
        for p in isl.polys:
            faces.append([o + i for i in p])
            mats.append(slot)
            smooth.append(isl.smooth)
            for i in p:
                buv.append(px[i])
                suv.append(isl.src[i] if isl.src else (0, 0))
                tuv.append(tile[i] if tile is not None else (0, 0))
    me = bpy.data.meshes.new(f"atlas{index}")
    me.from_pydata(co, [], faces)
    me.polygons.foreach_set("use_smooth", smooth)
    for name, data in (("bake", buv), ("src", suv), ("tile", tuv)):
        layer = me.uv_layers.new(name=name)
        layer.uv.foreach_set("vector", np.array(data, np.float32).ravel())
    for name in names:
        me.materials.append(None)
    me.polygons.foreach_set("material_index", mats)
    ob = bpy.data.objects.new(me.name, me)
    scene.collection.objects.link(ob)
    return ob, list(names)


objects = [make_mesh(i) for i in range(n_atlas)]
log("triangles", sum(len(p.vertices) - 2 for o, _ in objects
                     for p in o.data.polygons))


def assign(mode, targets=None, albedos=None):
    cache = {}
    for i, (ob, names) in enumerate(objects):
        slots = ob.data.materials  # clear() would reset the face indices.
        for slot, name in enumerate(names):
            key = (name, i if targets else 0)
            if key not in cache:
                cache[key] = make_material(
                    name, mode, targets and targets[i], albedos and albedos[i])
            if slot < len(slots):
                slots[slot] = cache[key]
            else:
                slots.append(cache[key])


def add_lamps():
    for i, (kind, p, size, power, color, d, spread) in enumerate(k.lamps):
        la = bpy.data.lights.new(f"lamp{i}", kind)
        la.energy, la.color = power, color
        if kind == "AREA":
            la.size, la.spread = size, math.radians(spread)
        else:
            la.shadow_soft_size = size
        ob = bpy.data.objects.new(la.name, la)
        ob.location = p
        ob.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
        scene.collection.objects.link(ob)
    # Sunlight raking through the observation windows.
    la = bpy.data.lights.new("sun", "SUN")
    la.energy, la.angle, la.color = 14, math.radians(.6), (1, .86, .68)
    ob = bpy.data.objects.new("sun", la)
    ob.rotation_euler = Vector((-.42, -.75, -.38)).to_track_quat(
        "-Z", "Y").to_euler()
    scene.collection.objects.link(ob)


add_lamps()

# -- space backdrop --------------------------------------------------------
# name: (centre, radius, texture, segments, faces inwards)
BACKDROP = {
    "sky": ((0, 30, 0), 700, "sky.jpg", 48, True),
    "planet": ((150, 560, 40), 210, "planet.jpg", 64, False),
    "moon": ((560, 110, 12), 85, "moon.jpg", 48, False),
}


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


def preview(names):
    assign("full")
    for name, (c, r, tex, seg, inward) in BACKDROP.items():
        p, t, tri = sphere(np.array(c), r, seg, inward)
        me = bpy.data.meshes.new(name)
        me.from_pydata(p.tolist(), [], tri.tolist())
        me.uv_layers.new(name="src").uv.foreach_set(
            "vector", t[tri.ravel()].astype(np.float32).ravel())
        n = Nodes(name)
        im = n.new("TexImage", (uv(n, "src"),),
                   image=image(args.textures / tex))
        me.materials.append(n.output(n.new("Emission", (im, 1))))
        ob = bpy.data.objects.new(name, me)
        for ray in ("diffuse", "shadow", "glossy"):
            setattr(ob, f"visible_{ray}", False)
        scene.collection.objects.link(ob)
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    cam.data.sensor_fit, cam.data.angle = "VERTICAL", math.radians(55)
    cam.data.clip_end = 2000
    scene.render.resolution_x, scene.render.resolution_y = 960, 540
    scene.view_settings.view_transform = "AgX"
    cy.samples, cy.use_denoising = 24, True
    for name in names or VIEWS:
        eye, target = map(Vector, VIEWS[name])
        cam.location = eye
        cam.rotation_euler = (target - eye).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = str(args.work / f"view_{name}.png")
        bpy.ops.render.render(write_still=True)
        log("rendered", name)


# -- baking ----------------------------------------------------------------
def pixels(im):
    px = np.empty(args.atlas * args.atlas * 4, np.float32)
    im.pixels.foreach_get(px)
    return px.reshape(args.atlas, args.atlas, 4)[..., :3]


def bake(kind, samples, tag, albedos=None, passes=()):
    """Bake one pass for every atlas; results are cached as .npy files."""
    files = [args.work / f"{tag}{i}.npy" for i in range(n_atlas)]
    if args.reuse and all(f.exists() for f in files):
        return files
    cy.samples = samples
    scene.render.bake.margin = 3
    scene.render.bake.margin_type = "EXTEND"
    scene.render.bake.use_clear = True
    for i, (ob, _) in enumerate(objects):
        im = bpy.data.images.new(f"{tag}{i}", args.atlas, args.atlas,
                                 float_buffer=True)
        im.colorspace_settings.name = "Non-Color"
        assign("light" if albedos else "albedo",
               [im] * n_atlas, albedos)
        for other, _ in objects:
            other.select_set(other is ob)
        bpy.context.view_layer.objects.active = ob
        bpy.ops.object.bake(type=kind, pass_filter=set(passes),
                            uv_layer="bake", normal_space="TANGENT")
        np.save(files[i], pixels(im).astype(np.float16))
        bpy.data.images.remove(im)
        for m in list(bpy.data.materials):
            if not m.users:
                bpy.data.materials.remove(m)
        log("baked", tag, i)
    return files


def denoise(data, name):
    """Run OpenImageDenoise over a baked atlas through the compositor."""
    sc = bpy.data.scenes.new("denoise")
    im = bpy.data.images.new(name, args.atlas, args.atlas, float_buffer=True)
    im.colorspace_settings.name = "Non-Color"
    rgba = np.ones((args.atlas, args.atlas, 4), np.float32)
    rgba[..., :3] = data
    im.pixels.foreach_set(rgba.ravel())
    im.update()
    tree = bpy.data.node_groups.new("denoise", "CompositorNodeTree")
    tree.interface.new_socket("Image", in_out="OUTPUT",
                              socket_type="NodeSocketColor")
    sc.compositing_node_group = tree
    src = tree.nodes.new("CompositorNodeImage")
    src.image = im
    dn = tree.nodes.new("CompositorNodeDenoise")
    out = tree.nodes.new("NodeGroupOutput")
    tree.links.new(src.outputs[0], dn.inputs[0])
    tree.links.new(dn.outputs[0], out.inputs[0])
    sc.render.resolution_x = sc.render.resolution_y = args.atlas
    sc.render.resolution_percentage = 100
    sc.view_settings.view_transform = "Raw"
    sc.camera = bpy.data.objects.new("c", bpy.data.cameras.new("c"))
    sc.collection.objects.link(sc.camera)
    sc.render.image_settings.file_format = "OPEN_EXR"
    sc.render.image_settings.color_depth = "16"
    path = args.work / f"{name}.exr"
    sc.render.filepath = str(path)
    bpy.ops.render.render(write_still=True, scene=sc.name)
    res = bpy.data.images.load(str(path))
    res.colorspace_settings.name = "Non-Color"
    px = pixels(res)
    for x in (res, im):
        bpy.data.images.remove(x)
    bpy.data.node_groups.remove(tree)
    bpy.data.scenes.remove(sc)
    path.unlink()
    return np.maximum(px, 0)


def smooth_thin(clean, raw, index, limit=20, reach=6):
    """Filter narrow islands on their own.

    The denoiser sees the whole atlas and bleeds light between neighbouring
    strips, so these use the raw samples, averaged along their length.
    """
    for (atlas, px) in placed:
        if atlas != index:
            continue
        x0, y0 = np.floor(px.min(0) * args.atlas + 1e-6).astype(int)
        x1, y1 = np.floor(px.max(0) * args.atlas + 1e-6).astype(int) + 1
        if min(x1 - x0, y1 - y0) > limit:
            continue
        a = raw[y0:y1, x0:x1].astype(np.float64)
        for axis in (0, 1):
            n = a.shape[axis]
            # Average along the strip, and only lightly across it.
            m = min(reach if n == max(a.shape[:2]) else 1, n - 1)
            c = np.cumsum(a, axis)
            c = np.concatenate([np.zeros_like(c.take([0], axis)), c], axis)
            i = np.arange(n)
            lo, hi = np.maximum(i - m, 0), np.minimum(i + m + 1, n)
            shape = [1, 1, 1]
            shape[axis] = n
            a = (c.take(hi, axis) - c.take(lo, axis)) / (hi - lo).reshape(
                shape)
        # Extend into the padding so that bilinear sampling stays clean.
        pad = 2
        clean[max(y0 - pad, 0):y1 + pad, max(x0 - pad, 0):x1 + pad] = np.pad(
            a, ((min(pad, y0), pad), (min(pad, x0), pad), (0, 0)), "edge")
    return clean


def tonemap(x):
    """ACES-style curve with a little highlight desaturation, sRGB output."""
    x = x + np.maximum(x.max(-1, keepdims=True) - 1.5, 0) * .06
    x = x * .72
    if PAINTED:  # Contrast around mid-grey, applied to luminance.
        lum = np.maximum(x.max(-1, keepdims=True), 1e-5)
        x = x * np.clip((lum / .18) ** .3, .4, 1.15)
    x = x * (2.51 * x + .03) / (x * (2.43 * x + .59) + .14)
    return srgb(x)


def srgb(a):
    a = np.clip(a, 0, 1)
    return np.where(a <= .0031308, a * 12.92, 1.055 * a ** (1 / 2.4) - .055)


def to_bytes(a):
    """Float texels, bottom row first, to 8-bit, top row first."""
    return np.flipud((np.clip(a, 0, 1) * 255 + .5).astype(np.uint8))


def bake_unlit():
    """Lighting-free textures: albedo, tangent-space normal and emission."""
    normal = bake("NORMAL", 4, "normal")
    emis = bake("EMIT", 1, "emit")
    albedo = bake("DIFFUSE", 32 if PAINTED else 12, "albedo", passes=("COLOR",))
    for i in range(n_atlas):
        e = np.load(emis[i]).astype(np.float32)
        yield {"base": to_bytes(srgb(np.load(albedo[i]).astype(np.float32))),
               "normal": to_bytes(np.load(normal[i]).astype(np.float32)),
               "emissive": to_bytes(srgb(e / np.maximum(
                   e.max(-1, keepdims=True), 1)))}


def bake_lit():
    emis = bake("EMIT", 1, "emit")
    albedo = bake("DIFFUSE", 32 if PAINTED else 12, "albedo", passes=("COLOR",))
    images = []
    for i, f in enumerate(albedo):
        im = bpy.data.images.new(f"albedo_tex{i}", args.atlas, args.atlas,
                                 float_buffer=False)
        im.colorspace_settings.name = "sRGB"
        a = np.clip(np.load(f).astype(np.float32), 0, 1)
        rgba = np.ones((args.atlas, args.atlas, 4), np.float32)
        rgba[..., :3] = srgb(a)
        im.pixels.foreach_set(rgba.ravel())
        im.pack()
        images.append(im)
    light = bake("DIFFUSE", args.samples, "light", images,
                 ("DIRECT", "INDIRECT"))
    rng = np.random.default_rng(1)
    for i in range(n_atlas):
        cache = args.work / f"clean{i}.npy"
        if args.reuse and cache.exists():
            lm = np.load(cache).astype(np.float32)
        else:
            raw = np.load(light[i]).astype(np.float32)
            lm = smooth_thin(denoise(raw, f"light{i}"), raw, i)
            np.save(cache, lm.astype(np.float16))
        if PAINTED:  # Roll off surfaces close to a lamp instead of clipping.
            lm = lm / (1 + lm.max(-1, keepdims=True) / 5)
        a = np.load(albedo[i]).astype(np.float32)
        e = np.load(emis[i]).astype(np.float32)
        # Compress visible lamps so that they keep their hue.
        e *= 2.4 / (2.4 + e.max(-1, keepdims=True))
        rgb = tonemap(a * (lm * args.exposure + (.035 if PAINTED else .012)) + e)
        rgb = rgb * 255 + rng.random(rgb.shape[:2])[..., None]
        log("composited", i)
        yield {"base": np.flipud(np.clip(rgb, 0, 255).astype(np.uint8))}


# -- export ----------------------------------------------------------------
def encode(rgb, name):
    """Encode with Blender's own JPEG writer; no extra Python packages."""
    h, w = rgb.shape[:2]
    im = bpy.data.images.new(name, w, h)
    rgba = np.ones((h, w, 4), np.float32)
    rgba[..., :3] = np.flipud(rgb) / 255
    im.pixels.foreach_set(rgba.ravel())
    path = args.work / f"{name}.jpg"
    im.filepath_raw, im.file_format = str(path), "JPEG"
    im.save(quality=90)
    bpy.data.images.remove(im)
    return path.read_bytes()


def tangent_frames(ob):
    """Per-vertex normals and tangents; w is the bitangent sign."""
    me = ob.data
    me.calc_tangents(uvmap="bake")
    n = len(me.loops)
    vert = np.empty(n, np.int32)
    nrm, tan = np.empty(n * 3, np.float32), np.empty(n * 3, np.float32)
    sign = np.empty(n, np.float32)
    me.loops.foreach_get("vertex_index", vert)
    me.loops.foreach_get("normal", nrm)
    me.loops.foreach_get("tangent", tan)
    me.loops.foreach_get("bitangent_sign", sign)
    me.free_tangents()

    def average(a):
        out = np.zeros((len(me.vertices), 3), np.float64)
        np.add.at(out, vert, a.reshape(-1, 3))
        return out / np.maximum(np.linalg.norm(out, axis=1), 1e-9)[:, None]

    normals = average(nrm)
    tangents = average(tan)
    tangents -= normals * (normals * tangents).sum(1, keepdims=True)
    tangents /= np.maximum(np.linalg.norm(tangents, axis=1), 1e-9)[:, None]
    w = np.empty(len(me.vertices))
    w[vert] = sign
    return normals, tangents, w


def y_up(a):
    a = np.asarray(a, np.float32)
    return np.stack([a[:, 0], a[:, 2], -a[:, 1]], 1)


def gltf_lights():
    """Lamps used by the bake as KHR_lights_punctual (approximate units)."""
    lights, nodes = [], []
    for ob in scene.objects:
        if ob.type != "LIGHT":
            continue
        la = ob.data
        color = [round(c, 4) for c in la.color]
        d = ob.matrix_world.to_3x3() @ Vector((0, 0, -1))
        rot = Vector((0, 0, -1)).rotation_difference(
            Vector((d.x, d.z, -d.y)))
        x, y, z = ob.location
        light = {"name": ob.name, "color": color}
        if la.type == "SUN":
            light.update(type="directional", intensity=la.energy)
        elif la.type == "POINT":
            light.update(type="point", intensity=la.energy)
        else:  # Area lamps become wide spots.
            light.update(type="spot", intensity=la.energy, spot={
                "innerConeAngle": .6, "outerConeAngle": 1.5})
        nodes.append({"name": ob.name, "translation": [x, z, -y],
                      "rotation": [rot.x, rot.y, rot.z, rot.w],
                      "extensions": {"KHR_lights_punctual": {
                          "light": len(lights)}}})
        lights.append(light)
    return lights, nodes


class Glb:
    """Minimal GLB writer."""

    def __init__(self):
        self.blob, self.views, self.accessors = bytearray(), [], []
        self.g = {
            "asset": {"version": "2.0", "generator": "tools/reactor-map"},
            "extensionsUsed": ["KHR_materials_unlit"], "scene": 0,
            "scenes": [{"nodes": []}], "nodes": [], "meshes": [],
            "materials": [], "textures": [], "images": [],
            # Clamped atlases have padding for levels 0 and 1 only.
            "samplers": [
                {"magFilter": 9729, "minFilter": 9987, "wrapS": 33071,
                 "wrapT": 33071, "extras": {"maxMipLevel": 1}},
                {"magFilter": 9729, "minFilter": 9987, "wrapS": 10497,
                 "wrapT": 10497}]}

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
        ctype = 5126 if a.dtype == np.float32 else 5125
        acc = {"bufferView": self.view(a.tobytes(), target),
               "componentType": ctype, "count": len(a), "type": kind}
        if bounds:
            acc["min"], acc["max"] = a.min(0).tolist(), a.max(0).tolist()
        self.accessors.append(acc)
        return len(self.accessors) - 1

    def texture(self, data, name, repeat=False):
        g = self.g
        mime = "image/png" if data[:4] == b"\x89PNG" else "image/jpeg"
        g["images"].append({"mimeType": mime, "name": name,
                            "bufferView": self.view(data)})
        g["textures"].append({"sampler": int(repeat),
                              "source": len(g["images"]) - 1})
        return {"index": len(g["textures"]) - 1}

    def mesh(self, name, material, co, tex, tri, frames=None):
        """`tex` has its origin at the bottom left, as in Blender."""
        g = self.g
        tex = np.asarray(tex, np.float32).copy()
        tex[:, 1] = 1 - tex[:, 1]
        attributes = {
            "POSITION": self.accessor(y_up(co), "VEC3", 34962, True),
            "TEXCOORD_0": self.accessor(tex, "VEC2", 34962)}
        if frames:
            nrm, tan, w = frames
            attributes["NORMAL"] = self.accessor(y_up(nrm), "VEC3", 34962)
            attributes["TANGENT"] = self.accessor(np.column_stack(
                [y_up(tan), w]).astype(np.float32), "VEC4", 34962)
        g["materials"].append({"name": name, **material})
        g["meshes"].append({"name": name, "primitives": [{
            "attributes": attributes, "material": len(g["materials"]) - 1,
            "indices": self.accessor(np.asarray(tri, np.uint32).ravel(),
                                     "SCALAR", 34963)}]})
        g["nodes"].append({"name": name, "mesh": len(g["meshes"]) - 1})

    def backdrop(self):
        for name, (c, r, tex, seg, inward) in BACKDROP.items():
            data = (args.textures / tex).read_bytes()
            self.mesh(name, {
                "extensions": {"KHR_materials_unlit": {}},
                "pbrMetallicRoughness": {
                    "baseColorTexture": self.texture(data, name),
                    "metallicFactor": 0}},
                *sphere(np.array(c), r, seg, inward))

    def lights(self):
        lights, nodes = gltf_lights()
        self.g["extensionsUsed"].append("KHR_lights_punctual")
        self.g["extensions"] = {"KHR_lights_punctual": {"lights": lights}}
        self.g["nodes"].extend(nodes)

    def write(self, path):
        g, blob = self.g, self.blob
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
        emitters.place(path)
        log(f"wrote {path}: {size / 1e6:.1f} MB")


def triangles(isl, offset):
    for p in isl.polys:
        for j in range(1, len(p) - 1):
            yield offset + p[0], offset + p[j], offset + p[j + 1]


def export(path, atlases, lit):
    """Write a GLB from an iterable of {"base", "normal", "emissive"}."""
    glb = Glb()
    for index, maps in enumerate(atlases):
        co, tex, tri = [], [], []
        for isl, (atlas, px) in zip(islands, placed):
            if atlas != index:
                continue
            tri.extend(triangles(isl, len(co)))
            co.extend(tuple(c) for c in isl.co)
            tex.extend(px)
        name = f"station{index}"
        images = {kind: glb.texture(
            encode(rgb, f"{path.stem}{index}_{kind}"), f"{name}_{kind}")
            for kind, rgb in maps.items()}
        material = {"pbrMetallicRoughness": {
            "baseColorTexture": images["base"], "metallicFactor": 0,
            "roughnessFactor": .6}}
        if lit:
            material["extensions"] = {"KHR_materials_unlit": {}}
        else:
            material.update(normalTexture=images["normal"],
                            emissiveTexture=images["emissive"],
                            emissiveFactor=[1, 1, 1])
        # make_mesh() appended the vertices in this same order.
        glb.mesh(name, material, co, tex, tri,
                 None if lit else tangent_frames(objects[index][0]))
    glb.backdrop()
    if not lit:
        glb.lights()
    glb.write(path)


# -- repeating textures ----------------------------------------------------
PANEL_TILE = 6.0  # Metres covered by the panel sheet.


def load_pixels(name, size, color):
    """Image as (size, size, 3) floats, bottom row first."""
    im = bpy.data.images.load(str(args.textures / name))
    if tuple(im.size) != (size, size):
        im.scale(size, size)
    px = np.empty(size * size * 4, np.float32)
    im.pixels.foreach_get(px)
    bpy.data.images.remove(im)
    px = px.reshape(size, size, 4)[..., :3]
    if color:
        px = np.where(px < .04045, px / 12.92, ((px + .055) / 1.055) ** 2.4)
    return px


def surface_tile(name):
    """Seamless (albedo, normal, metres) version of a SURFACES entry.

    Position-dependent grime and edge wear cannot repeat and are left out.
    """
    img, scale, tint, sat, panel, _ = SURFACES[name]
    if img is None:
        size, metres = 512, 2 / 1.9
        x = (np.arange(size) + .5) / size
        s = ((x[None] + x[:, None]) * 2 % 1 > .5)[..., None]
        col = np.where(s, (.62, .36, .03), (.035, .035, .04))
        height = np.zeros((size, size))
    else:
        if panel:
            size, metres = 2048, PANEL_TILE
            repeat = 2 if scale >= 2 else 4
        else:
            size, metres, repeat = 1024, scale, 1
        tex = np.tile(load_pixels(f"{img}_Diffuse.jpg", size // repeat, True),
                      (repeat, repeat, 1))
        weights = np.array([.2126, .7152, .0722])
        grey, mean = tex @ weights, tex.mean((0, 1))
        lum = float(mean @ weights)
        col = grey[..., None] * (1 - sat) + tex * sat
        col = col * np.array(tint) / (lum * (1 - sat) + mean * sat)
        height = grey * .012 / lum * .35
    if panel:
        h, tone, seam = np.moveaxis(load_pixels("panels.png", size, False),
                                    2, 0)
        t = tone * 1.5 * panel + 1 - .75 * panel
        col = col * (t * (1 - .62 * panel * seam))[..., None]
        height = height + h * .05 * panel
    step = 2 * metres / size
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / step
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / step
    n = np.stack([-.55 * dx, -.55 * dy, np.ones_like(dx)], 2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    return to_bytes(srgb(col)), to_bytes(n * .5 + .5), metres


def uv_frames(co, tex, tri):
    """Normals and tangents of split-vertex geometry, from its own UVs."""
    co, tex, tri = np.array(co), np.array(tex), np.array(tri)
    e1, e2 = co[tri[:, 1]] - co[tri[:, 0]], co[tri[:, 2]] - co[tri[:, 0]]
    d1, d2 = tex[tri[:, 1]] - tex[tri[:, 0]], tex[tri[:, 2]] - tex[tri[:, 0]]
    det = d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0]
    sign = np.where(det < 0, -1.0, 1.0)
    nrm, tan = np.zeros_like(co), np.zeros_like(co)
    w = np.ones(len(co))
    for k in range(3):
        np.add.at(nrm, tri[:, k], np.cross(e1, e2))
        np.add.at(tan, tri[:, k],
                  (e1 * d2[:, 1:] - e2 * d1[:, 1:]) * sign[:, None])
        w[tri[:, k]] = sign
    nrm /= np.maximum(np.linalg.norm(nrm, axis=1), 1e-12)[:, None]
    tan -= nrm * (nrm * tan).sum(1, keepdims=True)
    tan /= np.maximum(np.linalg.norm(tan, axis=1), 1e-12)[:, None]
    return nrm, tan, w


def export_tiled(path):
    """One mesh per material, textured with repeating images."""
    glb = Glb()
    groups = {}
    for isl in islands:
        groups.setdefault(isl.mat, []).append(isl)
    decals = glb.texture((args.textures / "decals.png").read_bytes(),
                         "decals")
    black = [0, 0, 0, 1]
    for name, members in sorted(groups.items()):
        pbr = {"metallicFactor": 0, "roughnessFactor": .6}
        material = {"pbrMetallicRoughness": pbr}
        metres = 1.0
        if name in LIGHTS:
            color, power = LIGHTS[name]
            # Painted lamps show their colour even without emissive support.
            pbr["baseColorFactor"] = [*color, 1] if PAINTED else black
            top = max(1, *(c * power for c in color))
            material["emissiveFactor"] = [c * power / top for c in color]
        elif name == "sign":
            pbr["baseColorTexture"] = decals
        elif name == "screen":
            if PAINTED:
                pbr["baseColorTexture"] = decals
            else:
                pbr["baseColorFactor"] = black
            material.update(emissiveTexture=decals, emissiveFactor=[1, 1, 1])
        else:
            if PAINTED:
                metres = palette.PAINTED[name][1]
                base, normal = (
                    (args.textures / f"paint_{name}{kind}.jpg").read_bytes()
                    for kind in ("", "_normal"))
            else:
                base, normal, metres = surface_tile(name)
                base = encode(base, f"tile_{name}")
                normal = encode(normal, f"tile_{name}_normal")
            pbr["baseColorTexture"] = glb.texture(base, name, True)
            material["normalTexture"] = glb.texture(
                normal, f"{name}_normal", True)
        co, tex, tri = [], [], []
        for isl in members:
            tri.extend(triangles(isl, len(co)))
            co.extend(tuple(c) for c in isl.co)
            tex.extend(isl.src or metric_uv(isl) / metres)
        glb.mesh(name, material, co, tex, tri, uv_frames(co, tex, tri))
    glb.backdrop()
    glb.lights()
    glb.write(path)


if args.preview is not None:
    preview(args.preview)
if args.tiled:
    export_tiled(args.tiled)
if args.unlit:
    export(args.unlit, bake_unlit(), lit=False)
if args.output:
    # The unlit export has just baked albedo and emission; do not repeat it.
    args.reuse = args.reuse or bool(args.unlit)
    export(args.output, bake_lit(), lit=True)
sys.stdout.flush()
os._exit(0)
