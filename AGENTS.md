# AGENTS.md

Voxel destruction engine in Zig. Everything is voxels, everything breaks, and
what is left must hold itself up or fall.

Read this file fully. Load `docs/` only when the task touches that area.

## Commands

```
make                # build (defaults to ReleaseFast)
make test           # the test suite, plain and instrumented, plus the game's
make engine-test    # the engine alone, with no game in the module graph
make run            # interactive window
make bench          # profiling scenes
make lint           # zig fmt --check
make check          # lint, then every test
make help           # every target
```

There is no `build.zig` at the repository root: each package owns its own, under
`engine/` and `game/`. `make` is the entry point. Without it, use
`zig build --build-file game/build.zig`.

Extra arguments go through `ARGS`: `make bench ARGS="--scene pile --json"`.

Requires Zig 0.16.x (`zig version` to check) and `glslc` from the Vulkan SDK.
The build finds it through `VULKAN_SDK`, the versioned directories under
`<drive>\VulkanSDK`, or `PATH`, and says what to install if it finds none;
`-Dglslc=<path>` overrides the search. Running additionally needs a Vulkan
driver; the loader is opened at run time, so a machine without one still
builds and still passes the test suite.

Verify every change with `make test`. For anything touching performance,
run `make bench` before and after and report the delta. `make bench
ARGS="--threads 1"` is the same measurement with the simulation's fan-out
switched off, which is how a threading change is told apart from a real one.

Use `-Doptimize=Debug` only when debugging: the simulation in Debug is slow
enough to read as a broken engine rather than a debug build.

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
   refresh, contacts, islands, solve, capture, debris. Interleaving them costs
   determinism, which is what makes a misbehaving collapse debuggable. Debris is
   last because it reads what the solve decided and then destroys and converts
   bodies; collapse at the top of the next frame is the first thing to see the
   result.

8. **A phase that fans out must partition its output and merge it in a fixed
   order.** Contact generation and the solve run on worker tasks when
   `World.useThreads` has been called, and a threaded frame is required to
   produce what a single-threaded one produces, bit for bit -- `World`'s
   "threading the frame changes no result" test is what holds that. Two rules
   keep it true: a task writes only storage nobody else touches, and the merge
   order comes from the data, never from which task finished first. The solve
   relies on the same property from `islands`: a contact joins two bodies only
   when both are dynamic, so an impulse can never cross between islands.

9. **A `World` holding a body cannot be copied or moved.** Every body's grid
   points at `World.pool`, so a moved world leaves its bodies pointing into the
   original. Build one in place and pass it by pointer. This fails silently
   whenever the compiler happens to elide the copy, which is how it survived
   until a field was added to `World`.

10. **Profiler zones are main-thread only; counters are thread-local.** Only the
    thread that owns the frame may call `profile.begin`; a phase that fans out
    is timed by one zone around the whole fan-out. A worker must call
    `profile.flushThread` before it exits or its counts are lost.

11. **`raymarch.comp` duplicates `Chunk`'s layout constants, and `Scene.zig`
   asserts them.** A shader cannot read Zig constants, so `Chunk.dim`,
   `Chunk.mip_block` and the row width are written out in GLSL. Change one
   without changing the other and the build fails, which is the point; delete
   the assertions and it renders garbage instead.

12. **`Scene`'s change signature does not see a material-only edit.** It covers
   each body's handle, solid count, chunk count and bounds, so a rewrite that
   changes which material a voxel is without changing whether it is solid will
   not be uploaded. Call `Scene.invalidate` after one. Nothing in the frame
   loop does this today.

13. **Device readbacks are one frame behind.** `Gpu.pick` and the shader's ray
    counters describe the frame *before* the one being built. Code that needs
    them to line up with the current world -- a measurement window closing, a
    test -- must call `Gpu.finish` first.

14. **The debug UI layer is premultiplied.** `Layer` clears to zero and
    `Canvas.blend` mixes from there, which *is* premultiplied alpha, and
    `composite.comp` relies on it. Adding an un-premultiply step at either end
    darkens every translucent panel.

15. **The engine must not know the game exists.** `game` imports `voxel`; never
    the reverse. The compiler enforces the direction — Zig module graphs are
    acyclic — but not the spirit: a room, a weapon, a key binding or a starting
    camera in `engine/` compiles fine and is still wrong. The test is whether a
    different game would want it. `Camera.move` is engine; which key calls it is
    game. The overlay is engine, because it describes the engine's own numbers.

16. **The engine owns the frame loop.** `runtime.run` drives the timestep and
    calls the game's `setup`, `input` and `drawUi`. A game must not run its own
    accumulator: the solver is stable only at `config.dt`, and the catch-up
    policy in `runtime.zig` is what keeps that true at any frame rate.

17. **A body the debris phase settled must not be promoted back to dynamic.**
    `World.collapse` promotes any static body holding one unanchored component,
    and `Body.anchor_below` anchors nothing by default, so a settled body would
    be promoted straight back on the next relabel and the conversion would look
    like a no-op. `Body.settled` is what stops it, and `Body.wake` is what clears
    it again. Code that turns a body static outside the debris phase has to
    decide which side of this it is on.

## Finding your way around

There are two modules, and two indexes. `engine/src/root.zig` indexes the engine
(`voxel`); `game/src/root.zig` indexes the game. Both are code, so unlike a list
in this file they cannot go stale — read the one for the side you are changing,
then the module header of whatever it points at. Module headers state units,
preconditions, what mutates, allocation behaviour and thread safety.

`tools/bench.zig` is the third consumer. It imports both, because its `room` and
`room_cut` scenes are the game's.

Deeper background, loaded on demand:

| Document | Covers |
|---|---|
| `docs/architecture.md` | data model, coordinate spaces, the frame, collapse |
| `docs/physics.md` | collision model, contact generation, solver |
| `docs/rendering.md` | Vulkan renderer, scene packing, resolutions, window, debug UI |
| `docs/profiling.md` | how to diagnose performance, metric contract |
| `docs/style.md` | code and documentation conventions |

## Conventions

- Metres, seconds, kilograms, radians. Right-handed, +Y up.
- Allocators are parameters, never globals. `profile` is the one exception and
  is process-wide instrumentation.
- `Foo.zig` exposes type `Foo`; `lowercase.zig` is a namespace of functions.
- Prefer larger cohesive files with their tests at the bottom.
- Nothing is thread-safe unless its own documentation says so. The exceptions
  are named in their own headers: `contacts.generateParallel`,
  `solver.stepThreaded` and the `islands.Set` they read.
- Documentation states contracts, not rationale. No comments inside a function
  body: hoist the note into the enclosing doc comment, or extract the block into
  a named function. See `docs/style.md`.

## Testing

Tests live at the bottom of the file they test. `make test` runs the suite
twice, once with profiling counters compiled in, so instrumented code cannot rot.

Write tests that pin behaviour which would otherwise regress silently. Worth
imitating: `Body` "recomputing mass keeps voxels in place in the world",
`connectivity` "every voxel lands in exactly one component", `Chunk` "mip never
claims empty where a voxel is solid".

Rendering bugs here have twice been invisible to tests, and there is no longer
a screenshot mode to catch them. For visual changes, run `make run` and look at
the window.

The renderer itself cannot be unit tested -- opening a device in a test would
make the suite depend on a GPU. What *is* testable is checked instead: `Scene`
packing against the layout the shader indexes, `Layer` premultiplication,
`vk`'s struct sizes against the specification, and the counter slots against
the constants in the shader. The traversal itself is checked by its counters:
`room_inside` must report `dda_steps_per_ray` 19.7 and `pile` must report
`aabb_tests_per_ray` 67. The `pile` figure was 73, inherited from the CPU
renderer this replaced, until the debris phase started merging its rubble; the `room_inside` one was 17.4 until the demo scene became a
house with a roof and interior, which is more geometry for a grazing ray to
cross.

`vk.zig`'s dispatch tables are `inline for`s over their own fields, so nothing
analyses their bodies until something calls them -- which no test can do without
a driver. `test "the dispatch tables compile"` takes their addresses to force
it. Without that, a wrong entry-point signature passes `make test` and
fails `make`, which has happened once.

The same gap covers every function only a real device reaches: nothing in
`Swapchain` past `init`, and most of `Device`'s setup. Zig analyses a function
only where it is called, so a broken or missing one there compiles clean under
`make test` and fails at `make` or `make bench`. `make check` is not enough for
a renderer change; build the binaries.

## When you finish

Update documentation in the same change as the code:

- A new invariant a future agent could violate goes in this file.
- A new counter or metric goes in `docs/profiling.md`.

Do not restate anything a compiler, test or formatter already enforces, and do
not duplicate a fact that lives in a module header — link to it. Every fact
should have exactly one home, or the copies drift and an agent trusts the wrong
one.

State what you did not do, and why, rather than leaving it implied.
