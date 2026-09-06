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
starts it. Running requires a Vulkan 1.3-capable driver and the Vulkan SDK,
whose `glslc` compiles the GLSL under `engine/shaders` into embedded SPIR-V at
build time. The first configure downloads the pinned SDL3, Vulkan-Hpp, VMA, and
Dear ImGui dependencies. `make build` defaults to `TARGET=game`; its accepted
targets are exactly `game` and `engine`.

Profiling is off by default. Configure with `-DVOXEL_ENABLE_PROFILER=ON` to
instrument the engine for Tracy; `-DVOXEL_ENABLE_IMGUI=OFF` compiles the
interface out; `-DVOXEL_BUILD_TESTS=OFF` skips the test executable. None of
them change `voxel::run`.

## Repository structure

```text
engine/
  include/voxel/          Public engine headers available to games
  core/                   Engine startup, frame loop, math, projection, slot map
  scene/                  Camera, lights, Scene, and the per-frame RenderFrame snapshot
  voxel/                  VoxelGrid storage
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
- Maintain a swapchain with a `D32Sfloat` depth attachment and present a frame
  through one dynamic rendering pass.
- Own a `Scene` the game fills through `App::start` and drives through
  `App::update`: cameras, voxel grids, directional, point, and spot lights
  behind generational handles, plus one `Environment` (background, gradient
  sky, ambient, ambient occlusion, exposure, tonemapper).
- Render every frame through six passes: a fragment raymarch of all grids into
  a G-buffer, a compute lighting pass tracing one jittered shadow ray per light
  and two cosine-weighted ambient-occlusion rays per pixel, temporal
  accumulation with camera-only reprojection, three edge-aware à-trous
  iterations, and a composite that applies albedo, sky, exposure, and ACES
  into the swapchain.
- Host a Dear ImGui context whose draw data is recorded after the composite.
- Compile out, or emit, Tracy CPU and GPU instrumentation.
- Survive resize, minimize, restore, and focus transitions.
- Tear every resource down in the correct order without leaks or validation
  errors.

There is no input, gameplay framework, physics system, emissive material, or
day/night logic yet; a day/night cycle is game code that rotates a
`DirectionalLight` and animates the `Environment`. The engine draws no interface
of its own; `UiImgui` only owns the context and its backends. Do not introduce
one as a side effect of unrelated work.

## Conventions of space and light

- Units are metres. The world is right-handed with +Y up. A camera looks down
  its local -Z; `Transform::basis` columns are right, up, back.
- `Camera` exposes a vertical field of view in degrees, `ClipRange` in metres,
  `KeepAspect`, and h/v offsets, mirroring Godot's `Camera3D`. Screen positions
  in the public API are normalized device coordinates in [-1, 1] with +Y up.
- `Projection` is API-agnostic OpenGL clip space (NDC z in [-1, 1]).
  `vulkan_depth_correction()` flips Y, reverses Z, and remaps to [0, 1] at the
  renderer boundary, so near maps to depth 1 and far to 0. The depth attachment
  clears to 0 and pipelines compare with `Greater`.
- A voxel is `VoxelGrid::voxel_size_meters` (0.1 m). Voxel `(x, y, z)` occupies
  `[origin + v * 0.1, origin + (v + 1) * 0.1)` and cells are stored x-fastest.
  Material 0 is empty; materials index a 256-entry palette of linear RGB.
- Every light carries a `Transform`; `direction()` is `-basis.z`, the
  direction light travels along, so a fresh light shines down -Z like Godot's.
  `set_direction`, `look_at`, and `look_at_from` rebuild the basis.
- Light units are artistic: GPU radiance is `color * energy * pi`, Godot's
  non-physical convention, so a directional light at energy 1 dominates the sky
  ambient. Point and spot lights use the windowed inverse-square falloff
  `(1 - (d²/r²)²)² / max(d², 1e-4)`; spot cones ramp between
  `angle * (1 - blend)` and `angle` with a squared smoothstep.
- The G-buffer stores the world hit position with the view distance in `w`
  (0 means miss) and the linear albedo with the face id in `a`, where ids
  0..5 are +X, -X, +Y, -Y, +Z, -Z.
- Lighting writes irradiance separately from albedo and ambient occlusion in
  its alpha. Composite computes `albedo * (irradiance + ambient * ao)`,
  multiplies by exposure, and tonemaps; the swapchain encodes sRGB.
- Temporal history is rejected on face-id or view-distance mismatch and is
  capped at 32 samples, dropping to 4 on any frame where the light list or
  environment changed, so scripted lights converge instead of ghosting.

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
  exposes `RendererVulkanInterop` and a `FramePasses` triple: an
  `OffscreenRecorder` that runs before `beginRendering` (it may open its own
  dynamic-rendering scopes, must clear and store the shared depth attachment,
  and owns every barrier on its own images), a `SceneRecorder` inside the
  swapchain pass, and an `OverlayRecorder` after it. When an offscreen recorder
  is present the swapchain pass loads depth instead of clearing it. These are
  internal interop boundaries and must not reach the public API. Every
  pipeline recorded into the swapchain pass must declare the swapchain color
  format and the depth format.
- `ui` owns the debug and menu interface. It may use `platform` and
  `drivers/vulkan`; neither may depend on it.
- `scene` owns `Camera`, `Scene`, and `build_render_frame`, which snapshots the
  scene into the driver-neutral `RenderFrame` declared in `renderer/`. `scene`
  may include `renderer/render_frame.hpp`; `renderer` never includes `scene`.
- `renderer` converts a `RenderFrame` into driver work. It reads `VoxelGrid`
  directly (a sideways dependency on `voxel`) to pack all grids into one grid
  table, one voxel buffer, and one palette buffer so shadow and occlusion rays
  cross grid boundaries. Scene objects never reach `drivers/vulkan`.
- Descriptor set 0 is shared by every pass: binding 0 the frame uniforms,
  1 the light array, 2 the grid table, 3 packed voxel bytes, 4 palettes. Each
  pass owns set 1 with its storage images and rebuilds it whenever the render
  targets are recreated. Non-attachment images stay in the general layout.
- `voxel` owns spatial representation and queries and stays usable without a
  window or Vulkan device.
- GPU uploads in `FrameResourcesVulkan::upload` write host-visible buffers and
  rebuild descriptors while recording. That is safe only because the renderer
  keeps one frame in flight and has already waited on the frame fence; any
  move to multiple frames in flight must revisit it.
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

Build and run with `make run`. The demo scene shows a grey voxel floor, an
orange block, and red, green, and blue marker voxels on the +X, +Y, and +Z
sides under a gradient sky; a mirrored image means a handedness bug. The block
casts a soft sun shadow toward the camera, a warm point light pools on the
floor beside it, and noise settles within about half a second while the camera
is still. Manually resize the window repeatedly, minimize and restore it,
Alt-Tab away and back, then close it normally. The process must exit cleanly
with no AddressSanitizer report and no Vulkan validation errors.

Run the headless tests with `ctest --test-dir build/debug --output-on-failure`
after `make build`. They cover math, projection, camera, lights, scene, voxel
grid, the grid table, and the GPU constant layouts, and run without a window or
graphics device.

When testable engine systems are added, introduce focused tests alongside them.
Keep platform- and GPU-independent tests runnable without a window or graphics
device. Rendering changes still require a real validation-enabled Vulkan run.

## Conventions

- Use C++23 without compiler extensions.
- Write no comments in code, not even documentation comments. The only
  permitted comment is the `} // namespace` closer clang-format emits. Put
  contracts into names, types, tests, and this file.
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
