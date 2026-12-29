# Rendering engine library plan

## Objective

Turn this project into a reusable rendering engine library while keeping `vulkan_example` as a small binary that demonstrates the library with the Viking room scene.

The refactor should preserve the working Vulkan 1.4 renderer, including Linux and macOS support, batched texture uploads, host-image-copy support with staging fallback, resize handling, and validation-clean shutdown.

## Current state

- The root manifest is a virtual Cargo workspace with two packages: `crates/vulkan-playground` for the reusable library and `crates/vulkan_example` for the demonstration executable. The executable depends on the library by path, and each package declares only its own direct dependencies.
- `crates/vulkan_example/src/main.rs` owns `winit`, window creation, and application lifecycle. `crates/vulkan_example/src/demo.rs` owns Viking-room asset loading, demo shader selection, camera setup, two-object composition, and rotation policy. Both objects share one mesh but have independent materials, textures, and transforms; the second texture is a generated checkerboard. The executable crate also owns the demo assets and shader build script.
- `crates/vulkan-playground/src/renderer.rs` owns the public `Renderer`/`RendererConfig` API, common initialization, frame submission/presentation, recreation, and shutdown. `crates/vulkan-playground/src/renderer/frame.rs` and `resources.rs` contain reusable frame state, status, recreation, and resource-creation policy.
- `crates/vulkan-playground/src/scene.rs` and `crates/vulkan-playground/src/scene/` define engine-owned mesh, vertex, texture, sampler/material, shader, camera, transform, and object inputs, plus opaque `MeshId`, `TextureId`, `MaterialId`, and `ObjectId` values. They do not expose Vulkan or VMA types.
- `crates/vulkan-playground/src/renderer/scene.rs` contains the private `GpuScene`, which coordinates stored `GpuObject`, `GpuMesh`, `GpuTexture`, and `GpuMaterial` resources and the canonical pipeline. Each object owns its transform, per-frame uniform buffers, descriptor pool, and descriptor sets. `Renderer::new` constructs an empty renderer, resources and objects are created explicitly, and `Renderer::render` takes only a camera.
- `crates/vulkan-playground/src/lib.rs` re-exports the renderer, resource and object IDs, engine-owned input types, frame statuses, and typed errors. `crates/vulkan-playground/src/backend/vulkan/` contains the Vulkan implementation and RAII object wrappers as a private library module. The executable handles retryable recreation by matching `RenderError` directly.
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
│       │   ├── scene.rs    # Private GPU scene and multi-object recording
│       │   ├── scene/
│       │   │   ├── material.rs
│       │   │   ├── mesh.rs
│       │   │   ├── object.rs
│       │   │   └── texture.rs
│       │   └── store.rs    # Private generational resource storage
│       ├── scene.rs        # Public engine-owned inputs and opaque IDs
│       ├── scene/
│       │   ├── camera.rs
│       │   ├── id.rs
│       │   ├── material.rs
│       │   ├── mesh.rs
│       │   ├── object.rs
│       │   ├── shader.rs
│       │   └── texture.rs
│       └── backend/
│           └── vulkan/     # Private Vulkan implementation
└── vulkan_example/         # Demonstration executable package
    ├── Cargo.toml
    ├── build.rs            # Demo shader compilation
    ├── src/
    │   ├── main.rs         # Event loop and application lifecycle
    │   └── demo.rs         # Assets, two-object composition, camera, and rotation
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

The current API constructs an empty renderer, then creates resources and objects explicitly. Objects own their per-frame uniforms and descriptors, so recording a frame does not rebuild descriptor sets:

```rust
let shaders = ShaderSet {
    vertex: ShaderSource::new(vertex_spirv, "main"),
    fragment: ShaderSource::new(fragment_spirv, "main"),
};
let mut renderer = Renderer::new(window, RendererConfig::new(shaders))?;
let mesh = renderer.create_mesh(MeshData { vertices, indices })?;
let texture = renderer.create_texture(TextureData {
    width,
    height,
    format,
    pixels,
})?;
let material = renderer.create_material(MaterialDesc {
    base_color: texture,
    sampler: SamplerDesc::default(),
})?;
let transform = Transform {
    model: [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ],
};
let object = renderer.create_object(ObjectDesc {
    mesh,
    material,
    transform,
})?;
renderer.set_object_transform(object, transform)?;
let status = renderer.render(&camera)?;
```

Public building blocks are:

- `Renderer` and `RendererConfig`.
- `Camera`, `Transform`, `MeshData`, `Vertex`, `TextureData`, `TextureFormat`, `MaterialDesc`, `SamplerDesc`, `Filter`, `AddressMode`, `ObjectDesc`, `ShaderSet`, and `ShaderSource`.
- Opaque generational `MeshId`, `TextureId`, `MaterialId`, and `ObjectId` values. Stale IDs cannot refer to newer resources, and a store-owner component prevents identical slot/generation pairs from different renderers from aliasing.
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

#### Checkpoint 1 — Resource IDs and storage

Tasks and status:

- [x] Add opaque `MeshId`, `TextureId`, and `MaterialId` types and a private generational store with stale-ID and slot-reuse tests.
- [x] Split the single-resource `GpuScene` into `GpuMesh`, `GpuTexture`, and `GpuMaterial` values held by that store.
- [x] Preserve the current `SceneDesc` constructor and single-transform `render` method as the compatibility path; rendering behavior must not change.
- [x] Document the target API below before changing it in checkpoint 2.

The store may support removal internally for generation tests, but GPU destruction is deliberately deferred to checkpoint 3. Materials reference textures by ID, so material storage must be dropped before texture storage; descriptor sets and pipelines must be dropped before the resources they reference.

Checkpoint 1 is complete: its compatibility constructor and render method were unchanged, and formatting, strict Clippy, rustdoc, 56 tests, and NVIDIA/lavapipe rendering and shutdown passed at that checkpoint.

#### Checkpoint 2 — Object and material API

Tasks and status:

- [x] Add `ObjectId` and `ObjectDesc`, with per-object transforms, uniform buffers, descriptor pools, and descriptor sets.
- [x] Preserve the old compatibility path until the temporary object API rendered two objects with independent textures on NVIDIA and lavapipe.
- [x] Remove `SceneDesc` and the compatibility object, make `MaterialDesc::base_color` a `TextureId`, and finalize `Renderer::new`, `create_material`, and `render(&Camera)` as the only public path.
- [x] Migrate the example to two objects sharing one mesh while using different materials, textures, and transforms.
- [x] Scope opaque IDs to their originating store so identical slot/generation pairs from different renderers cannot alias, with cross-store regression coverage.
- [x] Complete final static, public-boundary, independent-review, and NVIDIA/lavapipe validation for the removed compatibility path.

The following checkpoint 2 API is current:

```rust
pub struct MaterialDesc {
    pub base_color: TextureId,
    pub sampler: SamplerDesc,
}

pub struct ObjectDesc {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub transform: Transform,
}

impl Renderer {
    pub fn new(
        window: Arc<Window>,
        config: RendererConfig,
    ) -> Result<Self, RenderError>;

    pub fn create_mesh(&mut self, data: MeshData) -> Result<MeshId, RenderError>;
    pub fn create_texture(&mut self, data: TextureData) -> Result<TextureId, RenderError>;
    pub fn create_material(
        &mut self,
        desc: MaterialDesc,
    ) -> Result<MaterialId, RenderError>;

    // Objects own their per-frame uniform buffers and descriptor sets. Creating
    // them explicitly avoids reallocating descriptors during frame recording.
    pub fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId, RenderError>;
    pub fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> Result<(), RenderError>;
    pub fn render(&mut self, camera: &Camera) -> Result<FrameStatus, RenderError>;
}
```

Invalid IDs receive operation-specific `RenderError` variants. GPU removal remains deliberately absent until checkpoint 3.

Checkpoint 2 is complete on Linux: formatting, locked all-target checks, strict Clippy, rustdoc with warnings denied, 59 tests, the public-boundary audit, and NVIDIA/lavapipe render, resize, and shutdown all passed. Both textures were visually confirmed. Normal runs covered host image copy, and an out-of-tree forced-capability run covered staging fallback without changing the working tree. Independent review found cross-renderer ID aliasing; the owner-scoped ID fix and its regression test were re-reviewed with no remaining findings. macOS has not been rerun during Phase 3.

#### Correctness follow-ups after checkpoint 2

Tasks and status:

- [x] Replace the OpenGL-depth projection with `perspective_rh_zo`, retaining the Vulkan Y flip, and test near/far depths of 0 and 1.
- [x] Reject texture width or height above the physical device's `max_image_dimension2_d` with a typed error before GPU texture creation.
- [x] Use linear rather than squared norms for camera degeneracy thresholds and cover a small but valid camera distance.
- [x] Document both dependency patch tables for consuming workspaces and verify them with an external path-dependency package.
- [x] Complete full static and NVIDIA/lavapipe runtime validation for these follow-ups.

Canonical vertex and descriptor shader-interface validation is deliberately deferred to Phase 3 rather than included in these correctness follow-ups.

Follow-up validation is complete: 63 tests, strict Clippy, rustdoc with warnings denied, formatting, and diff checks passed. NVIDIA and lavapipe rendered and resized both objects and exited 0 without validation or VMA diagnostics. An external offline consumer resolved one pinned `ash` and the pinned `vk-mem` using the README instructions. Independent review reported no findings; zero and parallel `up` regression cases were added afterward. macOS has not been rerun.

#### Checkpoint 3 — Deferred destruction

The following methods are planned, not current. Logical removal will be immediate, while physical reclamation will be deferred until submitted frames no longer reference the resource:

```rust
impl Renderer {
    pub fn destroy_object(&mut self, id: ObjectId) -> Result<(), RenderError>;
    pub fn destroy_material(&mut self, id: MaterialId) -> Result<(), RenderError>;
    pub fn destroy_texture(&mut self, id: TextureId) -> Result<(), RenderError>;
    pub fn destroy_mesh(&mut self, id: MeshId) -> Result<(), RenderError>;
}
```

Checkpoint 3 adds these destroy methods and per-frame retirement queues. Destroying a mesh, texture, or material that is still referenced will fail with a dedicated `StillReferenced` error; callers will destroy objects before their dependencies.

Phase 3 exit criteria:

- [x] Multiple textures can be uploaded and bound through the public API.
- [ ] Batched staging and host-copy paths both remain covered.
- [ ] Resource destruction cannot invalidate in-flight frames.
- [ ] Canonical vertex and descriptor shader interfaces are validated rather than only checking entry point and stage.
- [x] The example demonstrates the library rather than accessing backend internals.

The batch criterion still needs an explicit multi-texture batch-upload test: the current public `create_texture` method uploads one texture per call. The checkpoint 2 runtime runs covered normal host image copy and forced staging fallback, but were not a multi-texture batch test.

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

The post-checkpoint-2 correctness follow-ups and their Linux validation are complete. Start checkpoint 3 with logical removal, reference validation, and per-frame deferred destruction. Before calling Phase 3 complete, also add explicit multi-texture batch-upload coverage and canonical shader-interface validation, and rerun the demo on macOS when that environment is available.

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
