TARGET ?= editor

ifeq ($(TARGET),engine)
BUILD_SOURCE := engine
BUILD_DIRECTORY := build/engine
BUILD_TARGET := voxel_engine
else ifeq ($(TARGET),authoring)
BUILD_SOURCE := authoring
BUILD_DIRECTORY := build/authoring
BUILD_TARGET := voxel_authoring
else ifeq ($(TARGET),editor)
BUILD_SOURCE := editor
BUILD_DIRECTORY := build/editor
BUILD_TARGET := voxel_editor voxel_editor_tests
else ifeq ($(TARGET),cli)
BUILD_SOURCE := cli
BUILD_DIRECTORY := build/cli
BUILD_TARGET := voxel voxel_cli_tests
else ifeq ($(TARGET),benchmark)
BUILD_SOURCE := benchmark
BUILD_DIRECTORY := build/benchmark
BUILD_TARGET := voxel_benchmark
else
$(error TARGET must be 'engine', 'authoring', 'editor', 'cli' or 'benchmark')
endif

RESOLUTIONS := 720p 1080p 1440p 2160p 4k
RESOLUTION := $(firstword $(filter $(RESOLUTIONS),$(MAKECMDGOALS)))
RESOLUTION_ARGS_720p := --width 1280 --height 720
RESOLUTION_ARGS_1080p := --width 1920 --height 1080
RESOLUTION_ARGS_1440p := --width 2560 --height 1440
RESOLUTION_ARGS_2160p := --width 3840 --height 2160
RESOLUTION_ARGS_4k := $(RESOLUTION_ARGS_2160p)

.PHONY: run debug build profile micro-benchmark benchmark fmt lint env $(RESOLUTIONS)

run:
	cmake -S editor -B build/editor-release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_EDITOR_BUILD_TESTS=OFF
	cmake --build build/editor-release --target run_editor

debug:
	cmake -S editor -B build/editor -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build build/editor --target run_editor

build:
	cmake -S $(BUILD_SOURCE) -B $(BUILD_DIRECTORY) -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build $(BUILD_DIRECTORY) --target $(BUILD_TARGET)

profile:
	cmake -S editor -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
		-DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF \
		-DVOXEL_EDITOR_BUILD_TESTS=OFF
	cmake --build build/profile --target run_editor

micro-benchmark:
	cmake -S engine -B build/engine-release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_BUILD_TESTS=OFF \
		-DVOXEL_BUILD_BENCHMARKS=ON
	cmake --build build/engine-release --target benchmark

benchmark:
	cmake -S benchmark -B build/benchmark-release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_ENABLE_SANITIZERS=OFF -DVOXEL_BUILD_TESTS=OFF \
		-DVOXEL_BENCHMARK_ARGUMENTS="$(ARGS) $(RESOLUTION_ARGS_$(RESOLUTION))"
	cmake --build build/benchmark-release --target run_benchmark

$(RESOLUTIONS):
	@:

env:
	cmake -S cli -B build/cli -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_CLI_BUILD_TESTS=OFF
	cmake --build build/cli --target voxel
	cmake -P cmake/env.cmake

fmt:
	cmake -DVOXEL_FORMAT_CHECK=OFF -P cmake/format.cmake

lint:
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake -DVOXEL_FORMAT_CHECK=ON -P cmake/format.cmake
	cmake -DVOXEL_BUILD_DIR=build/debug -P cmake/tidy.cmake
