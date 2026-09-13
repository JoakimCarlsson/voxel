# Voxel Engine

A C++23 voxel game engine, an editor built on it, and a separate demo game.
Keep the engine reusable: engine code must never depend on the game or the
editor, or contain game-specific rules, content, controls or scenes.

Read this file before changing the repository. It holds the rules. The
explanation of how the engine works lives in [docs](docs/), and architectural
detail belongs there, not here.

## Commands

```sh
make run   # Configure, build, and start the game
make editor # Configure, build, and start the editor
make build # Configure and build the game without running it
make build TARGET=engine # Configure and build only the standalone engine
make build TARGET=editor # Configure and build only the standalone editor
make profile # Configure and run a Tracy-instrumented RelWithDebInfo build
make fmt   # Format all first-party C++ files
make lint  # Check formatting and run clang-tidy
ctest --test-dir build/debug --output-on-failure  # Headless tests
```

`make build` accepts exactly `TARGET=game` (the default), `TARGET=engine` and
`TARGET=editor`.
Build options and requirements are in [docs/getting-started.md](docs/getting-started.md).

## Repository structure

```text
engine/
  include/voxel/          Public engine headers available to games
  assets/                 Vox model reading, prefab data and files, the asset library
  core/                   Engine startup, frame loop, frame statistics, math, projection, slot map
  scene/                  Camera, lights, Scene, entity transforms, and the per-frame RenderFrame snapshot
  voxel/                  VoxelGrid storage
  physics/                Rigid bodies, box collision, contact solver, islands
  renderer/               RenderFrame types, GPU layouts, render targets, passes
  shaders/                GLSL sources and includes compiled to SPIR-V by glslc
  platform/sdl/           Window creation and native event handling through SDL3
  drivers/vulkan/         Vulkan device, swapchain, depth attachment, sync, VMA
  ui/imgui/               Dear ImGui context and its SDL3 and Vulkan backends
  tests/                  Headless engine tests (voxel_engine_tests, CTest)
  CMakeLists.txt          Standalone project for the voxel_engine library

game/
  src/                    The game executable and, later, game-specific code
  CMakeLists.txt          The executable that links voxel::engine

editor/
  src/app/                Editor app, panel registry, actions, shortcuts, settings, theme
  src/document/           Document, command, history, selection, prefab editing
  src/preview/            Document to Scene, node and entity index, editor camera
  src/viewport/           Viewport, ray picking, tool dispatch, transform gizmo
  src/panels/             Hierarchy, inspector, assets, console, property rows, search
  src/subsystems/         One folder per engine subsystem being authored
  src/run/                Launching the game as a separate process
  tests/                  Headless editor tests (voxel_editor_tests, CTest)
  CMakeLists.txt          Standalone project for voxel_editor_lib and voxel_editor
```

The editor is described in [docs/editor.md](docs/editor.md). List editor
sources explicitly in `editor/CMakeLists.txt`; they are not globbed.

## Rules

- The dependency direction is always
  `game or editor -> public engine API -> engine implementation -> platform/rendering drivers`,
  and never the reverse. The editor must not link `game/` or know about it, and
  the engine must not know about either. A higher layer may use a lower one; a lower layer must
  not know about a higher one. Adding a dependency upward, or between unrelated
  subsystems, is an architectural change. The layers are described in
  [docs/architecture.md](docs/architecture.md).
- Public headers live under `engine/include/voxel` and include only the
  standard library and each other. Internal headers stay beside their
  subsystem. SDL and Vulkan types must never appear in the public API.
- `RendererVulkanInterop`, `FramePasses` and the recorder callbacks are an
  internal interop boundary. They must not reach the public API.
- `voxel`, `physics` and `core` stay usable without a window or graphics
  device, which is what keeps the tests headless. `physics` is
  single-threaded and deterministic: iterate in handle order, never in hash
  map order.
- Initialization failures must clean up what was created, log a useful message
  and return a nonzero exit code.
- `RenderFrame` points into the scene's storage instead of copying it, so
  `build_render_frame` runs after everything that can mutate the scene,
  including the user interface, and nothing may touch the scene between it and
  the draw. Creating or destroying a grid or body invalidates a frame built
  earlier. Entity removal during play therefore goes through
  `Scene::queue_destroy_entity` and is flushed at the single boundary after the
  user interface and before `build_render_frame`; immediate
  `Scene::destroy_entity` is only for setup and teardown. The order is in
  [docs/architecture.md](docs/architecture.md).
- `Scene::resolve_transforms` and `Scene::apply_transform_interpolation` are
  the last two calls before `build_render_frame`, in that order. Setting an
  entity transform only marks its subtree dirty, so nothing may read a
  transform-consuming component without a resolve first, and interpolation may
  write render consumers only: never an entity transform, a cached global or a
  physics body.
- The renderer keeps one frame in flight, which is the only reason host writes
  and descriptor rebuilds during recording are safe. Any move to multiple
  frames in flight must revisit every host write.
- Keep the engine independently configurable and buildable without the root
  project, `game/` or `editor/`. Its project declaration, C++23 requirement,
  options, dependencies, warnings, sanitizers and static analysis stay in
  `engine/CMakeLists.txt`. The editor is standalone the same way: configuring
  `editor/` alone pulls the engine in as a subdirectory.
- There is exactly one Dear ImGui context and one window, and the engine
  creates both. An application never creates a context or vendors its own copy
  of Dear ImGui; it configures the engine's through `App::configure_ui` and
  opts the engine's own heads-up display and debug panel out through
  `App::has_engine_hud` and `App::has_engine_debug_panel`.
- Editor layers depend downwards only: panels -> viewport -> preview ->
  commands -> document. Panels read state and issue commands; they never mutate
  the document directly. `document/` and `preview/` stay headless and tested.
- Adding support for a new engine subsystem in the editor means adding one
  folder under `editor/src/subsystems/` and registering it in
  `register_builtin_subsystems`. It never means editing `viewport/` or
  `document/`; when it does, the contribution interfaces are wrong.
- Nothing the editor owns for its own sake is written into a project's source
  tree. Editor settings and the dock layout live in the per-user configuration
  directory; per-project editor state lives in `<project>/.voxel-editor/`,
  which is not committed.
- Do not add speculative subsystems before their contracts and
  responsibilities are defined. Keep commits and changes scoped.

## Conventions

- Use C++23 without compiler extensions.
- **Write no comments in code**, not even documentation comments. The only
  permitted comment is the `} // namespace` closer clang-format emits.
  Contracts belong in names, types, tests and [docs](docs/).
- Format first-party C++ with the repository `.clang-format`. Clang-tidy runs
  during normal builds when installed; fix its diagnostics rather than
  disabling checks locally.
- Files and directories use `snake_case`, types use `PascalCase`, functions and
  variables use `snake_case`.
- Keep public APIs small and intentional. Prefer value types and stable handles
  over exposing ownership or backend details.
- Compile with warnings enabled. Suppress warnings only around third-party
  code, with the smallest possible scope.
- Units, axes, depth convention and light units are in
  [docs/conventions.md](docs/conventions.md). Follow them rather than inventing
  a local convention.

## Documentation

Changing a public header means updating its page under `docs/api` in the same
change. Adding a public type means adding a page and linking it from
`README.md`.

| Document | Contents |
| --- | --- |
| [docs/getting-started.md](docs/getting-started.md) | Requirements, build options, a minimal game |
| [docs/editor.md](docs/editor.md) | What the editor is, its layers, projects, and adding a subsystem |
| [docs/architecture.md](docs/architecture.md) | Layers, dependency direction, lifetime and error rules |
| [docs/rendering.md](docs/rendering.md) | Render passes, G-buffer, denoiser, GPU layouts, shaders |
| [docs/conventions.md](docs/conventions.md) | Units, handedness, light units, code conventions |
| [docs/physics.md](docs/physics.md) | Fixed step, solver, broadphase, islands and sleeping |
| [docs/api/](docs/api/) | Reference for every public type |

## Verification

Build and run with `make run`. The demo scene shows a grey voxel floor under a
gradient sky with one static block per material band standing on it, left to
right in band order, ending in an orange block with a nonzero `emissive` that
reads visibly brighter than the rest. Glass and ice show a tight specular
highlight where the sun's mirror direction lines up; the three metal bands read
as sky-tinted metal rather than black. The floor is 12.8 m square. Voxel crates
spawned from the debug panel's Game tab drop inside green collider
wireframes, tumble, settle without jitter and fall asleep, the wireframes
turning grey as they do; the Stats tab's Physics section shows the awake count
reach zero. The debug panel is anchored to the right edge with its Stats,
Physics and Game tabs: every draw view, pause and single step, the solver
sliders and the per-body table naming each rigid and static body's owning
entity beside its island and sleep state sit on the Physics tab, and the spawn
buttons on the Game tab. The Stats tab's Scene section reports the
entity count, which rises as crates are spawned and as they split, plus the
queued-entity and recent-change counts and the dirty, resolved and interpolated
transform counts. Those transform counts read zero while the camera is still
and nothing has moved, and the resolved count matches the moved subtree's size
when something has. Pressing F drops a row of five unbreakable cubes, G
stacks six of them, Space throws a plastic one, and I toggles render-pose
interpolation, which the
Physics tab also has a checkbox for: with it off the cubes visibly step once
per fixed step, with it on the same motion is smooth while the collider
wireframes, the per-body table and pointer ray casts are unchanged. Pointing at a crate and pressing X
queues its entity for destruction: the crate stays visible and simulated for
the rest of that frame, the queued count reads one and the change count rises,
and the crate is gone on the next frame with no flicker, no validation error
and no crash. Spawned
crates are real voxel bodies, so they render as well as simulate, up to the
renderer's 64-grid limit. The block casts
a soft sun shadow, a warm point light pools on the floor beside it, and noise
settles within about half a second while the camera is still. Resize the window
repeatedly, minimize and restore it, Alt-Tab away and back, then close it. The
process must exit cleanly with no AddressSanitizer report and no Vulkan
validation errors.

The editor opens with the hierarchy and assets on the left, the inspector on
the right, the console along the bottom and the viewport between them, drawn
over the live scene. Open a project directory, and its `.vox` and `.prefab`
files appear in the assets panel; double-click a model to add it, drag nodes in
the hierarchy to reparent them, drag the coloured gizmo axes to move and rotate
the selection, and watch the change land in the viewport as it is dragged.
Ctrl+Z undoes one whole drag, not a frame of it, and the tab title's asterisk
clears on save. Editing a `.vox` file in another program and returning to the
editor reloads it. Play launches the game as a separate process with its
output in the console panel, and the editor stays usable while it runs.

Run `ctest --test-dir build/debug --output-on-failure` after `make build`, and
`make lint` before finishing. Introduce focused tests alongside new testable
systems, keep them runnable without a window or graphics device, and still do a
validation-enabled run for rendering changes.

The debug panel is on by default and F3 toggles it. `make profile`
builds with Tracy instrumentation; the Stats tab reports whether a Tracy client
is connected.
