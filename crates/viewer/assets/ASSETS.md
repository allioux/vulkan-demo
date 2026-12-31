# Asset provenance

## Reactor map

`reactor.glb`, `reactor_unlit.glb`, and `reactor_tiled.glb` are original maps
created for this project by `tools/reactor-map`. Geometry, panel relief, signs,
screens, sky, and planets are procedural. They contain nothing from Doom 3 or
Warsow.

Surface detail derives from these **CC0 1.0** Poly Haven textures
(<https://polyhaven.com/license>), recoloured and combined with the panels:

- <https://polyhaven.com/a/blue_metal_plate>
- <https://polyhaven.com/a/container_side>
- <https://polyhaven.com/a/green_metal_rust>
- <https://polyhaven.com/a/metal_plate>
- <https://polyhaven.com/a/metal_plate_02>
- <https://polyhaven.com/a/rusty_painted_metal>

`reactor.glb` stores path-traced lighting in its base-color textures, for the
unlit renderer. `reactor_unlit.glb` has the same geometry and UVs without
lighting: albedo, tangent-space normal, and emissive textures, plus `NORMAL`
and `TANGENT` attributes. It lists the lamps used by the bake as
`KHR_lights_punctual`. Their intensities are Blender watts, not candela, and
area lamps are approximated by wide spots, so expect to rescale them. Its
albedo retains painted grime in corners. Sky and planets are self-lit in every
version.

`reactor_tiled.glb` has the same geometry and lamps as the unlit map, grouped
by material. Its albedo and normal textures repeat every one to six metres,
giving about 340 to 850 texels per metre instead of 45. It has no grime or edge
wear tied to a specific place. Expect shimmering until the renderer supports
mipmaps.

## Painted reactor map

`reactor_painted_lit.glb` and `reactor_painted.glb` are original too. All their
surface textures are procedural, from `tools/reactor-map/painted.py`; they use
no Poly Haven images. The first has baked lighting. The second has none, and
repeating albedo and normal textures with the lamps listed as above. Its lamps
and screens also have a base color, so they stay visible without emissive
support.
