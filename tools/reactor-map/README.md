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
| `build.py`    | Materials, preview renders, baking, GLB export        |

## Prepare the textures

Run from the repository root. `target/` is ignored by Git.

```sh
mkdir -p target/reactor-map/textures
python3 tools/reactor-map/textures.py target/reactor-map/textures
for name in blue_metal_plate container_side green_metal_rust metal_plate \
  metal_plate_02 rusty_painted_metal; do
  curl -Lo target/reactor-map/textures/${name}_Diffuse.jpg \
    "$(curl -s https://api.polyhaven.com/files/$name |
      python3 -c 'import json, sys
print(json.load(sys.stdin)["Diffuse"]["1k"]["jpg"]["url"])')"
done
```

## Preview and bake

```sh
blender -b --python tools/reactor-map/build.py -- \
  --textures target/reactor-map/textures --work target/reactor-map \
  --preview spawn cargo deck

blender -b --python tools/reactor-map/build.py -- \
  --textures target/reactor-map/textures --work target/reactor-map \
  --unlit crates/viewer/assets/reactor_unlit.glb \
  --output crates/viewer/assets/reactor.glb
```

The map with repeating textures needs no baking and takes seconds:

```sh
blender -b --python tools/reactor-map/build.py -- \
  --textures target/reactor-map/textures --work target/reactor-map \
  --tiled crates/viewer/assets/reactor_tiled.glb
```

## Painted style

This style has simpler walls, high-contrast lighting, and its own textures. It
needs no Poly Haven images. Use a separate work directory for its bake.

```sh
python3 tools/reactor-map/textures.py target/reactor-map/textures
python3 tools/reactor-map/painted.py target/reactor-map/textures

blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --tiled crates/viewer/assets/reactor_painted.glb

blender -b --python tools/reactor-map/build.py -- --style painted \
  --textures target/reactor-map/textures --work target/reactor-map/painted-work \
  --samples 128 --exposure 1.7 \
  --output crates/viewer/assets/reactor_painted_lit.glb
```

The photographic maps predate a layout fix to the coolant hall stairs. Rebuild
all three together, because a test compares their geometry.

## Notes

Previews land in the work directory. `--reuse` keeps finished bake passes, for
example to change only `--exposure`; do not use it after editing the layout.
Lower `--atlas`, `--texels`, and `--samples` for quick test bakes.

Blender 5.1 is the last release with GPU kernels for NVIDIA Pascal cards, such
as the GTX 1070 Ti. Fedora's package ships no GPU kernels; use the build from
blender.org.
