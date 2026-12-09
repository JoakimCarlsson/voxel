# Architecture

The scene is a hierarchy of stable `EntityHandle` values (a
`voxel_slot::Handle`). An entity owns its name, local transform, parent and
ordered children. Spatial components attach to entities and cache the resolved
global transform their subsystem needs. An entity holds at most one component of
each concrete type, and the scene keeps both directions of that ownership in
generation-stamped tables, so neither a reused entity slot nor a reused
component slot can resolve to a previous occupant's owner. The rules and the
typed lookups are in [docs/api/scene/entity.md](api/scene/entity.md). Physics
writes a simulated body's global pose back through its entity, so parented
bodies keep a meaningful local pose. Game-specific behaviour and composition
remain in the game; the engine defines no scripts, characters, weapons or
vehicles.

## Scope today

What the engine does:

- Creates a resizable, high-density window through `voxel_window` over winit,
  whose event loop the frame loop pumps once a frame.
- Creates a wgpu device that can present to that window, or none when headless,
  and a swapchain in an sRGB format, through `voxel_render`.
- Owns a `Scene` (`voxel_stage::Stage`) the game fills through `App::start` and
  drives through `App::update`: cameras, voxel grids, voxel bodies, directional,
  point and spot lights, and rigid and static bodies behind generational
  handles, plus one environment and one physics world.
- Steps rigid-body physics at a fixed 60 Hz from a frame-time accumulator,
  before `App::update`, and copies body transforms to attached voxel grids. See
  [Physics](physics.md).
- Renders through the passes in [Rendering](rendering.md).
- Draws no debug interface of its own, so a game shows none. The editor is a
  separate program that drives `voxel_render::Renderer` itself.
- Records nested CPU zones, GPU timestamp zones, zones from other threads and
  per-frame counters into a `.vprof` capture when run with `--profile`. The
  recorder is `voxel_diagnostic`, usable without a window or graphics device.
  See [Profiling](profiling.md).
- Survives resize, minimize, restore and focus transitions, and tears every
  resource down in order without leaks or validation errors.

## Repository structure

```text
Cargo.toml    Cargo workspace root: members are crates/*; Cargo.lock, rustfmt.toml and clippy.toml sit beside it
crates/       The workspace members, below
docs/         Guides and the API reference
Makefile      run, debug, build, env, fmt, lint, test
```

The crates, grouped by layer:

| Crate | Contents |
| --- | --- |
| `voxel_math` | Vectors, bases, quaternions, transforms, matrices, boxes and projections |
| `voxel_slot` | Generational handles and the slot map that issues them |
| `voxel_tasks` | The spinning worker pool the physics step and the gas solver of the particles run on, each on one of its own |
| `voxel_image` | Pixel images and the PNG encoder |
| `voxel_vox` | The MagicaVoxel `.vox` parser |
| `voxel_input` | Action maps and the keyboard and mouse state they read |
| `voxel_diagnostic` | Interned profile names, the frame recorder, worker zone streams, the `.vprof` capture reader, statistics and trace export |
| `voxel_platform` | Directory watching and process memory, with a null backend where a platform has none |
| `voxel_core` | Run options, frame timing, fixed-step planning and the frame loop, which owns the order of a frame's phases |
| `voxel_grid` | Voxel grid storage and the stress, fracture and splitting of destruction |
| `voxel_physics` | Rigid and static bodies, broadphase, contacts, the soft step solver, islands, sleeping, continuous collision and spatial queries; it never owns a grid |
| `voxel_audio` | WAV decoding, the mixer, spatialisation, zones and the audio world |
| `voxel_audio_device` | The cpal output device and the Symphonia FLAC, MP3 and Ogg Vorbis decoders |
| `voxel_animation` | Clips, sampling, players, blending and events |
| `voxel_particles` | The headless, deterministic particle simulation: emitters, effects, weather fields and the collision trait |
| `voxel_document` | JSON, identifiers, properties, entity records, the scene, prefab, interface, animation, particle, audio resource, game schema and project files, asset metadata and atomic file replacement |
| `voxel_assets` | The typed asset library: vox models with their material bands, prefabs, clips, particle effects and audio resources over the project's asset cache |
| `voxel_project` | The project listing and its watch, the asset index, creating and deleting project files, new-project scaffolding from `crates/voxel_project/templates`, behaviour sources and cargo build steps |
| `voxel_scene` | The entity hierarchy, the behaviour runtime, the voxel body table with the destruction pass, the realization walk and the geometry of cameras, lights and the world volume |
| `voxel_ui` | The game's control tree: arena, anchors, containers, themes, widgets, input routing, a TrueType reader, a glyph atlas and the draw list |
| `voxel_window` | The winit window, its events, the cursor, the clipboard, file dialogs and embedding a child process's window |
| `voxel_render` | The wgpu device, swapchain, offscreen target, the world passes in WGSL, the interface pass and the `Renderer` that owns them |
| `voxel_stage` | The live scene (`Stage`): component stores and adapters, realization of documents, physics, destruction, audio, animation and particle stepping, and the assembly of the render frame. The editor previews with it too |
| `voxel_engine` | The game-facing crate: `App`, `Behavior`, `ComponentRegistry`, `Runtime`, `Simulation`, `run` and `RunOptions`, and `desktop` |
| `voxel_authoring` | Open documents with history and selection, commands, the editing rules over components, prefab overrides and nodes, and the session protocol |
| `voxel_gui` | The editor's UI toolkit, drawn into a `voxel_ui` draw list with no window or device |
| `voxel_cli` | The `voxel` binary |
| `voxel_editor` | The `voxel_editor` binary and library on `voxel_gui`, `voxel_authoring`, `voxel_stage` and the renderer |

Workspace membership is not dependency. The authoring, CLI, editor and toolkit
crates sit beside the engine crates in `crates/`, and the dependency direction
below holds between them.

`voxel_authoring` is the headless document and command layer both front ends
share. It is authoring tooling over the engine, not engine, and it is not editor
because the CLI uses it without a window. Neither front end re-implements an
edit on an entity document, and neither links the other. The built-in component
schemas live in `crates/voxel_document/src/builtin_schema.rs`, and the stage
registers its adapters against them by key.

## Dependency direction

```text
game               -> voxel_engine -> engine crates
voxel_editor       -> voxel_authoring -> engine crates
voxel_cli          -> voxel_authoring -> engine crates
```

Dependencies never point the other way. winit, wgpu, cpal and symphonia types
stay inside `voxel_window`, `voxel_render` and `voxel_audio_device`, and do not
appear in the public API of `voxel_engine`. No engine crate depends on
`voxel_authoring`, `voxel_cli`, `voxel_gui` or `voxel_editor`, and a game
depends on none of them.

## Layers

A higher layer may use a lower layer; a lower layer must not know about a higher
one.

```text
game
voxel_engine / voxel_stage
simulation              ui
physics                 rendering
assets                  voxel_render
voxel_grid / geometry   window, audio device
platform
core
```

- **core** (`voxel_math`, `voxel_slot`, `voxel_core`, `voxel_diagnostic`,
  `voxel_tasks`, `voxel_image`) holds general primitives, time, identifiers,
  profiling and the frame loop. It knows nothing of gameplay or graphics APIs.
- **platform** (`voxel_platform`, `voxel_window`, `voxel_input`) owns windows,
  events, clocks, directory watching and input devices. winit details stay
  private to `voxel_window`, which translates native events into the
  driver-neutral input state games read. Named action bindings stay
  game-defined.
- **voxel_grid** owns spatial representation, stress, fracture and splitting. It
  stays usable without a window or graphics device, which keeps the tests
  headless.
- **assets** (`voxel_document`, `voxel_vox`, `voxel_assets`, `voxel_project`)
  reads content from disk and owns the authored data model: the entity record
  model and its validation, the versioned JSON `.scene` and `.prefab` formats,
  the `.meta` sidecars, the asset index, the component type registry, the asset
  library cache and the project tree. It is headless, and it is the only part of
  the engine that opens files at runtime. It knows nothing about the scene:
  turning records into live objects is `voxel_stage`'s job, through the
  realization walk of `voxel_scene`. The engine creates the `AssetLibrary` for
  the project root, so no filesystem root reaches `Scene`.
- **physics** (`voxel_physics`) owns bodies, shapes, materials, broadphase,
  narrowphase, contacts, the solver and islands. It depends on nothing above
  core and never sees a voxel grid. It is headless and deterministic. See
  [Physics](physics.md).
- **audio** (`voxel_audio`, `voxel_audio_device`) owns clips, voices, buses,
  spatial maths, acoustic zones and obstruction policy and the world that holds
  them. It is headless: the null and offline backends mix into memory, so tests
  never open a device. It knows nothing about the scene, the editor, authored
  records or gameplay rules.
- **particles** (`voxel_particles`) owns emitters and the world that simulates
  them from `.particles` effects. It is headless and deterministic. Collision
  reaches it only through a narrow collider trait that the stage implements
  over its voxel grids. The stage copies live particles into the render frame
  and the renderer sorts, lights and draws them. See [Particles](particles.md).
- **scene** (`voxel_scene`, `voxel_stage`) owns cameras, lights, the
  environment, the stage, the component adapters that realise authored records,
  and, through `voxel_engine::Runtime`, the behaviours, the spawn queue, scene
  transitions and event delivery. `voxel_scene` holds the entity hierarchy,
  groups, destroy queue and transform cache, the behaviour lifecycle order, the
  voxel body table with the destruction pass of the physics step (impacts become
  stress, stress breaks voxels, disconnected groups become pieces, bodies and
  entities), the realization walk, camera and light geometry and the render
  frame assembly. `voxel_stage` owns the objects those steps act on: the physics,
  audio, animation and particle worlds, the component pools and the change log.
- **rendering** (`voxel_render`) takes a `RenderFrame` and draws it. The frame
  holds borrows into the stage's voxels, palettes and particles, and the
  renderer packs every grid into one grid table, one voxel buffer and one
  palette buffer so shadow and occlusion rays cross grid boundaries. The wgpu
  device, swapchain, passes and synchronisation all live in `voxel_render`.
- **ui** (`voxel_ui`) owns the game interface: the control tree, layout, themes,
  widgets and routing. It may use platform and rendering; neither may depend on
  it.

Adding a dependency upward, or directly between unrelated subsystems, is an
architectural change. Prefer a narrow data interface at the correct layer.

One layer is planned but does not exist yet. A simulation layer would
coordinate destruction and entity state on top of physics, leaving the game to
decide what those results mean as gameplay. Today the fixed-step accumulator
lives in the frame loop in `voxel_core`.

## The game-facing crate

`voxel_engine` is the only engine crate a game names. It exports the `App` trait
a game implements, the `Behavior` trait of gameplay components, the
`ComponentRegistry` a game fills with explicit registration code, the `Runtime`
that loads scenes and runs behaviours, `Simulation`, which holds the scene,
runtime, assets and input of a run and exposes each step of a frame as a method,
and `run`, which builds a window and renderer and drives the frame loop. `Scene`
is `voxel_stage::Stage`. Everything in `Simulation` works without a window or
graphics device, so a test can drive a game step by step. The pages under
[docs/api](api/engine.md) list the items.

## The render frame snapshot

`Scene::render_frame` returns a `RenderFrame` that borrows the stage's grids
rather than copying voxel data. That makes the snapshot cheap and is why the
frame loop builds it **after** everything that can mutate the scene, which
today means after `App::update` and after the user interface. Creating or
destroying a grid or body invalidates a frame built earlier, and the borrow
keeps the scene untouched until the frame is dropped.

The order, written once in `run_frame_loop` in `voxel_core/src/frame_loop.rs`, is
per fixed step: `App::fixed_update`, `Runtime::fixed_update`,
`Scene::step_physics`, `Runtime::after_physics_step`. Then, per rendered frame:
`App::update`, `Runtime::update` (animation, behaviours, then particles), user
interface, `Runtime::structural_boundary`, `Scene::resolve_transforms`,
`Scene::apply_transform_interpolation`, `submit_scene_audio`, `render_frame`,
draw. Nothing between `render_frame` and `Renderer::draw` may touch the scene.

The loop owns the frame clock, the running and suspended flags, the mouse mode
and text input last applied, the screenshot, frame limit and exit decisions and
the profile zones of each phase. It never touches an object itself: each step is
an `Op` it asks a `LoopHost` to perform, and `voxel_engine` implements that host
over a `Simulation`, the window, the interface and the renderer. A host failure
ends the loop early and is reported as the reason the run failed. Setup before
the loop and the per-frame profile counters, which read the scene, stay in the
host.

Audio sits where it does for the same reason the render frame does: source,
listener and zone poses are only correct once transforms have resolved and
interpolation has run, and audio submission must not mutate the scene. It reads
resolved poses, casts its budgeted obstruction rays and publishes a mixer
snapshot; the device callback then consumes that snapshot on its own thread
without allocating, locking an unbounded mutex or touching the scene.

## The transform resolution boundary

Writing an entity transform marks its subtree dirty instead of walking it, so
between the write and the resolve the attached cameras, lights, grids and
bodies still hold their previous poses. `Scene::resolve_transforms` is where
that debt is paid, and the frame loop calls it after the structural boundary and
before `render_frame` for the same reason the boundary sits there: everything
that can move an entity has already run, and nothing reads the scene again
before the snapshot. Resolving after the flush also means no dirty root can name
an entity the flush has destroyed.

That single call is a placement, not a requirement. Every `Scene` accessor that
hands out a transform-consuming object resolves first, and so do
`Scene::step_physics` and `Scene::ray_cast`, so game code that moves an entity
and immediately reads its camera or ray-casts against its body sees the new
pose. Resolving twice costs nothing: the second call finds no dirty roots.

`Scene::apply_transform_interpolation` runs immediately after, in the last slot
before the snapshot, and it is the only scene write that happens with the dirty
set already empty. It writes render consumers only: no local transform, no
cached global, no physics body. Putting it after the resolve rather than inside
it is what keeps interpolation off the simulation: a step's writeback and a
hierarchy resolve both carry simulation poses, and only this last pass replaces
them with blended ones.

## The destroy queue boundary

`Scene::queue_destroy_entity` records a handle and changes nothing else, and
`Scene::flush_destroy_queue` is the one place in the frame where queued
entities are actually destroyed. `Runtime::structural_boundary` calls it, along
with everything else structural: it detaches the pending spawn and
scene-replacement requests, tears down the behaviours on dying entities, flushes
the destroy queue, then realises the additions. The frame loop calls that
boundary after the user interface and immediately before `render_frame`, which
is the only position that satisfies both sides of the problem: everything that
can queue an entity has already run, and nothing that holds a handle into the
scene runs again before the snapshot is rebuilt. Destruction requested from a
behaviour callback is queued for the next boundary and never recursively
flushed. Physics results, a `Scene::ray_cast` hit handed to game code and the
diagnostics all refer to entities that are still live for the whole frame in
which they were queued.

Immediate `Scene::destroy_entity` remains for setup and teardown, where the
caller knows nothing refers to the subtree. Destruction processing inside
`Scene::step_physics` destroys components immediately for the same reason: it
runs before anything in the frame has read the scene.

The writeback of a physics step resolves the body's subtree and writes every
render consumer in it, so a grid or light parented under a falling body moves
with it. Physics bodies are deliberately left out of that walk: the solver owns
a body's transform during a step, so a body parented under another body is not
dragged by it.

The render frame reads each entity's derived `active_in_hierarchy` state and
leaves an inactive entity's grids, lights and current camera out of the
snapshot. The scene applies the same state to physics by clearing `simulated`
on the body, which takes it out of the broadphase for the next step. Both are
one-way reads at boundaries that already exist; activation adds no ordering
constraint to the frame.

The flush also bounds the scene change stream, since it ends the previous
window of `Scene::changes()`. Both contracts are in
[docs/api/scene/scene.md](api/scene/scene.md) and
[docs/api/scene/scene-change.md](api/scene/scene-change.md).

## The renderer boundary

`voxel_render::Renderer` owns a device, the swapchain of a window or an
offscreen image, the world passes and the interface pass. Each frame the loop
hands over, in order:

| Call | What crosses | What the renderer does |
| --- | --- | --- |
| `submit_ui` | The interface draw data and, when it changed, the glyph atlas | Uploads the geometry for the next draw |
| `draw` | A `FrameDraw`: the `RenderFrame`, the drawable size, the clear colour and whether the frame is profiled | Acquires the swapchain image, renders the world at the frame's extent into the present rectangle, draws the interface over it in one pass, reads it back when a capture was asked for and presents |

An outdated or lost swapchain skips the frame and is configured again for the
next one. The editor drives the same `Renderer`: its `FrameDraw` names the world
frame, the rectangle of the target the world goes into (`placed`), debug lines
and the interface draw data. `Renderer::headless` has no window, and a capture
reads the finished frame back as RGBA, which is how the editor and `--screenshot`
take their images.

A profiled frame is drawn with timestamps around each pass. Before the next
profiled frame is drawn the renderer waits for the one before and keeps its
zones and ray counters, which the host hands to the recorder under a `frame`
root.

## Lifetime and error rules

- Resource ownership is explicit and deterministic. Prefer RAII (`Drop`) and
  make partial initialisation safe.
- Destroy in dependency order: the renderer, which waits for the GPU, before the
  window.
- Swapchain size comes from drawable pixel dimensions, not logical window size.
- Never create or recreate a swapchain for a zero-sized surface. Suspend work
  while minimized and retry after the surface becomes valid.
- Treat an outdated, lost or suboptimal swapchain as a lifecycle event, not a
  fatal error: skip the frame or configure the swapchain again.
- Initialisation failures must clean up everything already created, log a useful
  message and return a nonzero process exit code.
- `WGPU_VALIDATION=1` turns wgpu validation on in any build.

## The single-frame-in-flight invariant

The renderer waits for the GPU work of the previous frame before it submits
what the next takes from it. It uploads the next frame and records its passes
first, while the GPU is still busy, so that work costs the frame no time of
its own; only what the frame takes from the one before, the exposure its
meter read, is written after the wait (`WorldRenderer::record_frame`,
`wait_for_frame` and `submit_frame`). The passes that read no exposure, from
the world volume to the water, are submitted before the wait, behind the
frame before, so the GPU has work while the exposure is read back; the wait
is for the submission of the previous frame's passes, not for an idle device.
The exposure meter reading, the GPU profile and the capture readback all rely
on one frame being in flight. Any move to multiple frames in flight must
revisit them.

See [Rendering](rendering.md) for what those passes actually do.
