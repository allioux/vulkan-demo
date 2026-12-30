# Test asset provenance

`test_map.gltf`, `test_map.bin`, and `test_texture.png` are original
procedural assets created for this project. They contain no third-party
model, image, or other content and have no external license obligations.

The map is an asymmetric open room with a textured floor, two colored walls,
and a transformed cube with two materials. The 2x2 RGBA texture has distinct
colors and non-opaque source alpha values to verify UV orientation and opaque
import behavior.

## Space station map

`station.glb` and `Textures/colormap.png` use the **Space Station Kit** by
**Kenney** (`www.kenney.nl`).

- Official source: <https://kenney.nl/assets/space-station-kit>
- Download mirror: <https://github.com/shorepine/kenney>, directory
  `3d/space-station`.
- License: **CC0 1.0 Universal**; see `LICENSE-kenney.txt` and
  <https://creativecommons.org/publicdomain/zero/1.0/>.

The map combines the kit's floor, wall, door, window, console, display,
furniture, container, pipe, stair, and barrier models into one control room.
Repeated placements share mesh data. Modifications are limited to scene
assembly, node placement/rotation/scale, removal of no-op
`KHR_texture_transform` entries, and changing the sampler's `minFilter` from
`9984` (nearest mipmap nearest) to `9728` (nearest) until mipmap generation is
implemented. The shared colormap image is copied unmodified. The original
asymmetric test map remains unchanged for importer tests.
