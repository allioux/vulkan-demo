# Asset provenance

## Space station

`space_station.glb` is an original map created for this project by
`tools/station-map`. Geometry, surface textures, signs, screens, sky, and
planets are procedural. It contains nothing from Doom 3, Warsow, or Team
Fortress 2. Its sounds are listed in `tools/station-map/world.py`.

## Dream Garden

`dream_garden.glb` is an original map created for this project by
`tools/dream-garden-map`, in the style of 1970s science fiction films. All
geometry, including the giant heads, and all textures are procedural. It is the
default map.

The sounds are listed in `tools/dream-garden-map/world.py`.

## Launcher

The backgrounds in `crates/launcher/assets` are pictures of the maps:
`garden.jpg` is rendered by the map's tools, and `station.jpg` is a screenshot
of the game. The font, Rakkas, is used under the SIL Open Font License in
`crates/launcher/assets/rakkas-license.txt`.

## Light

Both maps have repeating albedo textures and separate baked lightmap pages.
Lightmap metadata is stored in material `extras.lightmap`, with UV1 in
`TEXCOORD_1`. The light has no highlights or reflections, because those depend
on the viewer.

Lightmap samplers stop at mip level 1 to avoid blending atlas islands.

## Collisions

Players collide with the nodes that have the custom property `collision: true`,
which are never drawn. Without any, they collide with everything visible. Dream
Garden leaves out its foliage this way, and the space station its thin rails.

## Sounds

The maps place their sounds, as nodes with these custom properties:

- `sound`: the name of a file in `sounds/`, without its extension.
- `sound_range`: the distances in metres at which the sound is loudest and
  silent. Without it, the sound is heard everywhere.

The loops in `sounds/` are synthesized by `tools/sounds/generate.py`. They use
no recordings. `dream_garden.py` in that folder makes the ones of Dream Garden.
