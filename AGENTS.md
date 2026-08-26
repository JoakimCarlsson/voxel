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
make golden         # re-render the committed golden reference image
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
builds and still passes the test suite. `make engine-test` runs a real
multi-frame loop on the null platform and the null renderer, so it needs
neither a window nor a driver; the one test that does need a device -- the
golden image -- skips itself without one.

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

7. **Keep the frame's phases ordered and separate.** `World.step` runs
   kinematic, collapse, refresh, index, contacts, reduce, islands, solve,
   capture, impact, debris, sensors. Interleaving them costs determinism, which is what makes a
   misbehaving collapse debuggable. Kinematic is first so every later phase sees
   this frame's pose. Debris reads what the solve decided and then destroys and
   converts bodies; collapse at the top of the next frame is the first thing to
   see the result. Sensors are after debris so every handle they report still
   resolves.

8. **A phase that fans out must partition its output and merge it in a fixed
   order.** Reduction is between them for this reason: it runs on the calling
   thread, over the merged contact list, so what the solver is given cannot
   depend on how generation fanned out. Contact generation and the solve run on
   worker tasks when `World.useThreads` has been called, and a threaded frame is required to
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

13. **Device readbacks are one frame behind.** The shader's ray counters
    describe the frame *before* the one being built. Code that needs them to
    line up with the current world -- a measurement window closing, a test --
    must call `Gpu.finish` first. Nothing else is read back: "what is under the
    crosshair" is a CPU question, answered by `physics/query.zig`.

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
    A camera is game data: `runtime.run` holds none and asks for them each
    frame, and `view.Camera`'s defaults sit at the origin rather than anywhere
    in a scene.

16. **The engine owns the frame loop.** `runtime.run` drives the timestep and
    calls the game's `setup`, `input`, `cameras`, `drawDebug` and `drawUi`. A
    game must not run its own accumulator: the solver is stable only at
    `config.dt`, and the catch-up policy in `runtime.zig` is what keeps that
    true at any frame rate.

17. **A body the debris phase settled must not be promoted back to dynamic.**
    `World.collapse` promotes any static body holding one unanchored component,
    and `Body.anchor_below` anchors nothing by default, so a settled body would
    be promoted straight back on the next relabel and the conversion would look
    like a no-op. `Body.settled` is what stops it, and `Body.wake` is what clears
    it again. Code that turns a body static outside the debris phase has to
    decide which side of this it is on.

18. **A spatial query is illegal inside a `World.step` phase.** Collapse creates
    and destroys bodies mid-step and refresh rebuilds derived data mid-step, so
    an answer taken there describes a world that half exists. `World`'s query
    wrappers assert `!in_step`; call them from the game's `input` hook, from the
    entity update hook, or anywhere else between steps.

19. **`physics/query.zig` and `raymarch.comp` walk the same lattice, and must
    agree.** Both run a mip-skipping DDA over `Chunk.mip`. They are the CPU and
    GPU answers to one question, and a shot the eye can see connect has to
    connect. Change the traversal in one and change it in the other.

20. **The order `contacts.reduce` emits a manifold's points in is a simulation
    result, not a detail.** The solve is sequential impulses, so the order it
    visits one plane's points in changes where a body ends up. `reduce` keeps
    the contact list's order for exactly this reason; emitting the four points
    in the order they were selected, with nothing dropped at all, raised
    `max_penetration` on `pile` by two orders of magnitude and stopped the heap
    settling. See `docs/physics.md`.

21. **A voxel edit `World` cannot see leaves the body index stale.** `World.bvh`
    is what contact generation and every query use instead of scanning the
    registry. `step`, `addBody`, `removeBody` and `carveSphere` mark it stale
    themselves; `voxel/edit.zig` applied straight to a `*Body` does not, because
    `World` is never told. Call `World.invalidateIndex` after one, or the next
    query answers from the box the body used to have. This is `Body.dirty` and
    `Scene.invalidate` again, one level up.

22. **`Bvh.Node`, `Bvh.max_stack` and `raymarch.comp` are one layout.**
    `Bvh.Node` is uploaded verbatim as the shader's `BvhNode`, with the child
    index and the leaf count read out of the `w` lanes by `floatBitsToUint`, and
    the shader's `BVH_STACK` must equal `Bvh.max_stack`. A `@sizeOf` assertion
    catches a resize; nothing catches a reordered field or a deeper tree, which
    renders holes in the world instead.

23. **The platform and renderer seams are comptime, and adding a runtime one
    silently costs a frame.** `runtime.run` takes both backends as comptime
    parameters, so `win.poll` and `renderer.draw` are direct calls that inline.
    A backend selected through a vtable or a tagged union would put an indirect
    call on the hottest per-frame paths and would compile and run correctly, so
    nothing catches it but this line. See `platform/platform.zig` and
    `render/renderer.zig` for the interfaces and `docs/rendering.md` for why.

24. **Nothing below the renderer seam may import `Scene`, `World` or
    `DebugDraw`.** `Device`, `Swapchain`, `Staging`, `Pipelines`, `passes`,
    `Counters` and `offscreen` take what they need as parameters; `Gpu` is the
    only module that knows both sides, and `golden.zig` is the only other file
    allowed to, because a golden-image test has to build a world and open a
    device. An upward import compiles and makes the next backend impossible.

25. **Debug geometry is not depth tested, and `-Ddebug_draw=false` must leave
    nothing behind.** `DebugDraw` projects on the CPU onto the UI `Layer`, so a
    line behind a wall draws over it. Compiled out, the capacity is zero and
    every submission returns on a comptime constant; a runtime `if (enabled)`
    guard instead would keep the arguments alive and cost frame time in a build
    that asked for none.

26. **`Body.dirty` cannot carry anything to the next frame; `Body.overloaded`
    is what does.** The collapse phase's load solve runs on the bodies the
    frame's dirty snapshot named, and `refresh` clears `dirty` later in the same
    frame -- so a body that shed voxels under load would never be looked at
    again, and a structure would fail once and stop. `Body.overloaded` is set
    when a solve took voxels off a body and cleared by the first solve that
    finds none, and the snapshot takes a body with either flag. Any other
    "look at this body again next frame" signal needs the same treatment; the
    dirty flag will eat it.

27. **The collapse phase stresses only `.static` bodies; the impact phase
    fractures only `.dynamic` ones.** `Body.anchor_below` is what the standing
    load solve treats as support, and a dynamic body is held by contacts, which
    that solve cannot see -- a promoted body keeps the `anchor_below` it had as
    static geometry, so stressing it would load a body in free fall from an
    anchor it no longer has. The impact phase is the other half: its sinks are
    the voxels a body landed on, and a static body is not the thing being
    arrested. Together they cover every body exactly once. See `World.collapse`,
    `World.impact` and `voxel/stress.zig`.

28. **The impact phase reads `Contact.approach_velocity`, not
    `normal_impulse`.** The approach velocity is sampled by the narrowphase
    before gravity and before the solve, so it is the frame's collision energy
    and nothing else. `normal_impulse` after the solve also carries the resting
    load and the warm-start history, so a body sitting still has a large one --
    driving fracture off it would crumble anything heavy that merely stands
    there. A body at rest has an approach velocity near zero.

29. **A voxel is judged on the load that passes *through* it, not on the load
    including its own weight.** `voxel/stress.zig` subtracts `Options.scale`
    before comparing against `material.physical.strength`, so a voxel with
    nothing outboard of it never fails however hard the body is loaded. Drop the
    subtraction and the standing case barely moves -- one unit against strengths
    in the hundreds -- while every impact turns into an erasure: a tree landing
    at 25 gravities puts all ten thousand of its leaf voxels over leaves'
    strength of 16 on self-weight alone, and 98% of the tree vanishes instead of
    breaking into fragments. The two tests that hold this are "carrying only
    itself never destroys a voxel" and "a neck fails before what hangs off it
    does".

30. **The collapse phase's cost is per dirty *body*, not per voxel changed.**
    `connectivity.label` and `voxel/stress.zig` each walk every solid voxel of a
    body whenever any of it changes, so one shot at a 217k-voxel body costs the
    same as demolishing it. A scene built as one big body reads as a frame-rate
    collapse the moment the player pulls the trigger: `game/src/yard.zig` is
    fifteen bodies for this reason, and `yard_shots` is the bench scene that
    measures it. Build a scene out of the pieces that can fall independently.

31. **A load solve takes everything over its limit, never a fraction of it.**
    Failing the worst few per step sounds like sag and is not: the tear crawls
    across a section a voxel per frame, and every one of those frames pays a
    whole solve over the body. Measured on `yard_cut`, a 5% band gave 3.6
    failures per solve over 68 solves where taking all of them gives 117 over 5.
    Progressive behaviour comes from the load redistributing onto the survivors
    between steps, not from a cap.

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
| `docs/entities.md` | the entity layer, its link to bodies, the collapse policy |
| `docs/physics.md` | body kinds, collision model, contact generation, solver, queries |
| `docs/rendering.md` | the platform and renderer seams, Vulkan renderer, scene packing, resolutions, debug UI, debug draw, the golden image |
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

Rendering bugs here have twice been invisible to tests. `render/golden.zig`
catches a change to the raymarched image on a machine with a driver; it does not
cover the compositor, the swapchain or the overlay. For visual changes, run
`make run` and look at the window.

The renderer itself cannot be unit tested -- opening a device in a test would
make the suite depend on a GPU. What *is* testable is checked instead: `Scene`
packing against the layout the shader indexes, `Layer` premultiplication,
`vk`'s struct sizes against the specification, and the counter slots against
the constants in the shader. The traversal itself is checked by its counters:
`room_inside` must report `dda_steps_per_ray` 17.6 and `pile` must report
`aabb_tests_per_ray` 2.0. Re-measure and update these in the same change as
anything that alters the demo scene or the traversal; a figure nobody rechecks
stops being a regression test.

`vk.zig`'s dispatch tables are `inline for`s over their own fields, so nothing
analyses their bodies until something calls them -- which no test can do without
a driver. `test "the dispatch tables compile"` takes their addresses to force
it. Without that, a wrong entry-point signature passes `make test` and
fails `make`, which has happened once.

`Device`, `Swapchain`, `Staging`, `Pipelines`, `passes`, `Counters`,
`offscreen` and `Gpu` have the same problem for the same reason, and each
carries a `"compiles without a driver to call it"` test that takes the addresses
of its device-only functions. Add to that list whenever you add a function no
test can reach, or it goes unanalysed until `make`.

The golden-image test in `render/golden.zig` is the one test that opens a
device, and it skips itself when none opens. Rendering is otherwise still
checked indirectly, so `make run` remains the visual check.

## When you finish

Update documentation in the same change as the code:

- A new invariant a future agent could violate goes in this file.
- A new counter or metric goes in `docs/profiling.md`.

Do not restate anything a compiler, test or formatter already enforces, and do
not duplicate a fact that lives in a module header — link to it. Every fact
should have exactly one home, or the copies drift and an agent trusts the wrong
one.

State what you did not do, and why, rather than leaving it implied.
