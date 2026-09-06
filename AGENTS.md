# Voxel Engine

This repository contains a C++23 voxel game engine and a separate game built
on top of it. Keep the engine reusable: engine code must never depend on the
game or contain game-specific rules, content, controls, or scenes.

Read this file before changing the repository. Update it when an architectural
rule changes, but do not duplicate details that are already enforced clearly by
the build or type system.

## Command

```sh
make run   # Configure, build, and start the game
make build # Configure and build the game without running it
make build TARGET=engine # Configure and build only the standalone engine
make fmt   # Format all first-party C++ files
make lint  # Check formatting and run clang-tidy
```

`make run` configures a Debug build with CMake and Ninja, builds the game, and
starts it. Running requires a Vulkan 1.3-capable driver and the Vulkan SDK. The
first configure downloads the pinned SDL3, Vulkan-Hpp, and VMA dependencies.
`make build` defaults to `TARGET=game`; its accepted targets are exactly `game`
and `engine`.

Profiling is off by default. Configure with `-DVOXEL_ENABLE_PROFILER=ON` to
instrument the engine for Tracy; `-DVOXEL_ENABLE_IMGUI=OFF` compiles the
interface out. Both leave `voxel::run` unchanged.

## Repository structure

```text
engine/
  include/voxel/          Public engine headers available to games
  core/                   Engine startup, lifetime, and top-level coordination
  platform/sdl/           Window creation and native event handling through SDL3
  drivers/vulkan/         Vulkan device, swapchain, synchronization, and VMA
  ui/imgui/               Dear ImGui context and its SDL3 and Vulkan backends
  CMakeLists.txt          Standalone project for the voxel_engine library

game/
  src/                    The game executable and, later, game-specific code
  CMakeLists.txt          The executable that links voxel::engine
```

The dependency direction is always:

```text
game -> public engine API -> engine implementation -> platform/rendering drivers
```

Dependencies must not point in the opposite direction. Public headers belong
under `engine/include/voxel`; internal headers stay beside their subsystem. Do
not expose SDL or Vulkan types through the public engine API unless a future
feature genuinely requires a native interop boundary.

The engine must remain independently configurable and buildable without the
root project or `game/`:

```sh
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```

Keep the engine's project declaration, C++23 target requirement, options,
dependency setup, warnings, sanitizers, and static-analysis integration inside
`engine/CMakeLists.txt`. The root CMake project is only a workspace that composes
the engine and game.

## Current foundation

The current milestone intentionally does only the following:

- Initialize SDL video and create a resizable, high-density Vulkan window.
- Initialize Vulkan, select a presentation-capable device, and create VMA.
- Maintain a swapchain and present a frame cleared through a dynamic rendering
  color attachment pass.
- Host a Dear ImGui context whose draw data is recorded inside that pass.
- Compile out, or emit, Tracy CPU and GPU instrumentation.
- Survive resize, minimize, restore, and focus transitions.
- Tear every resource down in the correct order without leaks or validation
  errors.

There is no gameplay framework, scene system, voxel storage, physics system,
first-party shader pipeline, or public per-frame callback yet. The engine draws
no interface of its own; `UiImgui` only owns the context and its backends. Do not introduce one as a
side effect of unrelated work.

## Engine layers

Grow the engine in explicit layers. A higher layer may use a lower layer; a
lower layer must not know about a higher one.

```text
game
scene / gameplay-facing engine API
simulation              ui
physics                 rendering
voxel / geometry        renderer resources and passes
platform                graphics driver
core
```

- `core` owns generally useful primitives, diagnostics, time, identifiers, and
  allocation policies. It must not know about gameplay or graphics APIs.
- `platform` owns windows, events, input devices, clocks, and other OS-facing
  services. SDL-specific details remain private to its backend.
- `drivers/vulkan` owns Vulkan objects and API-specific synchronization. It
  exposes `RendererVulkanInterop` so a user interface backend can record into a
  frame it owns, and accepts an `OverlayRecorder` callback for that purpose.
  This is an internal interop boundary and must not reach the public API.
- `ui` owns the debug and menu interface. It may use `platform` and
  `drivers/vulkan`; neither may depend on it.
- The future renderer converts engine-facing render data into driver work. Scene
  objects must not leak into low-level Vulkan code.
- The future voxel and geometry layers own spatial representation and queries;
  they must remain usable without opening a window or Vulkan device.
- The future physics layer operates on engine data and exposes stable handles,
  queries, and simulation results rather than internal pointers.
- The future simulation layer coordinates fixed steps, physics, destruction,
  and entity state. The game decides what those results mean as gameplay.

Adding a dependency upward or directly between unrelated subsystems is an
architectural change. Prefer a narrow data interface at the correct layer.

## Lifetime and error rules

- Resource ownership must be explicit and deterministic. Prefer RAII and make
  partial initialization safe.
- Destroy Vulkan resources in dependency order: finish device work, then destroy
  swapchain resources, synchronization, command resources, VMA, device, surface,
  debug messenger, and instance. Destroy the SDL window after the renderer.
- Swapchain size comes from drawable pixel dimensions, not logical window size.
- Never create or recreate a swapchain for a zero-sized surface. Suspend work
  while minimized and retry after the surface becomes valid.
- Treat `VK_ERROR_OUT_OF_DATE_KHR` and `VK_SUBOPTIMAL_KHR` as swapchain lifecycle
  events, not fatal engine errors.
- Presentation-complete semaphores are owned per swapchain image. Do not reuse a
  semaphore merely because graphics submission finished; presentation may still
  be waiting on it.
- Initialization failures must clean up everything already created, log a useful
  message, and return a nonzero process exit code.
- Debug runs should keep AddressSanitizer and Vulkan validation enabled when the
  current toolchain supports them.
- Profiling macros must compile to nothing when their backend is disabled.
  Include `core/profiling.hpp` from sources, not from headers.
- Destroy the GPU profiling context after the swapchain and before the device.

## Verification

For the current foundation, build and run with `make run`. Manually resize the
window repeatedly, minimize and restore it, Alt-Tab away and back, then close it
normally. The process must exit cleanly with no AddressSanitizer report and no
Vulkan validation errors.

When testable engine systems are added, introduce focused tests alongside them.
Keep platform- and GPU-independent tests runnable without a window or graphics
device. Rendering changes still require a real validation-enabled Vulkan run.

## Conventions

- Use C++23 without compiler extensions.
- Format first-party C++ with the repository `.clang-format` file. Clang-tidy
  runs automatically for first-party targets during normal builds when it is
  installed; fix its diagnostics rather than disabling checks locally.
- Files and directories use `snake_case`; types use `PascalCase`; functions and
  variables use `snake_case`.
- Keep public APIs small and intentional. Prefer value types and stable handles
  over exposing ownership or backend details.
- Compile with warnings enabled. Suppress warnings only around third-party code,
  with the smallest possible scope.
- Keep commits and changes scoped. Do not add speculative subsystems before their
  contracts and responsibilities are defined.
