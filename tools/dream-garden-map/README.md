# Dream Garden map generator

Builds `dream_garden.glb`, a surreal garden at night in the style of 1970s science
fiction films: giant heads, tiled arches, and glowing orange rooms.

| File          | Role                                                     |
| ------------- | -------------------------------------------------------- |
| `world.py`    | Areas, plants, lamps, sounds                             |
| `sculpt.py`   | The three heads, as distance fields turned into meshes   |
| `shapes.py`   | Curved walls, tunnels, mouldings, plants, and unwrapping |
| `surfaces.py` | Colour, pattern, and scale of every surface and lamp     |
| `textures.py` | Paints the repeating textures                            |
| `build.py`    | Preview renders, lightmap baking, GLB export             |

It uses the geometry kit in `tools/reactor-map` and needs the same Blender
build; see that README.

Run from the repository root. Paint the textures first, in seconds:

```sh
mkdir -p target/dream-garden-map/textures
python3 tools/dream-garden-map/textures.py target/dream-garden-map/textures
```

Preview some views:

```sh
blender -b --python tools/dream-garden-map/build.py -- \
  --work target/dream-garden-map/work --textures target/dream-garden-map/textures \
  --samples 24 --preview garden stern hall
```

Bake the map:

```sh
blender -b --python tools/dream-garden-map/build.py -- \
  --work target/dream-garden-map/work --textures target/dream-garden-map/textures \
  --texels 20 --samples 128 --output crates/demo/assets/dream_garden.glb
```

`--texels` is the sharpness of the light, in texels per metre. The textures do
not depend on it. `--reuse` keeps finished bake passes, for example to change
only `--exposure`; do not use it after editing the layout.

The map ends with an invisible mesh that stops players. To update it alone, for
example after changing what counts as solid:

```sh
blender -b --python tools/dream-garden-map/build.py -- \
  --work target/dream-garden-map/work --textures target/dream-garden-map/textures \
  --collision crates/demo/assets/dream_garden.glb
```

`--map station-map` builds the space station instead; see
`tools/station-map/README.md`.

Everything is matte: the bake holds only light that looks the same from
everywhere. Highlights and reflections are left to the engine.
