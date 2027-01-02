"""What each surface of the station looks like.

Shared by `textures.py`, which paints the images, and the build script.
Red is reserved for guardrails and the bands along corridors.
"""

# Walls, darker walls, structure, and painted edges, for each area.
AREAS = {
    "reactor": ("#6b7d88", "#3d4a54", "#838f97", "#93a3ab"),
    "cargo": ("#a08563", "#5c4e45", "#8c8175", "#b5a283"),
    "coolant": ("#858c74", "#434c46", "#8a9086", "#a3ab90"),
    "deck": ("#85868f", "#4b4d5a", "#90929c", "#a0a3b2"),
    "link": ("#6f777e", "#3b4249", "#7d858b", "#969c9f"),
}

# name: (recipe, metres per repeat, pixels, main colour, other options)
SURFACES = {
    "floor": ("plating", 4, 1024, "#55585b", {}),
    "tread": ("tread", 1.2, 1024, "#50575d", {}),
    "grate": ("grate", .8, 512, "#4a5056", {}),
    "rubber": ("studs", 1, 512, "#2b2f34", {}),
    "rail": ("paint", 2, 512, "#b3302b", {}),
    "steel": ("paint", 2, 512, "#8b959a", {}),
    "dark": ("paint", 2, 512, "#2c3138", {}),
    "pale": ("paint", 3, 1024, "#aeb0a8", {}),
    "pipe": ("paint", 2, 512, "#4f7f82", {}),
    "copper": ("paint", 2, 512, "#8a6247", {}),
    "hose": ("rings", .5, 256, "#33373d", {}),
    "hazard": ("hazard", 1.6, 512, "#d39a2c", {}),
    "fins": ("fins", 1, 512, "#4b535b", {}),
    "louvre": ("louvre", 1, 512, "#59636b", {}),
    "case": ("paint", 2, 512, "#6b7568", {}),
    "case_sand": ("paint", 2, 512, "#9a8a62", {}),
    "box_white": ("corrugated", 2.4, 1024, "#9b9d96", {}),
    "box_blue": ("corrugated", 2.4, 1024, "#3a6a8c", {}),
    "box_yellow": ("corrugated", 2.4, 1024, "#c08f34", {}),
    "edge": ("paint", 2, 256, "#8b9396", {}),
    "sign": ("picture", 1, 1024, "#808080", {"fit": True}),
}
for _area, _colors in AREAS.items():
    for _name, _color in zip(("wall", "wall2", "trim", "edge"), _colors):
        SURFACES[f"{_name}@{_area}"] = (
            "paint", 2 if _name == "edge" else 4,
            256 if _name == "edge" else 1024, _color, {})

# Seen without the lightmap. name: (linear colour, strength, shape of the
# glow across the surface, a picture, or None)
GLOWS = {
    "glow_white": ((.78, .88, 1), 4, None),
    "glow_warm": ((1, .74, .46), 3.5, None),
    "glow_mint": ((.52, 1, .68), 2.5, None),
    "glow_sky": ((.42, .62, 1), 3, None),
    "glow_cyan": ((.08, .62, 1), 5, None),
    "glow_core": ((.16, .72, 1), 3.5, "core.jpg"),
    "glow_amber": ((1, .42, .10), 6, None),
    "glow_red": ((1, .07, .03), 5, None),
    "glow_green": ((.16, 1, .28), 3.5, None),
    "glow_blue": ((.16, .34, 1), 6, None),
    "glow_tank": ((.14, .95, .34), 1.2, "tank.jpg"),
    "coolant": ((.10, .85, .26), 1.0, "coolant.jpg"),
    "holo": ((.10, .60, 1), 1.6, "holo.jpg"),
    "screen": ((.25, .55, .7), .8, "screen.jpg"),
    "window": ((1, .62, .30), .8, None),
}
LEAVES = ()
SMALL = set()


def fitted(name):
    return name in GLOWS or SURFACES[name][4].get("fit", False)
