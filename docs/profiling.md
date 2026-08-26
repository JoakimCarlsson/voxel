# Profiling

How to find out why something is slow, instead of guessing. The engine
instruments itself; `engine/src/core/profile.zig` is the implementation.

## Running it

```
make bench                            # all scenes, human readable
make bench ARGS="--json"              # one JSON object per scene, diffable
make bench ARGS="--scene pile"        # one scene
make bench ARGS="--frames 600"        # longer run
make bench ARGS="--width 1920"        # different render resolution
make bench ARGS="--no-render"         # simulation only
make bench ARGS="--no-shadows"        # measure what shadows cost
make bench ARGS="--no-ao"             # ... or ambient occlusion
make bench ARGS="--no-reflections"    # ... or traced reflections
make bench ARGS="--threads 1"         # single-threaded simulation
```

`--threads` sets the simulation's worker count; the default is one per logical
CPU, capped by `config.max_workers`. Threading changes no counter, only zone
times, so `--threads 1` against the default is a clean before-and-after of the
fan-out itself.

`make bench` pins ReleaseFast and enables the fine-grained counters, so
there is no flag to forget. For the demo, `-Dprofile=true` enables them there.

The benchmark runs headless: a Vulkan device with no surface, rendering into
an image nobody presents. If no device can be opened it says so and measures
the simulation alone rather than refusing to run.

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

Names are stable, so two runs can be diffed. `--json` emits
`{frames, total_ms, wall_ms, timer_ghz, fine_counters, zones{}, counters{},
derived{}}`, one object per scene per line.

The report goes to stdout and diagnostics to stderr, so a baseline is just a
redirect:

```
make bench ARGS="--json" > baseline.json
```

Everything outside `zones` and the `*_ms`/`*_ns` fields is deterministic: two
runs of the same binary produce identical `counters`, so a diff that shows only
timings is noise and a diff that shows a counter is a real change.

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
| `points_per_manifold` | at most `contacts.max_manifold_points`; well below it means most planes carry too few contacts to reduce |
| `unreduced_fraction` | share of the solve on planes too small to reduce; near 1 means fractured geometry, so the cost to attack is generation |
| `warm_start_hit_rate` | low on a settled scene: manifold points flickering, bodies will not sleep |
| `largest_island_fraction` | near 1: one heap of coupled bodies, so threading the solve cannot help |
| `contacts_per_island` | average solver task size; a handful means task overhead dominates |
| `us_per_contact` | narrowphase + solve divided by contacts |
| `awake_fraction` | should fall to 0 as a scene settles; stuck at 1 means sleeping is broken |
| `stress_voxels_per_body` | voxels the load solve walked per body it solved; this is the `stress` zone's cost, and it is the whole body rather than the part that was hit |
| `stress_failures_per_body` | everything over its limit in one step, so it is the size of the section that gave way; single digits mean a tear is crawling a voxel at a time instead of taking a section, and 0 over a whole window means nothing in the scene is loaded past its strength |
| `impact_voxels_per_body` | voxels the impact solve walked per collision it answered; the `impact` zone's cost, and the whole body rather than the part that was hit |
| `impact_failures_per_body` | voxels a hard landing costs the body that made it; 0 over a window means every impact was inside what the material carries, and a figure near `impact_voxels_per_body` means bodies are being erased rather than broken up |

`manifolds_dropped` and `manifold_points_dropped` carry no ratio either: both
count what `contacts.reduce` refused for want of `config.budget.manifolds` or
`config.budget.manifold_points`, and either being non-zero means the solver was
handed less than the frame found. Raise the budget rather than reading a rate.

`debug_lines_dropped` carries no ratio either. It counts the line segments
`render/DebugDraw.zig` refused because `config.budget.debug_lines` was full,
summed over the window, so a non-zero value means the frame drew less debug
geometry than it was asked for. It is always zero in `make bench`, which builds
with `-Ddebug_draw=false` and therefore has no debug store at all; the number is
for a `make run` session that submits more than the budget holds. Raise the
budget rather than reading a rate.

`impact_bodies_deferred` carries no ratio. It counts collisions the impact phase
left for a later frame because `config.budget.impact_bodies` was reached, in body
slot order, so a non-zero value means some body that landed hard this frame was
not examined at all. Raise the budget rather than reading a rate.

`stress_bodies_skipped` and `impact_bodies_skipped` carry no ratio either. It counts dirty bodies the load
solve refused because they hold more solid voxels than
`config.budget.stress_voxels`, which means those bodies silently never fail under
load or on impact. Raise the budget rather than reading a rate; the whole scratch
is one array set sized by that constant, so the cost of raising it is memory and
nothing else.

The `impact` zone is a phase of its own, between the solve and `debris`, and it
is the same `voxel/stress.zig` solve the `stress` zone times -- the two zones say
which phase asked. The `stress` zone is the load solve inside `collapse`, and it nests in it: a
`stress` figure close to `collapse` means the frame's collapse cost is the load
solve rather than the labelling. Both are O(solid voxels) of the bodies visited,
so the number to reach for when either is high is `stress_voxels_per_body`, not
the zone.

Three counters carry no ratio of their own. `bodies_settled` counts dynamic bodies
the debris phase returned to static geometry, `bodies_merged` counts bodies it
absorbed into a neighbour and destroyed; both are cumulative over the window.
What they move is `bodies_dynamic` and `awake_fraction`, which already have
interpretations, so a settled-per-frame ratio would say nothing the raw counts do
not. `entities_dropped` counts entities `Entities.create` refused because
`config.budget.entities` was full; any non-zero value means a scene silently held
fewer things than it asked for, so the number to read is the raw count and not a
rate.

The `query` zone is the CPU spatial queries from `physics/query.zig`. It sits
outside `simulate`, because a query is illegal inside a step; a scene with
`Scene.queries` set in `tools/bench.zig` fires a fixed fan of raycasts per frame
and is what the `query_*` metrics describe. `grid_rows_scanned` must stay at 0
with those on: a query reads `Body.voxelBounds`, never `Grid.bounds`, and a
non-zero value there means AGENTS.md invariant 3 has been broken.

The zone table carries **ms/call** beside ms/frame, and on a phase that does not
run every frame the two say different things. `collapse` on `yard_shots` is 0.77
ms/frame and 3.8 ms/call: the average is comfortable and the hitch is a quarter
of a 60 Hz frame. Read ms/call for anything with `calls/frame` below 1.

The report also prints the measured timer rate and the window's wall-clock
duration beside the zone total, so a wrong tick rate is visible instead of
silently scaling every figure.

## Scenes

Deterministic: fixed setup, no RNG, fixed camera. A difference between two runs
of one binary is noise; between builds it is real.

A scene with `shots` set carves that many spheres per frame before the step,
walking a line out of `shot_origin`, which is what a player holding the trigger
does. It is the only way the bench measures collapse as a **per-frame** cost:
without it a scene cuts once and then runs quiet, and the hitch averages away
over the window. `yard_shots` and `yard_teardown` exist for that and nothing
else.

| Scene | Stresses |
|---|---|
| `room` | raymarching a static scene from outside; render baseline |
| `room_cut` | one large fragment falling: collapse, contacts against static world |
| `tower` | many fragments from repeated cuts: labelling, splits, budget |
| `room_close` | camera against a wall: every pixel hits geometry and shadows |
| `room_inside` | camera inside the house: grazing rays through hollow space |
| `garden` | the whole demo scene: the tree's canopy, and a second body to clip |
| `cantilever` | a wooden beam held at one end, past what wood carries: the load solve, progressive failure, and the split that follows it |
| `overload` | a wooden column above its own crush height: the load solve failing at the base |
| `yard` | the demo map standing still, fifteen bodies and 217k voxels |
| `yard_cut` | the tower cut loose at its base: collapse, then a tall shaft falling |
| `yard_shots` | the trigger held on the tower's front wall, so a body is dirty every frame. The scene the collapse phase's per-frame cost is read from |
| `yard_teardown` | the tower cut loose *and* the trigger held on a warehouse: collapse, the load solve, impact fracture and the contact solve all busy at once |
| `felled` | the demo tree cut off at its foot: it topples, lands on the garden, and fractures itself where the load funnels |
| `pile` | 72 blocks resting on each other: broadphase, ray tests, the settled steady state, and 256 CPU raycasts per frame. The scene the body index was built for |

**Camera position matters enormously**, which is why there are three views of the
same house. A benchmark camera far from the geometry will not reproduce what a
player sees standing next to a wall — that mistake hid a 20 fps case behind a
143 fps measurement.

## Current numbers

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

## The debris lifecycle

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
with no dynamic bodies left at all. Run any scene with more `--frames` than its
warm-up hides to watch the transient rather than the steady state.

## Contact reduction

`contacts.reduce` coalesces the per-voxel contacts into per-plane manifolds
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

## Open bottlenecks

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
   once in `render/Scene.zig`, plus once more on the first query after the world
   changed. `bvh_build_ms` is 0.03 ms on `pile` and under 0.005 ms everywhere
   else, so it is far below what it saves -- but it scales with body count while
   the traversal scales with its logarithm, so refit-on-sleep is the next step
   when a scene holds thousands of bodies.

## The body index

`physics/Bvh.zig` is one BVH over body world boxes, read by the contact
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

- Add a variant to `Zone` or `Counter` in `engine/src/core/profile.zig`. Declaration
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
- A device-side counter needs a slot in `Counters` in `render/Gpu.zig`, the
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
  benchmark calls it around its warm-up frame and at the end of a run.
