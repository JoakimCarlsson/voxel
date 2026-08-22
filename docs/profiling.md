# Profiling

How to find out why something is slow, instead of guessing. The engine
instruments itself; `src/core/profile.zig` is the implementation.

## Running it

```
zig build bench                      # all scenes, human readable
zig build bench -- --json            # one JSON object per scene, diffable
zig build bench -- --scene pile      # one scene
zig build bench -- --frames 600      # longer run
zig build bench -- --width 1920      # different render resolution
zig build bench -- --threads 1       # pin render bands
zig build bench -- --no-render       # simulation only
zig build bench -- --no-shadows      # measure what shadows cost
```

`zig build bench` pins ReleaseFast and enables the fine-grained counters, so
there is no flag to forget. For the demo, `-Dprofile=true` enables them there.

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

| Metric | A bad value means |
|---|---|
| `frame_ms`, `fps` | overall; 16.7 ms is 60 fps |
| `rays_per_pixel` | above ~2, extra shading rays |
| `dda_steps_per_ray` | high: rays crawl empty space, wants empty-space skipping |
| `ns_per_ray` | read this when steps/ray is low: cost is per-ray setup |
| `ns_per_dda_step` | high: per-step work is wrong, not the step count |
| `chunk_lookups_per_dda_step` | 1.0 means a hash lookup every step |
| `grid_rows_scanned_per_ray` | must be 0; anything else is a full grid scan in a hot loop |
| `aabb_tests_per_ray` | equals body count; wants a spatial index |
| `contacts_per_frame` | solver cost scales with this times substeps |
| `warm_start_hit_rate` | low on a settled scene: contact set flickering, bodies will not sleep |
| `awake_fraction` | should fall to 0 as a scene settles; stuck at 1 means sleeping is broken |
| `mesh_merge_ratio` | 1.0 means greedy meshing merged nothing |

The report also prints the measured timer rate and the window's wall-clock
duration beside the zone total, so a wrong tick rate is visible instead of
silently scaling every figure.

## Scenes

Deterministic: fixed setup, no RNG, fixed camera. A difference between two runs
of one binary is noise; between builds it is real.

| Scene | Stresses |
|---|---|
| `room` | raymarching a static scene from outside; render baseline |
| `room_cut` | one large fragment falling: collapse, contacts against static world |
| `tower` | many fragments from repeated cuts: labelling, splits, budget |
| `room_close` | camera against a wall: every pixel hits geometry and shadows |
| `room_inside` | camera inside the room: grazing rays through hollow space |
| `pile` | 72 blocks resting on each other: broadphase, contacts, sleeping |

**Camera position matters enormously**, which is why there are three views of the
same room. A benchmark camera far from the geometry will not reproduce what a
player sees standing next to a wall — that mistake hid a 20 fps case behind a
143 fps measurement.

## Current numbers

1920x1080, all cores, both levels of skipping:

| Scene | ms/frame | fps |
|---|---|---|
| `room` | 13.6 | 73 |
| `room_close` | 17.5 | 57 |
| `room_inside` | 51.4 | 19 |
| `pile` | 227 | 4 |

At 960x540, `room_inside` is 11.4 ms (88 fps) and `pile` is 59.6 ms (17 fps).

## Open bottlenecks

In priority order:

1. **`pile`: `aabb_tests_per_ray` = 73.** Every ray tests every body. Rays need a
   spatial index over bodies. Largest single win available.
2. **`room_inside`: `dda_steps_per_ray` = 17.4.** Grazing rays along a wall still
   step a lot. A third skip level or a distance field would help.
3. **Sleeping.** See `docs/physics.md`.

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

- Add a variant to `Zone` or `Counter` in `src/core/profile.zig`. Declaration
  order is report order; keep zones roughly chronological.
- **If a new counter makes a ratio meaningful, add the ratio** to `derivedOf`
  with a hint. A number without an interpretation is barely better than no
  number.
- Zones nest; a re-entered zone is counted once, so wrapping recursion is safe.
- The `frame` zone must enclose everything, or the "% frame" column is
  meaningless. The application loop opens it, not `World.step`.
- Worker threads must call `profile.flushThread` before exiting.
- Exactly one `count(.frames, 1)` per frame, or every per-frame figure is wrong.

## Caveats

- Zone timing uses the CPU timestamp counter and returns 0 on architectures
  without one. Counters still work there.
- Ticks are converted using the measured wall-clock duration of the window
  itself, so no calibration step is needed and the rate is exact for the
  interval reported.
- The interactive overlay reads `profile.snapshot`, a completed window, so its
  numbers hold still long enough to read.
