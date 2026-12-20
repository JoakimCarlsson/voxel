# Voxel

A voxel game engine and editor written in Rust, built around destructible,
physically simulated worlds of 10 cm voxels. Inspired by Teardown, Box3D, Godot
and MagicaVoxel.

## Features

- Rendering: wgpu raymarcher with traced soft shadows, ambient occlusion,
  reflections, a temporal denoiser, fog, weather, foliage and volumetric smoke.
  Vulkan, DirectX 12 and Metal; WGSL shaders, no SDK or shader compiler needed.
- Physics: deterministic fixed-step rigid bodies with islands, sleeping and
  ray and shape queries, whatever the thread count.
- Destruction: voxel grids carry stress, fracture and split into new bodies
  on impact.
- Audio: mixer with buses, 3D spatialisation, zones and obstruction.
- Animation and particles: clips, blending and events; emitters with
  collision, sub emitters and lighting.
- Game UI: an anchored, themed control tree drawn by the renderer.
- Authoring: entities with components in diffable, versioned JSON scenes and
  prefabs, with geometry from MagicaVoxel `.vox` files.
- Editor: hierarchy, inspector, gizmos, undo, a live viewport running the real
  engine, animation, particle and profiler panels, and Play, which launches
  your game as its own process docked into the editor.
- CLI: `voxel`, a scriptable front end over the same edit commands, able to
  attach to a running editor so an agent's edits land in its undo stack.
- Headless by design: simulation, audio and editor logic are tested without a
  window or GPU.

## How it fits together

A game is a **project** kept outside this repository: `.vox` models, prefabs
and scenes plus its own Cargo crate that depends on `voxel_engine` and writes
gameplay as Rust `Behavior` components. The editor opens the project, edits the
same files the game loads and runs the game as a separate process, so no game
code is ever loaded into the editor.

```text
game        -> voxel_engine     -> engine crates
voxel_editor -> voxel_authoring -> engine crates
voxel_cli    -> voxel_authoring -> engine crates
```

See [Architecture](docs/architecture.md) and [Editor](docs/editor.md).

## Getting started

Requirements: Rust 1.100 or newer, GNU Make, and a GPU driver wgpu can use
(Vulkan on Linux, Vulkan or DirectX 12 on Windows, Metal on macOS). Exact
packages are in [Getting started](docs/getting-started.md), along with a
minimal game.

```sh
git clone https://github.com/JoakimCarlsson/voxel.git
cd voxel
make run
```

Then open any folder with a `project.voxel` file, or create a new project from
the editor.

```sh
make run              # Build and start the editor in release mode
make debug            # Build and start a debug editor
make build            # Build the editor without running it
make build TARGET=cli # Build the voxel command (target/debug/voxel)
make env              # cargo install the CLI and the editor
make test             # cargo test --workspace
make lint             # rustfmt check and clippy with warnings denied
```

The editor can render itself offscreen without a display:
`voxel_editor <project> --capture build/out.png --frames 6 --size 1600x900`.

## Contributing

Issues and pull requests are welcome. Read [AGENTS.md](AGENTS.md) first: it
holds the rules for changing the repository, among them the dependency
direction, documentation of every item, and keeping `make lint` and
`make test` clean. Keep changes scoped, and update the matching page under
`docs/` when a public API changes.

## Documentation

Guides:

| Page | Contents |
| --- | --- |
| [Getting started](docs/getting-started.md) | Requirements, build options, a minimal game |
| [Editor](docs/editor.md) | What the editor is, its layers, panels and dock, the toolkit boundary, and how a subsystem plugs into it |
| [Architecture](docs/architecture.md) | Engine layers, dependency direction, lifetime and error rules |
| [Rendering](docs/rendering.md) | The render passes, G-buffer, denoiser, GPU layouts, shaders |
| [Physics](docs/physics.md) | Fixed step, solver, broadphase, islands and sleeping |
| [Animation](docs/animation.md) | Clips, tracks, players, blending and animation events |
| [Particles](docs/particles.md) | Effects, emitters, emission timing, collision, sub emitters, lighting and volumetric smoke |
| [Audio](docs/audio.md) | Clips, voices, buses, spatialisation, zones and obstruction |
| [Authoring](docs/authoring.md) | Entities, components, scenes, prefabs, identity, behaviour lifecycle |
| [User interface](docs/ui.md) | The game's control tree, anchors, containers, themes, drawing and input routing |
| [Command line](docs/cli.md) | The `voxel` command: addressing, commands, output, exit codes, attached sessions |
| [Profiling](docs/profiling.md) | CPU and GPU zones, counters, captures, the Profiler panel and `voxel profile` |

API reference:

| Page | Contents |
| --- | --- |
| [Engine](docs/api/engine.md) | `run`, `RunOptions`, `App`, `AppContext` and `FrameInfo` of `voxel_engine`, the only crate a game depends on. |
| [Desktop](docs/api/desktop.md) | The `voxel_engine::desktop` module exposes the desktop capabilities of the platform layer, `voxel_window`: file drop, cursor shapes, mouse mode, clipboard, native file dialogs, window focus, display scale and the per-user configuration directory, expressed in engine terms. |
| [Process](docs/api/process.md) | A child process with its output captured. |
| [Image](docs/api/image.md) | The `voxel_image` crate holds the one thing the engine does with a block of pixels: write a PNG. |
| [Profiler](docs/api/core/profiler.md) | Zones and counters a game adds to the engine's frame profile. |
| [Profile capture](docs/api/core/profile-capture.md) | Reading, summarising and converting the `.vprof` captures a game writes with `--profile`, in the `voxel_diagnostic` crate. |
| [Input](docs/api/input.md) | The input API separates game actions from physical devices. |
| [Window](docs/api/window.md) | `WindowConfig` is what a game passes to `run_with_window`, or sets in `RunOptions::window`, to describe the window the engine opens. |
| [Asset library](docs/api/asset-library.md) | Loads and caches assets under one root directory. |
| [Project](docs/api/project.md) | Creating a project, building its game and adding behaviours to it. |
| [Project tree](docs/api/project-tree.md) | The project's files as the editor browses them, and the changes the operating system reports while it is open. |
| [Scene](docs/api/scene/scene.md) | `Scene` is `voxel_stage::Stage`, the single live scene of the engine and of the editor's preview. |
| [Entity](docs/api/scene/entity.md) | `Entity` is the scene's stable, named, spatial object. |
| [Scene change](docs/api/scene/scene-change.md) | `Scene` records what happened to it in a read-only stream of `SceneChange` values. |
| [Camera](docs/api/scene/camera.md) | A perspective or orthographic camera without scene-node machinery. |
| [Light](docs/api/scene/light.md) | Three light types share one `Light` struct holding what every light has. |
| [Environment](docs/api/scene/environment.md) | Per-scene settings that are not attached to any object: what the camera sees where nothing is hit, where ambient light comes from, how strong ambient occlusion is, how thick the fog is, and how the final image is exposed and tonemapped. |
| [Weather](docs/api/scene/weather.md) | The weather state a game asks the renderer to show: which way the wind blows, how wet or snowy the ground is and how bright a lightning flash is, plus the cover map that keeps all of it out from under roofs. |
| [Foliage](docs/api/scene/foliage.md) | Grass, flowers, reeds and anything else too fine for a 10 cm voxel: patches of small upright boxes the renderer draws over the voxel grids and bends in the wind. |
| [Water](docs/api/scene/water.md) | Rivers, lakes and seas: columns of water that flow over the ground, float what is lighter than they are, and are drawn as a surface that mirrors the world and shows what lies under it. |
| [Animation](docs/api/scene/animation.md) | `voxel_animation::World` owns animation clips and players; a Scene owns one, reachable through `Scene::animation()` and `Scene::animation_mut()`, the way it owns its audio world and physics world. |
| [Animation clips](docs/api/scene/animation-clip.md) | An animation clip is a `.anim` asset: UTF-8 JSON with a `.meta` sidecar, written by the same writer as `.scene` and `.audio`. |
| [Scene animation](docs/api/scene/scene-animation.md) | The scene layer's glue between authored documents and the animation world, matching scene audio. |
| [World volume](docs/api/scene/world-volume.md) | The settings of the dense occupancy volume the renderer traces shadows and reflections through, reached with `scene.world_volume()` and `scene.world_volume_mut()` the way `Scene::environment_mut()` is. |
| [Voxel memory](docs/api/scene/voxel-memory.md) | How full the GPU buffer holding the voxels of every drawn grid is and the most it may hold, reached with `scene.voxel_memory()`, for a game to budget its grids against. |
| [Grid fade](docs/api/scene/grid-fade.md) | How much of a voxel grid is drawn, set per grid with `scene.set_voxel_grid_fade()`, to dissolve one level of detail into another through a screen-space dither instead of popping. |
| [Particles](docs/api/scene/particles.md) | `voxel_particles::ParticleWorld` owns the loaded particle effects and the emitters that simulate them, the way the animation world owns clips and players. |
| [Particle effects](docs/api/scene/particle-effect.md) | A particle effect is a `.particles` asset: UTF-8 JSON with a `.meta` sidecar, written by the same writer as `.anim` and `.audio`. |
| [Scene particles](docs/api/scene/scene-particles.md) | The scene layer's glue between authored documents and the ParticleWorld, matching scene animation. |
| [Audio values](docs/api/audio/audio.md) | `voxel_engine::audio` is the `voxel_audio` crate. |
| [Audio clips](docs/api/audio/audio-clip.md) | A `Clip` is immutable decoded audio: interleaved 32-bit float samples plus the metadata describing them. |
| [Audio resources](docs/api/audio/audio-resource.md) | A `.audio` file is an authored selection resource: an ordered list of clips with weights, a selection mode, recent-repeat avoidance and gain and pitch ranges. |
| [Audio world](docs/api/audio/audio-world.md) | `AudioWorld` owns clips, selection resources, sources, listeners, zones, mix buses, playback voices and the boundary to the backend. |
| [Audio zones](docs/api/audio/audio-zone.md) | A zone is a transformable box that says how a region sounds. |
| [Scene audio](docs/api/scene/scene-audio.md) | The seam between a Scene and its audio world. |
| [Material](docs/api/voxel/material.md) | What a voxel is made of: its colour and shading properties, and the physical behaviour the physics and destruction systems read from it. |
| [Voxel grid](docs/api/voxel/voxel-grid.md) | A dense block of voxels with one material per cell, its own 256-entry palette and a rigid transform placing it in the world. |
| [Voxel body](docs/api/voxel/voxel-body.md) | Voxel bodies, their configuration and the destruction split a physics step reports. |
| [Voxel body blueprint](docs/api/voxel/voxel-body-blueprint.md) | The voxels of a body with its collider and render occupancy built ahead on a worker thread, so creating the body costs the scene's thread no pass over the voxels. |
| [Vox model](docs/api/voxel/vox-model.md) | A MagicaVoxel `.vox` file loaded into engine space: its named models, the scene graph that places them, and one 256-entry palette. |
| [Guid](docs/api/authoring/guid.md) | A random 128-bit identifier. |
| [Property values](docs/api/authoring/property.md) | One self-describing value in an authored component record. |
| [Component types](docs/api/authoring/component-type.md) | Every component type declares a stable key, a schema version, its editable properties with defaults, and its multiplicity and dependency rules. |
| [Component adapter](docs/api/authoring/component-adapter.md) | How one engine component type becomes runtime state. |
| [Entity document](docs/api/authoring/entity-document.md) | The headless record model shared by scenes and prefabs: a flat list of entity records and prefab instance records, each with a persistent `Guid`, a parent id and a sibling `order`. |
| [Scene assets](docs/api/authoring/scene-asset.md) | A scene and a prefab share the entity document record model and differ in role: a scene is a level with its own settings, a prefab is a reusable hierarchy instantiated into scenes and other prefabs. |
| [Asset metadata](docs/api/authoring/asset-meta.md) | Every `.vox`, `.scene`, `.prefab`, `.ui`, `.audio`, `.anim`, `.particles` and audio-clip asset has a committed `<asset>.meta` sidecar holding its `Guid`. |
| [Document files](docs/api/authoring/document-file.md) | Reads and writes `.scene`, `.prefab` and `.ui` as versioned UTF-8 JSON with stable field ordering and deterministic formatting, so reviews, merges and diffs are practical. |
| [Game schema](docs/api/authoring/game-schema.md) | How an external game's component types reach the editor. |
| [Scene realisation](docs/api/scene/scene-realization.md) | Turns authored records into runtime objects through the typed `Scene` API. |
| [Scene runtime](docs/api/scene/scene-runtime.md) | `voxel_engine::Runtime` owns the gameplay side of a loaded scene: the behaviours, the spawn queue, the scene transition queue and the event delivery. |
| [Behavior](docs/api/scene/behavior.md) | A gameplay component written in Rust, supplied by the game and created by the `Runtime` from a factory registered in the `ComponentRegistry`. |
| [Engine events](docs/api/scene/engine-events.md) | Typed buffered events for the two things gameplay most often reacts to. |
| [Rigid body](docs/api/physics/rigid-body.md) | A dynamic body simulated by the physics world: it has mass, falls under gravity, collides with other bodies and can be pushed around with impulses and forces. |
| [Static body](docs/api/physics/static-body.md) | An immovable collider: floors, walls and anything else rigid bodies rest on. |
| [Box shape](docs/api/physics/box-shape.md) | The one collider type. |
| [Shape cast](docs/api/physics/shape-cast.md) | Box sweeps and box overlaps against the physics world. |
| [Physics material](docs/api/physics/physics-material.md) | The surface and bulk properties of one box shape. |
| [Joint](docs/api/physics/joint.md) | A joint holds two bodies together: at a point and about an axis (a hinge), or altogether (a weld). |
| [Physics world](docs/api/physics/physics-world.md) | The simulation, in the crate `voxel_physics`. |
| [Ray cast](docs/api/physics/ray-cast.md) | `Query` describes a finite line segment through the physics world. |
| [Ui](docs/api/ui/ui.md) | A scene's interface is one `voxel_ui` control tree: one `World` holding every control and theme, one interface inside it with a root control, the fallback theme, and the focus, hover and popup state that routing needs. |
| [Node](docs/api/ui/ui-node.md) | A control of an interface is a `Control` stored in the `World` arena and named by a `Node` handle. |
| [Ui types](docs/api/ui/ui-types.md) | `Color` is straight red, green, blue and alpha as `f32`, opaque white by default. |
| [Theme](docs/api/ui/ui-theme.md) | A `Theme` maps a control type and an item name to a value. |
| [Math](docs/api/core/math.md) | Small hand-rolled vector and matrix types in the `voxel_math` crate, which `voxel_engine` re-exports as `math`. |
| [Projection](docs/api/core/projection.md) | Projection matrices and the queries needed to recover the parameters that built them. |
| [Handle](docs/api/core/handle.md) | Everything a Scene owns is addressed by a handle rather than a reference or an index. |

## License

[MIT](LICENSE).
