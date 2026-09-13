# Voxel Engine

A C++23 voxel game engine and the editor built on it. Keep the engine
reusable: engine code must never depend on the editor, or contain
game-specific rules, content, controls or scenes.

Read this file before changing the repository. It holds the rules. The
explanation of how the engine works lives in [docs](docs/), and architectural
detail belongs there, not here.

## Commands

```sh
make run   # Configure, build, and start the editor
make debug # Configure, build, and start a debug editor
make build # Configure and build the editor without running it
make build TARGET=engine # Configure and build only the standalone engine
make profile # Configure and run a Tracy-instrumented RelWithDebInfo build
make fmt   # Format all first-party C++ files
make lint  # Check formatting and run clang-tidy
ctest --test-dir build/editor --output-on-failure  # Headless tests
```

`make build` accepts exactly `TARGET=editor` (the default) and
`TARGET=engine`.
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

No game lives in this repository. A game is a **project**: a directory of vox
models, prefabs and levels kept outside the repository, which the editor opens.
The editor plays a scene by launching its own binary with `--play`, so running a
project never depends on a game-specific executable being built here.

## Rules

- The dependency direction is always
  `editor -> public engine API -> engine implementation -> platform/rendering drivers`,
  and never the reverse. The engine must not know about the editor. A higher layer may use a lower one; a lower layer must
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
  project or `editor/`. Its project declaration, C++23 requirement,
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

Build and run with `make run`, then open a project directory: any folder with a
`project.voxel` file beside its `.vox` models and `.prefab` scenes. The editor
opens with the hierarchy and assets on the left, the inspector on the right, the
console along the bottom and the viewport between them, drawn over the live
scene.

The project's `.vox` and `.prefab` files appear in the assets panel.
Double-click a model to add it, drag nodes in the hierarchy to reparent them,
drag the coloured gizmo axes to move and rotate the selection, and watch the
change land in the viewport as it is dragged. Ctrl+Z undoes one whole drag, not
a frame of it, and the tab title's asterisk clears on save. Editing a `.vox`
file in another program and returning to the editor reloads it.

Nothing simulates while authoring: give a voxel node a dynamic body and it stays
exactly where it is placed, because `App::simulates_physics` is false for the
editor and the fixed-step block is skipped entirely.

Play launches the program named by the project's `game_executable` as a
separate process, passing `--project <asset root>` and `--scene <path>`, with
its output drained into the console panel. A project without a
`game_executable` cannot be played, and Play says so: the editor contains no
game code and never runs a scene itself. On Windows that process's window is parked over the Game panel,
so it appears inside the editor while remaining its own process: it keeps its
own swapchain, a crash there leaves the editor and its unsaved work intact, and
switching back to the Scene panel hides it without stopping it. Switching
between the Scene and Game panels must not flicker, and the editor stays usable
throughout. Stop ends the process and the console reports its exit code.

Resize the window repeatedly, minimize and restore it, Alt-Tab away and back,
then close it. The process must exit cleanly with no AddressSanitizer report and
no Vulkan validation errors.

Run `ctest --test-dir build/editor --output-on-failure` after `make build`, and
`make lint` before finishing. Introduce focused tests alongside new testable
systems, keep them runnable without a window or graphics device, and still do a
validation-enabled run for rendering changes.

The engine's heads-up display and debug panel are opt-out through
`App::has_engine_hud` and `App::has_engine_debug_panel`; the editor turns both
off and owns the whole surface. `make profile` builds with Tracy
instrumentation.
