# Asset provenance

## Reactor map

`reactor_painted_lit.glb` and `reactor_painted.glb` are original maps created
for this project by `tools/reactor-map`. Geometry, surface textures, signs,
screens, sky, and planets are procedural. They contain nothing from Doom 3,
Warsow, or Team Fortress 2.

`reactor_painted_lit.glb` stores path-traced lighting in its base-color
textures, for the unlit renderer.

`reactor_painted.glb` has the same geometry without lighting, grouped by
material, with repeating albedo and tangent-space normal textures plus `NORMAL`
and `TANGENT` attributes. It lists the lamps used by the bake as
`KHR_lights_punctual`. Their intensities are Blender watts, not candela, and
area lamps are approximated by wide spots, so expect to rescale them. Its lamps
and screens also have a base color, so they stay visible without emissive
support. Expect shimmering until the renderer supports mipmaps.
