# Voxel Engine

A Rust voxel game engine and the editor built on it. Keep the engine reusable:
engine code must never depend on the editor, or contain game-specific rules,
content, controls or scenes.

Read this file before changing the repository. It holds the rules. The
explanation of how the engine works lives in [docs](docs/), and architectural
detail belongs there, not here.

## Commands

```sh
make run   # Build and start the editor (cargo run --release -p voxel_editor)
make debug # Build and start a debug editor
make build # Build the editor without running it
make build TARGET=cli # Build the command-line front end (target/debug/voxel)
make env   # cargo install the CLI and the editor
make fmt   # cargo fmt --all
make lint  # cargo fmt --all --check and cargo clippy --workspace --all-targets -- -D warnings
make test  # cargo test --workspace
cargo build --workspace
cargo test -p voxel_editor                         # Headless editor tests
cargo test -p voxel_cli                            # Headless CLI tests
```

`make build` accepts exactly `TARGET=editor` (the default) and `TARGET=cli`.
Cargo commands run at the repository root, which is the Cargo workspace.
Requirements are in [docs/getting-started.md](docs/getting-started.md).

## Repository structure

```text
Cargo.toml   Cargo workspace root: members are crates/*; Cargo.lock, rustfmt.toml and clippy.toml sit beside it
crates/      The workspace members
docs/        Guides and the API reference
Makefile     Commands above
```

The crates, from the bottom up:

- Core: `voxel_math`, `voxel_slot` (generational handles), `voxel_tasks` (the
  physics worker pool), `voxel_image` (PNG), `voxel_vox` (the `.vox` parser),
  `voxel_input` (action maps and device state), `voxel_diagnostic` (profile
  recorder, `.vprof` captures, statistics), `voxel_platform` (directory
  watching, process memory), `voxel_core` (run options, frame timing and the
  frame loop that owns the order of a frame's phases).
- Simulation: `voxel_grid` (grid storage, stress, fracture, splitting),
  `voxel_physics` (bodies, broadphase, contacts, solver, islands, sleeping,
  queries; never owns a grid), `voxel_audio` and `voxel_audio_device`
  (mixer, spatialisation, zones; the cpal device and Symphonia decoders),
  `voxel_animation`, `voxel_particles`.
- Data: `voxel_document` (JSON, identifiers, properties, records, the file
  formats, game schema, asset metadata), `voxel_assets` (the typed asset
  library), `voxel_project` (project listing, asset index, scaffolding from
  `crates/voxel_project/templates`, behaviour sources, cargo build steps).
- Scene: `voxel_scene` (entity hierarchy, behaviour runtime, voxel bodies and
  destruction, realization, frame assembly, camera and light geometry) and
  `voxel_stage` (the live scene, `Stage`: component stores and adapters,
  physics, destruction, audio, animation and particle stepping; it is also the
  editor's preview scene).
- Presentation: `voxel_window` (winit), `voxel_render` (wgpu, WGSL, the
  interface pass, `Renderer`), `voxel_ui` (the game's control tree).
- Game-facing: `voxel_engine` (`App`, `Behavior`, `ComponentRegistry`,
  `Runtime`, `Simulation`, `run` and `RunOptions`, `desktop`; `Scene` is
  `voxel_stage::Stage`).
- Tools: `voxel_authoring` (documents, history, selection, commands, the
  editing rules and the session protocol), `voxel_cli` (the `voxel` binary),
  `voxel_gui` (the editor's UI toolkit) and `voxel_editor` (the editor binary
  and library).

Workspace membership is not dependency: no engine crate depends on
`voxel_authoring`, `voxel_cli`, `voxel_gui` or `voxel_editor`,
`voxel_authoring` depends only on engine crates, `voxel_cli` depends on
`voxel_authoring` and engine crates, `voxel_editor` depends on
`voxel_authoring`, `voxel_gui`, `voxel_stage` and engine crates, and a game
never depends on any of them.

The editor is described in [docs/editor.md](docs/editor.md), and the CLI in
[docs/cli.md](docs/cli.md).

No game lives in this repository. A game is a **project**: a directory of vox
models, prefabs and scenes, plus its own Cargo project that depends on the
`voxel_engine` crate, kept outside the repository and opened by the editor. The
editor has no play mode of its own: it launches the project's `game_executable`
as a separate process, so no game code is ever loaded into the editor. A project
without a `game_executable` cannot be played, and Play says so.

## Rules

- The dependency direction is always
  `editor -> voxel_authoring -> engine crates` and
  `voxel_cli -> voxel_authoring -> engine crates`, beside
  `game -> voxel_engine -> engine crates`, and never the reverse. The engine
  must not know about the editor. A higher layer may use a lower one; a lower
  layer must not know about a higher one. Adding a dependency upward, or between
  unrelated subsystems, is an architectural change. The layers are described in
  [docs/architecture.md](docs/architecture.md).
- winit, wgpu, cpal and symphonia types must never appear in the public API of
  `voxel_engine`. `Renderer` and the window are internal to the host that
  `voxel_engine` implements for the frame loop and must not reach a game.
- `voxel_grid`, `voxel_physics`, `voxel_audio`, `voxel_particles`,
  `voxel_animation`, `voxel_core` and `Simulation` stay usable without a window
  or graphics device, which is what keeps the tests headless. Audio opens no
  device unless asked: its null and offline backends mix into memory.
  `voxel_physics` is deterministic whatever its thread count: iterate in handle
  order, never in hash map order, and merge parallel work in index order. It
  keeps the operand order of every float expression and never fuses a multiply
  with an add, and it never owns a voxel grid. Destruction's orchestration lives
  in `voxel_scene`, which reads the step's impact samples and applies each
  fracture to bodies, entities and handles.
- Initialization failures must clean up what was created, log a useful message
  and return a nonzero exit code.
- The `RenderFrame` borrows the scene's storage instead of copying it, so
  `Scene::render_frame` runs after everything that can mutate the scene,
  including the user interface, and nothing may touch the scene between it and
  the draw. Creating or destroying a grid or body invalidates a frame built
  earlier. Entity removal during play therefore goes through
  `Scene::queue_destroy_entity`, and `Runtime::structural_boundary` is the
  single boundary after the user interface and before `render_frame` where
  destruction, spawning and scene replacement all happen; immediate
  `Scene::destroy_entity` is only for setup and teardown. The order is in
  [docs/architecture.md](docs/architecture.md).
- `Scene::resolve_transforms` and `Scene::apply_transform_interpolation` are the
  last two calls before `submit_scene_audio` and `render_frame`, in that order.
  Audio reads resolved poses and never mutates the scene. Setting an entity
  transform only marks its subtree dirty, so nothing may read a
  transform-consuming component without a resolve first, and interpolation may
  write render consumers only: never an entity transform, a cached global or a
  physics body.
- The renderer keeps one frame in flight: each frame waits for the GPU work of
  the one before, which is what the exposure meter, the GPU profile and the
  frame's own readbacks rely on. Any move to multiple frames in flight must
  revisit them.
- Crates from crates.io are allowed where a crate needs them, chiefly wgpu and
  winit and the crates around them (cpal, symphonia, bytemuck, pollster,
  raw-window-handle, arboard, rfd, x11rb, windows-sys, open, dirs), pinned by
  `Cargo.lock`; nothing else is fetched. Shaders are WGSL inside `voxel_render`,
  joined from shared parts when a pipeline is built. `cargo fmt --all --check`
  and `cargo clippy --workspace --all-targets -- -D warnings` stay clean, and
  every item is documented, private ones included.
- A game registers its component types in explicit code, through
  `ComponentRegistry`, so no behaviour registers itself as a side effect of
  being linked.
- The editor's interface is `voxel_gui`. Reusable controls (layout, text
  fields, drag values, sliders, combos, trees, tables, tabs, menus, the dock,
  popups, drag and drop, the canvas painter) belong in `voxel_gui`, which has no
  window or device and knows nothing of documents; widgets that know the
  editor's data (property rows over schemas, asset slots, the timeline, curve
  and gradient editors) belong in `voxel_editor`, built from `voxel_gui`
  primitives. `voxel_ui` stays the game's control tree, and the editor uses it
  only to preview an interface document; the two are never merged and the game
  never links `voxel_gui`. The editor runs its own loop on `voxel_window` and
  draws through `voxel_render::Renderer`; the engine hosts no editor interface,
  so a game shows no debug interface.
- Editor layers depend downwards only: panels -> viewport -> preview ->
  commands -> document. Panels read state and send `voxel_authoring` commands;
  they never mutate the document directly. The document, commands, history and
  selection live in `voxel_authoring`, headless and tested, which both the
  editor and the CLI use directly; `preview/` is editor-only code in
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
  directory; per-project editor state lives in `<project>/.voxel-editor/`, which
  is not committed.
- A game's user interface is the `voxel_ui` control tree, owned by the `Scene`,
  which draws itself into draw data that the renderer's interface pass replays:
  `ui.wgsl` in `voxel_render`, one pipeline and a glyph atlas the crate
  rasterises. `voxel_gui` stays the editor's surface, never a game's: a widget
  must never name a graphics backend, and the control tree stays laid out,
  themed and routed without a window or a device. It is built in code or
  authored as a `.ui` entity document, one `Interface` component per control;
  entity parentage is control parentage and `Scene::resolve_ui_hierarchy` is the
  one shared pass that applies it, so a new widget is one adapter and never a
  change to realization, the viewport or the document. The contracts are in
  [docs/ui.md](docs/ui.md).
- Do not add speculative subsystems before their contracts and responsibilities
  are defined. Keep commits and changes scoped.

## Conventions

- Document every item, private ones included, with a rustdoc comment in the
  style of the standard library: a summary line, then `# Errors`, `# Panics` and
  `# Safety` sections where they carry information. Function bodies contain no
  comments.
- Format with `cargo fmt --all` and the repository `rustfmt.toml`. Fix clippy
  diagnostics rather than allowing lints locally.
- Files, modules and functions use `snake_case`, types use `PascalCase`.
- Keep public APIs small and intentional. Prefer value types and stable handles
  over exposing ownership or backend details.
- Return `Result` for failure; do not panic on bad input or a failing device.

## Documentation

Changing a public item of `voxel_engine`, `voxel_stage` or another crate a game
uses means updating its page under `docs/api` in the same change. Adding a
public type means adding a page and linking it from `README.md`.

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
Create to add a folder, a scene, a prefab or a Rust behaviour. Drag nodes in the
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

Run `cargo test --workspace` (`cargo test -p voxel_editor` for the editor alone)
and `make lint` before finishing. Introduce focused tests alongside new
testable systems, keep them runnable without a window or graphics device, and
still do a validation-enabled run for rendering changes: a headless game run
with `WGPU_BACKEND=vulkan WGPU_VALIDATION=1` turns on wgpu's checks, which panic
on any error, and the Vulkan validation layer.
