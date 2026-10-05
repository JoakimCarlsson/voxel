TARGET ?= editor

ifeq ($(TARGET),engine)
BUILD_DIRECTORY := build/engine
else ifneq ($(filter $(TARGET),editor cli),$(TARGET))
$(error TARGET must be 'engine', 'editor' or 'cli')
endif

.PHONY: run debug build profile fmt lint env

run:
	cargo run --release -p voxel_editor

debug:
	cargo run -p voxel_editor

build:
ifeq ($(TARGET),engine)
	cmake -S cpp/engine -B $(BUILD_DIRECTORY) -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake --build $(BUILD_DIRECTORY) --target voxel_engine
else ifeq ($(TARGET),cli)
	cargo build -p voxel_cli
else
	cargo build -p voxel_editor
endif

profile:
	cmake -S cpp/engine -B build/profile -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
		-DVOXEL_ENABLE_PROFILER=ON -DVOXEL_ENABLE_SANITIZERS=OFF
	cmake --build build/profile --target voxel_engine

env:
	cargo build --release -p voxel_cli -p voxel_editor
	cmake -P cmake/env.cmake

fmt:
	cargo fmt --all
	cmake -DVOXEL_FORMAT_CHECK=OFF -P cmake/format.cmake

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cmake -S . -B build/debug -G Ninja -DCMAKE_BUILD_TYPE=Debug
	cmake -DVOXEL_FORMAT_CHECK=ON -P cmake/format.cmake
	cmake -DVOXEL_BUILD_DIR=build/debug -P cmake/tidy.cmake
