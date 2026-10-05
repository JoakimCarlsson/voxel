TARGET ?= editor

ifeq ($(TARGET),engine)
BUILD_SOURCE := engine
BUILD_DIRECTORY := build/engine
BUILD_TARGET := voxel_engine
else ifeq ($(TARGET),editor)
BUILD_SOURCE := editor
BUILD_DIRECTORY := build/editor
BUILD_TARGET := voxel_editor voxel_editor_tests
else ifeq ($(TARGET),cli)
BUILD_SOURCE := cli
else
$(error TARGET must be 'engine', 'editor' or 'cli')
endif

.PHONY: run debug build profile fmt lint env

run:
	cmake -S cpp/editor -B build/editor-release -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DVOXEL_ENABLE_CLANG_TIDY=OFF -DVOXEL_EDITOR_BUILD_TESTS=OFF
	cmake --build build/editor-release --target run_editor

debug:
	cmake -S cpp/editor -B build/editor -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build build/editor --target run_editor

build:
ifeq ($(BUILD_SOURCE),cli)
	cargo build -p voxel_cli
else
	cmake -S cpp/$(BUILD_SOURCE) -B $(BUILD_DIRECTORY) -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build $(BUILD_DIRECTORY) --target $(BUILD_TARGET)
endif

profile:
	cmake -S cpp/editor -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
		-DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF \
		-DVOXEL_EDITOR_BUILD_TESTS=OFF
	cmake --build build/profile --target run_editor

env:
	cargo build --release -p voxel_cli
	cmake -P cmake/env.cmake

fmt:
	cmake -DVOXEL_FORMAT_CHECK=OFF -P cmake/format.cmake

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake -DVOXEL_FORMAT_CHECK=ON -P cmake/format.cmake
	cmake -DVOXEL_BUILD_DIR=build/debug -P cmake/tidy.cmake
