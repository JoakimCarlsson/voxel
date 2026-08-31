ZIG ?= zig

ARGS ?=

OPTIMIZE ?= ReleaseFast
OPT := -Doptimize=$(OPTIMIZE)

BASELINE ?= bench/baseline.json

.PHONY: all build run bench bench-baseline bench-check test engine-test fmt lint check clean help

all: build

build:
	$(ZIG) build $(OPT)

run:
	$(ZIG) build run $(OPT) -- $(ARGS)

bench:
	$(ZIG) build bench $(OPT) -- $(ARGS)

bench-baseline:
	$(ZIG) build bench $(OPT) -- --json $(BASELINE) $(ARGS)

bench-check:
	$(ZIG) build bench $(OPT) -- --baseline $(BASELINE) $(ARGS)

test:
	$(ZIG) build test $(OPT)

engine-test:
	$(ZIG) build engine-test $(OPT)

fmt:
	$(ZIG) fmt build.zig engine runtime game bench

lint:
	$(ZIG) fmt --check build.zig engine runtime game bench

check: lint test

clean:
	rm -rf zig-out .zig-cache

help:
	@grep -E '^[a-z][a-z-]*:' $(firstword $(MAKEFILE_LIST)) | cut -d: -f1
