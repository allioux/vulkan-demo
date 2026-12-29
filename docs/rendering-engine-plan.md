# Rendering engine library plan

## Objective

Turn this project into a reusable rendering engine library while keeping `vulkan_example` as a small binary that demonstrates the library with the Viking room scene.

The refactor should preserve the working Vulkan 1.4 renderer, including Linux and macOS support, batched texture uploads, host-image-copy support with staging fallback, resize handling, and validation-clean shutdown.

## Current state

- The root manifest is a virtual Cargo workspace with two packages: `crates/vulkan-playground` for the reusable library and `crates/vulkan_example` for the demonstration executable. The executable depends on the library by path, and each package declares only its own direct dependencies.
- `crates/vulkan_example/src/main.rs` owns `winit`, window creation, and application lifecycle. `crates/vulkan_example/src/demo.rs` owns Viking-room asset loading, demo shader selection, camera setup, and rotation policy. The executable crate also owns the demo assets and shader build script.
- `crates/vulkan-playground/src/renderer.rs` owns the public `Renderer`/`RendererConfig` API, common initialization, frame submission/presentation, recreation, and shutdown. `crates/vulkan-playground/src/renderer/frame.rs` and `resources.rs` contain reusable frame state, status, recreation, and resource-creation policy.
- `crates/vulkan-playground/src/scene.rs` and `crates/vulkan-playground/src/scene/` define engine-owned mesh, vertex, texture, sampler/material, shader, camera, transform, and scene inputs. They do not expose Vulkan or VMA types.
- `crates/vulkan-playground/src/renderer/scene.rs` contains the private `GpuScene`, which uploads the public inputs and owns the Vulkan buffers, texture, descriptors, and canonical pipeline. `Renderer::new` takes the scene; `Renderer::render` takes only a transform and camera.
- `crates/vulkan-playground/src/lib.rs` re-exports the renderer, scene input types, frame statuses, and typed errors. `crates/vulkan-playground/src/backend/vulkan/` contains the Vulkan implementation and RAII object wrappers as a private library module. The executable handles retryable recreation by matching `RenderError` directly.
- The executable's GLSL shaders compile into `OUT_DIR` and are embedded with `include_bytes!`; generated `.spv` files are absent from the source tree. Models and textures resolve from the executable crate's `CARGO_MANIFEST_DIR`, independently of the process working directory.
- Initialization unwind and the single-time command lifecycle use RAII object wrappers with stage-level failure-injection coverage.
- Swapchain recreation explicitly invalidates the old generation and retries; it does not preserve the old generation transactionally.
- The planned allocation/recreation failure-injection work and Linux/macOS validation are complete.

## Architectural decisions

1. **Use a two-package Cargo workspace.** `crates/vulkan-playground` is the library and `crates/vulkan_example` is the executable, connected by a path dependency. Shared versions live in `[workspace.dependencies]`, but each package declares only the dependencies it uses so the demo and backend dependency sets remain separate.
2. **Keep the Vulkan backend private.** Do not expose `ash`, `vk-mem`, raw Vulkan handles, `Base`, or `DeviceData` through the public API, and do not declare backend dependencies in the executable package.
3. **Keep the executable responsible for the event loop initially.** The library owns rendering; the example owns window creation, input, demo assets, and scene composition. An optional engine-owned runtime can be added later.
4. **Use engine-owned public data types.** Public APIs should use types such as `TextureFormat`, `Extent2D`, and `Extent3D`, not `vk::Format` or `vk::Extent3D`.
5. **Use typed errors and frame statuses.** Library failures use operation-specific `thiserror` variants, while `vulkan_example` uses `eyre` only for reporting. Frame and resize calls return `FrameStatus`; higher-level scene and frame abstractions remain a later phase.
6. **Avoid premature abstraction.** Do not introduce a multi-backend trait, ECS, bindless renderer, or general render graph before real examples require them.

## Target layout

```text
Cargo.toml                  # Virtual workspace and shared dependency versions
crates/
├── vulkan-playground/      # Reusable library package
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── renderer.rs     # Public Renderer API and common frame lifecycle
│       ├── renderer/
│       │   ├── frame.rs    # Frame state, statuses, and recreation
│       │   ├── resources.rs # Shared command/shader/synchronization creation
│       │   └── scene.rs    # Private GPU representation of scene inputs
│       ├── scene.rs        # Public engine-owned input types
│       ├── scene/
│       │   ├── camera.rs
│       │   ├── material.rs
│       │   ├── mesh.rs
│       │   ├── shader.rs
│       │   └── texture.rs
│       └── backend/
│           └── vulkan/     # Private Vulkan implementation
└── vulkan_example/         # Demonstration executable package
    ├── Cargo.toml
    ├── build.rs            # Demo shader compilation
    ├── src/
    │   ├── main.rs         # Event loop and application lifecycle
    │   └── demo.rs         # Asset loading, camera, and rotation
    ├── models/
    ├── shaders/
    └── textures/
```

Run the demonstration with:

```bash
cargo run -p vulkan_example
```

## Ownership boundaries

### Library

- Renderer and Vulkan backend initialization.
- GPU buffers, images, textures, samplers, and descriptors.
- Mesh, material, and texture uploads.
- Camera and scene rendering.
- Swapchain recreation and frame synchronization.
- Resource destruction and deferred cleanup.
- Typed errors, resource identifiers, and frame statuses.

### `vulkan_example` binary

- `EventLoop`, `Window`, and `ApplicationHandler` initially.
- Demo assets and shader selection.
- Scene composition.
- Camera movement and rotating-model behavior.
- Keyboard input and demo-specific error presentation.

## Public API boundary

The initial API passes owned inputs at construction and per-frame camera/model inputs at render time:

```rust
let shaders = ShaderSet {
    vertex: ShaderSource::new(vertex_spirv, "main"),
    fragment: ShaderSource::new(fragment_spirv, "main"),
};
let scene = SceneDesc {
    mesh: MeshData { /* vertices and indices */ },
    material: MaterialDesc { /* texture and sampler */ },
};
let mut renderer = Renderer::new(window, RendererConfig::new(shaders), scene)?;
let status = renderer.render(&transform, &camera)?;
```

Public building blocks are:

- `Renderer` and `RendererConfig`.
- `SceneDesc`, `Camera`, `Transform`, `MeshData`, `Vertex`, `MaterialDesc`, `SamplerDesc`, `TextureData`, `TextureFormat`, `ShaderSet`, and `ShaderSource`.
- `MeshId`, `TextureId`, and `MaterialId` in Phase 3, eventually using generational indices so stale IDs cannot refer to newer resources.
- `RenderError`, with recoverable and fatal failures distinguished without downcasting.
- `FrameStatus::{Presented, Suspended, Recreated}`.

## Delivery phases

### Phase 0 — Finish the correctness foundation

Tasks and status:

- [x] Make initialization unwind destroy every partially created resource.
- [x] Make single-time command allocation, recording, submission, and wait failures release resources safely.
- [x] Make swapchain, depth-image, and semaphore recreation explicitly retryable.
- [x] Add stage-level failure-injection tests for command allocation/submission/wait, swapchain image/view and semaphore creation, and recreation coordination.
- [x] Retest initialization, rendering, repeated resizing, and shutdown on NVIDIA and lavapipe, including missing-shader and missing-texture unwind.
- [x] Retest initialization, rendering, resizing, suspension where practical, and shutdown on macOS.

Exit criteria:

- No known initialization or single-time-command handle leaks remain.
- Recreation failures have defined recovery behavior, preserve primary and cleanup errors, and distinguish retryable from fatal outcomes.
- Validation and VMA report no leaks during tested failure and shutdown paths.

Phase 0 is complete: Linux and physical macOS validation have passed.

### Phase 1 — Extract the library without changing behavior

Tasks and status:

- [x] Add `src/lib.rs` and a library target.
- [x] Move `src/base/` behind a private `backend::vulkan` module.
- [x] Move reusable renderer code out of `vulkan_example.rs` into `Renderer` and its frame/resource modules.
- [x] Add `src/bin/vulkan_example.rs` for the executable.
- [x] Expose only a minimal `Renderer` facade initially.
- [x] Replace dynamic errors with operation-specific `thiserror` variants and use `eyre` for binary reporting.
- [x] Return explicit `FrameStatus` values from frame and resize operations.

Exit criteria:

- The same Viking room renders as before.
- The executable has no `ash` or `vk-mem` imports or direct backend dependencies.
- Vulkan implementation modules are private or `pub(crate)`.
- Formatting, checks, tests, and runtime validation still pass.

### Phase 2 — Separate demo content from the engine

Tasks and status:

- [x] Move the Viking room, demo textures, shader selection, camera setup, and rotation policy into the binary.
- [x] Split the library and executable into separate workspace packages so demo-only and backend dependencies are declared independently.
- [x] Provide engine-owned mesh, texture, material, shader, camera, transform, and scene inputs; upload them through the private `GpuScene` without exposing backend handles.
- [x] Compile shaders into `OUT_DIR` and embed them in the executable rather than storing generated files beside the sources.
- [x] Resolve assets relative to the owning crate or embed them deliberately; do not depend on the process working directory.

Exit criteria:

- [x] Demo policy and assets are absent from the library.
- [x] The library can be used without the Viking room assets.
- [x] The example runs from a working directory other than the repository root.
- [x] Shader compilation uses `OUT_DIR`, and clean builds do not require precompiled `.spv` files in the source tree.

Phase 2 is complete.

### Phase 3 — Add resource management and multiple textures

Tasks:

- Introduce typed mesh, texture, and material handles.
- Add resource storage and eventually generational ID validation.
- Add material descriptor-layout and descriptor-set management.
- Add deferred destruction for resources still referenced by submitted GPU work.
- Update the example to use multiple meshes or materials with different textures.

Exit criteria:

- Multiple textures can be uploaded and bound through the public API.
- Batched staging and host-copy paths both remain covered.
- Resource destruction cannot invalidate in-flight frames.
- The example demonstrates the library rather than accessing backend internals.

### Phase 4 — Introduce scene and frame abstractions

Tasks:

- Separate CPU scene data—nodes, transforms, cameras, meshes, and materials—from GPU representations.
- Make frame acquisition, recording, submission, presentation, suspension, and recreation explicit.
- Define render-pass boundaries where they improve the API.
- Add a render graph only when multiple passes justify one.

Exit criteria:

- Scene updates do not require access to Vulkan objects.
- Frame and resize outcomes are explicit and typed.
- Rendering multiple scene objects does not duplicate backend logic in the binary.

### Phase 5 — Add the optional runtime and production polish

Tasks:

- Offer an optional engine-owned `winit` runtime built on the same `Renderer` API.
- Add input, timing, logging, and configuration helpers as needed.
- Add Linux and macOS continuous integration.
- Add crate documentation, doc tests, additional examples, and semver rules for the public API.

Exit criteria:

- Users can choose between managing the event loop themselves and using the engine runtime.
- Both routes use the same rendering and resource APIs.
- Public API changes are deliberate and documented.

## Initial non-goals

Do not start with:

- An ECS.
- Bindless or descriptor-indexing rendering.
- A general render graph.
- A trait around every Vulkan operation.
- Multiple graphics backends.
- Advanced lighting or a full asset pipeline.

Revisit these only when concrete library users demonstrate the need.

## Immediate next step

Phase 2 is complete: the executable owns demo content and declares no backend dependencies, the library accepts engine-owned inputs and keeps `GpuScene` private, assets are independent of the process working directory, and shaders compile into `OUT_DIR`. Start Phase 3 with typed mesh, texture, and material IDs plus resource storage, then use multiple textures to validate material descriptors and deferred destruction before adding higher-level scene or runtime abstractions.

## Validation checklist for every phase

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
git diff --check
```

Also perform runtime validation appropriate to the changes:

- Render, resize, and close cleanly on Linux.
- Exercise both host-image-copy and staging-fallback paths when upload code changes.
- Retest on Apple silicon with macOS 26+, a current Vulkan SDK, and KosmicKrisp.
- Check Vulkan validation and VMA leak reports during normal and failure-path shutdown.
