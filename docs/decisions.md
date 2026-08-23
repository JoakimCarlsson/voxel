# Decisions

What was tried, what was measured, and what failed. Read this before optimising
or re-opening a design choice.

Entries are append-only. A negative result is as valuable as a positive one: two
performance theories here were confidently wrong, and the cost of rediscovering
that is a day each.

## Format

Each entry: what was believed, what was measured, what was decided. Numbers come
from `zig build bench` on one machine, so treat absolute values as
machine-specific and ratios as portable.

---

## Storage: dense chunks, not an octree

**Considered:** a sparse voxel octree, as most voxel renderers use.

**Decided:** fixed-size dense chunks in a hash map, sparsity by which chunks
exist.

Destruction rewrites voxels constantly. An octree edit restructures nodes; a
chunk edit is a hash lookup and an array store. Random access is O(1) and
meshing and connectivity are cache-linear. An octree remains the right structure
for a distant read-only LOD tier, which does not exist yet.

## Chunk dimension: 32

`Chunk.dim` is comptime specifically so this can be re-measured. 32 gives 32 KB
of material per chunk, which is L1-sized; 16 gives 4 KB and localises post-edit
work better, at eight times the chunk bookkeeping.

**Not yet measured.** Worth doing once destruction is heavier.

## Solver: substepping, not iteration

**Decided:** substepped sequential impulses with compliant normal constraints,
rather than more iterations of a single step.

A destruction engine's normal case is high mass ratios and deep piles — a slab
resting on gravel — which is where iterating one step goes soft and sinks. See
`docs/physics.md` for the mechanism.

## Solver inner loop stays one function

**Considered:** splitting the body of `solver.solveContacts` into a `Frame`
struct plus `solveNormal` and `solveFriction` helpers, so the normal and
friction halves are named instead of separated by comments.

**Measured:** `bench --scene pile`, solve zone, ms/frame.

| variant | solve ms/frame |
|---|---|
| one function | 1.94, 1.96 |
| split into helpers | 2.15, 2.13 |
| split, helpers marked `inline` | 2.08, 2.06, 2.03 |

**Decided:** keep it as one function.

`inline` recovers about half the loss and the rest does not come back. The two
halves are delimited by their own scopes and described in the function's doc
comment, which is enough. This is the one place in the engine where a long
function body is deliberate.

## Voxel inertia: box, not point mass

**Considered:** treating each voxel as a point mass, which drops the `m * s^2/6`
self term from every contribution in `Body.recomputeMass` and makes the inner
loop marginally cheaper.

**Decided:** keep the box term.

A point-mass tensor understates the inertia of a body whose voxels sit close to
its own centre of mass, and the error is worst exactly where fragments are
smallest. Small debris then spins far too freely. The term costs one add per
diagonal element.

## Speculative contact margin

**Symptom:** bodies rested at the correct height with near-zero penetration but
never slept. Angular velocity spiked intermittently.

**Cause:** body-vs-body contacts only existed after real penetration, so the
contact set flickered between "no contact, free fall" and "deep penetration,
large push-out". Warm starting amplified the wobble into a launch.

**Fix:** `contacts.probe` returns a signed distance, and contacts are generated
up to half a voxel before touching.

**Result:** settling went from never to under 50 frames, with zero drift and
zero residual penetration.

Loosening the sleep thresholds instead would have hidden the cause. Do not.

## Bounds caching — 75x

**Two wrong theories first**, both plausible, both stated confidently:

1. "It is the per-step hashmap lookups." Caching the chunk pointer across DDA
   steps took `chunk_lookups_per_dda_step` from 1.0 to 0.04 and the frame from
   80 ms to 72 ms. Real, minor.
2. "Rays cross empty space one voxel at a time, so it needs empty-space
   skipping." Wrong for this case: `dda_steps_per_ray` was 1.8.

**Actual cause,** found by adding a counter rather than reasoning: `Grid.bounds`
was called once per ray per body, scanning every chunk's occupancy rows.
`grid_rows_scanned_per_ray` read 4096; 581 M row reads per frame.

**Fix:** `Body.bounds_cache`, rebuilt in `refresh`.

**Result:** 487 ms → 6.5 ms per frame on `room`, 75x. The counter stays in the
profiler so a regression is visible.

A second instance of the same bug surfaced immediately: fragments created by
collapse rebuilt their surface list by hand instead of calling `refresh`, so they
never got a bounds cache. `room_cut` went 74.3 ms → 7.9 ms. Lesson: go through
`refresh`, never rebuild derived data piecemeal.

## Render threading — 5.6x

Bands of framebuffer rows across `std.Io.Group`. Bands partition the output, so
no locking. Measured 50.6 ms → 9.05 ms from 1 band to 16 on `room_inside`.

Counters had to become thread-local with a merge at the barrier: `dda_steps` is
the innermost loop in the engine, and an atomic there would cost more than it
measures.

## Empty-space skipping — chunk level alone does nothing

**Believed:** skipping absent chunks would fix `room_inside`, where
`dda_steps_per_ray` was 40.6.

**Measured:** implementing it changed `dda_steps_per_ray` by nothing at all. The
room spans only 8 chunks, so its hollow interior sits *inside* occupied chunks
and the skip never fires.

**Fix:** a second level — a 64-bit mip per chunk, one bit per 8-cubed block.

**Result:** `dda_steps_per_ray` 40.6 → 17.4; `room_inside` at 1080p 85.9 ms →
51.4 ms.

If a future scene is built from many sparse bodies rather than one hollow shell,
the chunk-level skip will start earning its keep. It is not dead code.

## Overlay drawn at window resolution

**Symptom:** the debug panel filled half the window and its bottom was clipped.

**Cause:** it was drawn into the 480x270 render target, which is then stretched
to the window. It scaled 1:1 with the window, so it always occupied the same
*fraction* of it.

**Fix:** `Window.beginComposite` upscales the scene into a client-resolution
buffer; the overlay draws into that.

A debug overlay wants constant apparent size — resizing should reveal more scene,
not a bigger panel.

## Render resolution follows the window

The render target was a hardcoded 480x270, which was a number that ran rather
than a decision. It now derives from the window with a divisor the overlay
exposes, because resolution is the dominant cost on a CPU raymarcher: 1080p is 16
times the pixels of 480x270.

## `-Doptimize` default

Defaults to ReleaseFast, since Debug raymarching looks like a broken engine.

Implemented by declaring the option by hand in both `build.zig` files. Passing
`preferred_optimize_mode` to `standardOptimizeOption` replaces `-Doptimize=` with
`-Drelease`, which silently breaks the flag everyone types.

## The renderer moved to Vulkan compute — 100x to 160x

**Decided:** the CPU raymarcher is gone. `raymarch.comp` runs the same traversal
as a compute shader; `render/Gpu.zig` owns the device, the swapchain and the two
dispatches.

**Measured**, 200 frames per scene, device time from timestamp queries against
the CPU renderer's recorded figures on the same machine:

| Scene | CPU 1080p, 16 threads | GPU 1080p | Ratio |
|---|---|---|---|
| `room` | 13.6 ms | 0.083 ms | 164x |
| `room_close` | 17.5 ms | 0.153 ms | 114x |
| `room_inside` | 51.4 ms | 0.499 ms | 103x |
| `pile` | 227 ms | 1.674 ms | 136x |

The ratios are more interesting than the absolute numbers, because they say the
win is not one trick: it is uniform across scenes that stress traversal depth
(`room_inside`), body count (`pile`) and pure fill (`room_close`).

**The port is checked by counters, not by eye.** The shader tallies
`dda_steps`, `chunk_lookups`, `aabb_tests` and both ray counts into a buffer
that is read back each frame, so the same ratios the CPU renderer produced are
still available. `room_inside` reports `dda_steps_per_ray` 17.37 against the
recorded 17.4, and `pile` reports `aabb_tests_per_ray` 72.95 against 73. Two
independent scenes matching to three digits is what says the traversal was
ported rather than reinvented.

The atomics that produce those counters are behind a specialization constant
tied to `-Dprofile`, so the shipped shader has none.

**What this changes about the project's bottlenecks.** Rendering was the
dominant cost in every scene and is now the dominant cost in none. `pile` is
2.5 ms per frame, of which 1.7 ms is the render and the rest is the solver — and
at 960 wide the render is 0.4 ms and the frame is still 2.5 ms, because
simulation does not care about resolution. The open item "a spatial index for
rays" has correspondingly lost most of its value; `aabb_tests_per_ray` is still
73 on `pile`, but 73 tests now cost 1.7 ms instead of 227 ms.

## Vulkan without a SDK dependency at build time

**Considered:** `vulkan-zig` or another generated binding, and linking
`vulkan-1`.

**Decided:** hand-written declarations in `render/vk.zig` for the ~70 entry
points the engine calls, loaded from `vulkan-1.dll` at run time through
`vkGetInstanceProcAddr`.

Nothing links against Vulkan, so the project still builds on a machine with no
Vulkan at all and a machine without a driver gets
`error.VulkanLoaderMissing` with a sentence about what to install, rather than
an executable that will not start. The dispatch tables are filled by an
`inline for` over their own field names, so adding an entry point is one line
and cannot get its name wrong.

The cost is that a struct in that file has to be exactly right. `VkPhysicalDeviceLimits`
is written out in full rather than abbreviated to the fields the engine reads,
because its eight `VkDeviceSize` members are 8-byte aligned and the padding they
introduce cannot be reproduced by counting `u32`s. There are `@sizeOf` tests for
the structs whose size is checkable.

`std.DynLib` has no Windows implementation in 0.16, so `LoadLibraryA` is
declared by hand next to the Win32 calls in `window.zig`.

## `glslc` is now a build dependency

**This reverses "no Vulkan SDK".** `build.zig` runs `glslc` and embeds the
resulting SPIR-V with `@embedFile`.

Finding it takes four attempts -- `-Dglslc=`, `VULKAN_SDK`, the versioned
directories under `<drive>\VulkanSDK`, then `PATH` -- and that is not
over-engineering, it is the first bug this change shipped. Checking
`VULKAN_SDK` and otherwise spawning bare `glslc` looks sufficient and is not:
the SDK installer sets that variable for shells started *afterwards*, so the
terminal that ran the install still cannot build, and the installer does not
put `glslc` on `PATH` at all. The directory scan covers exactly that gap.

The `PATH` search is done in `build.zig` rather than left to the process
spawn for the same reason: a missing compiler should be a sentence about the
Vulkan SDK, not `error: failed to spawn ... FileNotFound` on a command the
reader never typed. `b.addFail` carries the message, ordered before the
compile so it is what surfaces.

**Considered:** committing the compiled `.spv` alongside the GLSL, which would
keep the build dependency-free. Rejected because a checked-in binary that must
be regenerated by hand goes stale silently, and a stale shader is a rendering
bug with no compile error in front of it.

## Compositing through a blit, not straight into the swapchain

**Symptom, anticipated rather than suffered:** a storage image's format
qualifier in SPIR-V must match its view, and the presentable format is chosen by
the surface. `B8G8R8A8_UNORM` is the common one and GLSL has no `bgra8`
qualifier.

**Considered:** declaring `rgba8` and writing to a BGRA view anyway, which every
desktop driver tolerates and no specification allows; or swizzling in the shader
behind a push-constant flag.

**Decided:** the compositor writes its own `R8G8B8A8_UNORM` image and
`vkCmdBlitImage` copies it to the swapchain. A blit converts formats, where
`vkCmdCopyImage` between two 32-bit formats would silently swap red and blue.
The extra full-screen copy is under 0.05 ms at 1080p and the renderer stops
caring what the surface offers.

## The debug UI became a premultiplied layer

The overlay used to be drawn into a client-resolution buffer the window owned,
on top of an upscaled copy of the scene. The scene now lives in device memory,
so there is nothing on the CPU to draw over.

**Decided:** the UI is drawn into `render/Layer.zig` — a colour buffer plus a
coverage plane — and blended by the compositor.

The coverage plane is the whole design. Putting alpha in the top byte of the
existing `0x00RRGGBB` colour would have changed the meaning of every colour
constant in `ui/` and every test that compares one. A parallel `[]u8` that
`Canvas` maintains alongside its writes changes nothing for a canvas that does
not have one.

And the colours come out premultiplied for free: `Canvas.blend` lerps towards a
colour from a cleared black buffer, which *is* premultiplication. The composite
is `src + dst * (1 - a)` with no conversion step at either end.

## Picking reads back the centre pixel

Shooting needs a ray against the world, which was `raymarch.pick`.

**Considered:** keeping the CPU traversal for that one ray. Rejected: a second
implementation of the DDA that has to stay in agreement with the shader
forever, to answer one query per frame.

**Decided:** the shader invocation at the centre of the frame writes its hit to a
buffer, copied back to host memory and read at the start of the next frame. A
pick is one frame stale, which is far inside the reaction time of the hand
pulling the trigger.

## Documentation style

Doc comments state contracts, not rationale, and do not cite who invented an
algorithm. See `docs/style.md`. Rewriting the codebase to this standard surfaced
three real bugs: a doc comment attached to the wrong function, a dropped function
parameter, and a deleted constant.

## Fixed timestep, with the surplus dropped

**Considered:** stepping the solver by the real frame time.

**Decided:** real time goes into an accumulator spent one whole `config.dt` at a
time, with the remainder carried to the next frame. The solver is stable only at
`config.dt`, so the frame rate decides how many steps run, never how big they
are.

Catch-up is capped at `runtime.max_steps_per_frame`, and the owed steps leave the
accumulator whether or not they run. Dropping the surplus rather than carrying it
is what makes an overloaded machine run in slow motion instead of accumulating a
debt it can never repay and spiralling. A single frame contributes at most
`runtime.max_frame_time`, so a resize, a breakpoint or a stalled swapchain is
truncated instead of becoming a burst of steps.

The same shape as Bullet's `stepSimulation(dt, maxSubSteps, fixedTimeStep)` and
Unity's FixedUpdate backlog; the 0.25 s clamp is the one from Gaffer's "Fix Your
Timestep".

## Engine and game are separate modules

**Considered:** one module with the game in `src/main.zig`, which is what this
was. The engine was already free of game concepts, so the split looked like
bookkeeping.

**Decided:** two modules, `voxel` under `engine/` and `game` under `game/`, with
`tools/bench.zig` importing both.

What forced it was duplication, not tidiness. `buildRoom` and the sever sweep
existed twice, in `src/main.zig` and `src/bench.zig`, because there was nowhere
that both an entry point and the benchmark could reach. Nothing kept the copies
equal, so the benchmark could quietly stop measuring the geometry the game runs.
They had not yet diverged — every counter was identical after deduplicating —
but only by luck.

Zig module graphs are acyclic, so `game` importing `voxel` with no reverse import
makes the direction a compile error rather than a convention. An engine file that
reaches for a scene fails with `no module named 'game' available`.

The engine owns the frame loop and calls the game, which is the arrangement
Unreal, Unity and Godot all use. The reason it matters here is the timestep
above: it is engine property, and a game running its own accumulator would
reintroduce exactly the instability that entry describes. `runtime.run` is
generic over the game type, so the three hooks inline and cost nothing.

**Verified as a no-op:** every deterministic bench counter was byte-identical
across the change, as were the headless output and the rendered screenshot,
using the headless and screenshot modes that existed at the time. Only
`gpu_render_ns` moved, which is device wall-clock.

## Two Zig packages, entered through a Makefile

**Decided:** `engine/` and `game/` are each a Zig package with its own
`build.zig` and `build.zig.zon`. The game depends on the engine by path:

```zig
.voxel = .{ .path = "../engine" },
```

`make engine-test` runs the engine suite with the game absent from the module
graph entirely, which is what keeps the claim that the engine is standalone
honest — a game concept that crept into the engine fails a build that cannot
see the game. Publishing the engine is a url and a hash in place of the path.

`game/build.zig` requests two engine instances differing in `-Dprofile`, and
forwards `-Dglslc` only when given, so the engine's own four-place search still
runs otherwise.

The `Makefile` is the entry point, so the repository root holds no build
scripts: each one lives beside what it builds. It shells nothing — every target
is `zig build --build-file <pkg>/build.zig`, so no target depends on which
shell make picks. It also carries the things that were previously tribal
knowledge: `fmt`, `lint`, `check`, and `engine-test`.

The cost is that `zig build` at the root no longer works, and `make` is now
needed to build conveniently. `zig build --build-file game/build.zig` remains
the escape hatch for anyone without it.

**Two predictions here were wrong, both in the safe direction.** Instantiating
one package twice with different options was expected to hit the "file exists in
multiple modules" problem: it does not, because the instances go into different
executables. A path dependency pointing upward (`../engine`) and a source file
outside the package root (`../tools/bench.zig`) were both expected to be
rejected: neither is.

**`--prefix` is relative to the working directory, not the build root.** From
the repository root, `--build-file game/build.zig --prefix ../zig-out` writes
*outside the repository*. The Makefile uses `--prefix zig-out`, which lands at
the root as before.

## Threading the simulation at the phase seams -- 3.3x on contacts, nothing on the solve

**Believed:** the simulation is the only thing left on the CPU, and its phase
barriers are the natural seam, so fanning the phases out would take the frame
down across the board.

**Decided:** `World.useThreads` threads two phases. Contact generation splits
the first bodies across tasks by surface-voxel count, each filling its own list;
the lists are concatenated in slot order, which is the order one thread produces
them in. The solve is preceded by a new phase, `physics/islands.zig`, which
partitions the contacts into groups sharing no dynamic body, and each task
advances whole islands through the substep loop.

**Both are exact.** A threaded frame reproduces a single-threaded one bit for
bit: same contact list, same order within each island, and islands cannot see
each other. `World`'s "threading the frame changes no result" test steps two
worlds side by side for 40 frames and compares every position, orientation and
velocity. Worker count is a performance knob and nothing else.

**Measured:** `bench --no-render --frames 180`, 20 logical CPUs, two runs each,
`--threads 1` against the default 16.

| Scene | frame 1 thread | frame 16 | narrowphase 1 | narrowphase 16 | solve 1 | solve 16 |
|---|---|---|---|---|---|---|
| `pile` | 2.626, 2.645 | 2.330, 2.317 | 0.492, 0.505 | 0.155, 0.149 | 2.120, 2.126 | 2.129, 2.166 |
| `room_cut` | 0.217, 0.205 | 0.204, 0.202 | 0.030, 0.033 | 0.027, 0.032 | 0.152 | 0.156 |
| `tower` | 0.002, 0.003 | 0.002, 0.002 | 0.000 | 0.000 | 0.000 | 0.000 |

Contact generation is 3.3x on the only scene with enough of it to matter, and
`pile` is 13% faster overall. The solve does not move at all, and the reason is
the interesting part.

**The negative result: a pile is one island.** `pile` reports
`largest_island_fraction` 0.998 -- 846 of its 848 contacts in a single island.
The 72 blocks were expected to settle into 36 independent two-block stacks; they
spread as they fall and end up touching sideways, so the whole heap is one
constraint graph. Islands do their job where a scene has separate stacks, and
cost 0.007 ms/frame to compute, but the scene that costs the most is exactly the
one they cannot split. 92% of that frame is still one thread.

The next step is graph colouring inside an island, as Box2D v3 does: partition
one island's contacts into colours where no two contacts in a colour share a
body, and solve each colour in parallel with a barrier between colours. It is
deliberately not done here, because unlike everything above it **changes the
solve order and therefore the results**. That is a physics decision, not a
threading one, and it should be taken with its own before-and-after on stability
and settling rather than smuggled in as an optimisation.

**Fanning out unconditionally made small scenes slower.** The first version
spawned 16 tasks per phase regardless: `tower` went from 0.003 ms to 0.070 ms a
frame, and `room_cut` from 0.196 to 0.273, all of it in a narrowphase that had
almost nothing to do. Task start-up is roughly 4 us. Both phases now require a
task to be worth starting -- `min_surface_per_task` in `contacts`,
`min_contacts_per_task` in `solver`, plus a cap at one task per island and the
rule that the islands beside the largest must add up to a task's worth of work,
since they are all the concurrency there is. Below any of those the phase runs
on the calling thread and the numbers are back to the serial ones.

**Two zones were lost.** `warm_start` and `integrate` used to be timed inside
the substep loop. Zones write shared state and are main-thread only, and the
substep loop now runs inside worker tasks, so those two call sites are gone.
`solve` still covers the whole phase. Counters were already thread-local and
needed nothing.

**A latent bug surfaced.** `Scene`'s test helper built a world, put a slab in it
and returned it by value. A body's grid points at `World.pool`, so the returned
copy's body pointed into a dead stack frame; it had worked only because the
compiler was eliding the copy. Adding a field to `World` stopped it eliding, and
the test spun forever in `carveSphere` on a garbage grid. The helper now fills a
world the caller owns. A `World` holding a body cannot be moved.

---

## Open, with the diagnosis already done

1. **The solve inside one island.** `pile` is 92% solve and one island, so the
   threading above does not touch it. Graph colouring, with the caveat in the
   entry above that it changes results.
2. **`pile`: `aabb_tests_per_ray` = 73.** Every ray tests every body. Rays need a
   spatial index. Largest single win available.
3. **`room_inside`: `dda_steps_per_ray` = 17.4.** Grazing rays along a wall still
   step a lot. A third skip level or a distance field.
4. **Sleeping.** `awake_fraction` stays above zero on `room_cut` and `pile` long
   after they should settle, with `warm_start_hit_rate` at 0.04–0.31. Same class
   as the speculative-margin bug, not the same instance.
5. **No stress model.** Structures stand until disconnected instead of sagging
   first. The intended differentiator, and the one part with no reference
   implementation to copy.
