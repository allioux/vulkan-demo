# Engine

A Vulkan 1.4 rendering engine in Rust, with a small demo and a free-camera map
viewer.

![Flying through the reactor map.](/images/reactor.webp)

## Requirements

- A Rust toolchain, crates.io access, and GitHub SSH access for pinned Git
  dependencies.
- A Vulkan 1.4 loader and physical-device driver.
- [Git LFS](https://git-lfs.com) for the maps; run `git lfs pull` if you cloned
  without it.
- Optionally, the Vulkan validation layer for debug runs.

## Run the viewer

```sh
cargo run -p viewer
cargo run -p viewer -- --map reactor_tiled
cargo run -p viewer -- --map /path/to/map.glb
```

`--map` takes a path or the name of a map in `crates/viewer/assets`. The
default, `reactor`, is a large industrial space station with baked lighting.
`reactor_unlit` is the same map without lighting, and `reactor_tiled` replaces
its unique textures with sharper repeating ones. See
[`tools/reactor-map`](tools/reactor-map/README.md) to rebuild them and
`crates/viewer/assets/ASSETS.md` for provenance.

WASD moves, Q/E moves down/up, and Shift increases speed. Click to capture the
mouse; Escape releases it, and a second Escape exits.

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
