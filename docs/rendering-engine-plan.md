# Rendering engine library plan

## Objective

Turn this project into a reusable rendering engine library, with `engine-test` as a
small Viking-room smoke test and `demo` as a free-camera glTF map demo.

The refactor should preserve the working Vulkan 1.4 renderer, including Linux
and macOS support, batched staged texture uploads, resize handling, and
validation-clean shutdown.

## Current state

- The root manifest is a virtual Cargo workspace with three packages:
  `crates/engine` for the reusable library, `crates/engine-test` for a static-camera
  smoke test, and `crates/demo` for the interactive map demo. Both
  executables depend on the library by path, and each package declares only
  its own direct dependencies.
- `crates/engine-test/src/main.rs` owns the static-camera event loop and lifecycle.
  `crates/engine-test/src/demo.rs` owns Viking-room assets, shader selection, camera
  setup, two-object composition, and the destruction self-test. Both objects
  share one mesh but have independent materials, textures, and transforms.
- `crates/demo/src/main.rs` owns the interactive event loop, input, and
  retry policy. `camera_controller.rs` owns the free camera, `gltf.rs` owns
  the restricted importer, and `viewer.rs` uploads the flattened map scene.
  The demo also owns its shaders and original asymmetric test asset.
- `crates/engine/src/renderer.rs` owns the public `Renderer`/`RendererConfig`
  API, common initialization, resource creation/destruction, frame
  submission/presentation, recreation, deferred reclamation, and shutdown.
  `crates/engine/src/renderer/frame.rs` and `resources.rs` contain reusable
  frame state, status, recreation, and resource-creation policy.
- `crates/engine/src/scene.rs` and `crates/engine/src/scene/` define
  engine-owned mesh, vertex, texture, sampler/material, shader, camera,
  transform, and object inputs, the CPU-owned `Scene`/`NodeId` model, plus
  opaque `MeshId`, `TextureId`, `MaterialId`, `ObjectId`, and `NodeId` values.
  They do not expose Vulkan or VMA types.
- `crates/engine/src/renderer/scene.rs` contains the private `GpuScene`, which
  coordinates stored `GpuObject`, `GpuMesh`, `GpuTexture`, and `GpuMaterial`
  resources and the canonical pipeline. Each object owns its transform,
  descriptor pool, and descriptor sets. `GpuScene` owns the shared
  per-flight-frame camera buffers. Each draw records a 64-byte vertex model
  push constant and a 16-byte fragment base-color factor at offset 64.
  `renderer/scene/sync.rs` reconciles the CPU scene with private
  GPU objects and preserves deterministic draw order. `Renderer::new`
  initializes the shared frame data, resources and objects are created
  explicitly, and `Renderer::render` takes only a camera.
- `crates/engine/src/lib.rs` re-exports the renderer, resource and object IDs,
  engine-owned input types, frame statuses, and typed errors.
  `crates/engine/src/backend/` contains the Vulkan implementation and RAII
  object wrappers as a private library module. The demo handles retryable
  recreation by matching `RenderError` directly.
- Each executable's GLSL shaders compile into `OUT_DIR` and are embedded with
  `include_bytes!`; generated `.spv` files are absent from the source tree.
  Assets resolve from each executable crate's `CARGO_MANIFEST_DIR`,
  independently of the process working directory.
- Initialization unwind and the single-time command lifecycle use RAII object
  wrappers with stage-level failure-injection coverage.
- Swapchain recreation explicitly invalidates the old generation and retries; it
  does not preserve the old generation transactionally.
- The Phase 0 allocation/recreation failure-injection work and its planned
  Linux/macOS validation are complete. Current-checkpoint validation status is
  tracked separately below.

## Architectural decisions

1. **Use a three-package Cargo workspace.** `crates/engine` is the library;
   `crates/engine-test` and `crates/demo` are independent executables connected by
   path dependencies. Shared versions live in `[workspace.dependencies]`, but
   each package declares only the dependencies it uses. Parser dependencies
   belong only to the demo.
2. **Keep the Vulkan backend private.** Do not expose `ash`, `vk-mem`, raw
   Vulkan handles, `Base`, or `DeviceData` through the public API, and do not
   declare backend dependencies in the executable package.
3. **Keep the executables responsible for their event loops.** The library owns
   rendering; each executable owns window creation, input, assets, and scene
   composition. An optional engine-owned runtime can be added later.
4. **Use engine-owned public data types.** Public APIs should use types such as
   `TextureFormat`, `Extent2D`, and `Extent3D`, not `vk::Format` or
   `vk::Extent3D`.
5. **Use typed errors and frame statuses.** Library failures use
   operation-specific `thiserror` variants, while executables use `eyre` only
   for reporting. Frame and resize calls return `FrameStatus`; Phase 4
   introduces a flat CPU `Scene` and explicit private frame phases without
   adding a general render graph.
6. **Avoid premature abstraction.** Do not introduce a multi-backend trait, ECS,
   bindless renderer, or general render graph before real examples require them.

## Target layout

```text
Cargo.toml                  # Virtual workspace and shared dependency versions
crates/
├── engine/                 # Reusable library package
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── renderer.rs     # Public Renderer API and common frame lifecycle
│       ├── renderer/
│       │   ├── frame.rs    # Frame state, statuses, and recreation
│       │   ├── resources.rs # Shared command/shader/synchronization creation
│       │   ├── retirement.rs # Failure-atomic per-slot deferred reclamation
│       │   ├── scene.rs    # Private GPU scene, synchronization, and recording
│       │   └── scene/
│       │       ├── material.rs
│       │       ├── mesh.rs
│       │       ├── program.rs
│       │       └── sync.rs # CPU-scene reconciliation and draw ordering
│       ├── scene.rs        # Public scene inputs, CPU Scene, and opaque IDs
│       ├── scene/
│       │   ├── camera.rs
│       │   ├── graph.rs    # CPU-owned flat scene and node mutation
│       │   ├── id.rs
│       │   ├── material.rs
│       │   ├── mesh.rs
│       │   ├── object.rs
│       │   ├── shader.rs
│       │   ├── store.rs    # Shared generational resource storage
│       │   └── texture.rs
│       ├── backend.rs # Private Vulkan implementation
│       └── backend/  # Vulkan submodules and RAII object wrappers
├── engine-test/                   # Static-camera smoke-test package
    ├── Cargo.toml
    ├── build.rs            # Demo shader compilation
    ├── src/
    │   ├── main.rs         # Static-camera event loop and lifecycle
    │   └── demo.rs         # Assets, composition, and destruction self-test
    ├── models/
    ├── shaders/
    └── textures/
└── demo/                 # Interactive map-demo package
    ├── Cargo.toml
    ├── build.rs            # Viewer shader compilation
    ├── src/
    │   ├── main.rs         # Interactive event loop and retry policy
    │   ├── camera_controller.rs # Free-camera controller
    │   ├── retry.rs        # Bounded recreation backoff
    │   ├── gltf.rs         # Restricted static glTF importer
    │   ├── gltf/           # Importer tests
    │   └── viewer.rs       # Map upload and scene composition
    ├── shaders/
    └── assets/             # Original test map and provenance
```

Run the demo and demonstration with:

```bash
cargo run -p demo
cargo run -p demo -- /path/to/map.gltf
cargo run -p engine-test
```

Normal launches skip the temporary destruction cycle. Run it explicitly during
startup with:

```bash
cargo run -p engine-test -- --self-test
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

### `engine-test` binary

- `EventLoop`, `Window`, and `ApplicationHandler`.
- Demo assets, shader selection, and static-camera scene composition.
- Resource-destruction self-test and engine-test-specific error presentation.

### `demo` binary

- Interactive event loop, free-camera input, and bounded recreation retry.
- Restricted static glTF import and original test-asset provenance.
- Map resource upload and flattened scene composition.
- Viewer-specific error presentation.

## Public API boundary

The current API initializes shared frame data, then creates resources and
objects explicitly. Objects own their transforms and descriptors, while
`GpuScene` owns shared per-frame camera buffers; recording a frame does not
rebuild descriptor sets. Each draw pushes its model matrix and base-color
factor before drawing:

```rust
let shaders = ShaderSet {
    vertex: ShaderSource::new(vertex_spirv, "main"),
    fragment: ShaderSource::new(fragment_spirv, "main"),
};
let requirements = RendererRequirements {
    textures: vec![TextureRequirement::Sampled(format)],
};
let mut renderer = Renderer::new(window, RendererConfig::new(requirements))?;
let program = renderer.create_shader_program(
    shaders,
    ShaderInterface::TexturedMaterial,
)?;
let mesh = renderer.create_mesh(MeshData { vertices, indices })?;
let texture = renderer.create_texture(TextureData {
    width,
    height,
    format,
    pixels,
    generate_mipmaps: false,
})?;
let material = renderer.create_material(MaterialDesc {
    program,
    base_color: texture,
    base_color_factor: [1.0; 4],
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

`Renderer::create_textures` uploads a `Vec<TextureData>` in one batch and
returns IDs in input order. Empty input returns an empty vector.
`create_texture` remains as a one-item compatibility wrapper. Each texture's
`generate_mipmaps` field selects a full chain or a single base level; the
application declares the corresponding `Sampled` or `Mipmapped` requirements
in `RendererConfig`.

For CPU scene updates, add `ObjectDesc` values with `Scene::add_node`, call
`renderer.sync_scene(&scene)`, mutate transforms through `Scene::transform_mut`,
and synchronize again before `renderer.render(&camera)`. Direct objects keep
their relative slot order, but mixed direct/scene order is history-dependent
under slot reuse; use one creation path consistently when ordering matters.

Public building blocks are:

- `Renderer`, `RendererConfig`, `RendererRequirements`, and `TextureRequirement`.
- `Camera`, `Transform`, `MeshData`, `Vertex`, `TextureData`, `TextureFormat`,
  `MaterialDesc`, `SamplerDesc`, `Filter`, `AddressMode`, `ObjectDesc`, `Scene`,
  `ShaderSet`, `ShaderSource`, and `ShaderInterface`.
- Opaque generational `MeshId`, `TextureId`, `ShaderProgramId`, `MaterialId`,
  `ObjectId`, and `NodeId` values. Stale IDs cannot refer to newer resources,
  and a store-owner component prevents identical slot/generation pairs from
  different stores from aliasing.
- `RenderError`, with recoverable and fatal failures distinguished without
  downcasting.
- `FrameStatus::{Presented, Suspended, Recreated}`.

## Delivery phases

### Phase 0 — Finish the correctness foundation

Tasks and status:

- [x] Make initialization unwind destroy every partially created resource.
- [x] Make single-time command allocation, recording, submission, and wait
      failures release resources safely.
- [x] Make swapchain, depth-image, and semaphore recreation explicitly
      retryable.
- [x] Add stage-level failure-injection tests for command
      allocation/submission/wait, swapchain image/view and semaphore creation,
      and recreation coordination.
- [x] Retest initialization, rendering, repeated resizing, and shutdown on
      NVIDIA and lavapipe, including missing-shader and missing-texture unwind.
- [x] Retest initialization, rendering, resizing, suspension where practical,
      and shutdown on macOS.

Exit criteria:

- No known initialization or single-time-command handle leaks remain.
- Recreation failures have defined recovery behavior, preserve primary and
  cleanup errors, and distinguish retryable from fatal outcomes.
- Validation and VMA report no leaks during tested failure and shutdown paths.

Phase 0 is complete: Linux and physical macOS validation have passed.

### Phase 1 — Extract the library without changing behavior

Tasks and status:

- [x] Add `src/lib.rs` and a library target.
- [x] Move `src/base/` behind a private `backend` module.
- [x] Move reusable renderer code out of the executable into `Renderer` and its
      frame/resource modules.
- [x] Add the demonstration executable target.
- [x] Expose only a minimal `Renderer` facade initially.
- [x] Replace dynamic errors with operation-specific `thiserror` variants and
      use `eyre` for binary reporting.
- [x] Return explicit `FrameStatus` values from frame and resize operations.

Exit criteria:

- The same Viking room renders as before.
- The executable has no `ash` or `vk-mem` imports or direct backend
  dependencies.
- Vulkan implementation modules are private or `pub(crate)`.
- Formatting, checks, tests, and runtime validation still pass.

### Phase 2 — Separate engine-test content from the engine

Tasks and status:

- [x] Move the Viking room, engine-test textures, shader selection, camera setup, and
      rotation policy into the binary.
- [x] Split the library and executable into separate workspace packages so
      engine-test-only and backend dependencies are declared independently.
- [x] Provide engine-owned mesh, texture, material, shader, camera, transform,
      and scene inputs; upload them through the private `GpuScene` without
      exposing backend handles.
- [x] Compile shaders into `OUT_DIR` and embed them in the executable rather
      than storing generated files beside the sources.
- [x] Resolve assets relative to the owning crate or embed them deliberately; do
      not depend on the process working directory.

Exit criteria:

- [x] Demo policy and assets are absent from the library.
- [x] The library can be used without the Viking room assets.
- [x] The example runs from a working directory other than the repository root.
- [x] Shader compilation uses `OUT_DIR`, and clean builds do not require
      precompiled `.spv` files in the source tree.

Phase 2 is complete.

### Phase 3 — Add resource management and multiple textures

#### Checkpoint 1 — Resource IDs and storage

Tasks and status:

- [x] Add opaque `MeshId`, `TextureId`, and `MaterialId` types and a private
      generational store with stale-ID and slot-reuse tests.
- [x] Split the single-resource `GpuScene` into `GpuMesh`, `GpuTexture`, and
      `GpuMaterial` values held by that store.
- [x] Preserve the current `SceneDesc` constructor and single-transform `render`
      method as the compatibility path; rendering behavior must not change.
- [x] Document the target API below before changing it in checkpoint 2.

The store may support removal internally for generation tests, but GPU
destruction is deliberately deferred to checkpoint 3. Materials reference
textures by ID, so material storage must be dropped before texture storage;
descriptor sets and pipelines must be dropped before the resources they
reference.

Checkpoint 1 is complete: its compatibility constructor and render method were
unchanged, and formatting, strict Clippy, rustdoc, 56 tests, and NVIDIA/lavapipe
rendering and shutdown passed at that checkpoint.

#### Checkpoint 2 — Object and material API

Tasks and status:

- [x] Add `ObjectId` and `ObjectDesc`, with per-object transforms, uniform
      buffers, descriptor pools, and descriptor sets.
- [x] Preserve the old compatibility path until the temporary object API
      rendered two objects with independent textures on NVIDIA and lavapipe.
- [x] Remove `SceneDesc` and the compatibility object, make
      `MaterialDesc::base_color` a `TextureId`, and finalize `Renderer::new`,
      `create_material`, and `render(&Camera)` as the only public path.
- [x] Migrate the example to two objects sharing one mesh while using different
      materials, textures, and transforms.
- [x] Scope opaque IDs to their originating store so identical slot/generation
      pairs from different renderers cannot alias, with cross-store regression
      coverage.
- [x] Complete final static, public-boundary, independent-review, and
      NVIDIA/lavapipe validation for the removed compatibility path.

The checkpoint 2 API was:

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

    pub fn create_mesh(
        &mut self,
        data: MeshData,
    ) -> Result<MeshId, RenderError>;
    pub fn create_texture(
        &mut self,
        data: TextureData,
    ) -> Result<TextureId, RenderError>;
    pub fn create_material(
        &mut self,
        desc: MaterialDesc,
    ) -> Result<MaterialId, RenderError>;

    // Objects own their per-frame uniform buffers and descriptor sets. Creating
    // them explicitly avoids reallocating descriptors during frame recording.
    pub fn create_object(
        &mut self,
        desc: ObjectDesc,
    ) -> Result<ObjectId, RenderError>;
    pub fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> Result<(), RenderError>;
    pub fn render(
        &mut self,
        camera: &Camera,
    ) -> Result<FrameStatus, RenderError>;
}
```

At checkpoint 2, invalid IDs received operation-specific `RenderError` variants,
and GPU removal was deliberately absent until checkpoint 3.

Checkpoint 2 is complete on Linux: formatting, locked all-target checks, strict
Clippy, rustdoc with warnings denied, 59 tests, the public-boundary audit, and
NVIDIA/lavapipe render, resize, and shutdown all passed. Both textures were
visually confirmed. Normal runs covered host image copy, and an out-of-tree
forced-capability run covered staging fallback without changing the working
tree. Independent review found cross-renderer ID aliasing; the owner-scoped ID
fix and its regression test were re-reviewed with no remaining findings. macOS
has not been rerun during Phase 3.

#### Correctness follow-ups after checkpoint 2

Tasks and status:

- [x] Replace the OpenGL-depth projection with `perspective_rh_zo`, retaining
      the Vulkan Y flip, and test near/far depths of 0 and 1.
- [x] Reject texture width or height above the physical device's
      `max_image_dimension2_d` with a typed error before GPU texture creation.
- [x] Use linear rather than squared norms for camera degeneracy thresholds and
      cover a small but valid camera distance.
- [x] Document both dependency patch tables for consuming workspaces and verify
      them with an external path-dependency package.
- [x] Complete full static and NVIDIA/lavapipe runtime validation for these
      follow-ups.

Canonical vertex and descriptor shader-interface validation is deliberately
deferred to Phase 3 rather than included in these correctness follow-ups.

Follow-up validation is complete: 63 tests, strict Clippy, rustdoc with warnings
denied, formatting, and diff checks passed. NVIDIA and lavapipe rendered and
resized both objects and exited 0 without validation or VMA diagnostics. An
external offline consumer resolved one pinned `ash` and the pinned `vk-mem`
using the README instructions. Independent review reported no findings; zero and
parallel `up` regression cases were added afterward. macOS has not been rerun.

#### Checkpoint 3 — Deferred destruction

Tasks and status:

- [x] Design fence- and command-buffer-aware retirement and dependency
      validation.
- [x] Make store removal production-ready and retain object/material dependency
      IDs.
- [x] Add the public destroy methods and per-slot retirement queues.
- [x] Add stale-ID, reference, retirement, and destruction-during-rendering
      coverage.
- [x] Complete independent review and Linux runtime validation.

The following methods are current. Logical removal is immediate, while physical
reclamation is deferred until submitted frames no longer reference the resource:

```rust
impl Renderer {
    pub fn destroy_object(&mut self, id: ObjectId) -> Result<(), RenderError>;
    pub fn destroy_material(
        &mut self,
        id: MaterialId,
    ) -> Result<(), RenderError>;
    pub fn destroy_texture(&mut self, id: TextureId) -> Result<(), RenderError>;
    pub fn destroy_mesh(&mut self, id: MeshId) -> Result<(), RenderError>;
}
```

Design constraints:

> **Simplification:** Descriptor sets now belong to materials, so objects own no
> GPU resources and are dropped immediately. One retirement queue replaces the
> per-type queues: a resource can only be destroyed once nothing references it,
> so retirement order already drops dependents first. Statements about retired
> objects and per-type reclamation below are historical.

- Each retired value is shared by every frame-slot queue. A slot queue is
  cleared only after that slot’s fence wait and command-buffer reset; the value
  drops when the final slot releases it. Repeated reclamation of an empty slot
  is harmless.
- Normal reclamation happens before image acquisition and new recording. Failed
  fence waits or command-buffer resets leave the affected retirement queue
  untouched.
- Resource creation, suspended rendering, resize, and recreation also inspect
  every fence. All-slot polling collects every fence status, resets every
  signaled slot’s command buffer, and only then reclaims any queue. A status or
  reset failure therefore leaves every retirement queue untouched, although an
  earlier command-buffer reset may already have happened.
- These polling paths prevent completed work from being starved by suspension or
  repeated recreation without device-idle stalls. Retention can still grow while
  a fence remains unsignaled; there is no hard retention bound until the GPU
  completes and a later poll succeeds.
- Destroy methods deliberately do not poll before dependency checks, keeping
  active-reference results deterministic, and reject use after a failed frame.
  Retired-resource cleanup during suspended rendering, zero-sized resize, and
  recreation is best-effort: nonfatal errors leave the queues intact and are
  ignored so a later call can retry, while device or surface loss still
  propagates. Zero-sized resize establishes suspension first, and recreation
  keeps the same frame fences. Errors from recreation itself still follow the
  normal invalidation and state-finalization path.
- Only active objects/materials block dependency destruction. Once their
  dependents are retired, an object, material, texture, and mesh can be
  destroyed back to back. Dependents are retired before their dependencies, and
  each slot reclaims objects, materials, textures, then meshes, preserving GPU
  drop order even with staggered retirement and reclamation.
  `MaterialStillReferenced`, `TextureStillReferenced`, and `MeshStillReferenced`
  reject destruction while an active dependent still needs the resource.
- Removed IDs become stale immediately, while slot reuse increments the
  generation and allows old and new GPU values to coexist safely.
- Renderer shutdown waits for device idle and drops command buffers before the
  scene. Within the scene, retired values drop before active resources, and
  dependent resource types drop before their dependencies.

Checkpoint 3 deferred destruction is complete on Linux: 74 tests (72 library and
2 binary), formatting, locked all-target checks, strict Clippy, rustdoc with
warnings denied, and diff checks passed. Drop-event tests cover back-to-back
retirement, staggered and all-slot reclamation, and shutdown ordering. A normal
NVIDIA launch skipped the self-test and rendered, resized, and shut down
cleanly. Explicit `--self-test` runs on NVIDIA and lavapipe printed
`Vulkan destruction self-test passed`, then completed the back-to-back
destruction cycle, rendering, resizing, and shutdown with exit code 0 and no
Vulkan validation or VMA diagnostics. Independent reviews confirmed the
cross-type drop-order proof and found no scene-resource lifetime defect in the
best-effort cleanup interleavings; the relaxed recreation error contract is
documented above. macOS has not been rerun during Phase 3.

Phase 3 exit criteria:

- [x] Multiple textures can be uploaded and bound through the public API.
- [x] Batched staging and host-copy paths both remain covered.
- [x] Resource destruction cannot invalidate in-flight frames.
- [x] Canonical vertex and descriptor shader interfaces are validated rather
      than only checking entry point and stage.
- [x] The example demonstrates the library rather than accessing backend
      internals.

The batch criterion is covered by the persistent engine-test's two-item public batch
and the explicit host-copy and forced-staging runtime runs documented below.

#### Batch-upload follow-up

Tasks and status:

- [x] Trace the existing backend and design the public batch API.
- [x] Add `Renderer::create_textures`, returning IDs in input order, and keep
      `create_texture` as a one-item compatibility wrapper.
- [x] Validate every input before uploading and insert no IDs unless the
      complete batch succeeds.
- [x] Use one backend `upload_textures` call per public batch, with one
      reclamation pass per public call.
- [x] Upload the engine-test's two persistent textures in one batch while retaining
      single-texture and empty-batch coverage in the self-test.
- [x] Complete independent review and host-copy/staging runtime validation.

Design decisions:

- An empty input vector returns an empty ID vector. Nonempty results preserve
  input order.
- All public inputs and device limits are validated before GPU upload. GPU
  failures clean up pending images through RAII, and no resource IDs are
  inserted unless the entire batch succeeds.
- The existing backend records all staging copies in one command buffer and
  submits them together; host-image-layout transitions are also collected into
  one call. Host copies remain one call per destination image because
  `VkCopyMemoryToImageInfo` addresses a single image.
- The persistent engine-test uses a two-item batch. The destruction self-test continues
  to exercise `create_texture` and also checks empty-batch behavior.

Batch-upload validation is complete: 74 tests, formatting, locked all-target
checks, strict Clippy, rustdoc with warnings denied, and diff checks passed.
`vulkaninfo` confirmed host image copy and `R8G8B8A8_SRGB` host-transfer support
on both drivers. NVIDIA and lavapipe host-copy runs and an isolated
forced-staging NVIDIA run uploaded both persistent textures through one public
batch, passed the single/empty-batch self-test, rendered and resized correctly,
and exited 0 without Vulkan validation or VMA diagnostics. Independent review
confirmed ordering, validation, RAII cleanup, and zero partial ID insertion by
inspection, and found no correctness or lifetime issues. Deeper
failure-injection and invocation-count tests remain optional future hardening.

#### Shader-interface follow-up

> **R2 supersession:** This follow-up and the modernization section below record
> earlier interfaces. R2 additionally requires a canonical 16-byte fragment
> base-color block at offset 64. Statements forbidding fragment push constants
> are historical.

Tasks and status:

- [x] Inspect the canonical pipeline and reflection API, and record the
      validation design.
- [x] Replace the raw `spirv-reflect` FFI with a private, bounded pure-Rust
      reader supporting SPIR-V 1.0 through 1.6.
- [x] Remove `spirv-reflect`; use `rspirv` grammar and owned DR values without
      calling `rspirv::binary` on production input.
- [x] Share canonical vertex and descriptor layout definitions between pipeline
      creation and reflection validation.
- [x] Validate one matching entry point and stage, exact vertex inputs, all
      module descriptor declarations, the two-mat4 camera uniform block, the
      64-byte model push-constant block, and the 2D float sampled-image
      interface.
- [x] Add positive and negative tests with `shaderc` as a library dev-dependency
      only.
- [x] Complete independent review and Linux runtime validation.

Design decisions:

- Use `rspirv` 0.13 grammar and owned DR values behind a private bounded reader.
  SPIR-V 1.0 through 1.6 are accepted. Production input never enters
  `rspirv::binary` or a C parser. The reader checks the five-word header,
  version, ID bound, instruction counts and boundaries, result IDs, strings, and
  reflection-relevant operands; function bodies are skipped only after checked
  instruction framing, with spec-constant operations rejected in both global and
  function placements. Unsupported global instructions and
  `OpTypeStructContinuedINTEL` are rejected rather than silently omitted from
  canonical layout checks. Direct, member, group, and group-member decorations
  are resolved to a fixed point. This is a canonical reflection reader, not a
  complete SPIR-V semantic validator.
- Pipeline creation and validation use the same vertex-attribute,
  descriptor-binding, and push-constant-range definitions, preventing the
  contracts from drifting apart.
- Each module has exactly one entry point, with the requested name and expected
  stage. User-defined vertex inputs exactly match the canonical locations,
  formats, and component zero; built-in variables do not consume vertex
  attributes. Global Input declarations omitted from the entry-point interface
  are rejected so an incomplete interface cannot hide a noncanonical input.
- Every descriptor declaration must match the canonical set, binding, type,
  count, and stage for that module, with no descriptor arrays. Enumeration is
  module-wide, so helper-function uses cannot hide a binding. Expected
  declarations may be unused; missing expected declarations and unexpected
  declarations (including unused ones) are rejected. The vertex module must
  declare exactly one canonical model push-constant block, including when
  unused; missing, extra, and noncanonical blocks are rejected, and fragment
  push constants are forbidden. The camera UBO matches two column-major float32
  mat4 members (`view` and `proj`) at offsets 0 and 64 with total size 128. The
  model push-constant block matches one column-major float32 mat4 at offset 0
  with size 64. Validation checks the final SPIR-V layout rather than
  source-language matrix modifiers, so incompatible row-major output (including
  DXC output) is rejected. The fragment sampler is a non-arrayed, single-sampled
  2D image with depth flag 0 or 2 and a float32 sampled scalar. Depth value 1,
  reserved depth values, and integer samplers are rejected; value 2 remains
  accepted because DXC emits it for colour textures and the engine supplies
  known colour views. Conflicting `Block` and `BufferBlock` declarations are
  rejected.
- Existing `UnsupportedVertexShaderInterface` and
  `UnsupportedFragmentShaderInterface` errors report canonical mismatches;
  reflection failures retain their stage-specific errors.
- Tests compile small GLSL fixtures with `shaderc` only as a library
  dev-dependency. Normal library consumers do not acquire that dependency.
  Negative coverage includes short headers, malformed counts and strings,
  incorrect scalar widths and locations, nonzero components,
  missing/unlocated/interface-omitted inputs, row-major or otherwise incorrect
  uniform members, continued structs, conflicting block decorations, wrong or
  missing descriptor bindings, extra descriptors (including unused, helper-only,
  and genuinely uncalled-helper declarations), descriptor arrays, arrayed
  images, integer samplers, reserved image-depth values, used or unused fragment
  push constants and missing or noncanonical vertex model push constants, global
  and function-local spec-constant operations, and used or unused
  `StorageBuffer` descriptors. Positive coverage includes every SPIR-V version
  from 1.0 through 1.6, built-in inputs, called and genuinely uncalled expected
  helpers, declared-but-unused expected descriptors and canonical model push
  constants, and direct/grouped descriptor and UBO decorations.
- This validates the existing canonical material pipeline, not arbitrary shader
  graphs or cross-stage varying interfaces.

The earlier C-backed shader-interface checkpoint was complete on Linux: 82 tests
(80 library and 2 binary), formatting, locked all-target checks, strict Clippy,
rustdoc with warnings denied, public-boundary and dependency-pin audits, and
diff checks passed. That checkpoint is superseded by the pure-Rust modernization
below. Independent re-review confirmed the short-header guard, FFI ownership and
count handling, column-major matrix check, and negative-test isolation; no
important correctness or unsafe issues remain. Normal and `--self-test` runs on
NVIDIA and lavapipe rendered both persistent objects, resized, and exited 0
without Vulkan validation or VMA diagnostics. Both self-tests printed
`Vulkan destruction self-test passed`. macOS has not been rerun.

#### SPIR-V reflection modernization

Tasks and status:

- [x] Replace the C reflection boundary and its SPIR-V 1.3 ceiling with a
      bounded pure-Rust reader supporting SPIR-V 1.0 through 1.6.
- [x] Preserve module-wide descriptor validation, decoration groups,
      final-layout matrix checks, integer-sampler rejection, and fragment
      push-constant rejection.
- [x] Fix independent-review findings for nonzero input components, continued
      structs, function-local spec-constant operations, incomplete input
      interfaces, conflicting block decorations, and reserved image-depth
      values.
- [x] Expand positive coverage to every SPIR-V version from 1.0 through 1.6 and
      add genuinely uncalled expected and unexpected helper fixtures.
- [x] Replace per-object model/view/projection buffers with a shared 128-byte
      camera UBO per flight frame and a 64-byte model push constant recorded
      before each draw. Camera buffers drop after active and retired descriptor
      sets.
- [x] Complete independent re-review and the full static/public-boundary
      validation for the final worktree.
- [x] Rerun final NVIDIA normal and `--self-test` runtime validation after the
      allocation-guard fix. Lavapipe is intentionally skipped for this pass.
- [x] Bound descriptor and push-block counts before expansion and cap block
      members before allocation, with regressions requested by the final Claude
      review.
- [x] Complete the final Claude re-review and record its result.

The current checkpoint passes 117 tests (115 library and 2 binary) and strict
workspace Clippy. Final-worktree NVIDIA normal and `--self-test` runs rendered
and resized both persistent objects and exited 0 without Vulkan/VMA diagnostics;
the self-test printed `Vulkan destruction self-test passed`. Independent
subagent and Claude reviews found no remaining correctness issues after the
allocation guards and documentation fixes. Automated GPU readback assertions for
interleaved pipelines, distinct per-frame cameras, and retirement before fence
completion remain optional residual coverage. A non-identity `Mat4` test
verifies all 16 model push-constant values and their byte order. The DXC probe
confirmed that an ordinary colour texture can emit image depth value 2, while
matrix probes showed that source-level HLSL majorness modifiers do not reliably
describe the final SPIR-V layout. Depth value 2 therefore remains accepted for
known colour views, but reserved values are rejected. No end-to-end DXC fixture
or non-identity DXC matrix upload is claimed. Linux/NVIDIA validation for this
checkpoint is complete. macOS has not been rerun.

#### Shader-program/material follow-up

Tasks and status:

- [x] Record the public API, pipeline ownership, and destruction design before
      implementation.
- [x] Add `ShaderProgramId` and `ShaderInterface`, and remove renderer-wide
      shaders from `RendererConfig`.
- [x] Add `Renderer::create_shader_program` and move shader-module,
      descriptor-layout, pipeline-layout, and pipeline ownership into
      `GpuProgram`.
- [x] Make `MaterialDesc` reference a program and record each draw with its
      program's pipeline while preserving object order.
- [x] Add program destruction with active-material checks and dependent-first
      deferred retirement.
- [x] Migrate the engine-test and self-test, covering a shared program and two programs
      in one frame.
- [x] Complete independent review and Linux runtime validation.

Design decisions:

- The initial public API is
  `create_shader_program(shaders, ShaderInterface::TexturedMaterial)`, returning
  a `ShaderProgramId`. `MaterialDesc` contains that ID alongside its texture and
  sampler. `RendererConfig` retains frame configuration and the application's
  explicitly declared device capabilities.
- `ShaderInterface::TexturedMaterial` explicitly selects the existing canonical
  vertex, descriptor, UBO, and sampled-image layout. This establishes the
  per-program interface boundary without prematurely building a general shader
  framework. Additional interfaces will also require corresponding mesh and
  uniform abstractions.
- Each program ID owns one `GpuProgram`. Materials sharing an ID share its
  shader modules, layouts, and pipeline under the current fixed vertex and
  render state. Separately created identical programs remain distinct;
  hash-based deduplication is deferred.
- Draw commands carry their program's pipeline and pipeline layout. The backend
  binds a pipeline only when it changes between consecutive draws, preserving
  scene order rather than grouping draws by program. A global pipeline sort was
  considered and rejected because cross-pipeline order can affect blended output
  and depth writes; explicitly order-independent queues can be introduced later
  if profiling justifies them.
- Active materials block program destruction. Objects, materials, and programs
  retire in dependent-first order, so a program retired after its last material
  remains alive until every submitted frame that can reference it has cleared.
- The self-test creates a temporary second program from the existing shaders.
  Its temporary object therefore exercises two program pipelines in one
  submitted frame, followed by back-to-back object, material, and program
  destruction while that frame may still be in flight. A bounded helper retries
  `Recreated`, rejects `Suspended`, and requires `Presented` before retirement
  and for every post-retirement frame counted toward reclamation, so an
  arbitrary `Ok(FrameStatus)` cannot produce a false success.
- As before, pipelines assume surface and depth formats remain compatible across
  swapchain recreation. Recreating format-dependent programs is separate future
  work.

Shader-program/material validation is complete on Linux: 83 tests (81 library
and 2 binary), formatting, locked all-target checks, strict Clippy, rustdoc with
warnings denied, public-boundary and dependency-pin audits, and diff checks
passed. Independent review identified that discarded `FrameStatus` values could
let the self-test claim submission without a presented frame. The bounded
`Presented` helper fixed that gap, and re-review found no important remaining
issues. Final normal and `--self-test` runs on NVIDIA and lavapipe rendered both
persistent objects, resized, and exited 0 without Vulkan validation or VMA
diagnostics. The self-test covers invalid program creation, a shared persistent
program, one P0→P0→P1 pipeline transition, active and stale program IDs,
back-to-back retirement, and presented-frame reclamation. P0→P1→P0 interleaving,
program-slot reuse while retirement is pending, and a genuinely empty scene
remain optional additional coverage, not claimed runtime cases. macOS has not
been rerun.

### Phase 4 — Introduce scene and frame abstractions (complete)

Tasks:

- Separate CPU scene data—nodes, transforms, cameras, meshes, and materials—from
  GPU representations.
- Make frame acquisition, recording, submission, presentation, suspension, and
  recreation explicit.
- Define render-pass boundaries where they improve the API.
- Add a render graph only when multiple passes justify one.

Exit criteria:

- Scene updates do not require access to Vulkan objects.
- Frame and resize outcomes are explicit and typed.
- Rendering multiple scene objects does not duplicate backend logic in the
  binary.

**Status: complete against the stated exit criteria.** Scene updates use
CPU-only types, frame and resize outcomes are explicit and typed, and the engine-test
contains no Vulkan backend logic. The camera remains external to `Scene`; the
renderer retains ownership of GPU meshes, materials, and their lifetimes; and
node mesh/material assignments remain fixed, with remove and re-add as the
replacement path. These are accepted design decisions, not pending redesigns.

### Phase 5 — Add the optional runtime and production polish

**Status: deferred; superseded by the
[rendering-engine-first roadmap](rendering-engine-roadmap.md).**

Tasks:

- Offer an optional engine-owned `winit` runtime built on the same `Renderer`
  API.
- Add input, timing, logging, and configuration helpers as needed.
- Add Linux and macOS continuous integration.
- Add crate documentation, doc tests, additional examples, and semver rules for
  the public API.

Exit criteria:

- Users can choose between managing the event loop themselves and using the
  engine runtime.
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

## Later work

The following pending items are moved out of Phase 4 and deferred; they are not
blockers for its completion:

- Add GPU readback for pixel-level assertions. This remains deferred because it
  requires swapchain transfer usage, image-to-buffer copies, mapped reads,
  layout transitions, and public renderer API infrastructure.
- Broaden automated runtime coverage and add full Vulkan call-sequence and
  driver-failure injection.
- Add physical drop/reclamation assertions; the current self-test remains a
  submission/destruction smoke test, not a physical-reclamation proof.
- Clean up or document the internal changed-mesh/material replacement branch
  under the fixed-assignment contract; no public mutable-assignment API is
  planned.
- Profile and, if justified, optimize the known quadratic `SceneSync`
  construction cost.
- Define additional pass boundaries or a render graph only when multiple passes
  justify them.
- Revisit scene-owned cameras or CPU mesh/material ownership only if a concrete
  requirement emerges; the current external-camera and renderer-owned-resource
  model is accepted.
- Propagate device loss during the final `Renderer::drop` wait to the engine-test's
  exit status if required; it is currently cleanup-safe but not propagated.

Normal-engine-test redraw, resize, minimization/restoration, and manual close
validation is reported complete. Broader automated and cross-platform coverage
remains later work.

## Final checkpoint and roadmap status

The initial engine roadmap is closed. Optional Phase 5 ideas were not
implemented and are superseded by the
[rendering-engine-first roadmap](rendering-engine-roadmap.md). New engine work
is pulled by
demo milestones and reviewed as independent patches. The completed
Phase 4 vertical slice adds a flat CPU `Scene`/`NodeId`, ordered scene-to-GPU
synchronization, explicit private frame phases, and a named forward pass. The
engine-test updates CPU scene nodes, while the self-test covers direct-object and
CPU-node removal, real stale-ID error/retry paths, immediate resource recreation
with distinct IDs, and bounded normal scene updates. Focused fake-backend tests
cover synchronization failure/retry, scene switching, empty scenes, invalid
nodes, slot reuse, and transform updates; frame-policy tests cover presentation
and poisoning transitions.

The expanded `--self-test`, including stale-ID retry, immediate resource
recreation with distinct IDs, and normal scene updates, passed and exited 0
immediately after its bounded presented-frame checks on an Apple M4 Pro with
macOS 27.3.1, Vulkan 1.4.370/KosmicKrisp, and the Khronos validation layer,
printing `Vulkan self-test application shutdown complete`; captured output
contained no Vulkan validation or VMA diagnostics. Incomplete self-test exits
that return from `run_app` produce an error instead of printing success;
automation should require both exit code 0 and the shutdown message, with an
external timeout for zero-size startup or a hung driver. This remains a
submission/destruction smoke test, not readback or physical-reclamation proof.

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
- Exercise staged uploads with single-level and mipmapped textures when upload
  code changes.
- Retest on Apple silicon with macOS 26+, a current Vulkan SDK, and KosmicKrisp.
- Check Vulkan validation and VMA leak reports during normal and failure-path
  shutdown.
