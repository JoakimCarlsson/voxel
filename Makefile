TARGET ?= editor

ifeq ($(TARGET),engine)
BUILD_SOURCE := engine
BUILD_DIRECTORY := build/engine
BUILD_TARGET := voxel_engine
else ifeq ($(TARGET),editor)
BUILD_SOURCE := editor
BUILD_DIRECTORY := build/editor
BUILD_TARGET := voxel_editor voxel_editor_tests
else
$(error TARGET must be either 'engine' or 'editor')
endif

.PHONY: run debug build profile benchmark fmt lint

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

benchmark:
	cmake -S engine -B build/engine-release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_BUILD_TESTS=OFF \
		-DVOXEL_BUILD_BENCHMARKS=ON
	cmake --build build/engine-release --target benchmark

fmt:
	cmake -DVOXEL_FORMAT_CHECK=OFF -P cmake/format.cmake

lint:
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake -DVOXEL_FORMAT_CHECK=ON -P cmake/format.cmake
	cmake -DVOXEL_BUILD_DIR=build/debug -P cmake/tidy.cmake
