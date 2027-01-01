# Asset provenance

## Reactor map

`reactor_painted_lit.glb`, `reactor_painted_lightmapped.glb`, and
`reactor_painted.glb` are original maps created for this project by
`tools/reactor-map`. Geometry, surface textures, signs, screens, sky, and
planets are procedural. They contain nothing from Doom 3, Warsow, or Team
Fortress 2.

`reactor_painted_lit.glb` stores path-traced lighting in its base-color
textures, for the unlit renderer.

`reactor_painted_lightmapped.glb` has the same geometry with repeating albedo
textures and five separate 4096x4096 baked lightmap pages. Lightmap metadata is
stored in material `extras.lightmap`, with UV1 in `TEXCOORD_1`. Painted bevel/AO
edge modulation is omitted.

`reactor_painted.glb` has the same geometry without lighting, grouped by
material, with repeating albedo and tangent-space normal textures plus `NORMAL`
and `TANGENT` attributes. It lists the lamps used by the bake as
`KHR_lights_punctual`. Their intensities are Blender watts, not candela, and
area lamps are approximated by wide spots, so expect to rescale them. Its lamps
and screens also have a base color, so they stay visible without emissive
support.

Clamped texture samplers stop at mip level 1 to avoid blending atlas islands.
Extreme minification can still shimmer on those surfaces.

The maps also place their sounds, as nodes with these custom properties:

- `sound`: the name of a file in `sounds/`, without its extension.
- `sound_range`: the distances in metres at which the sound is loudest and
  silent. Without it, the sound is heard everywhere.

`tools/reactor-map/emitters.py` lists them.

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
which are never drawn. Without any, as in the reactor maps, they collide with
everything visible. Dream Garden leaves out its foliage this way.

## Sounds

The loops in `sounds/` are synthesized by `tools/sounds/generate.py`. They use
no recordings. `dream_garden.py` in that folder makes the ones of Dream Garden.
