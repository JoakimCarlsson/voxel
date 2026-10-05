# Getting started

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- Rust 1.88 or newer with `cargo`, for the Rust workspace at the repository root
- clang-format, clang-tidy and run-clang-tidy
- GNU Make
- A GPU driver wgpu can use: Vulkan on Linux and Windows, DirectX 12 as the
  fallback on Windows, Metal on macOS

The renderer is wgpu and the window winit, both Rust crates built by Cargo with
the rest of the workspace in `crates/`; the first build downloads them and the other crates
`Cargo.lock` pins. Shaders are WGSL inside the `voxel_render` crate and compiled
by wgpu when a pipeline is built, so no shader compiler or graphics SDK is
needed. The first engine configure downloads the pinned stb sources
into `.fetchcontent-cache`.

`WGPU_BACKEND` (`vulkan`, `dx12`, `metal`) limits the backends wgpu may pick.
`WGPU_VALIDATION=1` turns on wgpu's validation and, on Vulkan, the Khronos
validation layer when it is installed.

### Linux

winit opens a Wayland or an X11 window, loading the client libraries at run
time, and wgpu loads the Vulkan loader the same way, so nothing beyond the
driver has to be installed to build. Hosting another process's window inside
the editor's Game tab needs X11; with `WindowConfig::embed_host` set the
editor asks winit for its X11 backend whenever `DISPLAY` is set, through
XWayland on a Wayland desktop.

### Windows

wgpu renders through Vulkan or DirectX 12, whichever adapter it finds first.

### macOS

wgpu renders through Metal; no Vulkan loader or MoltenVK is involved.

```sh
brew install cmake ninja llvm rust
```

`llvm` provides clang-format and clang-tidy, which Apple's toolchain does not
ship.

## Commands

```sh
cargo build --workspace  # Build the Rust workspace at the repository root
cargo test --workspace   # Run the Rust crate tests
make run                 # Build and start the editor (cargo run --release -p voxel_editor)
make debug               # Build and start a debug editor
make build               # Build the editor without running it
make build TARGET=engine # Configure and build only the standalone C++ engine
make build TARGET=cli    # Build the command-line front end with cargo
make env                 # Build the CLI and the editor and put target/release on the PATH
make profile             # Configure and build the engine with Tracy instrumentation
make fmt                 # Format all first-party Rust and C++ files
make lint                # Check formatting, run clang-tidy, rustfmt and clippy
```

`make build` accepts exactly `TARGET=editor` (the default), `TARGET=engine` and `TARGET=cli`.

Run the headless tests:

```sh
cargo test -p voxel_editor
cargo test -p voxel_cli
make build TARGET=engine
ctest --test-dir build/engine --output-on-failure
```

The editor can also render itself without a window, for a look on a machine with
no display: `voxel_editor <project> --capture out.png --frames 6 --size 1600x900`.
The options are in [the editor guide](editor.md#running-it).

## Build options

| Option | Default | Effect |
| --- | --- | --- |
| `VOXEL_ENABLE_SANITIZERS` | `ON` | AddressSanitizer in Debug builds |
| `VOXEL_ENABLE_CLANG_TIDY` | `ON` | Runs clang-tidy while compiling first-party C++ |
| `VOXEL_ENABLE_AUDIO` | `ON` | Builds the cpal output device and the FLAC/MP3 decoders facade (needs ALSA headers on Linux); `OFF` still reads WAV and still mixes, into memory rather than a device |
| `VOXEL_ENABLE_PROFILER` | `OFF` | Instruments the engine for Tracy |
| `VOXEL_PROFILER_ON_DEMAND` | `ON` | Records only while a Tracy client is connected |
| `VOXEL_BUILD_TESTS` | `ON` | Builds `voxel_engine_tests` |
| `VOXEL_ENABLE_IPO` | `ON` | Enables interprocedural optimization for the engine in Release and RelWithDebInfo when the compiler supports it; Debug is unaffected |

None of them change the signature of `voxel::run`.

## Profiling

A `make debug` binary carries enough debug overhead, sanitizers and an
unoptimised Rust renderer that its timings say nothing about release
performance.

Tracy instrumentation is compiled out by default, so a normal build emits no
traces. Build the engine with it using:

```sh
make profile
```

which is the equivalent of:

```sh
cmake -S cpp/engine -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
    -DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF
cmake --build build/profile --target voxel_engine
```

Link a game against that engine and run it. Start the 0.14.1 profiler UI and connect to the running game. With
`VOXEL_PROFILER_ON_DEMAND` left on, the client records nothing until the
profiler connects.

The CPU zones follow the frame loop: `frame`, `events`, `update`, `ui`,
`submit interface` and `Renderer::draw`, with `bridge frame` inside it. The GPU
zones are written to `.vprof` captures, not to Tracy; they follow the passes described in
[Rendering](rendering.md): `primary`, `lighting`, `visibility`, `temporal`,
`atrous`, `fog` and `composite` among others, all nested under a per-frame
`frame` zone. [Profiling](profiling.md) lists them all.

## Building the engine independently

The engine is a standalone CMake project under `cpp/engine` and does not
require the game or the root CMake project. It finds the Cargo workspace two
directories above it:

```sh
cmake -S cpp/engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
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
