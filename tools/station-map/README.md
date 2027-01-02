# Space station map generator

Builds `space_station.glb`: a reactor hall, a cargo bay with a landing pad, a
coolant hall, and an observation deck, joined by two levels of corridors. It has
the layout of the older map in `tools/reactor-map`, with new shapes, textures,
and light.

| File          | Role                                                     |
| ------------- | -------------------------------------------------------- |
| `world.py`    | Areas, props, lamps, sounds, preview views               |
| `parts.py`    | Bevelled shapes, wall modules, corridors, rails, stairs  |
| `surfaces.py` | Colour, pattern, and scale of every surface and lamp     |
| `textures.py` | Paints the repeating textures, screens, and planets      |

Previews, baking, and export use `tools/dream-garden-map/build.py` with
`--map station-map`. It needs the Blender build described in
`tools/reactor-map/README.md`.

Run from the repository root. Paint the textures first. The signs and the stars
come from the older map's textures:

```sh
python3 tools/reactor-map/textures.py target/reactor-map/textures
python3 tools/station-map/textures.py target/station-map/textures \
  target/reactor-map/textures
```

Preview some views, without the backdrop of stars and planets:

```sh
blender -b --python tools/dream-garden-map/build.py -- --map station-map \
  --work target/station-map/work --textures target/station-map/textures \
  --samples 24 --preview spawn cargo deck
```

Bake the map:

```sh
blender -b --python tools/dream-garden-map/build.py -- --map station-map \
  --work target/station-map/work --textures target/station-map/textures \
  --texels 18 --samples 128 --output crates/demo/assets/space_station.glb
```

The style is hand-painted: flat brushwork without photographic grain, and a pale
line along every bevel. The lines are geometry with their own paint, so they do
not depend on the viewer. Red is kept for guardrails and the bands in corridors.

The light is meant to be ominous: few lamps work, and the space between them is
almost black. `CONTRAST` and the `fill` lamps in `world.py` control how dark.
