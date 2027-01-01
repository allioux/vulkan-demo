# Reactor map generator

Builds the `reactor*.glb` maps. The layout is code: edit
`layout.py`, preview it, then bake. The scripts need Blender, Python with
Pillow and NumPy, and the Noto Sans Condensed Black font.

| File          | Role                                                  |
| ------------- | ----------------------------------------------------- |
| `layout.py`   | Rooms, corridors, props, lamps                        |
| `kit.py`      | Geometry primitives, hidden-face removal, UV packing  |
| `textures.py` | Procedural panels, signs, screens, sky, planets       |
| `palette.py`  | Colours and surface kinds of the painted style        |
| `painted.py`  | Painted textures                                      |
| `emitters.py` | Sounds placed in the maps                             |
| `build.py`    | Materials, preview renders, baking, GLB export        |

## Prepare the textures

Run from the repository root. `target/` is ignored by Git.

```sh
mkdir -p target/reactor-map/textures
python3 tools/reactor-map/textures.py target/reactor-map/textures
python3 tools/reactor-map/painted.py target/reactor-map/textures
```

## Preview and build

```sh
blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --preview spawn cargo deck
```

The map without lighting needs no baking and takes seconds:

```sh
blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --tiled crates/demo/assets/reactor_painted.glb
```

The map with baked lighting takes about half an hour:

```sh
blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --samples 128 --exposure 1.7 \
  --output crates/demo/assets/reactor_painted_lit.glb
```

Rebuild both together, because a test compares their geometry.

### Separate lightmaps

`--lightmapped` writes the same geometry with sharp repeating textures and the
baked light in separate images. The bundled `reactor_painted_lightmapped.glb`
uses this format; `reactor_painted_lit.glb` remains the default. Select the
lightmapped map with `--map reactor_painted_lightmapped`.

```sh
blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --samples 128 --exposure 1.7 --reuse \
  --lightmapped target/reactor-map/lightmap-v1/reactor_painted_lightmapped.glb \
  --reference spawn hall_side cargo coolant deck
```

Leave out `--reuse` if the work directory has no finished bake. A `.json`
manifest next to the map lists the encoding, tonemap, samplers, sizes, cameras,
and probe points with expected colors. `--reference` renders `VIEW.png` and, for
the released map, `VIEW_released.png` into `reference/`.

Each lightmapped material has this `extras` entry, and its primitive has
`TEXCOORD_1`:

```json
{"lightmap": {"version": 1, "texture": 0, "texCoord": 1, "scale": 8.535,
              "encoding": "srgb8-scaled-linear"}}
```

The shader multiplies base color, the sRGB-decoded lightmap, and `scale`, then
applies the tonemap from the manifest. The light already contains exposure and
ambient. Materials without the entry are already tonemapped. Lightmaps must be
sampled without anisotropy, which glTF cannot express. Painted edge highlights
are left out.

To change only the sounds, edit `emitters.py`. This needs neither Blender nor a
new bake:

```sh
python3 tools/reactor-map/emitters.py crates/demo/assets/reactor_*.glb
```

`--style photo` still builds the earlier photographic look. No bundled map uses
it, and it needs six Poly Haven textures (CC0), saved as `NAME_Diffuse.jpg` in
the texture directory: `blue_metal_plate`, `container_side`,
`green_metal_rust`, `metal_plate`, `metal_plate_02`, and `rusty_painted_metal`.

## Notes

Previews land in the work directory. `--reuse` keeps finished bake passes, for
example to change only `--exposure`; do not use it after editing the layout.
Lower `--atlas`, `--texels`, and `--samples` for quick test bakes.

Blender 5.1 is the last release with GPU kernels for NVIDIA Pascal cards, such
as the GTX 1070 Ti. Fedora's package ships no GPU kernels; use the build from
blender.org.
