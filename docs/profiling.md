# Profiling

How to find out why something is slow, instead of guessing. The engine
instruments itself; `engine/src/core/profile/profile.zig` is the implementation.

## Running it

```
make bench                                                # every scene and sweep, headless
make run                                                  # live scene with the overlay
zig build run -Dprofile=true                              # ... with the fine counters
```

`make bench` is the one to reach for when a change needs a number: it needs no
window, so a collision or solver change is answered without playing the game.
`make run` and its always-visible overlay are for watching a live scene instead.

The frame loop brackets each measurement window itself, and the overlay reads
the last completed one, so the figures hold still long enough to read. Its
render-setting checkboxes are a measurement too: press `F1` to give the mouse to
the panel, turn shadows off and watch what moves.

The fine-grained counters -- the ray-level ones, on both the host and the
shader -- are compiled out unless `-Dprofile=true` asks for them.

`World.useThreads` sets the simulation's worker count; the default is one per
logical CPU, capped by `config.max_workers`. Threading changes no counter, only
zone times, so a single-worker run against the default is a clean
before-and-after of the fan-out itself.

For a harness of your own, `profile.beginRun`/`endRun` bracket a window and
`profile.report`/`profile.reportJson` write it out. Nothing in the profiler
needs a window or a device: `Gpu.open` with no surface renders headless, and the
CPU zones and counters are there with no renderer at all. `bench/` is the
harness this repository ships; see [Benchmarks](#benchmarks).

## Two clocks

Zones are CPU time, from the timestamp counter. The render is on the device,
and its cost comes from Vulkan timestamp queries bracketing the two dispatches,
reported as the `gpu_render_ns` counter and the `gpu_render_ms` ratio.

`ns_per_ray` and `ns_per_dda_step` divide device time by device events, so they
still mean what they always meant. **Do not divide the `render` zone by rays**:
that zone is what the CPU spent recording and submitting, which is a different
clock measuring a different thing.

Waiting for the previous frame is charged to `present`, not `render`. With
vsync on that wait is the display's pace; charging it to `render` reported a
0.14 ms renderer as a 3.6 ms one.

The ray counters (`rays_primary`, `rays_shadow`, `dda_steps`, `chunk_lookups`,
`aabb_tests`) are tallied by the shader into a buffer and read back one frame
later. The atomics that produce them are behind a specialization constant tied
to `-Dprofile`, so they cost nothing in a shipped build -- and read as zero in
one.

## How to read the output

**Read the `derived` block first.** Zone totals say where the time went; the
ratios say why. Each carries a hint describing what a bad value means.

Worked example — the first run of this tool, on the renderer:

```
render                487.437 ms/frame   100.0% of frame
dda_steps_per_ray       1.776 steps
ns_per_dda_step      1932.795 ns
grid_rows_scanned_per_ray 4096 rows      <- should be 0
```

1.8 steps per ray **rules out** "rays crawl through empty space". 1932 ns per
step says the per-step work is absurd. And `grid_rows_scanned_per_ray` names the
cause outright: a full grid scan was running once per ray, because the
raymarcher called `Grid.bounds` in its inner loop. Caching it took the frame from
487 ms to 6.5 ms.

Two guesses had been made before the tooling existed — "it is the hashmap
lookups", then "it needs empty-space skipping". Both were wrong. That is what
this is for.

## Metric contract

Names are stable, so two runs can be diffed. `profile.reportJson` emits
`{frames, total_ms, wall_ms, timer_ghz, fine_counters, zones{}, counters{},
derived{}}`, one object per window, so a baseline is whatever the caller does
with those bytes.

Everything outside `zones` and the `*_ms`/`*_ns` fields is deterministic: two
runs of the same binary over the same frames produce identical `counters`, so a
diff that shows only timings is noise and a diff that shows a counter is a real
change.

| Metric | A bad value means |
|---|---|
| `frame_ms`, `fps` | overall; 16.7 ms is 60 fps |
| `gpu_render_ms` | device time in the render passes; compare with `frame_ms` to see which side is the limit |
| `rays_per_pixel` | above ~2, extra shading rays |
| `dda_steps_per_ray` | high: rays crawl empty space, wants empty-space skipping |
| `ns_per_ray` | read this when steps/ray is low: cost is per-ray setup |
| `ns_per_dda_step` | high: per-step work is wrong, not the step count |
| `chunk_lookups_per_dda_step` | 1.0 means a hash lookup every step |
| `grid_rows_scanned_per_ray` | a CPU counter, so a non-zero value is `Body.refresh` rebuilding a bounds cache; climbing with ray count is what would mean a full-grid scan per ray |
| `aabb_tests_per_ray` | node and body boxes tested per device ray; logarithmic in body count, and equal to it if the shader fell back to its linear loop |
| `query_aabb_tests_per_ray` | the same thing for CPU queries, over the same tree |
| `query_dda_steps_per_ray` | voxel steps per CPU ray; 0 means every query ran at `.body` precision, or the fine counters are compiled out |
| `us_per_query` | cost of one CPU query; rising linearly with body count means the broadphase stopped pruning |
| `bvh_build_ms` | tree build per frame, summed over every consumer; compare against `narrowphase` and `query` to see whether the index pays for itself |
| `bvh_nodes_per_build` | approaches twice the body count; far below it means most bodies share a leaf |
| `bvh_depth_per_build` | log2 of body count on a well spread scene; near `Bvh.max_depth` means the split heuristic is degenerating |
| `bvh_overflow_rate` | builds that hit `config.budget.bvh_nodes` or `Bvh.max_depth` and emitted an oversized leaf; correct but slow, so non-zero means raise the budget |
| `broadphase_aabb_tests_per_body` | boxes tested per awake body to find its neighbours; equals body count without a spatial index |
| `broadphase_candidates_per_body` | pairs handed to the narrowphase per awake body; this times the surface voxel count is the narrowphase's work |
| `query_results_dropped_per_query` | non-zero: a multi-hit query is telling its caller less than the world knows, so the slice is too small |
| `contacts_per_frame` | manifold points entering the solver; solver cost scales with this times substeps |
| `contact_reduction_ratio` | share of generated contacts that reach the solver; 1 means reduction found no shared planes |
| `points_per_manifold` | at most `manifold.max_manifold_points`; well below it means most planes carry too few contacts to reduce |
| `unreduced_fraction` | share of the solve on planes too small to reduce; near 1 means fractured geometry, so the cost to attack is generation |
| `warm_start_hit_rate` | low on a settled scene: manifold points flickering, bodies will not sleep |
| `largest_island_fraction` | near 1: one heap of coupled bodies, so threading the solve cannot help |
| `contacts_per_island` | average solver task size; a handful means task overhead dominates |
| `us_per_contact` | narrowphase + solve divided by contacts |
| `awake_fraction` | should fall to 0 as a scene settles; stuck part-way means the sleep test is resetting on jitter, which also stops `bodies_merged` and `bodies_settled` dead |
| `impact_voxels_per_site` | crater the impact phase carves per site; pinned at what a `config.impact_radius_max` sphere holds means every impact is saturating the clamp |

`manifolds_dropped` and `manifold_points_dropped` carry no ratio either: both
count what `manifold.reduce` refused for want of `config.budget.manifolds` or
`config.budget.manifold_points`, and either being non-zero means the solver was
handed less than the frame found. Raise the budget rather than reading a rate.

`impact_sites`, `impact_voxels` and `impacts_dropped` come from
`destruction/impact.zig`, and only the first two carry a ratio between them. All
three are cumulative over the window. **`impact_sites` should return to zero once
a scene stops colliding**: a still scene with a non-zero rate means
`config.impact_speed_min` is low enough for resting contacts to grind material
away, which shows up next as `collapse` time, since every damaged body is
relabelled on the following frame. `impacts_dropped` counts sites refused for
`config.budget.impacts`; any non-zero value means a frame broke less than it
should have, so raise the budget rather than reading a rate.

`cohesion_voxels` and `shed_voxels` come from `destruction/cohesion.zig`, which
runs inside the `collapse` zone and has a `cohesion` zone of its own.
`cohesion_voxels` is what the pass walked: it is zero for a body of nothing but
unlimited-span material and for one with no anchor, so a scene that never touches
foliage never pays for the feature. Read the `cohesion` zone against `label`
beside it -- the pass is two walks where labelling is one, so much more than twice
`label` means the chunk cache in `Marks` has stopped hitting. `shed_voxels` counts
what came away for reaching further than its material carries; a steady non-zero
value on an undisturbed scene means a span is set below the scale of the geometry
built from it.

`impact_debris` counts the rubble bodies those sites threw off, and
`impact_debris_dropped` the chunks deleted instead for want of
`config.budget.impact_debris` or `config.budget.fragments`. Read `impact_debris`
against `bodies_dynamic`, `bodies_merged` and `bodies_settled`: rubble is what
feeds the debris phase, so a collision that raises the first without the last two
following it a second later means the pile is not settling and the solve will
carry it for ever.

Three counters carry no ratio of their own. `bodies_settled` counts dynamic bodies
the debris phase returned to static geometry, `bodies_merged` counts bodies it
absorbed into a neighbour and destroyed; both are cumulative over the window.
What they move is `bodies_dynamic` and `awake_fraction`, which already have
interpretations, so a settled-per-frame ratio would say nothing the raw counts do
not. `entities_dropped` counts entities `Entities.create` refused because
`config.budget.entities` was full; any non-zero value means a scene silently held
fewer things than it asked for, so the number to read is the raw count and not a
rate.

The `query` zone is the CPU spatial queries from `physics/world/`. It sits
outside `simulate`, because a query is illegal inside a step, and it is what the
`query_*` metrics describe. `grid_rows_scanned` must stay at 0 while queries
run: a query reads `Body.voxelBounds`, never `Grid.bounds`, and a non-zero value
there means AGENTS.md invariant 3 has been broken.

A scene with a walking character reads much higher on `queries` and `query_rays`
than the recorded figures below, which were taken with a free-flying camera.
`simulation/character.zig` issues roughly six to ten sweeps per fixed step —
the slide iterations, the ground drop, and the step-up probe — and each is a
full query. That cost is in the `query` zone and not in `simulate`; a character
standing still still pays the recovery overlap and the floor drop.

The report also prints the measured timer rate and the window's wall-clock
duration beside the zone total, so a wrong tick rate is visible instead of
silently scaling every figure.

## Benchmarks

`bench/` is a product beside `runtime/` and `game/`. It imports `engine` and
nothing else of it, so its fixtures are its own and a scene edit in the demo
cannot move a number here.

```
make bench                                   # every scene, then every sweep
make bench ARGS="--list"                     # what it knows how to measure
make bench ARGS="scenes --case pile"         # one case
make bench ARGS="capacity --case bodies"     # one sweep
make bench ARGS="--frames 60 --warmup 20"    # a fast pass
make bench ARGS="--no-render"                # the simulation alone
make bench ARGS="--threads 1"                # against the default: what fan-out buys
make bench-baseline                          # record bench/baseline.json
make bench-check                             # compare against it and gate
```

A measured frame is one `World.step` at `config.dt`, the case's carves and
queries, then scene packing and one draw -- the measured part of the runtime's
frame at the one step per frame its accumulator does in steady state. It is not
a whole runtime frame: no window, no input, no overlay.

### What a figure means

Timings are **per-frame distributions**, not one average. `bench/src/series.zig`
differences the profiler's running zone totals every frame, so each zone has a
p50, p95, p99 and max of its own. **Read p95 first.** A phase that spikes every
tenth frame is what a benchmark exists to catch, and a mean hides it behind
ninety good frames.

Everything that is not a timing is deterministic: fixed setup, no RNG anywhere,
fixed cameras, carve sites and query directions off integer lattices. Two runs
of one binary over the same frames produce identical counters, so a diff showing
only timings is noise and a diff showing a counter is a real change. The one
exception is `gpu_render_ns`, a device duration that happens to live in a
counter; it is as noisy as a zone and is compared as one.

`bytes_peak` is the world's peak allocation, including what `World.init`
preallocates for the frame budgets. That floor is hundreds of megabytes and
dominates a small scene, so read bytes per voxel off the far end of a capacity
ladder, where the voxels dominate it.

### The scenes

Names are stable and printed in every report; renaming one breaks comparison
with recorded runs, as renaming a counter does. A new one goes in
`bench/src/cases.zig`.

| Case | Stresses |
|---|---|
| `room` | a hollow building from outside: the render baseline, nothing dynamic |
| `room_inside` | the camera inside it: grazing rays along walls, every pixel on geometry |
| `wall_cut` | one large fragment severed and falling: collapse, labelling, contacts against static world |
| `projectiles` | fast voxel stones against a one-voxel wall: swept broadphase and continuous contacts |
| `tower` | a column cut at nine heights: many fragments at once, splits, the fragment budget |
| `pile` | seventy loose blocks over a floor: broadphase, islands, whether a scene settles |
| `pile_queries` | the same pile with 256 CPU raycasts a frame: the query path |
| `stack` | a footprint stacked twelve deep: one island the solve cannot split |
| `mixed` | concrete beside wood, dropped and sliding: per-material friction and restitution |
| `carving` | a sphere carved into static geometry every frame: damage, relabelling, refresh |

**Camera position matters enormously**, which is why there are two views of the
same building. A camera far from the geometry does not reproduce what a player
sees standing next to a wall -- that mistake once hid a 20 fps case behind a
143 fps measurement.

### The capacity sweeps

`make bench ARGS="capacity"` answers how many of a thing fit. Each axis climbs a
geometric ladder until a rung's p95 crosses `--budget-ms` (16.67 by default),
then bisects the bracket. Both the ladder and the limit are reported, because a
limit with no curve behind it is easy to misread. Every rung builds a world and
runs a full case, so rungs are measured over fewer frames than a scene report;
`capacity.rung_frames` says how many.

| Axis | Answers |
|---|---|
| `voxels_static` | voxels of static geometry that can exist at once |
| `voxels_dynamic` | voxels that can be moving at once, over a fixed sixteen bodies |
| `bodies` | loose bodies that can rest over a floor at once |
| `contacts` | stack depth the solver holds, which is the island it cannot split |
| `destruction` | voxels a body can hold while one sphere a frame is carved out of it |

Every rung records how many bodies were live, how many were dynamic and how
many were awake. `awake` is averaged over the rung's frames while `bodies` and
`dynamic` are counted at the end, so a scene whose fragments settle to static
can report more awake than dynamic.

A sweep stops for one of three reasons and says which, because they are
different answers:

| `stopped by` | Means |
|---|---|
| `time` | p95 crossed the budget; the rung below is the limit |
| `budget:<name>` | an engine budget filled, so the frame did less than it was asked for. Not an error -- see AGENTS.md invariant 4 -- but the scene past this point is no longer the one that was asked for |
| `ceiling` | the axis ran out of scale; the engine never got slow enough |

A full budget is read off the counter that records it -- `contacts_dropped`,
`manifolds_dropped`, `impacts_dropped`, `bvh_overflows` and the rest -- plus
outgrowing `config.budget.bodies` or `config.budget.chunks`.

### Baselines

`--json PATH` writes one document with stable snake_case keys; `-` writes it to
stdout. The shape is in `bench/src/document.zig`, which is also what reads it
back. Derived ratios are deliberately absent: every one is a function of the
zones and counters that are there, so a reader regenerates them rather than
trusting a second copy.

`--baseline PATH` compares against a recorded run and gates on it:

- **The stamp must match** -- optimize mode, `fine_counters`, target, threads,
  render settings. Two runs built differently are not measurements of the same
  thing, so the comparison refuses and exits 2. `--ignore-stamp` overrides.
- **Counters must match exactly**, because they are deterministic. A difference
  is a behaviour change, possibly the intended one, which is what
  `--allow-counter-drift` says.
- **Timings must clear both a tolerance and a floor.** `--tolerance` is 10% and
  `--min-delta-ms` is 0.05 ms. A percentage alone turns one descheduled frame in
  a microsecond-scale zone into a twenty-fold regression.

Exit code 0 clean, 1 for a regression or a counter that changed, 2 when the run
could not be measured or compared at all.

The harness refuses to run outside ReleaseFast, naming the mode it found, unless
`--allow-debug` is passed: a Debug build's figures describe the debug build and
nothing else, and would otherwise sit in a baseline someone later compares
against a real one.

## Recorded measurements

The figures below were taken with an earlier harness and are kept as the record
of what was measured and why each change was made. Its fixture names are not
today's: `room_close` was a third view of the demo house and `garden` the whole
demo scene, and neither has a case now.

### Current numbers

RTX 4070 Ti, 200 frames per scene. `gpu` is device time in the render passes;
`frame` is the whole frame, simulation included. Measured before the demo scene
grew from a bare room into a house and a garden, and before the shading model in
`docs/rendering.md`, so every row is optimistic; the shading roughly triples
`gpu` on the scenes where geometry fills the frame.

| Scene | 1920x1080 gpu | 1920x1080 frame | 960x540 gpu | 960x540 frame |
|---|---|---|---|---|
| `room` | 0.083 ms | 0.136 ms | 0.031 ms | 0.078 ms |
| `room_cut` | 0.087 ms | 0.237 ms | 0.033 ms | 0.213 ms |
| `tower` | 0.069 ms | 0.119 ms | 0.021 ms | 0.071 ms |
| `room_close` | 0.153 ms | 0.212 ms | 0.040 ms | 0.087 ms |
| `room_inside` | 0.499 ms | 0.556 ms | 0.125 ms | 0.181 ms |
| `pile` | 1.674 ms | 2.508 ms | 0.435 ms | 2.540 ms |

**Read the last row.** `pile` costs the same 2.5 ms per frame at both
resolutions, because what dominates it is the solver, which does not care how
many pixels there are. Rendering stopped being the bottleneck in every scene at
once.

### The debris lifecycle

`World`'s debris phase settles sleeping fragments back into static geometry and
merges small adjacent rubble; `docs/architecture.md` describes the rules. What it
does to the numbers, measured on an RTX 4070 Ti at 1920x1080 over 180 frames:

| Scene | `bodies_dynamic`/frame | `aabb_tests_per_ray` | `frame_ms` |
|---|---|---|---|
| `pile`, before | 72 | 72.9 | 2.727 |
| `pile`, after | 0 | 67.0 | 2.503 |

Every one of `pile`'s 72 loose blocks ends up static, and six of them are
absorbed into a neighbour first, so the scene renders 67 bodies instead of 73.
`room`, `room_close`, `room_inside` and `tower` have no loose debris and their
counters are unchanged, byte for byte.

`pile`'s warm-up is 480 frames rather than 120, because that is how long the heap
now takes to reach its steady state. The settling itself is a real cost while it
runs: `garden`, which measures from frame zero, spends more time in the solve
during the window than it did before (0.55 ms/frame -> 0.81 ms/frame) and ends
with no dynamic bodies left at all. A window longer than a scene's warm-up
measures the transient; a shorter one hides it.

### Contact reduction

`manifold.reduce` coalesces the per-voxel contacts into per-plane manifolds
before the solve; `docs/physics.md` describes the algorithm. What it did to the
numbers, over 180 frames per scene except `pile`, which is measured over its
first 300 frames so the transient is in the window rather than hidden by its
warm-up:

| Scene | contacts/frame | `warm_start_hit_rate` | `awake_fraction` | simulate/frame | solve share |
|---|---|---|---|---|---|
| `room_cut`, before | 40.0 | 0.263 | 0.828 | 0.187 ms | 76% |
| `room_cut`, after | 1.7 | 0.660 | 0.603 | 0.041 ms | 17% |
| `garden`, before | 174.9 | 0.447 | 0.325 | 0.900 ms | 96% |
| `garden`, after | 41.9 | 0.476 | 0.325 | 0.243 ms | 86% |
| `mixed`, before | 40.5 | 0.425 | 0.795 | 0.168 ms | 88% |
| `mixed`, after | 20.1 | 0.411 | 0.816 | 0.105 ms | 76% |
| `pile`, before | 400.3 | 0.523 | 0.715 | 0.670 ms | 81% |
| `pile`, after | 126.3 | 0.615 | 0.529 | 0.287 ms | 75% |

`contact_reduction_ratio` says how much of that is the manifold rather than the
scene settling sooner: 0.046 on `room_cut`, 0.25 on `garden`, 0.44 on `pile`,
0.53 on `mixed`. The spread is geometry. `room_cut`'s fragment meets the world
across a few large flat faces, so nine or more contacts collapse into four over
and over; `mixed`'s rubble meets it in patches of two and three, which are
already smaller than a manifold and pass through whole -- that is what
`unreduced_fraction` 0.24 is saying.

At its steady state `pile` reads zero on every one of these, before and after:
the heap settles and stops generating contacts at all. It settles sooner after
reduction -- around frame 110 rather than 450 -- which is why the row above
measures the transient instead.

### Open bottlenecks

In priority order, which the move to Vulkan reordered:

1. **The settling transient.** Converting a heap costs more solve time while it
   runs than leaving it asleep does, because settling one body wakes the sleepers
   above it to re-earn their support verdict. Visible on `garden`. The permanent
   saving is much larger than the transient, but the transient is the remaining
   cost with a known shape.
2. **The solve inside one island.** Contact generation is threaded and the solve
   is threaded across islands, but a coupled heap is one island, so that part of
   the frame is one thread. `garden` is the case: `largest_island_fraction` 0.98
   over 41.9 contacts/frame, 85% of a 0.24 ms step in the solve. Graph colouring
   is the known answer and changes solver results, so it is worth revisiting
   only once a *single* island costs enough to be worth the determinism: as a
   rule of thumb, `largest_island_fraction` above 0.9 with the solve over 1 ms
   per frame. Reduction and the debris phase both cut the same cost without
   changing the determinism contract, so measure after them rather than before.
3. **`room_inside`: `dda_steps_per_ray` = 17.4.** Grazing rays along a wall.
   The body index does not touch this: it is one body, and the cost is inside
   its lattice.
4. **The tree is rebuilt whole, twice a frame.** Once at the index phase and
   once in `renderer/render_world.zig`, plus once more on the first query after the world
   changed. `bvh_build_ms` is 0.03 ms on `pile` and under 0.005 ms everywhere
   else, so it is far below what it saves -- but it scales with body count while
   the traversal scales with its logarithm, so refit-on-sleep is the next step
   when a scene holds thousands of bodies.

### The body index

`physics/collision/broadphase/bvh.zig` is one BVH over body world boxes, read by the contact
broadphase, by every CPU query, and -- uploaded flat each frame -- by
`raymarch.comp` in place of its loop over every body. Measured on an RTX
4070 Ti, 180 frames per scene, at 480x270:

| Scene | `aabb_tests_per_ray` | `query_aabb_tests_per_ray` | `us_per_query` | `gpu_render_ms` |
|---|---|---|---|---|
| `pile`, before | 61.9 | 62.0 | 0.895 | 0.160 |
| `pile`, after | 2.0 | 6.3 | 0.119 | 0.029 |
| `garden`, before | 13.8 | - | - | 0.123 |
| `garden`, after | 2.1 | - | - | 0.093 |
| `mixed`, before | 13.0 | - | - | 0.045 |
| `mixed`, after | 3.9 | - | - | 0.024 |

A single-body scene pays one test more than it did -- the root node and then the
body -- which is `room` going from 1.0 to 1.26. That is the floor of the trade,
and it is invisible next to what the populated scenes gain.

`rays_primary`, `rays_shadow` and `pixels` are unchanged byte for byte on every
scene, which is what says the image did not move; `dda_steps` falls on the
populated ones because a node beyond the nearest hit so far is never opened.

## Adding instrumentation

```zig
const zone = profile.begin(.narrowphase);
defer zone.end();

profile.count(.contacts, n);       // always compiled in
profile.countFine(.dda_steps, 1);  // per-voxel loops; compiled out by default
```

Use `countFine` for anything inside a per-voxel or per-step loop: it vanishes
unless the build enables it, so the hot path is identical to an uninstrumented
build.

Rules:

- Add a variant to `Zone` or `Counter` in `engine/src/core/profile/profile.zig`. Declaration
  order is report order; keep zones roughly chronological. The formatters that
  render them live in `engine/src/core/profile/report.zig`.
- **If a new counter makes a ratio meaningful, add the ratio** to `derivedOf`
  with a hint. A number without an interpretation is barely better than no
  number.
- Zones nest; a re-entered zone is counted once, so wrapping recursion is safe.
- The `frame` zone must enclose everything, or the "% frame" column is
  meaningless. The application loop opens it, not `World.step`.
- Worker threads must call `profile.flushThread` before exiting.
- **Counters are thread-local; zones are not.** Only the thread that owns the
  frame may open a zone, so a phase that fans out is timed by one zone around
  the whole fan-out. This is why the solve's `warm_start` and `integrate` zones
  are gone: they now run inside worker tasks.
- A device-side counter needs a slot in `Counters` in `renderer/vulkan/backend.zig`, the
  matching `C_` constant in `raymarch.comp`, and the readback size to grow.
  The two lists are checked against each other by a test, not by the compiler.
- Exactly one `count(.frames, 1)` per frame, or every per-frame figure is wrong.

## Caveats

- Zone timing uses the CPU timestamp counter and returns 0 on architectures
  without one. Counters still work there.
- Ticks are converted using the measured wall-clock duration of the window
  itself, so no calibration step is needed and the rate is exact for the
  interval reported.
- The interactive overlay reads `profile.snapshot`, a completed window, so its
  numbers hold still long enough to read.
- Device readbacks are one frame behind. A measurement window that ends with a
  frame still in flight loses it; `Gpu.finish` drains one, which is why the
  frame loop calls it when a measurement window closes.
