# Voxel Engine

A C++23 voxel game engine and the Rust editor built on it. Keep the engine
reusable: engine code must never depend on the editor, or contain
game-specific rules, content, controls or scenes.

Read this file before changing the repository. It holds the rules. The
explanation of how the engine works lives in [docs](docs/), and architectural
detail belongs there, not here.

## Commands

```sh
make run   # Build and start the editor (cargo run --release -p voxel_editor)
make debug # Build and start a debug editor
make build # Build the editor without running it
make build TARGET=engine # Configure and build only the standalone C++ engine
make build TARGET=cli # Build the command-line front end with cargo (target/debug/voxel)
make env   # Build the CLI and the editor with cargo --release and put target/release on the PATH
make profile # Configure and build the engine with Tracy instrumentation
make fmt   # Format all first-party Rust and C++ files
make lint  # Check formatting, run clang-tidy, rustfmt and clippy
cargo fmt --all --check                            # Rust formatting
cargo clippy --workspace --all-targets -- -D warnings  # Rust lints
cargo test --workspace                             # Rust crate tests
cargo test -p voxel_editor                         # Headless editor tests
cargo build -p voxel_cli                           # The `voxel` command line
cargo test -p voxel_cli                            # Headless CLI tests
ctest --test-dir build/engine --output-on-failure  # Headless C++ engine tests
```

`make build` accepts exactly `TARGET=editor` (the default), `TARGET=engine`
and `TARGET=cli`.
Cargo commands run at the repository root, which is the Cargo workspace. The editor
and the CLI are Cargo crates with no CMake; the CMake build of `cpp/engine`
drives Cargo for `voxel_native` into its own build directory.
Build options and requirements are in [docs/getting-started.md](docs/getting-started.md).

## Repository structure

```text
Cargo.toml                Cargo workspace root: members are crates/*; Cargo.lock, rustfmt.toml and clippy.toml sit beside it
crates/                   The Cargo workspace members; cpp/engine/CMakeLists.txt links the engine's crates into one static library, voxel_native. The crates: voxel_math, voxel_vox (.vox parser), voxel_audio (the audio engine: WAV decoding, mixer, spatialisation, zones, world), voxel_diagnostic (interned profile names, the frame recorder, worker zone streams, the `.vprof` capture reader, statistics and trace export), voxel_input (action maps and the keyboard and mouse state they read), voxel_core (command line run options, frame timing, fixed-step planning and the frame loop, which owns the order of a frame's phases and calls the C++ host for each step that touches the window, scene, renderer or application), voxel_platform (directory watching on notify and process memory, with a null backend where a platform has none), voxel_audio_device (the cpal output device and the Symphonia FLAC, MP3 and Ogg Vorbis decoders), voxel_animation (clips, sampling, players, blending, events), voxel_document (JSON, identifiers, properties, entity records, the scene, prefab, UI, animation, particle, audio resource, game schema and project files, asset metadata, atomic file replacement and asset scans), voxel_project (the project listing and its watch, the asset index, the slot and loading bookkeeping of the asset library's cache, creating and deleting project files, new-project scaffolding, behaviour sources and build steps), voxel_authoring (open documents with their history and selection, commands, the editing rules over components, prefab overrides and nodes, the component registry and the session protocol), voxel_cli (the `voxel` binary: command table, parsing, dispatch, output formats and the commands), voxel_image (the PNG encoder), voxel_scene (the entity hierarchy: handles, parents, groups, activity, the destroy queue and the transform cache; the behaviour runtime: execution order, activation, event subscriptions, spawn requests and the callbacks that drive the behaviours' lifecycle; the table of voxel bodies, their colliders and the destruction pass of the physics step; the realization walk of an authored document; the assembly of the render frame; and the geometry of cameras, lights and the world volume), voxel_grid (voxel grid storage and the stress, fracture and splitting of destruction), voxel_physics (rigid and static bodies, broadphase, contacts, the soft step solver, islands, sleeping, continuous collision and the spatial queries; it never owns a voxel grid), voxel_tasks (the spinning worker pool the physics step runs on), voxel_slot (generational handles), voxel_ui (the game's control tree: the controls of every interface in one arena, anchors, minimum sizes and the containers, themes and their lookup, the widgets and what they do with an event, hover, capture, focus and popups, a TrueType reader and glyph atlas, and the draw list the renderer's interface pass replays, with the notifications each control raises), voxel_window (the winit window, its events, the cursor, the clipboard, file dialogs and the embedding of a child process's window), voxel_render (the wgpu device, swapchain and offscreen target, the world passes in WGSL, the interface pass and the `Renderer` facade that owns a device, a window or offscreen target, the world passes and the interface pass), voxel_gui (the editor's UI toolkit: elements, flex layout, input routing, text editing, the dock, menus, popups and the editor controls, drawn into a `voxel_ui` draw list with no window or device), voxel_particles (the headless, deterministic particle simulation: emitters, effects, weather fields and the collision trait), voxel_assets (the typed asset library: vox models with their material bands, prefabs, clips, particle effects and audio resources over the project's asset cache), voxel_stage (the live scene the editor previews: component stores and adapters, realization of documents, node bounds, particle stepping and the assembly of the render frame), voxel_editor (the editor: the `voxel_editor` binary and library, on voxel_gui, voxel_authoring, voxel_stage and the renderer) and voxel_native (the C ABI)

cpp/
  engine/
    include/voxel/          Public engine headers available to games
    assets/                 Vox model decoding over the Rust parser, the AssetLibrary whose cache bookkeeping and reference resolution run in Rust over typed values kept in C++, the PNG writer facade over the Rust encoder, the authored record model, the JSON scene, prefab, interface, animation, particle and audio files, the game schema and the project file read and written by the Rust document crate, asset metadata, the asset library, and the facades of the Rust project crate: the project tree, the asset index, project scaffolding, behaviour sources and build steps
    core/                   Engine startup and the host the Rust frame loop calls back into, over the Rust core crate, the facades of the Rust profiler and input crates, math, projection, slot map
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

Rust is the primary structure: the workspace and its crates sit at the root, and
`cpp/` is the compatibility tree of the C++ engine that links `voxel_native`
while C++ callers remain. `voxel_authoring`, `voxel_cli` and `voxel_editor` are
siblings of the engine crates in `crates/`. Workspace membership is not
dependency: no engine crate depends on `voxel_authoring`, `voxel_cli`,
`voxel_gui` or `voxel_editor`, `voxel_authoring` depends only on engine crates,
`voxel_cli` depends on `voxel_authoring` and engine crates, `voxel_editor`
depends on `voxel_authoring`, `voxel_gui`, `voxel_stage` and engine crates,
and a game never depends on any of them. `voxel_native` depends on none of
the three programs.

The editor is described in [docs/editor.md](docs/editor.md), and the CLI in
[docs/cli.md](docs/cli.md).

No game lives in this repository. A game is a **project**: a directory of vox
models, prefabs and scenes, plus its own CMake project that links the engine,
kept outside the repository and opened by the editor. The editor has no play
mode of its own: it launches the project's `game_executable` as a separate
process, so no game code is ever loaded into the editor. A project without a
`game_executable` cannot be played, and Play says so.

## Rules

- The dependency direction is always
  `editor -> voxel_authoring -> engine crates` and
  `voxel_cli -> voxel_authoring -> engine crates`, beside
  `game -> public engine API -> engine implementation -> platform/rendering drivers`,
  and never the reverse. The engine must not know about the editor. A higher layer may use a lower one; a lower layer must
  not know about a higher one. Adding a dependency upward, or between unrelated
  subsystems, is an architectural change. The layers are described in
  [docs/architecture.md](docs/architecture.md).
- Public headers live under `cpp/engine/include/voxel` and include only the
  standard library and each other. Internal headers stay beside their
  subsystem. winit, wgpu, cpal and symphonia types must never appear in the public API.
- The `Renderer` and `Window` facades and their bridges are an internal
  boundary. They must not reach the public API.
- `voxel`, `physics`, `audio`, `vfx` and `core` stay usable without a window or
  graphics device, which is what keeps the tests headless. Audio opens no
  device unless asked: its null and offline backends mix into memory. `physics` is
  deterministic whatever its thread count: iterate in handle order, never in
  hash map order, and merge parallel work in index order. The simulation lives in
  the Rust crate `voxel_physics`, which keeps the operand order of every float
  expression and never fuses a multiply with an add; `cpp/engine/physics` is only
  the facade whose bodies mirror Rust state. The voxel grid lives in the Rust
  crate `voxel_grid`, together with the stress, fracture and splitting of
  destruction; `cpp/engine/voxel` is the facade whose read copy of the cells and
  palette is refreshed from Rust, and `voxel_physics` never owns a grid.
  Destruction's orchestration stays in `scene.cpp`, which reads the step's
  impact samples and applies each fracture to bodies, entities and handles.
- Initialization failures must clean up what was created, log a useful message
  and return a nonzero exit code.
- `RenderFrame` points into the scene's storage instead of copying it, so
  `build_render_frame` runs after everything that can mutate the scene,
  including the user interface, and nothing may touch the scene between it and
  the draw. Creating or destroying a grid or body invalidates a frame built
  earlier. Entity removal during play therefore goes through
  `Scene::queue_destroy_entity`, and `SceneRuntime::structural_boundary` is the
  single boundary after the user interface and before `build_render_frame`
  where destruction, spawning and scene replacement all happen; immediate
  `Scene::destroy_entity` is only for setup and teardown. The order is in
  [docs/architecture.md](docs/architecture.md).
- `Scene::resolve_transforms` and `Scene::apply_transform_interpolation` are
  the last two calls before `submit_scene_audio` and `build_render_frame`, in
  that order. Audio reads resolved poses and never mutates the scene. Setting an
  entity transform only marks its subtree dirty, so nothing may read a
  transform-consuming component without a resolve first, and interpolation may
  write render consumers only: never an entity transform, a cached global or a
  physics body.
- The renderer keeps one frame in flight: each frame waits for the GPU work of
  the one before, which is what the exposure meter, the GPU profile and the
  frame's own readbacks rely on. Any move to multiple frames in flight must
  revisit them.
- Rust in the engine is a Cargo workspace at the repository root with its crates in `crates/`, linked as the one
  static library `voxel_native`, which is the only crate with a C ABI. The C++
  side owns every allocation: Rust receives inputs and fills structs and
  buffers C++ allocated, and no standard library object, exception or pointer
  to Rust memory crosses it. The workspace is built by Cargo from
  `cpp/engine/CMakeLists.txt`. Crates from crates.io are allowed where a crate
  needs them, chiefly wgpu and winit and the crates around them (cpal, symphonia, bytemuck,
  pollster, raw-window-handle, arboard, rfd, x11rb, windows-sys, open, dirs),
  pinned by `Cargo.lock`; nothing else is fetched. Shaders are WGSL inside
  `voxel_render`, joined from shared parts when a pipeline is built.
  `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` stay clean, and every
  item is documented, private ones included.
- Keep the engine independently configurable and buildable without the root
  project. Its project declaration, C++23 requirement, options, dependencies,
  warnings, sanitizers and static analysis stay in `cpp/engine/CMakeLists.txt`.
  The editor and the CLI are Cargo crates and build with
  `cargo build -p voxel_editor` and `cargo build -p voxel_cli`, with no CMake.
- The editor's interface is `voxel_gui`. Reusable controls (layout, text
  fields, drag values, sliders, combos, trees, tables, tabs, menus, the dock,
  popups, drag and drop, the canvas painter) belong in `voxel_gui`, which has no
  window or device and knows nothing of documents; widgets that know the
  editor's data (property rows over schemas, asset slots, the timeline, curve
  and gradient editors) belong in `voxel_editor`, built from `voxel_gui`
  primitives. `voxel_ui` stays the game's control tree, and the editor uses it
  only to preview an interface document; the two are never merged and the game
  never links `voxel_gui`. The editor runs its own loop on `voxel_window` and
  draws through `voxel_render::Renderer`; the engine hosts no editor
  interface, so a game shows no debug interface.
- Editor layers depend downwards only: panels -> viewport -> preview ->
  commands -> document. Panels read state and send `voxel_authoring` commands;
  they never mutate the document directly. The document, commands, history and
  selection live in the Rust crate `voxel_authoring`, headless and tested,
  which both the editor and the CLI use, and the editor calls it directly with
  no adapter or C ABI between them; `preview/` is editor-only code in
  `crates/voxel_editor/src/preview/` over `voxel_stage`. The CLI never depends
  on the editor and the editor never links the CLI.
- Adding support for a new engine subsystem in the editor means adding one
  folder under `crates/voxel_editor/src/subsystems/` and registering it in
  `register_builtin_subsystems` in `crates/voxel_editor/src/app/subsystem.rs`.
  It never means editing `viewport/` or `document/`; when it does, the
  contribution interfaces are wrong.
- Authored data is entities with component records, identified by persistent
  `Guid`s, in versioned JSON `.scene` and `.prefab` documents with committed
  `.meta` sidecars. Component types are registered with their schema, defaults,
  multiplicity and dependency rules, and realized through registered adapters;
  shared document, viewport and realization code carries no per-component-type
  switches. The contracts are in [docs/authoring.md](docs/authoring.md).
- Versions detect mismatch; they never imply compatibility. Do not add
  old-version readers, field aliases, coercions or migration chains: reject an
  incompatible file with a diagnostic naming the version found and required.
  Data whose schema is unavailable is preserved across a save, never deleted.
- Nothing the editor owns for its own sake is written into a project's source
  tree. Editor settings and the dock layout live in the per-user configuration
  directory; per-project editor state lives in `<project>/.voxel-editor/`,
  which is not committed.
- A game's user interface is the `voxel::ui` control tree, owned by the
  `Scene`, which lives in the Rust crate `voxel_ui` and draws itself into draw
  data that the renderer's interface pass replays: `ui.wgsl` in `voxel_render`, one
  pipeline and a glyph atlas the crate rasterises. `voxel_gui` stays the editor's surface, never a
  game's: a widget must never name a graphics backend, and the
  control tree stays laid out, themed and routed without a window or a
  device. It is built in code or authored as a `.ui`
  entity document, one `Interface` component per control; entity parentage is
  control parentage and `Scene::resolve_ui_hierarchy` is the one shared pass
  that applies it, so a new widget is one adapter and never a change to
  realization, the viewport or the document. The contracts are in
  [docs/ui.md](docs/ui.md).
- Do not add speculative subsystems before their contracts and
  responsibilities are defined. Keep commits and changes scoped.

## Conventions

- Use C++23 without compiler extensions.
- **Document every function** with a Doxygen-style comment (`@brief`, plus
  `@param`, `@return` and `@throws` where they carry information), once, at its
  declaration, or at its definition when it exists only in a `.cpp`. Function
  bodies contain no comments. The `} // namespace` closer clang-format emits is
  the only other permitted comment.
- Format first-party C++ with the repository `.clang-format`. Clang-tidy runs
  during normal builds when installed; fix its diagnostics rather than
  disabling checks locally.
- Files and directories use `snake_case`, types use `PascalCase`, functions and
  variables use `snake_case`.
- Keep public APIs small and intentional. Prefer value types and stable handles
  over exposing ownership or backend details.
- Compile with warnings enabled. Suppress warnings only around third-party
  code, with the smallest possible scope.

## Documentation

Changing a public header means updating its page under `docs/api` in the same
change. Adding a public type means adding a page and linking it from
`README.md`.

| Document | Contents |
| --- | --- |
| [docs/getting-started.md](docs/getting-started.md) | Requirements, build options, a minimal game |
| [docs/editor.md](docs/editor.md) | What the editor is, its layers, panels, dock, toolkit boundary, projects, and adding a subsystem |
| [docs/architecture.md](docs/architecture.md) | Layers, dependency direction, lifetime and error rules |
| [docs/rendering.md](docs/rendering.md) | Render passes, G-buffer, denoiser, GPU layouts, shaders |
| [docs/physics.md](docs/physics.md) | Fixed step, solver, broadphase, islands and sleeping |
| [docs/animation.md](docs/animation.md) | Clips, tracks, players, blending and animation events |
| [docs/audio.md](docs/audio.md) | Clips, voices, buses, spatialisation, zones and obstruction |
| [docs/particles.md](docs/particles.md) | Particle effects and emitters, emission timing, collision, sub emitters, lighting and volumetric smoke |
| [docs/authoring.md](docs/authoring.md) | Entities, components, scenes, prefabs, identity, saving, behaviour lifecycle |
| [docs/ui.md](docs/ui.md) | The game's control tree, anchors, containers, themes, drawing and input routing, and where `voxel_gui` begins |
| [docs/cli.md](docs/cli.md) | The `voxel` command: addressing, commands, output, exit codes, attached sessions |
| [docs/profiling.md](docs/profiling.md) | CPU and GPU zones, counters, `.vprof` captures, the Profiler panel, `voxel profile` |
| [docs/api/](docs/api/) | Reference for every public type |

## Verification

Build and run with `make run`, then open a project directory: any folder with a
`project.voxel` file beside its `.vox` models, `.prefab` hierarchies and
`.scene` levels. The editor opens with the hierarchy and the project on the
left, the inspector on the right, the console, animation and profiler tabs
along the bottom and the viewport between them, the live scene drawn into the
open middle of the dock.

The project panel browses the project's folders and every file in them, not
only assets. Double-click a model to add an entity with a voxel model
component, double-click a scene or prefab to open it as a document, and use
Create to add a folder, a scene, a prefab or a C++ behaviour. Drag nodes in the
hierarchy to reparent them, and drag the coloured gizmo axes to move and rotate
the selection, watching the change land in the viewport as it is dragged. Add
Component adds a light, a camera, voxel physics or a game behaviour; adding one
pulls in its prerequisites as a single undo entry. Ctrl+Z undoes one whole drag,
not a frame of it, and the tab title's asterisk clears on save. Editing a `.vox`
file in another program reloads it in the editor without switching windows.

Nothing simulates while authoring: `voxel_stage` keeps physics, audio and
animation components as inert data, so a dynamic voxel body stays exactly where
it is placed, an authored audio source makes no sound and a clip only moves
entities when the Animation panel scrubs it. Preview playback in the inspector
and the Project panel is the editor's own mixer. Particles are the exception:
they write nothing back to the document, so a `voxel.particle_emitter` previews
live in the viewport, updating as its `.particles` effect is edited in the
Particle Effect panel. Game behaviours are inert authored data in the editor;
no game code runs in its process.

Play is Save and Play: it saves the selected scene and any dirty prefab
documents, then launches the program named by the project's `game_executable`
as a separate process in the asset root, passing `--scene <path>`,
with its output drained into the console panel. Cancelling a save, or any save
failure, cancels Play. Build and Play builds the project, re-exports its game
schema through `--voxel-export-schema` and then launches; plain Play refuses
when the exported schema does not match the built executable. On Windows, and on Linux under X11, that process's window is parked over the Game tab, so it
appears inside the editor while remaining its own process: it keeps its own
swapchain, a crash there leaves the editor and its unsaved work intact, and
switching back to the Scene tab hides it without stopping it. Switching
between the Scene and Game tabs must not flicker, and the editor stays usable
throughout. Stop ends the process and the console reports its exit code.

Resize the window repeatedly, minimize and restore it, Alt-Tab away and back,
then close it. The process must exit cleanly with no wgpu validation errors.

Check a rendering or interface change without a display or a pointer by
capturing it headlessly, then read the PNG:
`cargo run -p voxel_editor -- <project> --capture out.png --frames 6 --size 1600x900`
renders the editor offscreen. `--scene`, `--select`, `--tool`, `--game-tab`,
`--effect`, `--clip`, `--show settings|project|quit` and `--scale` open a scene,
select a node, pick a tool, show the Game tab, open a particle effect or a
clip, open a dialog and set the display scale. Write captures to a git-ignored
`build/` directory, never to `/tmp`.

Build the CLI with `make build TARGET=cli` (`cargo build -p voxel_cli`) and check it against a project:
`voxel help`, `voxel scene tree <scene>` and `voxel component types` read,
`voxel entity create` and `voxel component set` write one undo entry each, and
`--dry-run` applies nothing. With the editor open on the same project,
`voxel session list` finds it and `--attach` lands the edit in the human's
viewport and undo stack instead of on disk; **Project, Allow attached
sessions** turns that off and the status bar says so.

Run `cargo test --workspace` (`cargo test -p voxel_editor` for the editor alone),
`ctest --test-dir build/engine --output-on-failure` after
`make build TARGET=engine`, and `make lint` before finishing. Introduce
focused tests alongside new testable systems, keep them runnable without a
window or graphics device, and still do a validation-enabled run for rendering
changes: a headless game run with `WGPU_BACKEND=vulkan WGPU_VALIDATION=1` turns
on wgpu's checks, which panic on any error, and the Vulkan validation layer.

`make profile` builds the engine with Tracy instrumentation.
