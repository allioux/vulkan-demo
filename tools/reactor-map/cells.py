"""Layout of the decal sheet, shared by the painter and the map."""

# Decal cells in pixels on the 1024x1024 sheet: x, y, width, height.
CELLS = {
    "REACTOR 01": (0, 0, 512, 128),
    "CARGO BAY": (512, 0, 512, 128),
    "COOLANT": (0, 128, 512, 128),
    "OBSERVATION": (512, 128, 512, 128),
    "AIRLOCK": (0, 256, 512, 128),
    "RESTRICTED": (512, 256, 512, 128),
    "01": (0, 384, 256, 256),
    "02": (256, 384, 256, 256),
    "03": (512, 384, 256, 256),
    "04": (768, 384, 256, 256),
    "screen0": (0, 640, 256, 192),
    "screen1": (256, 640, 256, 192),
    "screen2": (512, 640, 256, 192),
    "screen3": (768, 640, 256, 192),
    "biohazard": (0, 832, 192, 192),
    "arrow": (192, 832, 192, 192),
    "DECK C": (384, 832, 384, 192),
}
