# Voxel

The first foundation of a C++23 voxel game engine: an SDL3 window backed by a
Vulkan swapchain. The engine and the game are separate CMake targets and the
engine owns platform and renderer lifetime.

## Requirements

- CMake 3.25 or newer
- Ninja
- A C++23 compiler
- clang-format and clang-tidy
- GNU Make
- The Vulkan SDK and a Vulkan 1.3-capable driver

## Run

```sh
make run    # Build and start the game
make build  # Build the game without running it
make build TARGET=engine # Build only the standalone engine
make fmt    # Format first-party C++
make lint   # Check formatting and run clang-tidy
```

`make build` accepts `TARGET=game` (the default) or `TARGET=engine`.

The first configure downloads pinned SDL3, Vulkan-Hpp, and VMA sources. The
window intentionally contains no game content yet.

## Build the engine independently

The engine is a standalone CMake project and does not require the game or root
workspace:

```sh
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build/engine --target voxel_engine
```
