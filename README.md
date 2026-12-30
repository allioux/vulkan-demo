# Vulkan playground

The infamous [Vulkan Tutorial](https://vulkan-tutorial.com/) in Rust (to begin with).

![A rotating viking room.](/images/viking_room.gif)

## Workspace layout

- `crates/vulkan-playground` is the reusable rendering library. Its Vulkan backend is private.
- `crates/vulkan_example` is the demonstration executable. It owns the event loop, demo assets, and shader build script, and depends on the library by path.

The demo uses the public resource API to render two objects that share one mesh and one shader program while using independent materials, textures, and transforms. It creates the program with `Renderer::create_shader_program`, references it from both `MaterialDesc` values, and uploads both textures with `Renderer::create_textures`; `create_texture` remains available for single-texture uploads.

Each package declares only its own dependencies. In particular, demo-only crates such as `eyre`, `image`, and `tobj` are not dependencies of the library.

The executable's GLSL shaders are compiled into Cargo's `OUT_DIR` and embedded in the binary; generated `.spv` files are not stored in the source tree. When creating a shader program, the library validates each module's entry point, stage, vertex inputs, and descriptor interface against the selected `ShaderInterface` before creating the Vulkan pipeline. Models and textures resolve relative to the executable crate, so the demonstration does not depend on the caller's working directory.

Run the demonstration from the workspace root:

```sh
cargo run -p vulkan_example
```

Normal launches create only the persistent demo scene. To also exercise deferred destruction during startup, pass the explicit self-test flag:

```sh
cargo run -p vulkan_example -- --self-test
```

## Requirements

- A Vulkan 1.4 loader and physical-device driver.
- A Rust toolchain and GitHub SSH access for the pinned Git dependencies.
- The Vulkan validation layer is used in debug builds when available.

## Use from another workspace

Add the library as a path dependency in the consuming package:

```toml
[dependencies]
vulkan-playground = { path = "/path/to/vulkan-playground/crates/vulkan-playground" }
```

Cargo ignores patch tables declared by dependencies. Copy **both** patch tables from this repository's root [`Cargo.toml`](Cargo.toml) into the top-level consuming `Cargo.toml`, and keep them synchronized when the pinned revisions change:

```toml
[patch.crates-io]
ash = { git = "ssh://git@github.com/ash-rs/ash.git", rev = "262b731dca440eba411f2abd70cbfc3c7edec0d2" }
ash-window = { git = "ssh://git@github.com/ash-rs/ash.git", rev = "262b731dca440eba411f2abd70cbfc3c7edec0d2" }
vk-mem = { git = "ssh://git@github.com/gwihlidal/vk-mem-rs.git", rev = "0f4774b46161dbe0dc38aa4450f58252aeacebc0" }

[patch."https://github.com/ash-rs/ash.git"]
ash = { git = "ssh://git@github.com/ash-rs/ash.git", rev = "262b731dca440eba411f2abd70cbfc3c7edec0d2" }
```

The second table is necessary because the pinned `vk-mem` revision refers to `ash` through the HTTPS Git URL. Without both tables, a consuming workspace can resolve different `ash` sources or revisions instead of the versions tested here.

## macOS on Apple silicon

Use macOS 26 or later with a current LunarG Vulkan SDK that includes KosmicKrisp. Source the SDK's `setup-env.sh` before building and running so the Vulkan loader is available at link time and runtime:

```sh
source /path/to/VulkanSDK/setup-env.sh
vulkaninfo --summary
cargo run -p vulkan_example
```

Confirm that `vulkaninfo` reports KosmicKrisp and Vulkan 1.4. Then verify rendering, window resizing, and closing the window without validation errors or VMA leak reports. Older systems that only provide MoltenVK without Vulkan 1.4 are not currently supported.
