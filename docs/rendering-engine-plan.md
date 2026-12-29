# Rendering engine library plan

## Objective

Turn this project into a reusable rendering engine library while keeping `vulkan_example` as a small binary that demonstrates the library with the Viking room scene.

The refactor should preserve the working Vulkan 1.4 renderer, including Linux and macOS support, batched texture uploads, host-image-copy support with staging fallback, resize handling, and validation-clean shutdown.

## Current state

- `src/main.rs` owns `winit`, window creation, and application lifecycle.
- `src/vulkan_example.rs` mixes reusable rendering with demo-specific assets, shaders, pipeline descriptors, and rotation logic.
- `src/base/` contains the Vulkan implementation and RAII owners, but it is currently compiled only into the binary.
- Texture and extent data expose Vulkan types at what would become the library boundary.
- Shader compilation writes beside the source files, and runtime asset paths depend on the process working directory.
- Initialization unwind and the single-time command lifecycle use RAII owners with stage-level failure-injection coverage.
- Swapchain recreation explicitly invalidates the old generation and retries; it does not preserve the old generation transactionally.
- The planned allocation/recreation failure-injection work and Linux validation are complete. Physical macOS/KosmicKrisp validation remains.

## Architectural decisions

1. **Start with one package containing a library and a binary.** Introduce a Cargo workspace only when components need independent versioning or reuse.
2. **Keep the Vulkan backend private.** Do not expose `ash`, `vk-mem`, raw Vulkan handles, `Base`, or `DeviceData` through the public API.
3. **Keep the binary responsible for `winit` initially.** The library owns rendering; the example owns the event loop, window, input, demo assets, and scene composition. An optional engine-owned runtime can be added later.
4. **Use engine-owned public data types.** Public APIs should use types such as `TextureFormat`, `Extent2D`, and `Extent3D`, not `vk::Format` or `vk::Extent3D`.
5. **Use typed errors and frame statuses.** Replace public `Box<dyn Error>` and boolean recreation results with structured errors and explicit frame outcomes. Prefer `thiserror` for library error types and `eyre` for `vulkan_example` reporting.
6. **Avoid premature abstraction.** Do not introduce a multi-backend trait, ECS, bindless renderer, or general render graph before real examples require them.

## Target layout

```text
src/
├── lib.rs
├── renderer/
│   ├── mod.rs          # Public Renderer API
│   ├── frame.rs        # Acquire/record/submit/present lifecycle
│   └── resources.rs    # Typed GPU-resource management
├── scene/
│   ├── mod.rs
│   ├── camera.rs
│   ├── mesh.rs
│   ├── material.rs
│   └── transform.rs
├── backend/
│   └── vulkan/         # Current base/ implementation, kept private
└── bin/
    └── vulkan_example.rs

assets/
├── engine/
└── vulkan_example/     # Viking room, demo textures, and demo shaders
```

Run the demonstration with:

```bash
cargo run --bin vulkan_example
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

The following is illustrative rather than a final signature:

```rust
let mut renderer = Renderer::new(window, RendererConfig::default())?;

let mesh = renderer.create_mesh(MeshData { /* ... */ })?;
let texture = renderer.create_texture(TextureData { /* ... */ })?;
let material = renderer.create_material(MaterialDesc {
    base_color_texture: Some(texture),
    ..Default::default()
})?;

let status = renderer.render(&scene, &camera)?;
```

Public building blocks should include:

- `Renderer` and `RendererConfig`.
- `Scene`, `Camera`, `MeshData`, `MaterialDesc`, and `TextureData`.
- `MeshId`, `TextureId`, and `MaterialId`, eventually using generational indices so stale IDs cannot refer to newer resources.
- `RenderError`, with recoverable and fatal failures distinguished without downcasting.
- `FrameStatus::{Presented, Suspended, Recreated}` or an equivalent explicit result.

## Delivery phases

### Phase 0 — Finish the correctness foundation

Tasks and status:

- [x] Make initialization unwind destroy every partially created resource.
- [x] Make single-time command allocation, recording, submission, and wait failures release resources safely.
- [x] Make swapchain, depth-image, and semaphore recreation explicitly retryable.
- [x] Add stage-level failure-injection tests for command allocation/submission/wait, swapchain image/view and semaphore creation, and recreation coordination.
- [x] Retest initialization, rendering, repeated resizing, and shutdown on NVIDIA and llvmpipe, including missing-shader and missing-texture unwind.
- [ ] Retest initialization, rendering, resizing, suspension where practical, and shutdown on macOS.

Exit criteria:

- No known initialization or single-time-command handle leaks remain.
- Recreation failures have defined recovery behavior, preserve primary and cleanup errors, and distinguish retryable from fatal outcomes.
- Validation and VMA report no leaks during tested failure and shutdown paths.

The Linux exit criteria are met; final Phase 0 closure awaits the physical macOS/KosmicKrisp run.

### Phase 1 — Extract the library without changing behavior

Tasks:

- Add `src/lib.rs` and a library target.
- Move `src/base/` behind a private `backend::vulkan` module.
- Move reusable renderer code out of `vulkan_example.rs`.
- Add `src/bin/vulkan_example.rs` for the executable.
- Expose only a minimal `Renderer` facade initially.

Exit criteria:

- The same Viking room renders as before.
- The binary has no `ash` or `vk-mem` imports.
- Vulkan implementation modules are private or `pub(crate)`.
- Formatting, checks, tests, and runtime validation still pass.

### Phase 2 — Separate demo content from the engine

Tasks:

- Move the Viking room, demo textures, shader selection, and rotation policy into the binary.
- Provide library operations for mesh upload, cameras, materials, and scene rendering.
- Compile shaders into `OUT_DIR` rather than beside source files.
- Resolve assets relative to the owning crate or embed them deliberately; do not depend on the process working directory.

Exit criteria:

- Demo policy and assets are absent from the library.
- The library can be used without the Viking room assets.
- The example runs from a working directory other than the repository root.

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

Run the remaining Phase 0 validation on Apple silicon with macOS 26+, a current Vulkan SDK, and KosmicKrisp: initialization, rendering, resizing, suspension where practical, failure-path unwind, and shutdown. Once that is clean, perform Phase 1 as a zero-behavior-change library extraction. Keep the first public API minimal and stabilize it using the multi-texture example in Phase 3 before adding higher-level scene or runtime abstractions.

## Validation checklist for every phase

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
git diff --check
```

Also perform runtime validation appropriate to the changes:

- Render, resize, and close cleanly on Linux.
- Exercise both host-image-copy and staging-fallback paths when upload code changes.
- Retest on Apple silicon with macOS 26+, a current Vulkan SDK, and KosmicKrisp.
- Check Vulkan validation and VMA leak reports during normal and failure-path shutdown.
