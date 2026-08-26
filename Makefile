ZIG ?= zig

ENGINE := --build-file engine/build.zig
GAME   := --build-file game/build.zig --prefix zig-out

ARGS ?=

OPTIMIZE ?= ReleaseFast
OPT := -Doptimize=$(OPTIMIZE)

.PHONY: all build run test engine-test bench golden fmt lint check clean help

all: build

build:
	$(ZIG) build $(GAME) $(OPT)

run:
	$(ZIG) build run $(GAME) $(OPT) -- $(ARGS)

test:
	$(ZIG) build test $(GAME) $(OPT)

engine-test:
	$(ZIG) build test $(ENGINE)

bench:
	$(ZIG) build bench $(GAME) -- $(ARGS)

golden:
	$(ZIG) build golden $(GAME) -- $(ARGS)

fmt:
	$(ZIG) fmt engine game tools

lint:
	$(ZIG) fmt --check engine game tools

check: lint test engine-test

clean:
	rm -rf zig-out .zig-cache engine/.zig-cache engine/zig-out game/.zig-cache game/zig-out

help:
	@grep -E '^[a-z][a-z-]*:' $(firstword $(MAKEFILE_LIST)) | cut -d: -f1
