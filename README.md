# Vulkan playground

The infamous [Vulkan Tutorial](https://vulkan-tutorial.com/) in Rust (to begin with).

![A rotating viking room.](/images/viking_room.gif)

## Workspace layout

- `crates/vulkan-playground` is the reusable rendering library. Its Vulkan backend is private.
- `crates/vulkan_example` is the demonstration executable. It owns the event loop, demo assets, and shader build script, and depends on the library by path.

Each package declares only its own dependencies. In particular, demo-only crates such as `eyre`, `image`, and `tobj` are not dependencies of the library.

The executable's GLSL shaders are compiled into Cargo's `OUT_DIR` and embedded in the binary; generated `.spv` files are not stored in the source tree. Models and textures resolve relative to the executable crate, so the demonstration does not depend on the caller's working directory.

Run the demonstration from the workspace root:

```sh
cargo run -p vulkan_example
```

## Requirements

- A Vulkan 1.4 loader and physical-device driver.
- A Rust toolchain and GitHub SSH access for the pinned Git dependencies.
- The Vulkan validation layer is used in debug builds when available.

## macOS on Apple silicon

Use macOS 26 or later with a current LunarG Vulkan SDK that includes KosmicKrisp. Source the SDK's `setup-env.sh` before building and running so the Vulkan loader is available at link time and runtime:

```sh
source /path/to/VulkanSDK/setup-env.sh
vulkaninfo --summary
cargo run -p vulkan_example
```

Confirm that `vulkaninfo` reports KosmicKrisp and Vulkan 1.4. Then verify rendering, window resizing, and closing the window without validation errors or VMA leak reports. Older systems that only provide MoltenVK without Vulkan 1.4 are not currently supported.
