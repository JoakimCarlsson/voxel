# Getting started

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- clang-format and clang-tidy
- GNU Make
- The Vulkan SDK and a Vulkan 1.3-capable driver

`glslc` from the Vulkan SDK compiles the GLSL under `engine/shaders` into
SPIR-V that is embedded in the engine at build time. The first configure
downloads the pinned SDL3, Vulkan-Hpp, VMA and Dear ImGui sources into
`.fetchcontent-cache`.

## Commands

```sh
make run                 # Configure, build, and start the game
make build               # Configure and build the game without running it
make build TARGET=engine # Configure and build only the standalone engine
make fmt                 # Format all first-party C++ files
make lint                # Check formatting and run clang-tidy
```

`make build` accepts exactly `TARGET=game` (the default) and `TARGET=engine`.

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
| `VOXEL_ENABLE_PROFILER` | `OFF` | Instruments the engine for Tracy |
| `VOXEL_PROFILER_ON_DEMAND` | `ON` | Records only while a Tracy client is connected |
| `VOXEL_BUILD_TESTS` | `ON` | Builds `voxel_engine_tests` |

None of them change the signature of `voxel::run`.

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
frame.

```cpp
#include <voxel/engine.hpp>

namespace {

class MinimalApp final : public voxel::App {
  public:
    void start(voxel::Scene& scene) override {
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

    void update(voxel::Scene&, const voxel::FrameInfo&) override {}
};

} // namespace

int main() {
    MinimalApp app;
    return voxel::run(app);
}
```

The grid is 8 by 4 by 8 voxels, so at 0.1 m per voxel it spans 0.8 m on the
horizontal axes. Material 0 is empty, so only the material 1 floor is solid.

`game/src/main.cpp` is a larger version of the same shape, adding marker
voxels, a point light, a spot light and environment settings.

## Where to go next

- [Scene](api/scene/scene.md) creates and destroys everything a frame draws.
- [Camera](api/scene/camera.md) and [Light](api/scene/light.md) are what game
  code moves each frame.
- [Conventions](conventions.md) explains the units and axes the API assumes.
