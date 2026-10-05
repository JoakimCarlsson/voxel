# Architecture

The scene is organized as a hierarchy of stable `EntityHandle` values. An
entity owns its name, local transform, parent, and ordered children. Spatial
components attach to entities and cache the resolved global transform needed by
their subsystem. An entity holds at most one component of each concrete type,
and the scene keeps both directions of that ownership in generation-stamped
tables, so neither a reused entity slot nor a reused component slot can resolve
to a previous occupant's owner. The rules and the typed lookups are in
[docs/api/scene/entity.md](api/scene/entity.md). Physics writes a simulated
body's global pose back through its entity so parented bodies retain a
meaningful local pose. Game-specific
behavior and composition remain in the application; the engine does not define
scripts,
characters, weapons, or vehicles.

## Scope today

What the engine does:

- Initializes SDL video and creates a resizable, high-density Vulkan window.
- Initializes Vulkan 1.3, selects a presentation-capable device and creates VMA.
- Maintains a swapchain with a `D32Sfloat` depth attachment.
- Owns a `Scene` the game fills through `App::start` and drives through
  `App::update`: cameras, voxel grids, voxel bodies, directional, point and
  spot lights and rigid and static bodies behind generational handles, plus
  one `Environment` and one `PhysicsWorld`.
- Steps rigid-body physics at a fixed 60 Hz from a frame-time accumulator,
  before `App::update`, and copies body transforms to attached voxel grids.
  The physics layer is described in [Physics](physics.md).
- Renders through the passes described in [Rendering](rendering.md).
- Hosts a Dear ImGui context whose draw data is recorded after the composite,
  for the editor to draw into. The engine draws no Dear ImGui of its own, so a
  game shows no debug interface.
- Replaces the global `operator new` and `operator delete` with counting
  wrappers over `malloc`, except under AddressSanitizer, so a profile can show
  allocations per frame.
- Records nested CPU zones, GPU timestamp zones, zones from other threads and
  per-frame counters into a `.vprof` capture when run with `--profile`, and emits the same zones to
  Tracy in profiler builds. The recorder lives in `core/` and stays usable
  without a window or graphics device; the GPU half, `GpuProfilerVulkan`, is
  owned by `RendererVulkan` and reaches the passes through
  `OffscreenContext::gpu_profiler` and `RecordContext::gpu_profiler`, so each
  pass emits its own GPU zone. See [Profiling](profiling.md).
- Survives resize, minimize, restore and focus transitions, and tears every
  resource down in order without leaks or validation errors.

## Repository structure

```text
engine/
  include/voxel/          Public engine headers available to games
  assets/                 Vox model decoding over the Rust parser, the authored record model, the JSON scene, prefab, interface, animation, particle and audio files, the game schema and the project file read and written by the Rust document crate, asset metadata, the asset library
  core/                   Engine startup, frame loop, frame statistics, math, projection, slot map
  scene/                  Camera, lights, Scene, the EntityWorld facade over the Rust scene crate, realization, the behaviour runtime, the AnimationWorld facade over the Rust animation crate, and the per-frame RenderFrame snapshot
  voxel/                  VoxelGrid storage
  physics/                The PhysicsWorld, RigidBody and StaticBody facade over the Rust physics crate: C++ mirrors of the bodies, the C ABI bridge, and the impact samples destruction reads
  audio/                  The AudioWorld facade over the Rust audio crate: authored sources, listeners, zones and buses, the clip class, the device and decoder hooks
  vfx/                    Particle emitters, their headless simulation and ParticleWorld
  renderer/               RenderFrame types, GPU layouts, render targets, passes
  shaders/                HLSL sources and includes compiled to SPIR-V by dxc
  platform/sdl/           Window creation and native event handling through SDL3
  platform/win32/         Native directory watching and process memory
  platform/linux/         Process memory
  platform/null/          Directory watching and process memory where a platform has no backend
  drivers/vulkan/         Vulkan device, swapchain, depth attachment, sync, VMA
  drivers/audio/          The miniaudio device and decoder, and the silent driver that replaces it
  ui/                     The game-facing control tree: layout, theme, widgets, input routing
  ui/draw_list.cpp        The backend-agnostic draw data the control tree emits
  ui/font/                stb_truetype glyph rasterisation and the packed atlas
  ui/imgui/               Dear ImGui context and its SDL3 and Vulkan backends, for the editor
  templates/              Project and behaviour file templates
  rust/                   Cargo workspace built by engine/CMakeLists.txt into one static library: voxel_math, voxel_vox (.vox parser), voxel_audio (the audio engine: decoding, mixer, spatialisation, zones, world), voxel_animation (clips, sampling, players, blending, events), voxel_document (JSON, identifiers, properties, entity records, the scene, prefab, UI, animation, particle, audio resource, game schema and project files, asset metadata, atomic file replacement and asset scans), voxel_scene (the entity hierarchy: handles, parents, groups, activity, the destroy queue and the transform cache), voxel_physics (rigid and static bodies, broadphase, contacts, the soft step solver, islands, sleeping, continuous collision and the spatial queries; it never owns a voxel grid), voxel_tasks (the spinning worker pool the physics step runs on), voxel_slot (generational handles) and voxel_native (the C ABI)
  tests/                  Headless engine tests (voxel_engine_tests, CTest)
  CMakeLists.txt          Standalone project for the voxel_engine library

authoring/
  src/document/           Document, command, history, selection, document editing
  src/preview/            Document to Scene, authoring camera
  src/json/               JSON reading and writing for the documents and the session protocol
  src/session/            The session protocol an attached editor serves
  CMakeLists.txt          Standalone project for the voxel_authoring library

editor/
  src/app/                Editor app, panel registry, actions, shortcuts, settings, theme
  src/viewport/           Viewport, ray picking, tool dispatch, transform gizmo
  src/panels/             Hierarchy, inspector, project, console, property rows, search
  src/subsystems/         One folder per engine subsystem being authored
  src/run/                Launching the game as a separate process
  tests/                  Headless editor tests (voxel_editor_tests, CTest)
  CMakeLists.txt          Standalone project for voxel_editor_lib and voxel_editor

cli/
  src/command/            Command table, parsing, dispatch, help
  src/output/             Human, json, ndjson and tsv writers, exit codes
  src/session/            Discovery of and attachment to a running editor
  src/ops/                One file per noun: project, scene, prefab, entity, component, asset, schema
  tests/                  Headless CLI tests (voxel_cli_tests, CTest)
  CMakeLists.txt          Standalone project for voxel_cli_lib and voxel
```

Keep the engine's project declaration, C++23 requirement, options, dependency
setup, warnings, sanitizers and static-analysis integration inside
`engine/CMakeLists.txt`. The root CMake project is only a workspace that
composes the five; each builds on its own.

`authoring/` is the headless document and command layer both front ends share.
It is not engine, because it is authoring tooling over the engine, and it is
not editor, because the CLI uses it without a window. Neither front end
re-implements an edit on an `EntityDocument`, and neither links the other.

## Dependency direction

```text
game   -> public engine API -> engine implementation -> platform/rendering drivers
editor -> authoring -> public engine API
cli    -> authoring -> public engine API
```

Dependencies never point the other way. Public headers belong under
`engine/include/voxel`; internal headers stay beside their subsystem. SDL,
Vulkan and miniaudio types must not appear in the public API unless a future
feature genuinely requires a native interop boundary.

## Layers

A higher layer may use a lower layer; a lower layer must not know about a
higher one.

```text
game
scene / gameplay-facing engine API
simulation              ui
physics                 rendering
assets                  renderer resources and passes
voxel / geometry        graphics driver
platform
core
```

- **core** owns generally useful primitives, diagnostics, time, identifiers and
  allocation policies. It must not know about gameplay or graphics APIs. Today
  that is the math and projection types, the generational `SlotMap` behind
  every handle, the frame loop and the profiling macros.
- **platform** owns windows, events, input devices, clocks and directory
  watching. SDL-specific and Win32-specific details stay private to its
  backends. It translates native events into the
  driver-neutral input state exposed to games. Named action bindings remain
  game-defined.
- **voxel** owns spatial representation and queries. It stays usable without a
  window or a graphics device, which is what lets the tests run headless.
- **assets** owns reading content from disk and the authored data model:
  `VoxModel` and the MagicaVoxel reader, the `EntityDocument` record model and
  its validation, the versioned JSON `.scene` and `.prefab` formats, the
  `.meta` sidecars and the `AssetIndex` that maps identities to paths, the
  component type registry, the `AssetLibrary` cache, and the `ProjectTree`
  that lists a project's files and reports changes to them. It depends on
  `core`, `voxel` and, for the directory watcher behind `ProjectTree`,
  `platform`. It stays headless, and it is the only part of the engine that
  opens files at runtime. It deliberately knows nothing
  about `Scene`: turning records into live objects is `scene`'s job, in
  `scene/scene_realization.cpp`, the same downward dependency as the renderer's
  on `voxel`. The engine creates the `AssetLibrary` for the project root, so no
  filesystem root reaches `Scene`.
- **physics** owns `RigidBody`, `StaticBody`, `BoxShape`, `PhysicsMaterial`
  and `PhysicsWorld`. It is the facade over the Rust crate
  `engine/rust/voxel_physics`, which holds the bodies, broadphase,
  narrowphase, contacts, solver and islands, reached through the token-addressed
  C ABI in `physics/physics_bridge.hpp` the way `audio` reaches its crate. The
  facade's bodies are C++ mirrors of the Rust state that setters write through
  and the world refreshes after every step, query and destroy, so a body
  reference stays valid until its body is destroyed; `PhysicsBodyAccess` and
  `PhysicsWorldInternal` in the bridge are the only friends, so the public
  headers expose nothing internal. It depends on `core` and, for
  `VoxelGridHandle` only, on `voxel`; the Rust side never sees a voxel grid.
  It is headless and deterministic. See [Physics](physics.md#implementation).
- **audio** owns `AudioClip`, the `.audio` selection resource's runtime side,
  the voices, buses, spatial maths, acoustic zones and obstruction policy, and
  the `AudioWorld` that holds them. It depends on `core` and `assets`, and it
  is headless: `AudioBackendKind::Null` and `AudioBackendKind::Offline` mix
  into memory, so tests never open a device. It deliberately knows nothing
  about `Scene`, the editor, authored component records or gameplay rules, in
  the same way `physics` does not.
- **vfx** owns `ParticleEmitter` and the `ParticleWorld` that simulates
  them from `.particles` effects, which `assets` reads. It depends on `core`
  and `assets` and is headless and deterministic: collision reaches it only
  through the narrow `ParticleCollider` interface, which `scene` implements
  over its voxel grids in `scene/particle_collider.cpp`. It knows nothing
  about `Scene` or the renderer. `scene` copies live particles into the
  `RenderFrame` and `renderer` sorts, lights and draws them. See
  [Particles](particles.md).
- **drivers/audio** owns miniaudio. It decodes FLAC and MP3 and opens the
  output device behind the narrow `audio_driver` interface in
  `audio/audio_device.hpp` and `audio/audio_decode.hpp`. `VOXEL_ENABLE_AUDIO`
  chooses it; without it the null driver reports no device and no decoder and
  the engine still builds, still reads WAV and still mixes. No miniaudio type
  reaches a public header.
- **scene** owns `Camera`, the light types, `Environment`, `Scene`, the
  voxel-body coordinator, the component adapters that realise authored records,
  and the `SceneRuntime` that owns behaviours, the spawn queue, scene
  transitions and event delivery. It owns the `PhysicsWorld`, rebuilds voxel colliders,
  consumes solver impacts, splits disconnected voxel components, and copies
  body transforms into attached grids in `step_physics`. The entity hierarchy,
  the groups, the destroy queue and the cache of global transforms live in the
  Rust crate `engine/rust/voxel_scene`, reached through the `EntityWorld`
  facade in `scene/entity_world.hpp`; the per-body pose history stays in
  `scene/entity_transforms.hpp`. It also owns
  `build_render_frame`, which snapshots the scene into
  the driver-neutral `RenderFrame` declared in `renderer/`. `scene` may include
  `renderer/render_frame.hpp`; `renderer` never includes `scene`.
- **renderer** converts a `RenderFrame` into driver work. It reads `VoxelGrid`
  directly, a deliberate sideways dependency on `voxel`, to pack every grid
  into one grid table, one voxel buffer and one palette buffer so shadow and
  occlusion rays cross grid boundaries. Scene objects never reach
  `drivers/vulkan`.
- **drivers/vulkan** owns Vulkan objects and API-specific synchronization.
- **ui** owns the debug and menu interface. It may use `platform`,
  `drivers/vulkan` and `physics`, the last so the physics tab can read the
  world and spawn test bodies; none of them may depend on it.

`core/debug_lines.hpp` holds the line-vertex builder that physics fills and
the renderer draws, which is why it sits in `core` rather than in either.
`scene/render_frame.cpp` includes `physics/physics_debug.hpp` to run the walk,
a downward dependency like the renderer's on `voxel`.

Adding a dependency upward, or directly between unrelated subsystems, is an
architectural change. Prefer a narrow data interface at the correct layer.

One layer is planned but does not exist yet. A simulation layer would
coordinate destruction and entity state on top of physics, leaving the game to
decide what those results mean as gameplay. Today the fixed-step accumulator
lives in the frame loop in `core/engine.cpp`.

## The render frame snapshot

`RenderFrame` holds `const VoxelGrid*` straight into the scene's slot map
rather than copying voxel data. That makes the snapshot cheap and is why the
frame loop must build it **after** everything that can mutate the scene, which
today means after `App::update` and after the user interface, since the physics
panel creates and destroys bodies and grids when its buttons are pressed.
Creating a grid reallocates the slot map's storage and destroying one ends a
grid's lifetime, so a frame built earlier would be left holding dangling
pointers and the renderer would upload freed memory.

The order in `core/engine.cpp` is therefore, per fixed step:
`App::fixed_update`, `SceneRuntime::fixed_update`, `Scene::step_physics`,
`SceneRuntime::after_physics_step`. Then, per rendered frame: `App::update`,
`SceneRuntime::update` (animation, behaviours, then particles), user interface, `SceneRuntime::structural_boundary`,
`Scene::resolve_transforms`, `Scene::apply_transform_interpolation`,
`submit_scene_audio`, `build_render_frame`, draw. Nothing between
`build_render_frame` and `RendererVulkan::draw` may touch the scene.

Audio sits where it does for the same reason the render frame does: source,
listener and zone poses are only correct once transforms have resolved and
interpolation has run, and audio submission must not mutate the scene. It reads
resolved poses, casts its budgeted obstruction rays and publishes a mixer
snapshot; the device callback then consumes that snapshot on its own thread
without allocating, locking an unbounded mutex or touching `Scene`.

## Where the entities live

`EntityWorld` is a facade in the style of `AnimationWorld`: the state is in
Rust and the `Entity` records, the live list, the group index and the destroy
queue that `Scene` hands out are read-only copies, refreshed after every call
that changes them. A reference to an `Entity` or a span over a list therefore
stays valid until the next call that changes what it shows. What the Rust side
decides that a component owner must act on, a change of an entity's activity in
the hierarchy or a global transform to write to its consumers, comes back as an
ordered list that `Scene` applies, so the order in which the components are
touched is the order they always were. `Scene` keeps the component pools, the
owner tables, the physics, audio, animation and particle worlds and the change
log, and records the entity-level changes from those lists.

## The transform resolution boundary

Writing an entity transform marks its subtree dirty instead of walking it, so
between the write and the resolve the attached cameras, lights, grids and
bodies still hold their previous poses.
`Scene::resolve_transforms` is where that debt is paid, and the frame loop calls
it after the flush and before `build_render_frame` for the same reason the flush
sits there: everything that can move an entity has already run, and nothing
reads the scene again before the snapshot. Resolving after the flush also means
no dirty root can name an entity the flush has destroyed.

That single call is a placement, not a requirement. Every `Scene` accessor that
hands out a transform-consuming object resolves first, and so do
`Scene::step_physics` and `Scene::ray_cast`, so game code that moves an entity
and immediately reads its camera or ray-casts against its body sees the new
pose. Resolving twice costs nothing: the second call finds no dirty roots.

`Scene::apply_transform_interpolation` runs immediately after, in the last slot
before the snapshot, and it is the only scene write that happens with the dirty
set already empty. It writes render consumers only — no local transform, no
cached global, no physics body — so it cannot create new dirty work and the
resolve inside `build_render_frame`'s accessors stays a no-op. Putting it after
the resolve rather than inside it is what keeps interpolation off the
simulation: a step's writeback and a hierarchy resolve both carry simulation
poses, and only this last pass replaces them with blended ones.

## The destroy queue boundary

`Scene::queue_destroy_entity` records a handle and changes nothing else, and
`Scene::flush_destroy_queue` is the one place in the frame where queued
entities are actually destroyed. `SceneRuntime::structural_boundary` is what
calls it, along with everything else structural: it detaches the pending spawn
and scene-replacement requests, tears down the behaviours on dying entities,
flushes the destroy queue, then realises the additions. The frame loop calls
that boundary after the user interface and immediately before
`build_render_frame`, which is the only position that satisfies both sides of
the problem: everything that can queue an entity has already run, and nothing
that holds a handle into the scene runs again before the snapshot is rebuilt.
Destruction requested from a behaviour callback is queued for the next
boundary and never recursively flushed. Physics results, a `Scene::ray_cast` hit
handed to game code, and the diagnostics panels therefore all refer to entities
that are still live for the whole frame in which they were queued, and the
render frame is built from a scene the flush has already settled.

Immediate `Scene::destroy_entity` remains available for setup and teardown,
where the caller knows nothing refers to the subtree. Destruction processing
inside `Scene::step_physics` destroys components immediately for the same
reason: it runs before anything in the frame has read the scene.

The transform cache changes what the physics writeback touches. A step used to
copy each body's transform onto its entity and onto that body's own grid, and
stop there, so a grid or light parented under a falling body did not move. It
now resolves the body's subtree and writes every render consumer in it. Physics
bodies are deliberately left out of that walk: the solver owns a body's
transform during a step, so a body parented under another body is not dragged
by it, and physics results are unchanged.

`build_render_frame` reads each entity's derived `active_in_hierarchy` state
and leaves an inactive entity's grids, lights and current camera out of the
snapshot, so activation costs nothing further downstream. The scene applies the
same state to physics by clearing `RigidBody::simulated` and
`StaticBody::simulated`, which takes the body out of the broadphase for the
next step. Both directions are one-way reads of scene state at the boundaries
that already exist; activation adds no new ordering constraint to the frame.

The flush is also what bounds the scene change stream, since it ends the
previous window of `Scene::changes()`. Both contracts are in
[docs/api/scene/scene.md](api/scene/scene.md) and
[docs/api/scene/scene-change.md](api/scene/scene-change.md).

## The driver interop boundary

`drivers/vulkan` exposes `RendererVulkanInterop` and a `FramePasses` triple:

| Recorder | When it runs | Responsibilities |
| --- | --- | --- |
| `OffscreenRecorder` | Before `beginRendering` | May open its own dynamic-rendering scopes. Clears and stores the shared depth attachment. Owns every barrier on its own images. |
| `SceneRecorder` | Inside the swapchain pass | Draws into the swapchain colour attachment. |
| `OverlayRecorder` | After the scene recorder, same pass | Dear ImGui draw data. |

When an offscreen recorder is present the swapchain pass loads depth instead of
clearing it. Every pipeline recorded into the swapchain pass must declare the
swapchain colour format and the depth format. These are internal interop
boundaries and must not reach the public API.

Both contexts also carry `gpu_profiler`, the `GpuProfilerVulkan` owned by
`RendererVulkan`, which writes a timestamp pair around each
`VOXEL_PROFILE_GPU_ZONE` and holds the Tracy Vulkan context in profiler
builds. It writes nothing while no frame is being recorded, so a recorder
never checks it. Its results are read after the next fence wait, which is safe
only because there is one frame in flight.

Inside `RendererVulkan::draw` the CPU zones `present wait`, `acquire`,
`record` and `submit` split the cost of a frame. The wait is idle time under
vsync, or the GPU still finishing the previous frame when headless, and is
reported separately for that reason.

## Lifetime and error rules

- Resource ownership is explicit and deterministic. Prefer RAII and make
  partial initialization safe.
- Destroy Vulkan resources in dependency order: finish device work, then
  swapchain resources, synchronization, command resources, VMA, device,
  surface, debug messenger and instance. Destroy the SDL window after the
  renderer.
- Swapchain size comes from drawable pixel dimensions, not logical window size.
- Never create or recreate a swapchain for a zero-sized surface. Suspend work
  while minimized and retry after the surface becomes valid.
- Treat `VK_ERROR_OUT_OF_DATE_KHR` and `VK_SUBOPTIMAL_KHR` as swapchain
  lifecycle events, not fatal errors.
- Presentation-complete semaphores are owned per swapchain image. Do not reuse
  a semaphore merely because graphics submission finished; presentation may
  still be waiting on it.
- Initialization failures must clean up everything already created, log a
  useful message and return a nonzero process exit code.
- Debug runs keep AddressSanitizer and Vulkan validation enabled when the
  toolchain supports them.
- Profiling macros compile to nothing when their backend is disabled. Include
  `core/profiling.hpp` from sources, not from headers.
- Destroy the GPU profiling context after the swapchain and before the device.

## The single-frame-in-flight invariant

`FrameResourcesVulkan::upload` writes host-visible buffers and rebuilds
descriptors while recording a command buffer. That is safe only because the
renderer keeps one frame in flight and has already waited on the frame fence.
Any move to multiple frames in flight must revisit every host write in the
renderer.

See [Rendering](rendering.md) for what those passes actually do.
