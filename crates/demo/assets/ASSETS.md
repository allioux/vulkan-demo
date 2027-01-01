# Asset provenance

## Reactor map

`reactor_painted_lightmapped.glb` is an original map created for this project by
`tools/reactor-map`. Geometry, surface textures, signs, screens, sky, and
planets are procedural. It contains nothing from Doom 3, Warsow, or Team
Fortress 2. Release packages leave it out to keep the download small.

It has repeating albedo textures and five separate 4096x4096 baked lightmap
pages. Lightmap metadata is stored in material `extras.lightmap`, with UV1 in
`TEXCOORD_1`. Painted bevel/AO edge modulation is omitted.

Clamped texture samplers stop at mip level 1 to avoid blending atlas islands.
Extreme minification can still shimmer on those surfaces.

Both maps place their sounds, as nodes with these custom properties:

- `sound`: the name of a file in `sounds/`, without its extension.
- `sound_range`: the distances in metres at which the sound is loudest and
  silent. Without it, the sound is heard everywhere.

`tools/reactor-map/emitters.py` lists those of this map.

## Dream Garden

`dream_garden.glb` is an original map created for this project by
`tools/dream-garden-map`, in the style of 1970s science fiction films. All
geometry, including the giant heads, and all textures are procedural. It is the
default map.

It has repeating surface textures and separate baked lightmaps, in the same
format as `reactor_painted_lightmapped.glb`. The light has no highlights or
reflections, because those depend on the viewer. The sounds are listed in
`tools/dream-garden-map/world.py`.

The launcher's background, `crates/launcher/assets/garden.jpg`, is a picture of
this map rendered by the same tools. Its font, Rakkas, is used under the SIL
Open Font License in `crates/launcher/assets/rakkas-license.txt`.

## Collisions

Players collide with the nodes that have the custom property `collision: true`,
which are never drawn. Without any, as in the reactor map, they collide with
everything visible. Dream Garden leaves out its foliage this way.

## Sounds

The loops in `sounds/` are synthesized by `tools/sounds/generate.py`. They use
no recordings. `dream_garden.py` in that folder makes the ones of Dream Garden.
