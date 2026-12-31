# Game-driven FPS roadmap

**Status: superseded.** See the
[rendering-engine-first roadmap](rendering-engine-roadmap.md).

This document is retained as a historical game-logic draft. Game logic and
collisions are postponed. The initial engine refactor remains documented in the
[rendering engine plan](rendering-engine-plan.md).

## 1. Product target

### Gameplay

- Responsive mouse-look and WASD movement, jumping, gravity, and collision
  sliding.
- Compact levels with verticality, secrets, and interconnected spaces rather
  than large open worlds.
- A small weapon set mixing hitscan and projectile weapons.
- A few enemies with distinct, readable behavior rather than a large roster.
- Health, armor, ammunition, weapons, keys, and other pickups.
- Doors, switches, or keys that gate progression through a level.
- HUD, menus, pause, sound, and explicit win/lose/restart flows.

The target is an original-Quake-inspired game with modern, responsive controls,
not a strict clone and not an arena-shooter ruleset copied from a later game.
Original assets will be created or properly licensed; no copyrighted Quake
content is required.

### Definition of a complete first game

A player can start the game, navigate a finished level, fight encounters, obtain
a key or activate a switch, reach an exit, and win or die and restart without
developer shortcuts. The critical path contains no placeholder art, missing
audio, debug teleports, or incomplete game states. Additional levels are
desirable only after this loop is stable.

### Initial non-goals

- Networking, cooperative play, mods, user-generated content, or a level editor.
- A large content pipeline, procedural levels, or AAA-scale art production.
- An ECS, general render graph, bindless framework, or multiple graphics
  backends without a concrete requirement.
- An engine-owned application runtime until the game and engine-test demonstrate
  duplicated runtime code that justifies one.

## 2. Workspace and responsibility boundaries

The intended workspace grows from two crates to three:

- `crates/engine`: reusable engine library with rendering, GPU resources, scene
  representation, and reusable runtime services promoted by actual use. Its
  Vulkan backend remains private.
- `crates/engine-test`: small Viking-room demonstration of the public engine API.
  Preserve it as a compact example and regression smoke test.
- `crates/game`: working name for the new FPS binary. It owns game rules,
  levels, input policy, player controller, weapons, AI, game states, and game
  content. Rename it when the game has a title.

### Boundaries

- `game` and `engine-test` depend on `engine` through its public API. Neither imports
  `ash`, `ash-window`, `vk-mem`, SPIR-V reflection internals, or other backend
  implementation details.
- Game-specific rules, enemy behavior, weapon behavior, level format, and
  progression stay in `game` initially.
- Input, timing, collision math, asset loading, UI, and audio may begin as
  game-side code or direct dependencies. Promote only stable, reusable portions
  into `engine` when a second consumer or a clear engine boundary justifies it.
- Rendering capabilities move into `engine` when the game needs them, but
  shaders, meshes, level content, and gameplay policy remain game-owned.
- Use explicit `Game`, `Player`, `Enemy`, and `Weapon` state and small systems
  initially. Do not adopt an ECS merely to organize the first milestones.
- Add render-pass boundaries for concrete needs such as the world, viewmodel,
  particles, or HUD. Add a general render graph only if those passes develop
  dependencies that a simple ordered sequence cannot express clearly.

### Runtime model

- Game logic uses a fixed timestep with a bounded accumulator; rendering remains
  variable-rate.
- Define whether transforms are interpolated for rendering and test behavior
  after pauses, breakpoints, and focus loss.
- Mouse-look uses relative motion with pointer capture. Focus loss releases
  capture and pauses or clears input so the player does not keep moving or
  firing.
- Resize, minimization, suspension, recreation, and shutdown are explicit
  runtime states, not incidental event-loop behavior.

### Engine change policy

Engine edits are small, independent, reviewable patches with a named game
driver, public API documentation where applicable, regression tests, and runtime
validation. Do not bundle engine redesigns into content or gameplay patches.
Game-side experiments may prototype a need before an engine API is promoted.

## 3. Milestone 0 — Runtime correctness hardening

**Purpose:** remove known liveness and state-reporting hazards before the game
builds on the event loop and frame API. This is a narrow correctness milestone,
not a general engine rewrite.

Recent independent reviews identified issues that the existing smoke tests did
not exercise. They remain open until fixed and verified.

### Required work

- Make retryable swapchain recreation actually retry with bounded backoff or an
  explicit retry event. Suspended redraws must not spin forever while doing no
  useful work.
- Bound the self-test lifecycle, including zero-sized startup and stuck fence,
  acquisition, presentation, or shutdown waits. A timeout must produce failure,
  never a success message.
- Define native window destruction and formal suspension behavior. Supported
  targets must never render into an invalidated native surface or remain
  permanently suspended after resume.
- Define frame outcomes so successful presentation and subsequent recreation are
  represented independently. A successful suboptimal present must not be
  reported as though no frame was presented.
- Latch fatal renderer state so later calls cannot disguise device or surface
  loss as ordinary `Ok(Suspended)` results.
- Apply the renderer-usability contract consistently to transform updates and
  other public operations.
- Either support surface-format changes by querying the new format and
  rebuilding dependent state, or reject them explicitly without an endless retry
  loop.
- Make final device loss visible in the engine-test/game exit status instead of
  printing unconditional shutdown success.

### Exit criteria

- Fault-injection tests cover retryable recreation, fatal recreation, zero-sized
  startup, destroyed/suspended windows, and suboptimal presentation.
- A retry eventually succeeds or reaches a documented terminal error; no path
  busy-spins indefinitely.
- The self-test cannot hang indefinitely or report success after a timeout,
  incomplete test, or final device loss.
- Normal engine-test rendering, resize, suspension/restoration where supported, and
  close remain validation-clean on NVIDIA.

## 4. Milestone 1 — Greybox movement vertical slice

### Game deliverable

- Add the `game` crate and a single small greybox level containing rooms, a
  corridor, steps, and a jump gap.
- Implement pointer capture, mouse-look, WASD, jump, gravity, and a resettable
  player spawn.
- Implement swept collision and sliding against simple brushes or boxes. Keep
  the first collision representation simple and testable.
- Add pause and focus-loss behavior, a fixed-timestep loop, and an on-screen
  debug position readout if useful.

### Likely engine drivers

- Public camera and transform capabilities sufficient for a first-person
  controller.
- Efficient transform updates and scene synchronization for moving objects.
- Reusable input/timing or collision math only where the game-side prototype
  establishes a stable boundary.

### Exit criteria

- A player can traverse the greybox level, jump the designed gap, slide along
  walls, and reset.
- Collision tests cover resting contact, slopes or steps if supported,
  high-speed movement, and zero-sized deltas; the player cannot tunnel through
  level geometry at the defined timestep.
- A long frame or focus loss cannot produce an unbounded simulation jump.
- The game and original engine-test both build and run without backend imports or
  Vulkan validation errors.

## 5. Milestone 2 — Combat vertical slice

### Game deliverable

- Add a crosshair, a weapon viewmodel, and one hitscan weapon with ammunition
  and a fire cooldown.
- Add one enemy with explicit idle/alert/attack/damage/death states and a simple
  navigation method appropriate to the greybox level.
- Add player health, enemy damage, player damage, death, and restart.
- Add ammunition and health pickups and basic hit/death feedback.

### Likely engine drivers

- Ray/hit-query support may remain game-side initially.
- Viewmodel field of view and depth behavior, plus a crosshair/HUD path.
- Additional shader or mesh interfaces only if the existing canonical textured
  pipeline cannot express the required content.
- A separate viewmodel or UI pass only when clipping, depth, or composition
  requires it.

### Exit criteria

- The player can kill the enemy, be killed by it, collect pickups, and restart
  into a clean state.
- Weapon cooldown, ammunition, damage, and death transitions have deterministic
  unit tests.
- Destroying enemies, weapons, or level objects cannot invalidate submitted
  frames.
- A complete combat encounter is playable with keyboard and mouse, not only
  through unit tests.

## 6. Milestone 3 — Complete game loop

### Game deliverable

- Add a projectile weapon and a second enemy with behavior distinct from the
  first.
- Add doors plus a key or switch objective, an exit trigger, and explicit
  playing/paused/won/lost states.
- Add HUD, main/pause menus, restart, and basic settings for sensitivity, FOV,
  and volume.
- Assemble one compact level that can be completed from spawn to exit.

### Likely engine drivers

- Revision-based scene dirty tracking and, if needed, hierarchical transforms.
- CPU asset descriptions and a deterministic level/resource loading path.
- Multiple materials or pipelines, projectile rendering, UI composition, and
  audio playback.
- Resource ownership changes only where the current renderer-owned ID model
  prevents a real game use case.

### Exit criteria

- A full start-to-win playthrough and a death-to-restart playthrough both work
  without debug shortcuts.
- Game-state transitions are explicit and tested, including pause during combat
  and focus loss.
- Levels and resources load deterministically, and missing or invalid assets
  produce typed, actionable errors.
- No critical-path placeholder UI or audio remains in the completed greybox game
  loop.

## 7. Milestone 4 — Content and presentation

### Game deliverable

- Replace critical-path greybox content with finished geometry, textures, models
  or sprites, animation, and sound.
- Add lighting, sky, particles, muzzle flashes, impact effects, and transparent
  effects where they improve readability.
- Complete the small weapon and enemy sets, secrets, vertical spaces, and the
  level's visual identity.
- Add music and ambient sound if they improve the game rather than merely
  checking a feature box.

### Likely engine drivers

- Lightmaps or another concrete lighting path, animated meshes or billboard
  sprites, transparency ordering, and particle rendering.
- A real asset pipeline with validation and reproducible imports.
- Additional render passes only for demonstrated needs; consider a render graph
  only if pass dependencies become difficult to manage.

### Exit criteria

- The complete level has no critical-path placeholder content.
- Transparent and animated content renders in a deterministic, visually correct
  order.
- Asset imports are reproducible from documented source files and fail cleanly
  on invalid input.
- Baseline performance and memory measurements are recorded, and any regression
  from the greybox version is explained or fixed.

## 8. Milestone 5 — Production polish and release candidate

- Complete controls, audio/video settings, pause/resume, restart, and optional
  save/checkpoint behavior.
- Add accessibility and usability settings that the playtests show are
  necessary.
- Profile frame time, memory growth, loading time, and long play sessions; fix
  leaks or unbounded queues.
- Add Linux and macOS continuous integration where the required Vulkan
  environments can be provided honestly.
- Finish engine crate documentation, examples, public API/semver rules, and the
  decision about an optional engine-owned runtime.
- Perform a full release-candidate playthrough on NVIDIA and on
  macOS/KosmicKrisp when that environment is available.

### Release exit criteria

- The complete game loop and all critical content work from a clean documented
  build.
- Long-session testing shows no unbounded resource growth and no Vulkan/VMA
  diagnostics.
- Runtime tests have enforced timeouts and truthful exit statuses.
- The original engine-test still runs, and both executables respect the private-backend
  boundary.
- Known unsupported platforms or surface configurations are documented rather
  than left as ambiguous retry loops.

## 9. Scene and storage follow-ups

These items are scheduled by the milestone that needs them rather than treated
as a separate engine redesign:

- Replace float-equality transform dirty checking with explicit CPU revisions or
  bit-accurate comparisons. Add signed-zero and repeated-NaN regressions;
  revision-based dirty tracking is the preferred direction.
- Add a scene-wide unchanged fast path, per-node transform revisions, and a
  separate draw-order revision. Preserve partial-failure retry behavior and keep
  resource reclamation independent of dirty early-outs.
- Measure no-op, transform-only, post-churn empty-scene, and initial
  construction costs before optimizing further. The current cost is broader than
  initial construction alone.
- Add destroy and transform failure-injection tests to the scene synchronization
  driver.
- Handle owner/generation exhaustion without corrupting free-list state during
  unwind. This is low-probability hardening and should not delay the playable
  vertical slice unless storage code is already being changed.
- Add GPU readback and physical-reclamation assertions when the game needs
  visual verification or when retirement code changes; a presented frame alone
  is not proof of correct draws or destruction.

## 10. Validation at every milestone

- Run formatting, locked all-target checks, strict Clippy, all tests, rustdoc
  with warnings denied, and diff checks.
- Keep `game` and `engine-test` free of direct backend dependencies and imports.
- Run actual playtests for every playable milestone; unit tests and a
  presented-frame status are not substitutes for input, visual, or game-state
  verification.
- Capture screenshots after rendering changes and verify actual resize,
  pause/focus, restoration where supported, and clean close behavior.
- Use NVIDIA for routine Linux runtime validation under the current project
  constraint. Use macOS/KosmicKrisp when available; do not claim coverage on an
  unavailable driver or platform.
- Give automated runtime tests external and, where practical, in-process
  timeouts. Require truthful success markers and exit codes.
- Add fault injection whenever frame recreation, native surface lifetime,
  resource retirement, or asset failure behavior changes.

## 11. First implementation slice

Start with **one Milestone 0 patch for retryable recreation livelock**,
including a regression test and a bounded retry policy. Keep the other hardening
items as separate reviewable patches. Once the runtime retry behavior is agreed,
write the Milestone 1 game design covering controls, fixed timestep, greybox
dimensions, collision primitives, and the exact public engine gaps before
creating the `game` crate.
