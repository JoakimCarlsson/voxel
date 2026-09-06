# Voxel

A C++23 voxel game engine: an SDL3 window backed by a Vulkan swapchain that
raymarches 10 cm voxels from a game-controlled camera, with traced soft
shadows, ambient occlusion, and a temporal denoiser. The engine and the game
are separate CMake targets; the engine owns platform and renderer lifetime and
a `Scene` of cameras, voxel grids, directional, point, and spot lights, and an
environment (sky, ambient, exposure, tonemapping) that the game fills in
through `voxel::App`.

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- clang-format and clang-tidy
- GNU Make
- The Vulkan SDK (including `glslc`) and a Vulkan 1.3-capable driver

## Run

```sh
make run    # Build and start the game
make build  # Build the game without running it
make build TARGET=engine # Build only the standalone engine
make fmt    # Format first-party C++
make lint   # Check formatting and run clang-tidy
```

`make build` accepts `TARGET=game` (the default) or `TARGET=engine`.

The window hosts a Dear ImGui context and the engine is instrumented for the
Tracy profiler. Profiling is compiled out unless configured on:

```sh
cmake -S . -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo       -DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF
cmake --build build/profile --target voxel_game
```

The first configure downloads pinned SDL3, Vulkan-Hpp, VMA, and Dear ImGui
sources, plus Tracy when profiling is enabled. GLSL shaders under
`engine/shaders` are compiled to SPIR-V by `glslc` during the build and embedded
into the engine.

## Tests

```sh
make build
ctest --test-dir build/debug --output-on-failure
```

The tests are headless and need no window or graphics device.

## Build the engine independently

The engine is a standalone CMake project and does not require the game or root
workspace:

```sh
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```
