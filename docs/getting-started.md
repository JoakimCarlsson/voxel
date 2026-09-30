# Getting started

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- clang-format, clang-tidy and run-clang-tidy
- GNU Make
- A Vulkan 1.3 driver and `dxc`

`dxc` compiles the HLSL under `engine/shaders` into SPIR-V that is embedded
in the engine at build time. It is invoked with `-spirv`,
`-fspv-target-env=vulkan1.3` and `-fvk-use-gl-layout`, so uniform buffers keep
std140 and storage buffers std430, matching the layouts the C++ side asserts. The first configure downloads the pinned SDL3,
Vulkan-Hpp, VMA, Dear ImGui and miniaudio sources into `.fetchcontent-cache`.

### Windows and Linux

Install the Vulkan SDK, which provides the loader, the validation layers and
`dxc`.

On Linux the Xlib and Xext development headers are an optional dependency. With
them the engine can host another process's window inside its own, which is how
the editor shows a running game in its Game panel; without them that window
opens beside the editor instead.

### macOS

There is no native Vulkan driver on macOS. The engine runs on MoltenVK, which
implements Vulkan on top of Metal, through `VK_KHR_portability_enumeration` on
the instance and `VK_KHR_portability_subset` on the device. Both are enabled
only when the loader reports them, so the same code path is a no-op on a native
driver.

```sh
brew install cmake ninja molten-vk vulkan-loader vulkan-headers \
             vulkan-validationlayers llvm
```

`molten-vk` provides the driver and `llvm` provides clang-format and
clang-tidy, which Apple's toolchain does not ship. Homebrew has no `dxc`
formula, so install the LunarG Vulkan SDK for macOS alongside these and put
its `dxc` on the `PATH`.
No `VULKAN_SDK` environment variable is needed. `brew install vulkan-tools`
adds `vulkaninfo --summary`, which must list a MoltenVK device before the
engine can run.

Homebrew's validation layer manifest names its library without a path, so
`make run` runs the game with `DYLD_LIBRARY_PATH` set to the directory holding
the Vulkan loader. Launching the binary directly instead leaves the layer
unloadable; the engine then logs a warning and continues without validation.

## Commands

```sh
make run                 # Configure, build, and start the game
make build               # Configure and build the game without running it
make build TARGET=engine # Configure and build only the standalone engine
make fmt                 # Format all first-party C++ files
make lint                # Check formatting and run clang-tidy
```

`make build` accepts exactly `TARGET=editor` (the default) and
`TARGET=engine`.

Run the headless tests after `make build`:

```sh
ctest --test-dir build/debug --output-on-failure
```

## Build options

| Option | Default | Effect |
| --- | --- | --- |
| `VOXEL_ENABLE_SANITIZERS` | `ON` | AddressSanitizer in Debug builds |
| `VOXEL_ENABLE_CLANG_TIDY` | `ON` | Runs clang-tidy while compiling first-party C++ |
| `VOXEL_ENABLE_IMGUI` | `ON` | Builds the Dear ImGui interface; `OFF` compiles it out |
| `VOXEL_ENABLE_AUDIO` | `ON` | Builds the miniaudio device and FLAC/MP3 decoder; `OFF` still reads WAV and still mixes, into memory rather than a device |
| `VOXEL_ENABLE_PROFILER` | `OFF` | Instruments the engine for Tracy |
| `VOXEL_PROFILER_ON_DEMAND` | `ON` | Records only while a Tracy client is connected |
| `VOXEL_BUILD_TESTS` | `ON` | Builds `voxel_engine_tests` |
| `VOXEL_BUILD_BENCHMARKS` | `OFF` | Builds the headless `voxel_physics_benchmark`, `voxel_transform_benchmark` and `voxel_audio_benchmark` plus the `benchmark` run target |
| `VOXEL_ENABLE_IPO` | `ON` | Enables interprocedural optimization for the engine in Release and RelWithDebInfo when the compiler supports it; Debug is unaffected |

None of them change the signature of `voxel::run`.

Run `make micro-benchmark` to build and run a release-mode headless benchmark of two
1 m voxel cubes dropping onto a floor. It runs 600 fixed steps three times
with destruction disabled, with destruction enabled and sleeping disabled,
and with both enabled. Output reports total, median, p95 and maximum step
time, peak body/contact counts, self-contact counts and a final-state checksum.
Timings cover `Scene::step_physics`, including destruction and collider
synchronization, but exclude rendering, scene setup and result collection.
Use the sleeping-disabled case to measure sustained active-body cost. The
sleeping-enabled case includes time after bodies have settled.

`voxel_physics_benchmark` also takes a mode argument for the solver scenes,
which `make micro-benchmark` does not run. `scenes [threads]` steps a 465-crate
pyramid, a 1000-crate pile and a 4800-crate pile for 200 to 300 steps with
sleeping disabled at 1, 2, 4 and 8 worker threads, or at one given count, and
prints the mean and median step time, the time in each phase of the step, the
fastest body speed, the top of the stack and a checksum of the final state.
The checksum is identical at every thread count and at every SIMD
width; set `VOXEL_LANES=4` or `VOXEL_LANES=8` to pick the width. `bullets` fires 100 small
crates at 200 m/s at a 10 cm floor with continuous collision off and on, and
then at a thin dynamic plate with the bullet flag off and on, and reports how
many end below the surface each time. `asleep` steps the 4800-crate pile until it
sleeps and reports the cost of a step with nothing awake. `sparse` does the
same with 400 separate stacks and drops a few crates on one of them, so that
only a small part of the world wakes. `stress [steps]` churns a world of
crates at random: it pushes, moves, reshapes, sleeps, wakes, disables and
destroys bodies and creates new ones while a kinematic platform sweeps
through. It prints one line at 1 and one at 4 threads, which must agree, and in
a Debug build it checks the world's island, set and graph bookkeeping after
every step and aborts on the first inconsistency.

`make micro-benchmark` then runs a second executable that measures entity transform
resolution. It builds a 512-deep chain and a 4161-entity fan two levels wide,
and for each one reports, per 200 iterations: `cached_ms`, the cost of moving
the root and calling `Scene::resolve_transforms`; `naive_ms`, the same work
done by recomputing every descendant's global transform from the root, which is
what the engine did before the transform cache; `settled_ms`, the cost of
resolving when nothing is dirty; and `query_ms`, the cost of reading a leaf's
global transform. It closes with 64 falling voxel bodies to separate
`Scene::step_physics` from `Scene::apply_transform_interpolation`. The dirty,
invalidated, resolved and synchronized counters come straight from
`Scene::transform_stats`.

A third executable profiles audio in representative scenes: outdoor with 64
sources, indoor with 48 sources behind 24 walls and 12 acoustic zones, the same
indoor scene with the obstruction budget raised from 8 rays a frame to 32, and
a crowded scene of 256 sources against a 64-voice budget. Each line reports the
per-frame cost of obstruction ray casts plus `AudioWorld::update`, how many
voices were audible and how many were virtualised, the rays actually cast per
frame and the dropped-command count, which stays at zero while the bounded
main-to-audio queue keeps up. It closes by timing the mixer alone, as a
percentage of real time for a 1024-frame block.

The executables are `build/release/engine/voxel_physics_benchmark`,
`build/release/engine/voxel_transform_benchmark` and
`build/release/engine/voxel_audio_benchmark` (`.exe` on Windows). `VOXEL_ENABLE_IPO=OFF` allows comparisons without link-time
optimization. Run benchmarks without concurrent builds or profiling tools
for useful timing comparisons. The benchmark opens no window or graphics
device, though configuring the engine still requires its normal dependencies.

## Demo controls

`make run` starts the demo scene described in the [README](../README.md).

| Input | Effect |
| --- | --- |
| Right mouse drag | Pan the orbit camera |
| Middle mouse drag | Orbit the camera |
| Mouse wheel | Zoom |
| Left mouse | Push the body under the pointer with an impulse |
| Space | Throw a cube from the pointer |
| F | Drop a staggered row of five unbreakable cubes |
| G | Stack six unbreakable cubes on the floor |
| I | Toggle render-pose interpolation |
| X | Queue the entity under the pointer for destruction |
| R | Reset the target cubes |
| T | Toggle the `Targets` branch active |

Space, F and G exist to compare interpolated and uninterpolated motion on the
same frame budget: a thrown cube crossing the view, a row of cubes falling from
different heights, and a stack settling. Hold I down for a moment on either
side of the toggle. With interpolation off,
motion steps once per fixed step and reads as a stutter whenever the render
rate is not a multiple of the physics rate; with it on, the same bodies move
smoothly while the solver, the collider wireframes and every ray cast stay
exactly where the last step left them.

The three starting cubes are children of a `Targets` entity and are members of
the `targets` group. T flips that one parent's `active` flag, so the whole
branch stops rendering and simulating in place and comes back exactly as it
was.
[Entity](api/scene/entity.md) has the rules this demonstrates.

## Profiling

A `make run` binary carries enough debug overhead, sanitizers and validation
layers that its timings say nothing about release performance.

Tracy instrumentation is compiled out by default, so a normal `make run` build
emits no traces. Build and run an instrumented binary with:

```sh
make profile
```

which is the equivalent of:

```sh
cmake -S . -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
    -DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF \
    -DVOXEL_BUILD_TESTS=OFF
cmake --build build/profile --target run
```

Start the Tracy 0.14.1 profiler UI and connect to the running game. With
`VOXEL_PROFILER_ON_DEMAND` left on, the client records nothing until the
profiler connects, and the overlay reports `Tracy connected` once it does.

The CPU zones follow the frame loop: `frame`, `events`, `update`, `ui`,
`RendererVulkan::draw` and, inside it, `present wait`, `acquire`, `record` and
`submit`. The GPU zones follow the passes described in
[Rendering](rendering.md): `primary`, `lighting`, `temporal`, `atrous` and
`composite`, all nested under a per-frame `frame` zone.

## Building the engine independently

The engine is a standalone CMake project and does not require the game or the
root workspace:

```sh
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```

## A minimal game

A game implements [`voxel::App`](api/engine.md) and hands it to `voxel::run`.
`start` runs once before the first frame; `update` runs once per rendered
frame. Both receive an `AppContext` with the `Scene`, the
[`SceneRuntime`](api/scene/scene-runtime.md) and the project's
[`AssetLibrary`](api/asset-library.md). Passing a
[`voxel::WindowConfig`](api/window.md) as well chooses the size, title and mode
of the window; without one the engine opens its default 1152 by 648 window.

```cpp
#include <voxel/engine.hpp>

namespace {

class MinimalApp final : public voxel::App {
  public:
    void start(const voxel::AppContext& context) override {
        voxel::Scene& scene = context.scene;
        const voxel::VoxelGridHandle grid_handle =
            scene.create_voxel_grid(voxel::GridDims{8, 4, 8});
        voxel::VoxelGrid& grid = scene.voxel_grid(grid_handle);
        grid.set_material(1, voxel::Material{voxel::Color{0.8F, 0.4F, 0.2F}});
        grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                                  voxel::VoxelCoord{7, 0, 7}},
                  1);

        const voxel::CameraHandle camera_handle = scene.create_camera();
        voxel::Camera& camera = scene.camera(camera_handle);
        camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
        camera.look_at_from(voxel::Vec3{2.0F, 1.5F, 2.0F},
                            voxel::Vec3{0.4F, 0.0F, 0.4F});
        scene.set_current_camera(camera_handle);

        const voxel::DirectionalLightHandle sun =
            scene.create_directional_light();
        scene.directional_light(sun).set_direction(
            voxel::Vec3{0.6F, -0.45F, 0.65F});
        scene.directional_light(sun).set_energy(0.6F);
    }

    void update(const voxel::AppContext&,
                const voxel::FrameInfo&) override {}
};

} // namespace

int main() {
    MinimalApp app;
    return voxel::run(app, voxel::RunOptions{});
}
```

The grid is 8 by 4 by 8 voxels, so at 0.1 m per voxel it spans 0.8 m on the
horizontal axes. Material 0 is empty, so only the material 1 floor is solid.

The editor is a larger version of the same shape, adding marker
voxels, a point light, a spot light and environment settings.

A game that the editor opens usually builds nothing in code at all: it
registers its [behaviour types](api/scene/behavior.md) and lets `run` load the
scene named by `--scene`, which the editor passes when it launches the game.
The program reads its own arguments, and the schema export must come first so
`--voxel-export-schema` can write the
[game schema](api/authoring/game-schema.md) without opening a window.

```cpp
int main(int argc, char** argv) {
    register_types(voxel::component_registry());
    const std::span<char*> arguments{argv, static_cast<std::size_t>(argc)};
    if (schema_export_requested(arguments)) {
        voxel::save_game_schema(
            voxel::export_game_schema(voxel::component_registry(),
                                      voxel::executable_identity(argv[0])),
            schema_path(arguments));
        return 0;
    }
    Game game;
    return voxel::run(game, run_options(arguments));
}
```

`make run`, then **File, New Project** writes exactly that project: a
`CMakeLists.txt` linking the engine, a `src/main.cpp` with a door behaviour
registered, a `project.voxel` naming the executable and the startup scene, and
an empty `scenes/main.scene`.

## Where to go next

- [Window](api/window.md) sets the size, title and mode of the window.
- [Scene](api/scene/scene.md) creates and destroys everything a frame draws.
- [Camera](api/scene/camera.md) and [Light](api/scene/light.md) are what game
  code moves each frame.
- [Authoring](authoring.md) explains entities, components, scenes, prefabs and
  the behaviour lifecycle.
- [Conventions](conventions.md) explains the units and axes the API assumes.
