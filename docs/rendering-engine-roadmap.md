# Rendering-engine-first roadmap

**Status: R0, R1, and R2 complete; R3 is next**

Build a static map importer and a noclip free-camera demo before adding game
logic or collisions. The demo should become explorable quickly and drive
rendering-engine development through concrete asset and rendering needs.

This direction supersedes the older game-logic draft. The initial engine
refactor and its validation history remain in the
[rendering engine plan](rendering-engine-plan.md).

## 1. Target and non-goals

### Initial demo

- Load a small static map and explore it with a free camera.
- Render textured geometry with basic flat or directional lighting.
- Support WASD, mouse-look, vertical movement, and a speed modifier.
- Handle focus loss, resize, recreation, and clean shutdown.
- Load one properly licensed IQM prop after the static map path is stable.

### Deferred

- Game logic, collisions, AI, weapons, and game states.
- Full skeletal animation and a general animation framework.
- Level editing, ECS, a general render graph, and multiple backends.
- An engine-owned application runtime.
- A shared abstraction over every possible map and model format.

## 2. Fixed decisions

### Camera before importer

Add the free camera to the existing Viking-room scene first. This provides an
explorable demo immediately and a tool for debugging imported assets. Extract
the final map demo into `crates/demo` when import work starts; preserve
`engine-test` as the small engine smoke test.

### World convention

Use a right-handed, Z-up world measured in metres. This matches the current
engine-test and reduces friction with likely Quake assets. Convert glTF's Y-up data on
import and lock the conversion down with an asymmetric test map.

Keep back-face culling disabled until winding is validated numerically,
including mirrored nodes. Do not infer winding correctness from a visible image
alone.

### Ownership

- `engine` owns plain CPU asset descriptions, GPU upload, materials, scene
  rendering, and reusable rendering services.
- `demo` owns the event loop, free camera, map composition, and the first
  format importers.
- Parser dependencies do not become renderer dependencies. Promote stable
  import utilities into `engine` only when a second consumer justifies it.
- Noclip viewing does not require retained CPU geometry. Retain it for reload,
  debugging, or a later collision consumer, not speculatively.

### Simplicity

Prefer direct state, ownership, and control flow. Do not add abstractions or
recovery machinery for hypothetical cases; accept complexity only when the
feature itself requires it.

### Formats and assets

- Use a restricted glTF 2.0 subset for the first static map.
- Use IQM for props, characters, and viewmodels, not as the default map format.
- Treat Quake MAP and BSP as separate optional importers, not interchangeable
  formats. MAP contains brush planes; BSP contains compiled geometry and
  lightmaps.
- Record source, author, license, and modifications for every external asset in
  an asset manifest. Format and tool licenses do not license the content.

## 3. Milestones

### R0 — Minimal rendering correctness

**Result: complete**

- The shared depth image has a full early/late depth barrier before every
  depth-using render pass, including its clear.
- Debug-utils errors are copied into an owned log. The engine-test checks the log
  during operation and after teardown; warnings remain nonfatal.
- Running, suspended, retry-pending, and failed recreation states are
  distinct. Retry reuses the normal resize path with bounded engine-test backoff:
  50 ms initially, doubling to one second, with at most eight attempts.
- Suspended rendering stops redraw requests. Zero window or surface extents
  return before the recreation idle wait; a nonzero resize retries.

**Verification:** 149 tests, formatting, strict Clippy, rustdoc, and diff
checks pass. NVIDIA self-test and normal resize/close runs pass with
synchronization validation enabled and no captured Vulkan errors. The normal
run resized from 839x1372 to 739x1372. Focused reviews found no blockers.

**Limits:** the depth hazard was established by inspection, not reproduced.
Frame-state transitions and backoff are unit-tested; real renderer fault
injection and engine-test event-loop retry automation were not performed. Lavapipe
was not run. Fence, acquisition, recreation, upload, and shutdown waits can
still block, so automation retains an external timeout. Finite-wait policy and
native surface reconstruction remain deferred rather than adding speculative
runtime machinery.

### R1 — Free camera on the existing scene

**Result: complete**

- WASD moves, Q/E moves down/up, and Shift increases speed. Click captures
  the mouse for relative mouse-look; Escape releases it, then exits on a
  second press.
- Pointer capture tries locked mode first and falls back to confined mode.
- Pitch and frame time are clamped. Focus loss and cursor release clear all
  pressed keys and pending look input.
- The camera uses near and far planes of 0.1 and 1000.0. Controller tests
  cover movement math, pitch limits, and large frame deltas.

**Verification:** 158 tests, formatting, locked all-target checks, strict
Clippy, rustdoc, and diff checks pass. Native Wayland input tests on NVIDIA
verified movement, mouse-look, capture release, focus-loss clearing, resize,
and clean Escape shutdown. The original self-test passes with synchronization
validation and no captured Vulkan errors.

**Limits:** the confined-cursor fallback and macOS/KosmicKrisp were not
runtime-tested. Lavapipe was not run.

### R2 — Restricted static glTF import

**Result: complete**

- Extract the final demo application into `crates/demo`.
- Define plain CPU mesh, material, texture, and flattened-instance descriptions.
- Import triangle lists, positions, texture coordinates, indices, node
  transforms,
  and base-color materials. Flatten the node hierarchy into the current flat
  scene model.
- Generate indices when absent. Reject non-finite positions, invalid index
  counts, unsupported required extensions, and unsupported sampler modes with
  typed errors.
- Start with one object per glTF primitive because draws currently lack
  first-index and vertex offsets.
- Add a small public material change for base-color factors and a white
  fallback texture rather than overloading vertex colors.
- Force alpha to 1 for glTF `OPAQUE` materials. Reject `MASK` and `BLEND`
  initially instead of rendering them incorrectly.
- Use unlit texturing or derivative-based flat shading until the normal-bearing
  interface arrives.

**Exit criteria:** the demo loads and explores a small asymmetric glTF map
that exposes axis, scale, winding, and UV mistakes. Invalid inputs produce
actionable errors, and `engine-test` remains independent of parser dependencies.

At this milestone, only textures referenced by `baseColorTexture` were imported.
The subset accepted 8-bit luma, RGB, and RGBA images, plus nearest/linear
non-mipmapped sampling with matching repeat or clamp-to-edge wrap modes.
COLOR_0, skinning, morph targets, MASK/BLEND, and required extensions were
rejected explicitly. Asset
provenance is recorded in
[`crates/demo/assets/ASSETS.md`](../crates/demo/assets/ASSETS.md).

At this stage, the demo defaulted to `reactor_painted_lit.glb`, an original industrial
space station generated by
[`tools/reactor-map`](../tools/reactor-map/README.md) with baked lighting. That map has since been removed. It replaced a small control room built from Kenney's CC0 Space
Station Kit, which the verification below refers to as the station GLB. The
asymmetric map now lives in the importer tests.

**Verification:** 174 tests, formatting, locked all-target checks, strict
Clippy, rustdoc, Markdown links, and diff checks pass. The NVIDIA engine-test
destruction self-test passes with synchronization validation. Native Wayland
interaction tests covered movement, mouse-look, capture release, focus-loss
clearing, resize, and clean shutdown. The station GLB also passed portrait and
landscape render/resize/close runs on NVIDIA with synchronization validation;
its screenshots were visually inspected. Invalid paths exit 1 with actionable
errors.

**Limits:** back-face culling remains disabled and mirrored-node winding is not
yet validated. Optional extensions are ignored, including texture transforms
when they are not required. The confined-cursor fallback and
macOS/KosmicKrisp were not runtime-tested. Lavapipe was not run.

### R3 — Rendering essentials and import performance

- Add GPU-generated mipmaps using staged uploads, with sampler filter/LOD
  control and atlas-aware limits.
- Verify sRGB texture and swapchain handling, including format fallback.
- Reject unsupported address modes explicitly; add variants only when needed.
- Measure mesh-upload and scene-construction costs on a real map. Batch upload
  work and remove quadratic synchronization costs when measurements justify it.
- Add first-index or vertex offsets only if one-object-per-primitive becomes a
  demonstrated problem.

**Exit criteria:** tiled textures do not shimmer, a real map loads within a
recorded baseline, and no avoidable queue-idle stall or quadratic build
dominates
loading.

### R4 — Lighting and material variants

- Add a normal-bearing public vertex layout and matching `ShaderInterface`.
- Implement a simple directional plus ambient lighting model and inspect it on
  the test map.
- Choose the final baked-lighting approach before producing content. Lightmaps
  need a project convention and a second UV set; core glTF does not supply a
  standard lightmap path.
- Add opaque, mask, and blended pipeline variants only as content requires them,
  with explicit depth-write and draw-order rules.

**Exit criteria:** the map has deterministic, visually inspected lighting and
material behavior without invalid pipeline state or undefined blend ordering.

### R5 — IQM static-model spike

- Import one properly licensed static IQM prop and place it in the map.
- Validate the header, version, offsets, counts, positions, indices, and
  material
  references. Treat malformed input as a typed import error.
- Test exporter-dependent axes, winding, scale, and UV origin with a known
  asset.
- Resolve IQM material names through an explicit project material manifest.
- Omit tangents initially because the renderer cannot consume them yet.
- Record limitations involving nodes, transforms, shared vertex arrays, bounds,
  and second UV sets before considering any broader IQM use.

**Exit criteria:** a static IQM prop renders correctly inside the map, its
provenance is recorded, and a short decision record states whether IQM remains
the model format. Skeletal animation is a separate later milestone.

### R6 — Scale and scene rendering

Profile before optimizing. Add only the capabilities justified by the map:

- Mesh batching or instancing.
- Visibility and frustum culling after winding and bounds are reliable.
- Scene hierarchy and revision-based dirty tracking.
- Resource streaming and reload support.
- Additional passes only for concrete composition needs.

**Exit criteria:** recorded frame-time, loading-time, and memory baselines are
met during a long demo session without unbounded resource growth.

### R7 — Optional Quake map compatibility

Choose one format if existing Quake maps become a requirement:

- MAP requires brush geometry construction and external texture resolution.
- BSP provides compiled geometry and lightmaps but requires a different import
  path.

Do not force both through a premature shared abstraction. IQM props can remain
a separate model-import path.

### R8 — Viewer production polish

- Complete the asset provenance manifest and runtime-relative asset packaging.
- Document clean-build and dependency instructions for consumers.
- Add demo settings such as FOV, movement speed, and inverted look where
  useful.
- Add screenshot or GPU-readback checks for import and lighting regressions.
- Add Linux and macOS continuous integration where honest Vulkan environments
  are available.

**Exit criteria:** a clean documented build loads and explores the map on
NVIDIA and on macOS/KosmicKrisp when available, with truthful test statuses and
no Vulkan/VMA diagnostics.

## 4. Engine change policy

Engine edits remain small, independent, reviewable patches with a named demo
driver, regression tests, public API documentation where applicable, and
runtime validation. Game-independent importer experiments may remain in
`demo` until their boundary stabilizes.

Do not bundle renderer redesigns into asset-content patches. Do not introduce
an ECS, render graph, runtime, or universal asset abstraction without a concrete
requirement.

## 5. Validation at every milestone

- Run formatting, locked all-target checks, strict Clippy, all tests, rustdoc
  with warnings denied, and diff checks.
- Keep Markdown lines at or below 80 columns and validate documentation links.
- Keep `demo` and `engine-test` free of direct Vulkan backend imports.
- Exercise the actual camera and imported map; unit tests and exit code 0 are
  not substitutes for visual and input verification.
- Capture screenshots after rendering changes and test resize, focus loss,
  recreation, and clean close.
- Use NVIDIA for routine Linux validation under the current constraint and
  macOS/KosmicKrisp when available. Do not claim unavailable coverage.
- Give automated runtime tests enforced timeouts and require truthful success
  markers and exit statuses.

## 6. First implementation patches

1. **Free camera on the existing Viking room — complete.** R1 added the
   controller, input/focus behavior, and runtime validation described above.
2. **Restricted glTF import into the demo — complete.** R2 added the
   asymmetric map, typed import failures, and axis/scale/winding/UV checks.
3. **Rendering essentials and import performance.** Add mipmaps and measure
   upload and scene construction before optimizing them.

Follow with the normal-bearing lighting interface in R4. Keep each patch
independent and reviewable.

## 7. Initial demo definition of done

A user can start `demo`, load a properly licensed static glTF map, and explore
it with the free camera. Geometry, materials, and coordinate conversion are
visually and numerically verified. The original `engine-test` still runs, external
assets have recorded provenance, and runtime validation produces no unhandled
errors or diagnostics.
