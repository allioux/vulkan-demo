# Vulkan playground

The infamous [Vulkan Tutorial](https://vulkan-tutorial.com/) in Rust (to begin with).

![A rotating viking room.](/images/viking_room.gif)

## Requirements

- A Vulkan 1.4 loader and physical-device driver.
- A Rust toolchain and GitHub SSH access for the pinned Git dependencies.
- The Vulkan validation layer is used in debug builds when available.

## macOS on Apple silicon

Use macOS 26 or later with a current LunarG Vulkan SDK that includes KosmicKrisp. Source the SDK's `setup-env.sh` before building and running so the Vulkan loader is available at link time and runtime:

```sh
source /path/to/VulkanSDK/setup-env.sh
vulkaninfo --summary
cargo run
```

Confirm that `vulkaninfo` reports KosmicKrisp and Vulkan 1.4. Then verify rendering, window resizing, and closing the window without validation errors or VMA leak reports. Older systems that only provide MoltenVK without Vulkan 1.4 are not currently supported.
