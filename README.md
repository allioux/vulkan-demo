# Engine

A Vulkan 1.4 rendering engine in Rust, with a demo that flies through a map.

![Flying through the reactor map with painted surfaces.](/images/reactor.webp)

## Play without building

Download the launcher from the [latest
release](https://github.com/allioux/vulkan-demo/releases/latest):
`launcher-windows.exe`, `launcher-macos.zip`, or `launcher-linux.zip`. It keeps
itself and the game, which it puts in a `demo-files` folder next to it, up to
date. It works offline once the game is installed.

## Publish a version

Push a tag that starts with `v`. GitHub Actions then builds the game and the
launcher for each system and publishes them, unless one of the builds fails.

```sh
git tag v0.0.6
git push origin v0.0.6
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

## Run the demo

```sh
cargo run -p demo
cargo run -p demo -- --map reactor_painted
cargo run -p demo -- --map /path/to/map.glb
```

`--map` takes a path or the name of a map in `crates/demo/assets`:

| Map                   | Surfaces                 | Lighting |
| --------------------- | ------------------------ | -------- |
| `reactor_painted_lit` | Painted (default)        | Baked    |
| `reactor_painted`     | Painted, repeating       | None     |

All are versions of the same industrial space station. See
[`tools/reactor-map`](tools/reactor-map/README.md) to rebuild them and
`crates/demo/assets/ASSETS.md` for provenance.

WASD moves, Q/E moves down/up, and Shift increases speed. Click to capture the
mouse; Escape releases it, and a second Escape exits.

M mutes the sound, and the performance window has a volume slider. The map places
its own sounds, so they get louder as you approach their source.

F3 shows or hides the performance window: frame rate, GPU time per frame, video
memory used and available to the demo, draw calls, and triangles. The GPU
percentage is the share of each frame spent on the demo's own work, not the
total load of the graphics card.

The importer accepts a restricted, opaque, unlit glTF subset. Unsupported or
invalid input produces an actionable error.

## Test the engine

```sh
cargo run -p engine-test
cargo run -p engine-test -- --self-test
```

`engine-test` shows a model with a static camera. The self-test is a resource
and scene smoke test, not a rendering-correctness proof. Use an external timeout
when automating it.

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
cargo run -p engine-test
```

Confirm that `vulkaninfo` reports KosmicKrisp and Vulkan 1.4.
