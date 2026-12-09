# AGENTS.md

Instructions for coding agents working on this repository. Humans start with
[README.md](README.md); how the engine works is in [docs/](docs/). This file
holds only what an agent needs to change the code safely.

## Project

A voxel game engine and its editor, in Rust (1.100 or newer), as one Cargo
workspace at the repository root with its members in `crates/`. Rendering is
wgpu with WGSL shaders, windowing is winit, audio is cpal and Symphonia.

No game lives here. A game is a **project** outside the repository: `.vox`
models, `.prefab` and `.scene` documents, a `project.voxel` file, and its own
Cargo crate depending on `voxel_engine`. The editor opens a project and runs
its `game_executable` as a separate process; no game code is ever loaded into
the editor, and a project without a `game_executable` cannot be played.

## Commands

Run from the repository root.

```sh
make build                 # Build the editor (TARGET=editor, the default)
make build TARGET=cli      # Build the CLI: target/debug/voxel
make run                   # Build and start the editor in release mode
make debug                 # Build and start a debug editor
make fmt                   # cargo fmt --all
make lint                  # cargo fmt --all --check and clippy --workspace --all-targets -D warnings
make test                  # cargo test --workspace
cargo test -p voxel_editor # Headless editor tests
cargo test -p voxel_cli    # Headless CLI tests
make env                   # cargo install the CLI and the editor
```

`make build` accepts exactly `TARGET=editor` and `TARGET=cli`. Before
finishing any change, `make lint` and `make test` must pass.

## Crates

Bottom to top; a crate may use the layers below it, never above.

- Core: `voxel_math`, `voxel_slot` (generational handles), `voxel_tasks`
  (worker pool of physics and the gas solver), `voxel_image` (PNG),
  `voxel_vox` (`.vox` parser), `voxel_input`, `voxel_diagnostic` (profiler,
  `.vprof`), `voxel_platform`
  (directory watching, process memory), `voxel_core` (run options, frame
  timing, the frame loop and the order of its phases).
- Simulation: `voxel_grid` (storage, stress, fracture, splitting),
  `voxel_physics`, `voxel_audio`, `voxel_audio_device` (cpal, Symphonia),
  `voxel_animation`, `voxel_particles`.
- Data: `voxel_document` (JSON, ids, records, file formats, game schema, asset
  metadata), `voxel_assets` (typed asset library), `voxel_project` (listing,
  asset index, templates in `crates/voxel_project/templates`, cargo builds).
- Scene: `voxel_scene` (hierarchy, behaviour runtime, voxel bodies and
  destruction, realization, frame assembly) and `voxel_stage` (`Stage`, the
  live scene, also the editor's preview).
- Presentation: `voxel_window` (winit), `voxel_render` (wgpu, WGSL,
  `Renderer`), `voxel_ui` (the game's control tree).
- Game-facing: `voxel_engine` (`App`, `Behavior`, `ComponentRegistry`,
  `Runtime`, `Simulation`, `run`, `RunOptions`, `desktop`; `Scene` is
  `voxel_stage::Stage`). The only crate a game depends on.
- Tools: `voxel_authoring` (documents, history, selection, commands, session
  protocol), `voxel_cli` (the `voxel` binary), `voxel_gui` (the editor's UI
  toolkit), `voxel_editor` (the editor).

Allowed dependency directions, and no others:

```text
game          -> voxel_engine    -> engine crates
voxel_editor  -> voxel_authoring -> engine crates   (plus voxel_gui, voxel_stage)
voxel_cli     -> voxel_authoring -> engine crates
```

No engine crate depends on `voxel_authoring`, `voxel_cli`, `voxel_gui` or
`voxel_editor`. The CLI and editor never depend on each other. Details:
[docs/architecture.md](docs/architecture.md).

## Code style

- Document every item, private ones included, with standard-library-style
  rustdoc: a summary line, then `# Errors`, `# Panics`, `# Safety` where they
  carry information. No comments inside function bodies.
- `snake_case` for files, modules and functions; `PascalCase` for types.
- Format with `cargo fmt --all` and the repository `rustfmt.toml`. Fix clippy
  diagnostics; never `#[allow]` them locally.
- Return `Result` for failure. Never panic on bad input or a failing device.
- Keep public APIs small. Prefer value types and stable handles over exposing
  ownership or backend details.
- Initialization failures clean up what they created, log a useful message and
  exit nonzero.

## Architecture rules

Engine boundaries:

- The engine knows nothing of the editor and holds no game-specific rules,
  content, controls or scenes.
- winit, wgpu, cpal and symphonia types never appear in `voxel_engine`'s
  public API. `Renderer` and the window never reach a game.
- `voxel_grid`, `voxel_physics`, `voxel_audio`, `voxel_particles`,
  `voxel_animation`, `voxel_core` and `Simulation` work without a window or
  GPU. Audio opens no device unless asked; its null and offline backends mix
  into memory.
- `voxel_physics` is deterministic at any thread count: iterate in handle
  order, never hash map order; merge parallel work in index order; keep the
  operand order of every float expression; never fuse a multiply with an add.
  It never owns a voxel grid. Destruction is orchestrated in `voxel_scene`.

Frame order ([docs/architecture.md](docs/architecture.md)):

- `RenderFrame` borrows scene storage, so `Scene::render_frame` runs after
  everything that mutates the scene, UI included, and nothing touches the
  scene between it and the draw. Creating or destroying a grid or body
  invalidates an earlier frame.
- During play, remove entities with `Scene::queue_destroy_entity`.
  `Runtime::structural_boundary`, after the UI and before `render_frame`, is
  the only place destruction, spawning and scene replacement happen.
  `Scene::destroy_entity` is for setup and teardown only.
- `Scene::resolve_transforms` then `Scene::apply_transform_interpolation` are
  the last calls before `submit_scene_audio` and `render_frame`. Setting a
  transform only marks its subtree dirty, so resolve before reading any
  transform-consuming component. Interpolation writes render consumers only,
  never an entity transform, cached global or physics body. Audio reads
  resolved poses and never mutates the scene.
- The renderer keeps one frame in flight; the exposure meter, GPU profile and
  readbacks rely on it. Changing that means revisiting them.

Authored data ([docs/authoring.md](docs/authoring.md)):

- Entities with component records, identified by persistent `Guid`s, in
  versioned JSON `.scene` and `.prefab` documents with committed `.meta`
  sidecars. Component types register schema, defaults, multiplicity and
  dependencies, and are realized through registered adapters. Shared document,
  viewport and realization code has no per-component-type switches.
- Games register components in explicit code through `ComponentRegistry`,
  never as a side effect of linking.
- Versions detect mismatch, never imply compatibility. No old-version readers,
  field aliases, coercions or migrations: reject with a diagnostic naming the
  version found and required. Data whose schema is unavailable survives a save.

Editor ([docs/editor.md](docs/editor.md)):

- The editor UI is `voxel_gui`: reusable controls with no window, device or
  document knowledge. Widgets that know editor data live in `voxel_editor`,
  built from `voxel_gui` primitives. The editor runs its own loop on
  `voxel_window` and draws through `voxel_render::Renderer`; a game shows no
  debug interface and never links `voxel_gui`.
- Editor layers depend downwards: panels -> viewport -> preview -> commands ->
  document. Panels read state and send `voxel_authoring` commands; they never
  mutate the document. `preview/` lives in `crates/voxel_editor/src/preview/`
  over `voxel_stage`.
- A new engine subsystem in the editor is one folder under
  `crates/voxel_editor/src/subsystems/`, registered in
  `register_builtin_subsystems` in `crates/voxel_editor/src/app/subsystem.rs`.
  Needing to edit `viewport/` or `document/` means the interfaces are wrong.
- The editor writes nothing of its own into a project's source tree. Settings
  and dock layout go in the per-user config directory; per-project state in
  `<project>/.voxel-editor/`, which is not committed.

Game UI ([docs/ui.md](docs/ui.md)):

- A game's UI is the `voxel_ui` control tree owned by the `Scene`, replayed by
  the renderer's interface pass (`ui.wgsl`, one pipeline, a glyph atlas). It is
  laid out, themed and routed without a window or device, and never names a
  graphics backend. `voxel_ui` and `voxel_gui` are never merged; the editor
  uses `voxel_ui` only to preview `.ui` documents.
- `.ui` documents hold one `Interface` component per control; entity parentage
  is control parentage, applied by `Scene::resolve_ui_hierarchy`. A new widget
  is one adapter, never a change to realization, the viewport or the document.

## Boundaries

Always:

- Keep `make lint` and `make test` clean, and add focused headless tests with
  new testable systems.
- Update the page under `docs/api` when changing a public item of a crate a
  game uses (`voxel_engine`, `voxel_stage` and the crates they expose). A new
  public type gets a page linked from `README.md`.
- Keep changes and commits scoped to one purpose.

Ask first:

- Any new crates.io dependency. Allowed today: wgpu, winit, cpal, symphonia,
  bytemuck, pollster, raw-window-handle, arboard, rfd, x11rb, windows-sys,
  open, dirs, pinned by `Cargo.lock`.
- Any new dependency edge between workspace crates, which is an architectural
  change.
- A new subsystem whose contract and responsibilities are not yet defined.

Never:

- Add an upward dependency or an engine dependency on a tool crate.
- Write build output, captures or scratch files to `/tmp`; use the
  git-ignored `build/` directory.
- Add a shader outside `voxel_render` or in a language other than WGSL.

## Verifying changes

- Rendering or editor UI: capture offscreen, then look at the PNG.
  `cargo run -p voxel_editor -- <project> --capture build/out.png --frames 6 --size 1600x900`.
  Options: `--scene`, `--select`, `--tool`, `--game-tab`, `--effect`, `--clip`,
  `--show settings|project|publish|quit`, `--scale`.
- Rendering: also run a headless game with
  `WGPU_BACKEND=vulkan WGPU_VALIDATION=1`, which panics on any wgpu error and
  enables the Vulkan validation layer.
- CLI: `make build TARGET=cli`, then against a project: `voxel help`,
  `voxel scene tree <scene>` and `voxel component types` read;
  `voxel entity create` and `voxel component set` write one undo entry each;
  `--dry-run` applies nothing. With the editor open, `voxel session list`
  finds it and `--attach` sends edits to its viewport and undo stack, unless
  Project, Allow attached sessions is off.
- Editor by hand (`make run`, open a project folder): expected behaviour,
  including that nothing simulates while authoring except particle preview,
  how Play and Build and Play launch the game, and the resize, minimize and
  close checks that must end with no wgpu validation errors, is described in
  [docs/editor.md](docs/editor.md).
