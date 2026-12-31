# Engine

A Vulkan 1.4 rendering engine in Rust, with a small demo and a free-camera map
viewer.

![Flying through the reactor map with painted surfaces.](/images/reactor.webp)

## Play without building

Download the launcher from the
[latest release](https://github.com/allioux/vulkan-playground/releases/latest):
`play-windows.exe`, `play-macos.zip`, or `play-linux.tar.gz`. It installs the
game, updates it at every start, and works offline afterwards.

## Publish a version

Push a tag that starts with `v`. GitHub Actions then builds the game and the
launcher for each system and publishes them, unless one of the builds fails.

```sh
git tag v0.0.1
git push origin v0.0.1
```

## Requirements

- A Rust toolchain, crates.io access, and GitHub SSH access for pinned Git
  dependencies.
- A Vulkan 1.4 loader and physical-device driver.
- On Linux, the ALSA development files (`alsa-lib-devel` on Fedora,
  `libasound2-dev` on Debian and Ubuntu).
- [Git LFS](https://git-lfs.com) for the maps and sounds; run `git lfs pull`
  if you cloned without it.
- Optionally, the Vulkan validation layer for debug runs.

## Run the viewer

```sh
cargo run -p viewer
cargo run -p viewer -- --map reactor_painted
cargo run -p viewer -- --map /path/to/map.glb
```

`--map` takes a path or the name of a map in `crates/viewer/assets`:

| Map                   | Surfaces                 | Lighting |
| --------------------- | ------------------------ | -------- |
| `reactor_painted_lit` | Painted (default)        | Baked    |
| `reactor_painted`     | Painted, repeating       | None     |

All are versions of the same industrial space station. See
[`tools/reactor-map`](tools/reactor-map/README.md) to rebuild them and
`crates/viewer/assets/ASSETS.md` for provenance.

WASD moves, Q/E moves down/up, and Shift increases speed. Click to capture the
mouse; Escape releases it, and a second Escape exits.

M mutes the sound, and the performance window has a volume slider. The map places
its own sounds, so they get louder as you approach their source.

F3 shows or hides the performance window: frame rate, GPU time per frame, video
memory used and available to the viewer, draw calls, and triangles. The GPU
percentage is the share of each frame spent on the viewer's own work, not the
total load of the graphics card.

The importer accepts a restricted, opaque, unlit glTF subset. Unsupported or
invalid input produces an actionable error.

## Run the demo

```sh
cargo run -p demo
cargo run -p demo -- --self-test
```

The demo uses a static camera. The self-test is a resource and scene smoke test,
not a rendering-correctness proof. Use an external timeout when automating it.

## Use from another workspace

```toml
[dependencies]
engine = { path = "/path/to/repository/crates/engine" }
```

Cargo ignores patch tables declared by dependencies. Copy **both** patch tables
from the root [`Cargo.toml`](Cargo.toml) into the consuming workspace and keep
them synchronized with the pinned revisions.

## macOS on Apple silicon

Use macOS 26 or later with a current LunarG Vulkan SDK that includes
KosmicKrisp. Older MoltenVK-only setups without Vulkan 1.4 are unsupported.

```sh
source /path/to/VulkanSDK/setup-env.sh
vulkaninfo --summary
cargo run -p demo
```

Confirm that `vulkaninfo` reports KosmicKrisp and Vulkan 1.4.
