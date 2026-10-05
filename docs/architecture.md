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

- Creates a resizable, high-density window through the Rust crate
  `voxel_window` over winit, whose event loop the frame loop pumps once a frame.
- Creates a wgpu device that can present to that window, or none when
  headless, and a swapchain in an sRGB format, through the Rust crate
  `voxel_render`.
- Owns a `Scene` the game fills through `App::start` and drives through
  `App::update`: cameras, voxel grids, voxel bodies, directional, point and
  spot lights and rigid and static bodies behind generational handles, plus
  one `Environment` and one `PhysicsWorld`.
- Steps rigid-body physics at a fixed 60 Hz from a frame-time accumulator,
  before `App::update`, and copies body transforms to attached voxel grids.
  The physics layer is described in [Physics](physics.md).
- Renders through the passes described in [Rendering](rendering.md).
- Draws no debug interface of its own, so a game shows none. The editor is a
  separate program that drives `voxel_render::Renderer` itself.
- Replaces the global `operator new` and `operator delete` with counting
  wrappers over `malloc`, except under AddressSanitizer, so a profile can show
  allocations per frame.
- Records nested CPU zones, GPU timestamp zones, zones from other threads and
  per-frame counters into a `.vprof` capture when run with `--profile`, and emits the same zones to
  Tracy in profiler builds. The recorder lives in the Rust crate `voxel_diagnostic`, behind facades in `core/`, and stays usable
  without a window or graphics device; the GPU half is the Rust world
  renderer's timestamp queries, whose zones `Renderer` hands to the recorder.
  See [Profiling](profiling.md).
- Survives resize, minimize, restore and focus transitions, and tears every
  resource down in order without leaks or validation errors.

## Repository structure

```text
Cargo.toml                Cargo workspace root: members are crates/*; Cargo.lock, rustfmt.toml and clippy.toml sit beside it
crates/                   The Cargo workspace members; cpp/engine/CMakeLists.txt links the engine's crates into one static library, voxel_native. The crates: voxel_math, voxel_vox (.vox parser), voxel_audio (the audio engine: WAV decoding, mixer, spatialisation, zones, world), voxel_diagnostic (interned profile names, the frame recorder, worker zone streams, the `.vprof` capture reader, statistics and trace export), voxel_input (action maps and the keyboard and mouse state they read), voxel_core (command line run options, frame timing, fixed-step planning and the frame loop, which owns the order of a frame's phases and calls the C++ host for each step that touches the window, scene, renderer or application), voxel_platform (directory watching on notify and process memory, with a null backend where a platform has none), voxel_audio_device (the cpal output device and the Symphonia FLAC, MP3 and Ogg Vorbis decoders), voxel_animation (clips, sampling, players, blending, events), voxel_document (JSON, identifiers, properties, entity records, the scene, prefab, UI, animation, particle, audio resource, game schema and project files, asset metadata, atomic file replacement and asset scans), voxel_project (the project listing and its watch, the asset index, the slot and loading bookkeeping of the asset library's cache, creating and deleting project files, new-project scaffolding, behaviour sources and build steps), voxel_authoring (open documents with their history and selection, commands, the editing rules over components, prefab overrides and nodes, the component registry and the session protocol), voxel_cli (the `voxel` binary: command table, parsing, dispatch, output formats and the commands), voxel_image (the PNG encoder), voxel_scene (the entity hierarchy: handles, parents, groups, activity, the destroy queue and the transform cache; the behaviour runtime: execution order, activation, event subscriptions, spawn requests and the callbacks that drive the behaviours' lifecycle; the table of voxel bodies, their colliders and the destruction pass of the physics step; the realization walk of an authored document; the assembly of the render frame; and the geometry of cameras, lights and the world volume), voxel_grid (voxel grid storage and the stress, fracture and splitting of destruction), voxel_physics (rigid and static bodies, broadphase, contacts, the soft step solver, islands, sleeping, continuous collision and the spatial queries; it never owns a voxel grid), voxel_tasks (the spinning worker pool the physics step runs on), voxel_slot (generational handles), voxel_ui (the game's control tree: the controls of every interface in one arena, anchors, minimum sizes and the containers, themes and their lookup, the widgets and what they do with an event, hover, capture, focus and popups, a TrueType reader and glyph atlas, and the draw list the renderer's interface pass replays, with the notifications each control raises), voxel_window (the winit window, its events, the cursor, the clipboard, file dialogs and the embedding of a child process's window), voxel_render (the wgpu device, swapchain and offscreen target, the world passes in WGSL, the interface pass and the `Renderer` facade that owns a device, a window or offscreen target, the world passes and the interface pass), voxel_gui (the editor's UI toolkit: elements, flex layout, input routing, text editing, the dock, menus, popups and the editor controls, drawn into a `voxel_ui` draw list with no window or device), voxel_particles (the headless, deterministic particle simulation: emitters, effects, weather fields and the collision trait), voxel_assets (the typed asset library: vox models with their material bands, prefabs, clips, particle effects and audio resources over the project's asset cache), voxel_stage (the live scene the editor previews: component stores and adapters, realization of documents, node bounds, particle stepping and the assembly of the render frame), voxel_editor (the editor: the `voxel_editor` binary and library, on voxel_gui, voxel_authoring, voxel_stage and the renderer) and voxel_native (the C ABI)

cpp/
  engine/
    include/voxel/          Public engine headers available to games
    assets/                 Vox model decoding over the Rust parser, the authored record model, the JSON scene, prefab, interface, animation, particle and audio files, the game schema and the project file read and written by the Rust document crate, asset metadata, the asset library
    core/                   Engine startup, the frame loop's C++ host, frame statistics, math, projection, slot map
    scene/                  Camera, lights, Scene, the EntityWorld facade over the Rust scene crate, realization, the behaviour runtime, the AnimationWorld facade over the Rust animation crate, and the per-frame RenderFrame snapshot
    voxel/                  The VoxelGrid facade over the Rust grid crate: the C ABI bridge, a read copy of the cells and palette, and the damage and fracture handles destruction uses
    physics/                The PhysicsWorld, RigidBody and StaticBody facade over the Rust physics crate: C++ mirrors of the bodies, the C ABI bridge, and the impact samples destruction reads
    audio/                  The AudioWorld facade over the Rust audio crate: authored sources, listeners, zones and buses, the clip class, the device and decoder hooks
    vfx/                    Particle emitters, their headless simulation and ParticleWorld
    renderer/               RenderFrame types, the facades of the Rust CPU atmosphere and the Vulkan depth correction, the C ABI bridges of the frame and the interface draw data, and the Renderer facade over the Rust renderer
    platform/window/        The Window facade over the Rust window crate: events, input and interface event translation, the desktop calls, processes and embedding
    platform/rust/          The directory watching and process memory facades over the Rust platform crate
    drivers/audio/          The facades over the Rust audio device and decoders, and the silent driver that replaces them
    ui/                     The Node, Ui and Theme handles to the Rust control tree and the bridge to it (`ui_native`)
    templates/              Project and behaviour file templates
    tests/                  Headless engine tests (voxel_engine_tests, CTest)
    CMakeLists.txt          Standalone project for the voxel_engine library
```

Keep the engine's project declaration, C++23 requirement, options, dependency
setup, warnings, sanitizers and static-analysis integration inside
`cpp/engine/CMakeLists.txt`. The root CMake project is only a workspace that
composes the C++ project under `cpp/` (the engine); it builds on its own.
The editor and the CLI are Cargo crates with no CMake.

The Cargo workspace is the repository root, and every Rust crate is a member of
`crates/*`, so engine crates and the `voxel_authoring` and `voxel_cli` crates
are siblings. Membership does not imply dependency: the dependency direction
below holds between crates as it does between the C++ projects. `voxel_native`
stays the one crate with a C ABI while C++ callers remain, and it carries no
ABI over `voxel_authoring`.

`crates/voxel_authoring` is the headless document and command layer both front
ends share. It is not engine, because it is authoring tooling over the engine,
and it is not editor, because the CLI uses it without a window. The `voxel_cli`
and `voxel_editor` crates depend on it directly. Neither
front end re-implements an edit on an entity document, and neither links the
other. The built-in component schemas live in Rust, in
`crates/voxel_document/src/builtin_schema.rs`; the C++ engine registers its
adapters against them by key.

## Dependency direction

```text
game   -> public engine API -> engine implementation -> platform/rendering drivers
voxel_editor       -> voxel_authoring -> engine crates
voxel_cli          -> voxel_authoring -> engine crates
```

Dependencies never point the other way. Public headers belong under
`cpp/engine/include/voxel`; internal headers stay beside their subsystem. winit,
wgpu, cpal and symphonia types must not appear in the public API, and no C++ header
names them at all: they stay behind the C ABI in `voxel_native`.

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
  watching. `platform/window` is the facade over `voxel_window`: `Window`
  pumps the winit event loop and hands out `WindowEvent`s, and the desktop
  calls, process launching and window embedding go through the same bridge.
  winit-specific and Win32-specific details stay private to its backends. It translates native events into the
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
  `scene/scene_realization.cpp`, which hosts the realization walk of the Rust
  crate `voxel_scene`, the same downward dependency as the renderer's on
  `voxel`. The engine creates the `AssetLibrary` for the project root, so no
  filesystem root reaches `Scene`.
- **physics** owns `RigidBody`, `StaticBody`, `BoxShape`, `PhysicsMaterial`
  and `PhysicsWorld`. It is the facade over the Rust crate
  `crates/voxel_physics`, which holds the bodies, broadphase,
  narrowphase, contacts, solver and islands, reached through the token-addressed
  C ABI in `physics/physics_bridge.hpp` the way `audio` reaches its crate. The
  facade's bodies are C++ mirrors of the Rust state that setters write through
  and the world refreshes after every step, query and destroy, so a body
  reference stays valid until its body is destroyed; `PhysicsBodyAccess` and
  `PhysicsWorldInternal` in the bridge are the only friends, so the public
  headers expose nothing internal. It depends on `core` and, for
  `VoxelGridHandle` only, on `voxel`; the physics crate never sees a voxel grid.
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
- **drivers/audio** is the C++ side of the Rust crate `voxel_audio_device`, which
  decodes FLAC and MP3 with Symphonia and opens the output device with cpal,
  behind the narrow `audio_driver` interface in
  `audio/audio_device.hpp` and `audio/audio_decode.hpp`. `VOXEL_ENABLE_AUDIO`
  chooses it; without it the null driver reports no device and no decoder and
  the engine still builds, still reads WAV and still mixes. No cpal or symphonia type
  reaches a public header.
- **scene** owns `Camera`, the light types, `Environment`, `Scene`, the
  component adapters that realise authored records, and the `SceneRuntime` that
  owns behaviours, the spawn queue, scene transitions and event delivery. It owns
  the `PhysicsWorld`, the component objects and the grids. The entity
  hierarchy, the groups, the destroy queue and the cache of global transforms
  live in the Rust crate `crates/voxel_scene`, reached through the
  `EntityWorld` facade in `scene/entity_world.hpp`. The component table of each
  entity, the owner of each component, the change log, the per-body pose
  history and the counter that names generated entities live in the same crate
  (`components`), reached through `scene/scene_components.hpp`. The crate also
  decides what the scene
  integration does, and asks the C++ side, which owns the objects, to perform
  each step that touches one, through a host of callbacks:
  - the behaviour callbacks (`runtime::Driver`): the order of a load, an unload
    and a spawn, the activation pass, the fixed and variable updates with their
    profiler zones, the delivery of events to subscribers and the structural
    boundary. The behaviours stay C++ objects owned by `SceneRuntime` and are
    named by the ids the runtime issues; `scene/runtime_bridge.hpp` is the
    boundary.
  - the voxel bodies (`bodies::Bodies`): the table of voxel body state, the
    greedy boxes that cover a grid, and `Scene::step_physics` with the
    destruction pass: impacts become stress, stress breaks voxels, and the
    disconnected groups become pieces, bodies and entities. `scene/bodies_bridge.hpp`
    is the boundary, and `VoxelBodyTable` the facade of the table.
  - the realization walk (`realize`): the entities, groups and components of a
    document in order, the prefab instances it nests, the failure cleanup and
    the scene asset's starting camera. The documents and the component
    adapters stay in C++; `scene/realize_bridge.hpp` is the boundary.
  - the scene geometry (`camera`, `view`): the limits the setters of cameras,
    lights and the world volume apply, a camera's pose, view and projection,
    its rays and screen positions, and the basis that faces a light. The
    public classes keep their values and call these as inline members through
    `voxel/scene_native.hpp`, which declares that boundary and is not an
    interface for games.
  - the render frame assembly (`frame`): which components are active in the
    hierarchy, the lights, the atmosphere's dimming of the sky lights, the
    cloud shadow light, the particles, styles, fields and particle lights.
    `build_render_frame` flattens the scene into `scene/frame_bridge.hpp`'s
    arrays and keeps the result as the driver-neutral `RenderFrame` declared in
    `renderer/`. `scene` may include `renderer/render_frame.hpp`; `renderer`
    never includes `scene`.
- **renderer** hands a `RenderFrame` to the Rust renderer. `RenderFrameWire`
  lays the frame out as plain structs that point into the scene's voxels,
  palettes and particles, a deliberate sideways dependency on `voxel`, and
  `voxel_render` packs every grid into one grid table, one voxel buffer and one
  palette buffer so shadow and occlusion rays cross grid boundaries. The wgpu
  device, swapchain, passes and synchronisation all live in `voxel_render`;
  `Renderer` is the C++ owner of one, by token. Scene objects never cross the
  boundary.
- **ui** owns the game interface. The control tree
  itself (layout, themes, widgets, routing) lives in the Rust crate
  `crates/voxel_ui`; `Node`, `Ui` and `Theme` are handles to it, which
  `ui/ui_native.hpp` reaches through one call, and the callbacks stay in C++.
  It may use `platform` and `renderer`; neither may depend on it.

`core/debug_lines.hpp` holds the line-vertex builder that physics fills and
the renderer draws, which is why it sits in `core` rather than in either.
`scene/render_frame.cpp` includes `physics/physics_debug.hpp` to run the walk,
a downward dependency like the renderer's on `voxel`.

Adding a dependency upward, or directly between unrelated subsystems, is an
architectural change. Prefer a narrow data interface at the correct layer.

One layer is planned but does not exist yet. A simulation layer would
coordinate destruction and entity state on top of physics, leaving the game to
decide what those results mean as gameplay. Today the fixed-step accumulator
lives in the frame loop in the Rust crate `voxel_core`.

## The render frame snapshot

`RenderFrame` holds `const VoxelGrid*` straight into the scene's slot map
rather than copying voxel data. That makes the snapshot cheap and is why the
frame loop must build it **after** everything that can mutate the scene, which
today means after `App::update` and after the user interface, since the physics
panel creates and destroys bodies and grids when its buttons are pressed.
Creating a grid reallocates the slot map's storage and destroying one ends a
grid's lifetime, so a frame built earlier would be left holding dangling
pointers and the renderer would upload freed memory.

The order, written once in `run_frame_loop` in `voxel_core/src/frame_loop.rs`, is therefore, per fixed step:
`App::fixed_update`, `SceneRuntime::fixed_update`, `Scene::step_physics`,
`SceneRuntime::after_physics_step`. Then, per rendered frame: `App::update`,
`SceneRuntime::update` (animation, behaviours, then particles), user interface, `SceneRuntime::structural_boundary`,
`Scene::resolve_transforms`, `Scene::apply_transform_interpolation`,
`submit_scene_audio`, `build_render_frame`, draw. Nothing between
`build_render_frame` and `Renderer::draw` may touch the scene.

The loop owns the frame clock, the running and suspended flags, the mouse mode
and text input last applied, the screenshot, frame limit and exit decisions and
the profile zones of each phase. It never touches an object itself: each step is
an `Op` it asks the host to perform, and `core/engine.cpp` holds that host,
which performs the step on the window, scene, renderer or application and
keeps any exception it throws, which the loop turns into an early return
without finishing. Setup before the loop and the per-frame profile counters,
which read the scene, stay in C++.

The scene integration is driven the same way. Rust decides the order of the
physics step, the destruction pass, the behaviour lifecycle and the
realization walk, and each step that touches a C++ object is an op the host
performs. A host keeps the exception an op throws and the call returns a
status, so no exception crosses the boundary; the C++ caller rethrows the one
the host kept. The bookkeeping is locked only while one step reads it, never
across an op, because a behaviour may call back into the runtime from inside a
step; the voxel body table is the exception, and stays locked for the length of
a physics step, so a host op there must not read it.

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

## The renderer boundary

`Renderer` (`renderer/renderer.hpp`) owns one Rust renderer through the C ABI
in `renderer/render_bridge.hpp`, which mirrors
`crates/voxel_native/src/ffi/render.rs`. The interface draw data
crosses through `renderer/ui_bridge.hpp`, the frame through
`renderer/render_frame_bridge.hpp`. Each frame the loop hands over, in order:

| Call | What crosses | What Rust does |
| --- | --- | --- |
| `Renderer::submit_ui` | The interface draw data and, when it changed, the glyph atlas | Uploads the geometry for the next draw |
| `Renderer::draw` | The `RenderFrame`, the drawable size, the clear colour and whether the frame is profiled | Acquires the swapchain image, renders the world at the frame's extent into the present rectangle, draws the interface over it in one pass, reads it back when a capture was asked for and presents |

Rust reads every pointer only during the call and keeps nothing of C++'s, and
C++ never sees a wgpu object. An outdated or lost swapchain skips the frame
and is configured again for the next one. These are internal boundaries and
must not reach the public API.

`voxel_render::Renderer` is the Rust-native owner of all of this: a device, the
swapchain of a window or an offscreen image, the world passes and the interface
pass. `ffi/render.rs` in `voxel_native` is a thin layer of tokens over it for the
C++ engine, and a Rust host drives it directly. The editor does: its
`FrameDraw` names the world frame, the rectangle of the target the world goes
into (`placed`), debug lines, and the interface draw data, and `Renderer::draw`
renders the world at the frame's extent into that rectangle and the interface
over the whole target. `Renderer::headless` has no window, and a capture reads
the finished frame back as RGBA, which is how the editor takes its screenshots.

A profiled frame is drawn with timestamps around each pass. Before the next
profiled frame is drawn the renderer waits for the one before and keeps its
zones and ray counters, which `Renderer` then takes through caller-sized
buffers and hands to the recorder under a `frame` root.

## Lifetime and error rules

- Resource ownership is explicit and deterministic. Prefer RAII and make
  partial initialization safe.
- Destroy in dependency order: the renderer, which waits for the GPU, before the window.
- Swapchain size comes from drawable pixel dimensions, not logical window size.
- Never create or recreate a swapchain for a zero-sized surface. Suspend work
  while minimized and retry after the surface becomes valid.
- Treat an outdated, lost or suboptimal swapchain as a lifecycle event, not a
  fatal error: skip the frame or configure the swapchain again.
- Initialization failures must clean up everything already created, log a
  useful message and return a nonzero process exit code.
- Debug runs keep AddressSanitizer and wgpu validation enabled when the
  toolchain supports them; `WGPU_VALIDATION=1` turns validation on in any
  build.
- Profiling macros compile to nothing when their backend is disabled. Include
  `core/profiling.hpp` from sources, not from headers.

## The single-frame-in-flight invariant

The world renderer waits for the GPU work of the previous frame before it
records the next, as the C++ renderer waited on its fence. The exposure meter
reading, the GPU profile and the capture readback all rely on that. Any move to
multiple frames in flight must revisit them.

See [Rendering](rendering.md) for what those passes actually do.
