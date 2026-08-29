ZIG ?= zig

ARGS ?=

OPTIMIZE ?= ReleaseFast
OPT := -Doptimize=$(OPTIMIZE)

.PHONY: all build run test engine-test fmt lint check clean help

all: build

build:
	$(ZIG) build $(OPT)

run:
	$(ZIG) build run $(OPT) -- $(ARGS)

test:
	$(ZIG) build test $(OPT)

engine-test:
	$(ZIG) build engine-test $(OPT)

fmt:
	$(ZIG) fmt build.zig engine runtime game

lint:
	$(ZIG) fmt --check build.zig engine runtime game

check: lint test

clean:
	rm -rf zig-out .zig-cache

help:
	@grep -E '^[a-z][a-z-]*:' $(firstword $(MAKEFILE_LIST)) | cut -d: -f1
