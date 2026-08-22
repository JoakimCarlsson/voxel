# AGENTS.md

Voxel destruction engine in Zig. Everything is voxels, everything breaks, and
what is left must hold itself up or fall.

Read this file fully. Load `docs/` only when the task touches that area.

## Commands

```
zig build                     # build (defaults to ReleaseFast)
zig build test                # the test suite, plain and instrumented
zig build run                 # interactive window
zig build bench               # profiling scenes
zig build run -- --headless   # scripted run, prints frame stats, no window
```

Requires Zig 0.16.x; `zig version` to check. No other dependencies.

Verify every change with `zig build test`. For anything touching performance,
run `zig build bench` before and after and report the delta.

Use `-Doptimize=Debug` only when debugging: Debug raymarching is roughly 20x
slower, which reads as a broken engine rather than a debug build.

## Non-negotiable invariants

Breaking one of these produces code that compiles, reads correctly, and is
wrong. None of them is recoverable by inspecting the code.

1. **Refer to bodies by `Body.Id`, never by pointer, across a `World.step`.**
   Collapse destroys and creates bodies inside the frame, so a `*Body` taken
   before a step may dangle after it. Re-resolve with `World.get`.

2. **Set `Body.dirty` in any code that edits voxels.** Mass properties, the
   surface list, the bounds cache and the chunk mips are derived and rebuilt by
   `Body.refresh`. Reading them while dirty gives stale answers.

3. **Never call `Grid.bounds` in a loop.** It scans every chunk's bitset. Use
   `Body.voxelBounds`, which is cached. The `grid_rows_scanned` counter exists to
   catch a regression here; it must stay at zero per ray.

4. **A full budget is not an error.** `config.budget` capacities are
   preallocated. Code that hits one picks a behaviour and records it in
   `World.Stats`. Do not add an `error.OutOfMemory` path to the frame loop.

5. **`Chunk.mip` may over-report occupancy, never under-report.** `set` marks a
   block; `clear` never unmarks. Under-reporting lets rays pass through solid
   geometry. Exactness comes only from `rebuildMip`.

6. **Convert between coordinate spaces with `Body`'s helpers.** `Body.pos` is the
   world position of the centre of mass, not the voxel origin. Never hand-roll
   the transform. See `docs/architecture.md`.

7. **Keep the frame's phases ordered and separate.** `World.step` runs collapse,
   refresh, contacts, solve, capture. Interleaving them costs determinism, which
   is what makes a misbehaving collapse debuggable.

## Finding your way around

`src/root.zig` is the module index. It is code, so unlike a list in this file it
cannot go stale — read it first, then the module header of whatever it points at.
Module headers state units, preconditions, what mutates, allocation behaviour and
thread safety.

Deeper background, loaded on demand:

| Document | Covers |
|---|---|
| `docs/architecture.md` | data model, coordinate spaces, the frame, collapse |
| `docs/physics.md` | collision model, contact generation, solver |
| `docs/rendering.md` | raymarcher, resolutions, window, debug UI |
| `docs/profiling.md` | how to diagnose performance, metric contract |
| `docs/decisions.md` | what was tried, what was measured, what failed |
| `docs/style.md` | code and documentation conventions |

## Conventions

- Metres, seconds, kilograms, radians. Right-handed, +Y up.
- Allocators are parameters, never globals. `profile` is the one exception and
  is process-wide instrumentation.
- `Foo.zig` exposes type `Foo`; `lowercase.zig` is a namespace of functions.
- Prefer larger cohesive files with their tests at the bottom.
- Nothing is thread-safe unless its own documentation says so.
  `raymarch.renderThreaded` is the exception.
- Documentation states contracts, not rationale. See `docs/style.md`.

## Testing

Tests live at the bottom of the file they test. `zig build test` runs the suite
twice, once with profiling counters compiled in, so instrumented code cannot rot.

Write tests that pin behaviour which would otherwise regress silently. Worth
imitating: `Body` "recomputing mass keeps voxels in place in the world", `greedy`
"quads never overlap and cover every visible face exactly once", `Chunk` "mip
never claims empty where a voxel is solid".

Rendering bugs here have twice been invisible to tests. For visual changes use
`--screenshot` and look at the image.

## Before you start

Read `docs/decisions.md`. It records measurements and dead ends, including
optimisations that did not work and why. Two performance theories have already
been wrong; the file exists so they are not tried a third time.

## When you finish

Update documentation in the same change as the code:

- A new invariant a future agent could violate goes in this file.
- A performance result, positive or negative, goes in `docs/decisions.md` with
  its measurement.
- A new counter or metric goes in `docs/profiling.md`.

Do not restate anything a compiler, test or formatter already enforces, and do
not duplicate a fact that lives in a module header — link to it. Every fact
should have exactly one home, or the copies drift and an agent trusts the wrong
one.

State what you did not do, and why, rather than leaving it implied.
