# Vulkan playground

The infamous [Vulkan Tutorial](https://vulkan-tutorial.com/) in Rust (to begin with).

![A rotating viking room.](/images/viking_room.gif)

## Workspace layout

- `crates/vulkan-playground` is the reusable rendering library. Its Vulkan backend is private.
- `crates/vulkan_example` is the demonstration executable. It owns the event loop, demo assets, and shader build script, and depends on the library by path.

The demo uses the public resource API to render two objects that share one mesh and one shader program while using independent materials, textures, and transforms. It creates the program with `Renderer::create_shader_program`, references it from both `MaterialDesc` values, and uploads both textures with `Renderer::create_textures`; `create_texture` remains available for single-texture uploads.

The demo also keeps a CPU-owned `Scene` of `ObjectDesc` nodes. `Renderer::sync_scene` reconciles node additions, removals, and transform changes with private GPU objects while preserving scene order. The direct `create_object` API remains available for lower-level use and self-tests. Direct objects keep their relative slot order, but mixed direct/scene order is history-dependent under slot reuse; use one creation path consistently when ordering matters. Mesh and material assignments are fixed for a node's lifetime; remove and re-add a node to change them. A renderer tracks one synchronized CPU scene at a time; switching scenes processes removals first, so old objects can be retired even if a later upsert fails. Dropping a `Scene` does not itself retire its GPU objects, so synchronize an empty scene when that is desired. Synchronization stops at the first failed upsert, and a permanently invalid node must be removed before later nodes can make progress; re-add it with valid IDs if it is still needed.

Each package declares only its own dependencies. In particular, demo-only crates such as `eyre`, `image`, and `tobj` are not dependencies of the library.

The executable's GLSL shaders are compiled into Cargo's `OUT_DIR` and embedded in the binary; generated `.spv` files are not stored in the source tree. When creating a shader program, the library validates each module's single entry point and stage, canonical vertex inputs, all module descriptor declarations, the two-mat4 camera uniform block, the 64-byte model push-constant block, and sampled-image type against the selected `ShaderInterface` before creating the Vulkan pipeline. Vertex inputs must use the canonical locations and component zero, and global inputs omitted from the entry-point interface are rejected. Descriptor validation is module-wide, including helper-function and unused declarations: expected declarations may be unused, while missing expected declarations and unexpected declarations are rejected. Integer samplers, depth images, and reserved image-depth values are rejected; depth value 2 (unknown) is accepted for the engine's known colour textures.

Matrix validation checks the final SPIR-V memory layout, not source-language modifiers. The camera UBO contains column-major float32 `view` and `proj` matrices at offsets 0 and 64, totaling 128 bytes. The model push-constant block contains one column-major float32 `model` matrix at offset 0, totaling 64 bytes. GLSL, HLSL, and DXC inputs are therefore judged by their emitted layout and matrix math; incompatible row-major output is rejected rather than accepted on the basis of its source declaration.

The renderer shares one camera UBO per flight frame across all objects and records each object's current model matrix with `vkCmdPushConstants` immediately before its draw. This removes per-object camera duplication and per-object uniform-buffer allocation.

Shaders may target SPIR-V 1.0 through 1.6. Reflection uses a private, bounded Rust reader for the global module data; it does not call the old C parser or `rspirv::binary` on production input. The reader checks instruction boundaries, IDs, strings, and decoration groups, and rejects unsupported operations such as spec-constant operations and continued structs instead of allowing them to bypass canonical layout validation. This remains a canonical material interface, not a general SPIR-V semantic validator or an arbitrary shader-graph API. Models and textures resolve relative to the executable crate, so the demonstration does not depend on the caller's working directory.

Run the demonstration from the workspace root:

```sh
cargo run -p vulkan_example
```

Normal launches create only the persistent demo scene. To also exercise deferred destruction during startup, pass the explicit self-test flag:

```sh
cargo run -p vulkan_example -- --self-test
```

The self-test exercises direct-object and CPU-scene-node destruction, stale mesh/material synchronization failures and retry, stale direct calls, immediate resource recreation with distinct IDs, dependent retirement, and bounded normal scene updates. After its bounded presented-frame checks, it exits through `winit` and explicitly drops the application; success prints `Vulkan self-test application shutdown complete`. Normal launches do not auto-exit. If an incomplete self-test returns from `run_app`, it produces an error instead of printing success; automation should require both exit code 0 and the shutdown message, with an external timeout for zero-size startup or a hung driver. This remains a submission/destruction smoke test, not a GPU readback assertion or physical-reclamation proof. Device loss during the final `Renderer::drop` wait is cleanup-safe but is not propagated to the demo's exit status. Readback is intentionally deferred to avoid expanding the backend and public renderer API.

At startup, the demo logs the selected device and driver, instance and device API versions, and the enabled extensions and layers. On Linux, setting `VK_DRIVER_FILES` to one ICD JSON file forces that driver—for example, `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/nvidia_icd.x86_64.json cargo run -p vulkan_example` selects NVIDIA.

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
