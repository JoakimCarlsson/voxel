TARGET ?= game

ifeq ($(TARGET),engine)
BUILD_SOURCE := engine
BUILD_DIRECTORY := build/engine
BUILD_TARGET := voxel_engine
else ifeq ($(TARGET),game)
BUILD_SOURCE := .
BUILD_DIRECTORY := build/debug
BUILD_TARGET := voxel_game voxel_engine_tests
else
$(error TARGET must be either 'engine' or 'game')
endif

.PHONY: run debug build profile benchmark fmt lint

run:
	cmake -S . -B build/release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_BUILD_TESTS=OFF
	cmake --build build/release --target run

debug:
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build build/debug --target run

build:
	cmake -S $(BUILD_SOURCE) -B $(BUILD_DIRECTORY) -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build $(BUILD_DIRECTORY) --target $(BUILD_TARGET)

profile:
	cmake -S . -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
		-DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF \
		-DVOXEL_BUILD_TESTS=OFF
	cmake --build build/profile --target run

benchmark:
	cmake -S . -B build/release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_BUILD_TESTS=OFF \
		-DVOXEL_BUILD_BENCHMARKS=ON
	cmake --build build/release --target benchmark

fmt:
	cmake -DVOXEL_FORMAT_CHECK=OFF -P cmake/format.cmake

lint:
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake -DVOXEL_FORMAT_CHECK=ON -P cmake/format.cmake
	cmake -DVOXEL_BUILD_DIR=build/debug -P cmake/tidy.cmake
