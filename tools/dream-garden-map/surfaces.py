"""What each surface looks like: texture recipe, size, and colours.

Shared by `textures.py`, which paints the images, and `build.py`.
"""

# name: (recipe, metres per repeat, pixels, main colour, other options)
SURFACES = {
    # Heads
    "coral": ("glaze", 6, 1024, "#d23a34", {}),
    "pink": ("glaze", 4, 1024, "#d0699f", {}),
    "lilac": ("glaze", 5, 1024, "#7f7bd0", {}),
    "lips": ("creases", 3, 512, "#c4150f", {}),
    "mauve": ("creases", 3, 512, "#a24a78", {}),
    "tongue": ("papillae", 2, 512, "#e2492f", {}),
    "eye_pale": ("glaze", 3, 512, "#a9c6c8", {}),
    "eye_violet": ("glaze", 2, 512, "#4a35c8", {}),
    "pupil": ("glaze", 2, 256, "#101014", {}),
    # Ground and stone
    "ground": ("grass", 2.4, 1024, "#2c5a27", {}),
    "path": ("flagstones", 3.2, 1024, "#b48e7c", {"joint": "#54443c"}),
    "coping": ("stone", 2.4, 1024, "#c2a08d", {}),
    "rock": ("rock", 3, 1024, "#8d8796", {}),
    "soil": ("soil", 1.2, 512, "#2a211a", {}),
    "terrazzo": ("terrazzo", 2, 1024, "#a3bccd", {
        "chips": ("#e6eef2", "#6f87a0", "#d9a79a", "#46566a")}),
    "terrazzo_warm": ("terrazzo", 2, 1024, "#cdb8ae", {
        "chips": ("#f2e9e2", "#a07a6c", "#e08a5c", "#6c5a58")}),
    "poured": ("terrazzo", 2.5, 1024, "#ee5a1c", {
        "chips": ("#ff8a4a", "#c93c10", "#ffb078", "#d84a14"), "soft": True}),
    "brass": ("brushed", 1, 256, "#b08a45", {}),
    "steel": ("brushed", 1, 256, "#5c6070", {}),
    # Plants
    "hedge": ("thicket", 1.6, 1024, "#16331a", {}),
    "bark": ("bark", 1.2, 512, "#5a4231", {}),
    "palm_bark": ("palm_bark", 1.0, 512, "#6a5340", {}),
    "trunk": ("pale_bark", 2.4, 1024, "#e9dcd6", {}),
    # Plaster, concrete, and panels
    "white": ("plaster", 4, 1024, "#e2cdc8", {}),
    "pink_wall": ("plaster", 4, 1024, "#d98087", {}),
    "orange": ("plaster", 3, 1024, "#ee5a1c", {}),
    "red_step": ("plaster", 3, 1024, "#e8402c", {}),
    "facade": ("panels", 3.5, 1024, "#3157b4", {"grid": (1, 1)}),
    "plum": ("ribs", 2, 1024, "#6a3a5c", {"count": 10}),
    "sage": ("panels", 4, 1024, "#8b9a86", {"grid": (2, 1)}),
    "dark_green": ("ribs", 2, 1024, "#2e4638", {"count": 8}),
    "ceiling": ("panels", 3, 1024, "#8f8f96", {"grid": (2, 2),
                                                "pores": True}),
    "tower_low": ("blocks", 3.2, 1024, "#6478a8", {}),
    "tower_high": ("blocks", 3.2, 1024, "#77786a", {}),
    # Glazed tiles
    "tile_rose": ("tiles", 2.4, 1024, "#cf938f", {"grout": "#f8e4da"}),
    "tile_trim": ("tiles", 2.4, 1024, "#b5625f", {"grout": "#e6bdb2"}),
    "tile_blue": ("tiles", 2.4, 1024, "#1d3f9c", {"grout": "#7d97dc"}),
    "tile_blue_pale": ("tiles", 2.4, 1024, "#7f93d2", {"grout": "#c9d2f2"}),
    "tile_amber": ("tiles", 2.4, 1024, "#e07c3e", {"grout": "#f5c9a0"}),
    "tile_red": ("tiles", 2.4, 1024, "#c93a34", {"grout": "#f0968a"}),
    "tile_green": ("tiles", 2.4, 1024, "#2f6b3f", {"grout": "#7bab7a",
                                                   "count": 6}),
    # Water, lit from within
    "water": ("water", 4, 1024, "#1a56c8", {}),
    # One leaf or petal fills the whole image.
    "leaf_dark": ("leaf", 1, 256, "#1f4f28", {"fit": True}),
    "leaf_mid": ("leaf", 1, 256, "#31713a", {"fit": True}),
    "leaf_light": ("leaf", 1, 256, "#5a9c42", {"fit": True}),
    "leaf_broad": ("leaf", 1, 512, "#2c6a45", {"fit": True, "veins": 9}),
    "lily": ("pad", 1, 256, "#3c7d3e", {"fit": True}),
    "blade": ("blade", 1, 128, "#3f7a30", {"fit": True}),
    "flower": ("petal", 1, 128, "#ea5fa4", {"fit": True}),
    "lotus": ("petal", 1, 128, "#f0b6cf", {"fit": True}),
}
# Seen without the lightmap. name: (linear colour, strength, shape of the
# glow across the surface or None)
GLOWS = {
    "glow_orange": ((1, .11, .015), 7, None),
    "glow_amber": ((1, .19, .04), 2.6, "disc"),
    "glow_alcove": ((1, .10, .012), 4.5, "alcove"),
    "glow_pink": ((1, .50, .46), 6, "disc"),
    "glow_white": ((.75, .82, 1), 6, "disc"),
    "glow_blue": ((.07, .17, 1), 4, "panel"),
    "glow_lamp": ((1, .62, .32), 6, None),
    "eye_fire": ((1, .07, .012), 2.6, None),
    "window_lit": ((1, .22, .04), .75, "window"),
    "window_dark": ((.10, .16, .45), .32, "window"),
}
LEAVES = ("leaf_dark", "leaf_mid", "leaf_mid", "leaf_light")
# One flat colour of light each is enough for these small pieces.
SMALL = {"leaf_dark", "leaf_mid", "leaf_light", "blade", "flower", "lotus"}


def fitted(name):
    return name in GLOWS or SURFACES[name][4].get("fit", False)
