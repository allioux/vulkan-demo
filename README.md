# Engine

A Vulkan 1.4 rendering engine in Rust, with a small demo and a free-camera map
viewer project.

![Viking-room demo.](/images/viking_room.gif)

## Requirements

- A Rust toolchain and GitHub SSH access for the pinned Git dependencies.
- A Vulkan 1.4 loader and physical-device driver.
- Optionally, the Vulkan validation layer for debug runs.

## Run the demo

```sh
cargo run -p demo
cargo run -p demo -- --self-test
```

WASD moves, Q/E moves down/up, and Shift increases speed. Click to capture
the mouse; Escape releases it, and a second Escape exits.

The self-test is a resource and scene smoke test, not a rendering-correctness
proof. Use an external timeout when automating it.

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
