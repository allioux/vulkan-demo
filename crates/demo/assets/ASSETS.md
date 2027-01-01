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
edge modulation is omitted. Select it with `--map reactor_painted_lightmapped`;
`reactor_painted_lit.glb` remains the default.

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

## Sounds

The loops in `sounds/` are synthesized by `tools/sounds/generate.py`. They use
no recordings.
