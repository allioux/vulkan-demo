"""Painted style: surface kinds and colours, without dependencies.

Red is reserved for guardrails and the bands along corridors. "orange", "rust", and "cont_red" are surface
roles shared with the photo style; their painted colours are neutral.

Themed names, such as "wall@cargo", override a surface in one area.
"""

# name: (kind, metres per repeat, base colour in sRGB)
PAINTED = {
    "wall": ("panels", 8.0, "#737a7c"),
    "wall_dark": ("plain", 4.0, "#4b5258"),
    "trim": ("plain", 4.0, "#8a8e8e"),
    "dark": ("plain", 3.0, "#3a3e46"),
    "steel": ("plain", 3.0, "#98a2a5"),
    "floor": ("tiles", 8.0, "#69655f"),
    "deck": ("tiles", 8.0, "#70747a"),
    "tread": ("tread", 2.0, "#5d6469"),
    "grate": ("tread", 2.0, "#42464a"),
    "rail": ("plain", 4.0, "#b3302b"),
    "orange": ("plain", 4.0, "#565e68"),
    "pipe": ("plain", 3.0, "#5b8a88"),
    "rust": ("plain", 3.0, "#71828a"),
    "crate": ("planks", 1.6, "#96804e"),
    "cont_red": ("ribs", 2.4, "#a3a59c"),
    "cont_blue": ("ribs", 2.4, "#40708f"),
    "cont_yellow": ("ribs", 2.4, "#cc9838"),
    "hazard": ("hazard", 2 / 1.9, "#d8a030"),
    "wall@reactor": ("panels", 8.0, "#5f7886"),
    "wall_dark@reactor": ("plain", 4.0, "#3e5261"),
    "wall@cargo": ("panels", 8.0, "#a07b54"),
    "wall_dark@cargo": ("plain", 4.0, "#704e3c"),
    "wall@coolant": ("panels", 8.0, "#758663"),
    "wall_dark@coolant": ("plain", 4.0, "#475b49"),
    "wall@observation": ("panels", 8.0, "#626f94"),
    "wall_dark@observation": ("plain", 4.0, "#3c4769"),
    "trim@reactor": ("plain", 4.0, "#8b9da6"),
    "trim@cargo": ("plain", 4.0, "#c3a57c"),
    "trim@coolant": ("plain", 4.0, "#9aa886"),
    "trim@observation": ("plain", 4.0, "#8f99b8"),
}


def theme(area):
    """Surface overrides for one area: {"wall": "wall@cargo", ...}."""
    return {name.split("@")[0]: name for name in PAINTED
            if name.endswith("@" + area)}
