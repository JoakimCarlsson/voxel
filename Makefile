TARGET ?= editor

ifeq ($(filter $(TARGET),editor cli),)
$(error TARGET must be 'editor' or 'cli')
endif

.PHONY: run debug build env fmt lint test

run:
	cargo run --release -p voxel_editor

debug:
	cargo run -p voxel_editor

build:
ifeq ($(TARGET),cli)
	cargo build -p voxel_cli
else
	cargo build -p voxel_editor
endif

env:
	cargo install --path crates/voxel_cli --locked
	cargo install --path crates/voxel_editor --locked

fmt:
	cargo fmt --all

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace
