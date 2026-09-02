# AGENTS.md

Voxel destruction engine in Zig. Everything is voxels, everything breaks, and
what is left must hold itself up or fall.

Read this file fully. Load `docs/` only when the task touches that area.

## Commands

```
make                # build (defaults to ReleaseFast)
make test           # the test suite, plain and instrumented, plus the products'
make engine-test    # the engine alone, with no product in the module graph
make run            # interactive window
make bench          # the benchmark harness: scenes, then capacity sweeps
make bench-check    # ... compared against bench/baseline.json, gating on it
make lint           # zig fmt --check
make check          # lint, then every test
make help           # every target
```

One package, one `build.zig` at the repository root. `make` is the entry point;
without it, `zig build` works from the root.

Extra arguments go through `ARGS`: `make run ARGS="--native"`.

Requires Zig 0.16.x (`zig version` to check) and `glslc` from the Vulkan SDK.
The build finds it through `VULKAN_SDK`, the versioned directories under
`<drive>\VulkanSDK`, or `PATH`, and says what to install if it finds none;
`-Dglslc=<path>` overrides the search. Running additionally needs a Vulkan
driver; the loader is opened at run time, so a machine without one still
builds and still passes the test suite. `make engine-test` runs a real
multi-frame loop on the null platform and the null renderer, so it needs
neither a window nor a driver.

Verify every change with `make test`. For anything touching performance, run
`make bench` and read the deltas: it is headless, so a collision or solver
change is answered without playing the game. `-Dprofile=true` adds the
fine-grained ray counters, at the cost of moving every timing. The `F1` overlay
is for watching a live scene instead. `docs/profiling.md` says what each metric
means and how the harness works.

Use `-Doptimize=Debug` only when debugging: the simulation in Debug is slow
enough to read as a broken engine rather than a debug build.

## Layer rules -- the thing to get right

```
P2  game/  bench/               gameplay, and what the engine costs
P1  runtime/                    the host: window, renderer, frame loop
=== engine/engine.zig ========= the facade; everything above enters here
L8  renderer/
L7  scene/
L6  simulation/
L5  destruction/
L4  physics/
L3  geometry/
L2  voxel/     gpu/     assets/
L1  platform/  jobs/
L0  core/
```

Every layer is a module in `build.zig` with an explicit `.imports` list, and
that list **is** the rule: a module absent from another's list cannot be
imported from it, and the compiler says so. The graph:

```
core         -> (nothing but the standard library, plus build_options)
platform     -> core
jobs         -> core
voxel        -> core, jobs
gpu          -> core
assets       -> core, voxel
geometry     -> core, jobs, voxel
physics      -> core, jobs, voxel, geometry
destruction  -> core, jobs, voxel, geometry, physics
simulation   -> core, jobs, voxel, geometry, physics, destruction
scene        -> core, assets, voxel, physics, simulation
renderer     -> core, platform, gpu, voxel, physics, simulation
engine       -> every subsystem above
runtime      -> engine
game         -> engine, runtime
bench        -> engine
```

A directory `foo/` is entered only through `foo/foo.zig`. Never import a file
inside another module's directory; the module entry file is the curated surface,
and widening it is the visible act.

**Adding an edge to this graph is an architectural change.** Say so in the commit
message. If a change seems to require a new upward or sideways edge, stop and say
so instead of adding it.

Products import `engine` and nothing else of the engine. The engine never names
a product: no file under `engine/` contains `runtime`, `game`, `bench` or
`editor`. `bench/` does not import `game` either, so a scene edit in the demo
cannot silently move every benchmark. The
compiler enforces the direction but not the spirit -- a room, a weapon or a key
binding in `engine/` compiles fine and is still wrong. The test is whether a
different game would want it.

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
   `core.Stats`. Do not add an `error.OutOfMemory` path to the frame loop.

5. **`Chunk.mip` may over-report occupancy, never under-report.** `set` marks a
   block; `clear` never unmarks. Under-reporting lets rays pass through solid
   geometry. Exactness comes only from `rebuildMip`.

6. **Convert between coordinate spaces with `Body`'s helpers.** `Body.pos` is the
   world position of the centre of mass, not the voxel origin. Never hand-roll
   the transform. See `docs/architecture.md`.

7. **Keep the frame's phases ordered and separate.** `simulation/pipeline.zig` runs
   kinematic, collapse, refresh, index, contacts, reduce, islands, solve,
   capture, impact, debris, sensors. Interleaving them costs determinism, which is what makes a
   misbehaving collapse debuggable. Kinematic is first so every later phase sees
   this frame's pose. Impact and debris both read what the solve decided: impact
   breaks material and debris destroys and converts bodies; collapse at the top
   of the next frame is the first thing to see either result. Sensors are after
   debris so every handle they report still resolves.

8. **A phase that fans out must partition its output and merge it in a fixed
   order.** Reduction is between them for this reason: it runs on the calling
   thread, over the merged contact list, so what the solver is given cannot
   depend on how generation fanned out. Contact generation and the solve run on
   worker tasks when `World.useThreads` has been called, and a threaded frame is required to
   produce what a single-threaded one produces, bit for bit -- `World`'s
   "threading the frame changes no result" test is what holds that. Two rules
   keep it true: a task writes only storage nobody else touches, and the merge
   order comes from the data, never from which task finished first. The solve
   relies on the same property from `physics/dynamics/island.zig`: a contact joins two bodies only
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
    crosshair" is a CPU question, answered by `physics/world/`.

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
    calls the game's `setup`, `input`, `cameras` and `drawUi`. A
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

19. **`voxel/queries/dda.zig` and `raymarch.comp` walk the same lattice, and must
    agree.** Both run a mip-skipping DDA over `Chunk.mip`. They are the CPU and
    GPU answers to one question, and a shot the eye can see connect has to
    connect. Change the traversal in one and change it in the other.

20. **The order `manifold.reduce` emits a manifold's points in is a simulation
    result, not a detail.** The solve is sequential impulses, so the order it
    visits one plane's points in changes where a body ends up. `reduce` keeps
    the contact list's order for exactly this reason; emitting the four points
    in the order they were selected, with nothing dropped at all, raised
    `max_penetration` on `pile` by two orders of magnitude and stopped the heap
    settling. See `docs/physics.md`.

21. **A voxel edit `World` cannot see leaves the body index stale.** `World.bvh`
    is what contact generation and every query use instead of scanning the
    registry. `step`, `addBody`, `removeBody` and `carveSphere` mark it stale
    themselves; `Body.fillBox` applied straight to a `*Body` does not, because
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
    `renderer/renderer.zig` for the interfaces and `docs/rendering.md` for why.

24. **Nothing below the renderer seam may import `Scene` or `World`.**
    `Device`, `Swapchain`, `Staging`, `Pipelines`, `passes`, `Counters` and
    `offscreen` take what they need as parameters; `Gpu` is the only module that
    knows both sides. An upward import compiles and makes the next backend
    impossible.

25. **On a body it damages, the impact phase writes voxels, `Body.dirty` and
    `Body.wake` -- never a velocity or a transform.** `destruction/impact.zig`
    reads the solve's impulses and breaks the material they acted on. The contact
    impulse has already slowed the impacting body this frame, so charging it
    again for the damage would take the energy twice. The rubble it creates is
    the exception and is not the same thing: a new body's velocity is set once,
    at birth. It also reads `Contact.peak_normal_impulse` rather than
    `normal_impulse`: the solve's relax pass drives the accumulated impulse back
    towards zero, and reaches zero at a contact the frame ends separating, which
    is exactly the collision worth breaking something over.

26. **A resting contact must never damage anything.** `config.impact_speed_min`
    is what holds that: reduction gives one contact plane at most four points, so
    those four carry a whole tower's weight, and a load test alone would grind a
    settled structure away. Damage is gated on the contact's closing speed and a
    settled scene therefore produces the numbers it produced before the phase
    existed. `impact_sites` stuck above zero on a still scene means the gate has
    been lowered too far.

27. **Stillness needs both tests, and either one passing is enough.**
    `Body.isStill` accepts a body that has barely *moved* or one that is barely
    *fast*, because the two fail on opposite scenes. A body jittering in a pile
    has a real velocity and goes nowhere, so a speed test alone leaves it awake
    for ever -- eleven bodies and 177 contacts on the demo scene. A body creeping
    in a settling heap is too slow to see but never stops, and drift measured
    from an anchor grows until it trips, so a drift test alone made the `pile`
    fixture take four times as long to settle. Deleting either half regresses one
    of those and neither shows up in a small scene. `merge` and `settle` both
    require a *sleeping* body, so getting this wrong gates the whole debris
    pipeline. See `docs/physics.md`.

28. **Moving a body outside the solver requires `Body.anchorSleepTest`.**
    `sleepDrift` is measured from a pose captured when the timer last restarted,
    so assigning `pos` or `rot` directly -- a test fixture, a teleport -- reads as
    drift and wakes the body on the next check. `recomputeMass` is the one place
    exempt, because it shifts the anchor by the same amount it shifts `pos`:
    removing voxels moves the centre of mass without moving any material.

29. **The cohesion pass runs before the relabel, and only sheds what it can
    reach from the core.** `destruction/cohesion.zig` decides what a body's
    materials can still carry; two things about it are easy to get wrong and
    silently destroy a scene. The core must include anchored voxels *and* the
    structural material reachable from them, or a limited material at the anchor
    -- a lawn -- caps everything standing on it, which sheds the roof of a house
    built on grass. And a voxel the walk cannot reach must be left alone, not
    shed: a severed crown is unreachable by definition, and shedding it would
    dissolve every fragment the moment it came loose. The relabel that follows in
    the same call is what drops the unreachable part as one body.

30. **A material's `cohesion.span` must stay above the scale of the geometry
    built from it.** Below it, that geometry falls apart on the first relabel
    rather than when something hits it. This is why the demo tree carries a twig
    skeleton: 20% of a bare canopy sits further from wood than `leaves` reaches.
    `scenes`' "every leaf is close enough to wood" test pins the pair together;
    changing either span or canopy without the other is what it catches.

31. **`Contact.PointId` names the surface voxel that produced the contact, and
    the struct must stay free of padding.** The voxel is a coordinate in the
    probing body's own lattice, so it does not move while the bodies do; keying
    on the *other* body's cell, as this once did, gives an identity that shifts
    whenever the pair slides. It is `extern` with a `u32` face for the padding
    reason: `pipeline`'s "one worker and sixteen reduce to the same manifolds"
    compares these by their bytes, and with three undefined padding bytes it
    reported differences that did not exist -- which is what made that test flaky
    in Debug on a clean tree. Adding a field narrower than its alignment brings
    the flake back.

32. **`warm_start_hit_rate` is diluted by speculative contacts.** Two thirds of
    the contacts on a heap are generated inside `probe.speculative_margin`
    without ever touching, so they end the frame with no impulse, are not
    captured, and cannot be warm started. A reading of 0.29 there is about 85% of
    the *load-bearing* contacts, not a broken cache. Diagnosing it as contact
    churn once cost a wrong commit message; see `docs/physics.md`.

33. **A code-driven body is moved by writing `vel`, never by assigning `pos`.**
    `kinematic.integrate` skips a body whose `vel` and `omega` are both zero,
    and that skip takes `World.disturbOverlapping` with it, so a body teleported
    by `pos` never wakes the sleeping rubble it walks into and passes straight
    through geometry the renderer is drawing. `Body.velocityAt` reports the same
    `vel` to every contact resolved against it, so a `pos`-driven body also
    reads to the solver as a static wall that jumps: it pushes nothing and
    carries nothing. Compute the safe displacement first and hand it over as
    `displacement / config.dt`; `simulation/character.zig` is the worked example.

34. **A kinematic body is never the first body of a pair, so it has no contacts
    of its own — not even against the ground plane.** `pairs.firstBody` requires
    `.dynamic` and awake, and `ground.groundContacts` is only reached from a
    first body's pass. So driving one is free of narrowphase cost and gets
    contacts *against* it for nothing, and gets nothing at all that holds it up:
    whatever drives it owns its collision entirely. A controller that leans on
    the solver for its own floor sinks through y = 0 wherever a scene forgot to
    build a slab, which is the case no test covers. `Character` clamps its feet
    to y = 0 itself for exactly this reason.

35. **A CCD body needs both swept broadphase bounds and swept voxel probes.**
    `narrowphase.generate` enables the pair only when frame motion crosses the
    body's smallest half-extent; growing only the BVH query still probes the old
    pose and misses the wall, while sweeping probes behind an unswept query never
    receives the wall as a candidate. Swept contacts subtract
    `probe.speculative_margin` from time-of-impact separation so the final solver
    substep stops at the surface instead of half a voxel inside it. Keep the
    discrete fast path separate: making every resting pair pay motion math moves
    the collision benchmarks without improving their contacts.

## Finding your way around

`engine/engine.zig` is the facade and the index of the whole engine;
`game/src/root.zig` indexes the game. Both are code, so unlike a list in this
file they cannot go stale — read the one for the side you are changing, then the
module entry file (`foo/foo.zig`) of whatever it points at, then the header of
the file that names. Module headers state the layer, units, preconditions, what
mutates, allocation behaviour and thread safety.

Deeper background, loaded on demand:

| Document | Covers |
|---|---|
| `docs/architecture.md` | data model, coordinate spaces, the frame, collapse |
| `docs/entities.md` | the entity layer, its link to bodies, the collapse policy |
| `docs/physics.md` | body kinds, collision model, contact generation, solver, queries |
| `docs/rendering.md` | the platform and renderer seams, Vulkan renderer, scene packing, resolutions, debug UI |
| `docs/profiling.md` | how to diagnose performance, metric contract |
| `docs/style.md` | code and documentation conventions |

## Conventions

- Metres, seconds, kilograms, radians. Right-handed, +Y up.
- Allocators are parameters, never globals. `profile` is the one exception and
  is process-wide instrumentation.
- Files and directories are `snake_case`. A file exposing one type is named for
  it: `body.zig` exposes `Body` with `const Body = @This()`. A file named for a
  plural or a verb is a namespace of functions: `queries.zig`, `edit.zig`.
- One type per file. `math/` is `vec3.zig`, `ivec3.zig`, `quat.zig`, `mat3.zig`;
  `containers/` is `handle.zig` and `slot_map.zig`.
- A directory carries a `name.zig` that re-exports the rest and states what the
  stage is for; that file is the one to read first, and for a registered module
  it is the only way in.
- Prefer larger cohesive files with their tests at the bottom.
- Nothing is thread-safe unless its own documentation says so. The exceptions
  are named in their own headers: `narrowphase.generateParallel`,
  `solver.stepThreaded` and the `island.Set` they read.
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

Rendering bugs here have twice been invisible to tests. Nothing in the suite
looks at a rendered image, so for visual changes run `make run` and look at the
window.

The renderer itself cannot be unit tested -- opening a device in a test would
make the suite depend on a GPU. What *is* testable is checked instead: `Scene`
packing against the layout the shader indexes, `Layer` premultiplication,
`vk`'s struct sizes against the specification, and the counter slots against
the constants in the shader. The traversal itself is read off the overlay's
counters: `dda_steps_per_ray` and `aabb_tests_per_ray` on the demo scene, before
and after anything that alters the scene or the traversal.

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

## When you finish

Update documentation in the same change as the code:

- A new invariant a future agent could violate goes in this file.
- A new counter or metric goes in `docs/profiling.md`.
- A new benchmark scene goes in `bench/src/cases.zig` and its table in
  `docs/profiling.md`. Case and axis names are matched by `--case` and printed
  in every report, so renaming one breaks comparison with recorded runs.

Do not restate anything a compiler, test or formatter already enforces, and do
not duplicate a fact that lives in a module header — link to it. Every fact
should have exactly one home, or the copies drift and an agent trusts the wrong
one.

State what you did not do, and why, rather than leaving it implied.
