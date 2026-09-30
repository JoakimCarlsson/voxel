# Benchmark

`voxel_benchmark` measures what the engine can carry. It is a program built on
the public engine API, not a game and not a hardware test: the number it
produces is how much load a scene can hold inside a frame budget, so an
engine change can be compared with the one before it.

```sh
make benchmark                                  # opens the launcher
make benchmark ARGS="--run"                     # skip the launcher, run everything
make benchmark ARGS="--headless --scenario pile"  # no window, for scripts and agents
make benchmark 1440p                            # 720p, 1080p, 1440p, 2160p or 4k
make build TARGET=benchmark                 # Debug build, for lint
```

## The launcher

With a window and no `--run`, the tool opens a launcher in the window before it
measures anything. It is built from the engine's own `voxel::ui` controls, the
same tree a game uses, and it edits one settings struct, `BenchmarkSettings`,
which is also what the command line fills in, so a person and an agent set
exactly the same things:

| Setting | In the launcher | On the command line |
| --- | --- | --- |
| Scenarios | check boxes, with All, Physics, Rendering and None | `--scenario names`, `all`, `physics` or `rendering` |
| Mode | Score or Thread scaling | `--mode score\|threads` |
| Physics threads, solver width | choice rows | `--threads`, `--lanes` |
| Frame budget, stage length, repeats | choice rows | `--budget-ms`, `--stage-frames`, `--repeat` |
| Sleeping, continuous collision | check boxes | `--no-sleep`, `--no-continuous` |
| Window mode and resolution | check boxes: windowed, borderless, fullscreen; 720p, 900p, 1080p, 1440p, 2160p and the display's native size. Ticking several compares them in one run | `--display windowed,borderless`, `--resolution 1920x1080,2560x1440`, `--width`, `--height` |
| Baseline | a text field | `--baseline` |

Run starts the measurement, and the results screen offers Run again, which goes
back to the launcher with the same settings, and Exit. The launcher keeps the
settings of the last run in the per-user configuration directory and starts from
them next time. The output directory is fixed for a process and shown
read-only; set it with `--out`. `--vsync` and `--headless` are command line
only, because they decide how the window and renderer are created.

An agent uses the command line. `--print-settings` prints the effective
settings as JSON and exits, `--save-settings file` writes them and carries on,
and `--settings file` loads them, with any other flag applied on top. The file
has `format` `voxel.benchmark.settings` and `version` 1; another version is
rejected with a message naming both. A run started with `--headless`,
`--run` or `--settings` never reads the launcher's saved settings, so it does
not depend on what a person last chose.

## Display modes

The display settings measure the same scenes in a window, a borderless window
and fullscreen, at different resolutions. Tick one window mode and one
resolution for a normal run. Tick several and the tool runs the selected
scenarios once for every pair, in one process, and shows a table with a column
per pair and `sweep.json` beside it. Between two pairs it changes the running
window with `voxel::set_display_mode` and waits about a second.

What a pair means:

- **Windowed** and **borderless** resize the window to the resolution, and the
  scene renders at the window's size. The tool reads the real size back with
  `window_size` and prints a warning, and records it as `window_width` and
  `window_height` in the run's JSON, when the window manager did not give the
  size that was asked for.
- **Fullscreen** covers the display at its desktop resolution and never changes
  the video mode. The resolution is the render resolution: the scene is drawn
  at that size and scaled into the display with its aspect ratio kept and black
  bars, so 2560 by 1440 on a 5120 by 1440 monitor is centred with a bar on each
  side rather than stretched. The interface is drawn at the display's own size.

A comparison of several displays needs a window and is refused with `--headless`.

## How a run works

Each scenario adds load in stages. A stage is `--stage-frames` frames
(300 by default) at a fixed sixtieth of a second per frame, and each stage
carries the load of the previous one times the square root of two, so the load
doubles every second stage. At the start of a stage the scenario spawns the
difference; what came before stays, so debris accumulates.

A stage passes when its mean frame time is within `--budget-ms` (16.67 by
default). The run ends at the first stage that fails, or at `--max-stages`,
and the score is the load of the last stage that passed. The first two frames
of a stage are left out of its numbers, because spawning thousands of bodies
lands in one frame and would drown the steady cost.

Frames are wall-clock timed with the display not pacing them: the window opens
with vsync off and a fixed frame time (`RunOptions::vsync` and
`RunOptions::fixed_frame_time`), so a slow frame makes the run slower, not the
simulation different. `--vsync` restores presentation pacing. `--headless`
renders with no window, which keeps the GPU passes and drops the heads-up
display.

The renderer draws at most 64 grids, so the debris of the destructive scenarios
is simulated but mostly not drawn. The scores measure the engine as it is; they
will move when that limit does.

## Scenarios

| Name | Unit | What it loads |
| --- | --- | --- |
| `pile` | crates | Columns of eight ten-voxel crates settling on an unbreakable floor. Almost no destruction: the baseline cost of awake bodies and contacts. |
| `rain` | crates | Six-voxel crates dropped four metres onto brick slabs, so every crate is an impact and the slabs and crates shed debris. |
| `sparse` | crates | The `pile` field plus eight three-crate towers dropped from 18 m at every stage, so a few islands wake inside a large world that is mostly asleep. |
| `churn` | crates | Crates pushed, moved, slept, woken, disabled, destroyed and created at random while a kinematic platform sweeps through, from a fixed seed. More crates mean more operations per second. In a Debug build the engine checks its island, set and graph bookkeeping after every step, so a broken invariant aborts the run. |
| `barrage` | projectiles | Heavy-metal cubes fired at 15 m/s into masonry walls, forty to a wall. |
| `bullets` | projectiles | Small heavy blocks fired at 200 m/s at a 0.2 m thick, 6 m high wall, a fresh volley at every stage, starting with one and doubling: 1, 2, 4, 8 and so on. The blocks stop dead on the wall, without restitution. A block that crosses the wall below its top counts as having gone through, and a stage where any does fails however fast it ran, so the score is the largest volley that never got through. The stage line and the JSON `note` say how many did. With `--no-continuous` every one does. |
| `city` | buildings | Static brick buildings with glass windows on concrete ground, growing outward from the centre, under a physical sky, clouds and sun shadows. Stresses grid count, voxel cells and the world volume, which covers 102.4 m; buildings past it fall back to the slower index. Stops at 9216 buildings. |
| `lights` | lights | A fixed district of 144 buildings in fog, lit by shadow-casting point lights and, for every fourth unit, spot lights. Stresses the light clusters, lighting, visibility and fog passes. |
| `smoke` | emitters | Volumetric smoke plumes on a lattice. Stresses the particle simulation and the particle pass. |
| `clouds` | fps | The same 144 building district under the physical sky, held for one stage each at no clouds, few, scattered, broken, overcast, heavy, and heavy with the sun's cloud shadows off. A fixed-load scenario: it does not ramp, it reports the frame time of every setting and its score is the frames per second of the slowest. |
| `weather` | fps | The same district held for one stage each in clear, cloudy, overcast, drizzle, rain, storm, snow and blizzard, with the clouds' coverage, density and type, fog, wind, wet, puddled and snowy surfaces, rain and snow particle fields following the camera, and lightning flashes in the storm. The presets and numbers are those of the materials test project. Also fixed-load, scored by the slowest condition. |
| `terrain` | m/s | A camera flies at a set speed, 22 m above the ground, around a loop over a landscape of 40 by 40 chunks (512 m) of grass, dirt, rock and snow. The whole world is generated before the run starts and is not timed. During the flight only the chunking is measured: chunks of 128 by 128 voxels (12.8 m) within 8 chunks are seeded into the scene as voxel grids ahead of the camera and destroyed behind it, and the world volume follows the camera. The load is the flight speed. Today every batch of new chunks stalls the frame for hundreds of milliseconds, mostly the renderer re-uploading the world, so the score is a modest speed. |

The physics scenarios add awake bodies and debris; `city`, `lights`, `smoke` and
`terrain` add almost no physics, so their scores are renderer and scene limits.
A scenario can cap its own ramp (`Scenario::last_units`), which `city` uses so
the run ends before memory does.

`terrain` builds its world with `TerrainGenerator::generate(ChunkCoord)` in
`benchmark/src/terrain.cpp`, a pure function of the seed and the chunk
coordinate, so a chunk streamer can call it to produce the same landscape on
demand. The benchmark itself only calls it during setup.

A scenario is one class in `benchmark/src/scenarios/`: it builds its static
scene, says how to raise the load from one unit count to another, and where the
camera looks. Register it in `make_scenarios` and `scenario_names`.

## Score

A run ends with a score screen in the window, in the manner of a graphics
benchmark: the overall score large in the middle, the physics and rendering
scores beneath it, a bar and the points for every scenario, and an Exit button.
The same figures are printed to the terminal and written to `summary.json`.
A headless run has no window, so it only prints them.

```text
  Physics score        1006
  Rendering score      1025
  OVERALL SCORE        1013
```

Each scenario gets a smooth figure rather than a stage count: the load at which
its mean frame time would equal the budget, interpolated between the last stage
that passed and the first that failed. A run that never fails, because the
scenario reached its cap, extrapolates linearly from its last stage. That load
is divided by a fixed reference load and multiplied by 1000, so 1000 points
means the reference machine. The physics score is the geometric mean of `pile`,
`rain`, `sparse`, `churn`, `barrage`, `bullets` and `demolition`, the rendering
score that of `city`, `lights`, `smoke`, `terrain`, `clouds` and `weather`, and the overall score the
geometric mean of all thirteen. `benchmark-results/summary.json` holds them with
each scenario's load and points.

The reference loads are in `benchmark/src/scoring.cpp`. They were measured on an
Intel i5-14600K at the default settings, which are 1600 by 900, 300 frames per
stage, automatic thread count and a 16.67 ms budget. Scores are comparable only
at the same settings: a higher resolution, a shorter stage or another budget
moves them. The destructive scenarios also vary by several percent between
runs, because debris does not settle the same way twice under different frame
timings. Change the reference loads deliberately, and note the machine, when the
engine gets faster or a scenario changes, since the change moves every score.


## Comparing runs

To see what a change did, keep the results of a run, change the code, and run
again against them:

```sh
make benchmark ARGS="--headless --repeat 3 --out benchmark-results/before"
# ... change the engine ...
make benchmark ARGS="--headless --repeat 3 --baseline benchmark-results/before --out benchmark-results/after"
```

After the score summary the tool prints, per scenario, the load before and now,
the change, the noise band and a verdict of better, worse or same. Every
scenario whose verdict is not the same then gets its stage at the largest load
both runs reached: the frame and GPU time before and now, and the four zones
whose time changed most, so it shows which part of the step got faster or
slower. The fixed-load scenarios list the conditions whose frame time moved by
10% or more. The results screen shows the change beside each scenario, green
when it is better than the noise and red when it is worse. `comparison.json`
holds the table. The baseline must be another directory than `--out`; a
difference in resolution, threads, lanes, stage length, budget or CPU is
reported as a warning above the table.

`--repeat N` runs the whole list N times in the same window. The score of a
scenario is the median run and the summary shows the spread between the best and
the worst run. A change smaller than the larger of 3% and half of either run's
spread counts as noise. Each run writes `<scenario>-r<N>.json`, and
`<scenario>.json` is the median one. Use at least three repeats for changes that
are meant to be a few percent.

`summary.json` records the commit (with a `+` when the working tree had changes),
the date, the CPU, and the settings of the run, so a saved directory says what it
measured.

## Analysis

After each scenario's table the tool prints an analysis of its last stage, which
is the one that failed the budget or the largest one that ran, and stores the
same figures under `analysis` in `<scenario>.json`. It is where to look for what
to improve:

- **bound**: `GPU-bound` when the GPU takes at least 80% of the frame,
  `CPU-bound` at 50% or less, otherwise balanced, with the time spent waiting
  for the GPU.
- **CPU time**: the six heaviest zones by self time, each with its share of the
  frame and a growth exponent from a fit over every stage: `n^1.0` scales
  linearly with the load, `n^2` quadratically, and a value near 0 does not
  grow. A heavy zone with a high exponent is what limits the score at higher
  loads.
- **GPU passes**: the six heaviest passes with their share.
- **workers**: the time the physics worker threads spend inside jobs, summed
  over the threads. It includes spinning at stage barriers, so a large figure
  next to a slow solve means the workers are waiting, not working.
- **hitches**: the percentage of frames over the budget, the frames more than
  three times the median, and the worst frame with the zone that dominated it.
  The score uses the mean, so this is where rare stalls show.
- **memory**: peak resident memory, GPU memory in use and allocations per
  frame.
- **physics**: awake bodies, contacts, solver colours, the contacts that found
  no free colour and were solved serially, and islands.

The headline, such as `CPU-bound: solve contacts 63%`, is shown beside each
scenario on the results screen and stored in `summary.json`.

## Thread scaling

`--mode threads` answers how much the worker threads buy. It gives every
physics scenario the same ramp at 1, 2, 4 and 8 threads and reports the load
each reached. A speedup close to 1 means the scenario's cost is not in the
threaded part of the step: `pile` is dominated by per-body loops in
`Scene::step_physics` and by grid upload, and can even lose a little to the
worker pool, while the contact solver in `rain` and `demolition` stops scaling
after about four threads. The sweep is the place to look when a change is meant
to make the step scale.

## Determinism

Every stage ends with a checksum of all rigid body positions and rotations,
printed after the table and stored in the JSON. Steps are fixed and the physics
is deterministic, so the checksum of a scenario is the same at every
`--threads` and `--lanes` value and from run to run; only the timings change.
A difference between two runs of the same scenario is a determinism bug.

```sh
make benchmark ARGS="--headless --scenario rain --threads 1"
make benchmark ARGS="--headless --scenario rain --threads 8"
```

## Output

Progress prints as each stage ends, then a table per scenario: frame time (mean
and p95), GPU time, and the CPU cost of physics, voxel destruction, collider
rebuilds and `build render frame`, with the awake body, grid, light and voxel
cell counts, and the heaviest GPU passes and CPU zones by time at the last
stage.

`--out <dir>` (default `benchmark-results`) receives:

- `benchmark.vprof`, the [profile capture](profiling.md) of the whole run, which
  opens in the Profiler panel or reads with `voxel profile`; every stage in the
  reports records the frames it covers;
- `summary.json`, the overall, physics and rendering scores and the load and
  points of each scenario;
- `<scenario>.json` for each scenario, the score, the run settings and one object per stage with
  the same figures as the table plus contacts, voxel cells and the top zones.

## Arguments

| Argument | Meaning |
| --- | --- |
| `--scenario <names>` | One scenario name, a comma separated list such as `pile,rain`, `all`, `physics` or `rendering`. Every scenario runs in the same window, one after another; the scene is emptied between them. |
| `--run` | Start without the launcher. |
| `--settings <file>`, `--save-settings <file>`, `--print-settings` | Load, write or print the settings as JSON; see the launcher. |
| `--mode <score\|threads>` | What to run: the score or a thread sweep. |
| `--display <modes>` | Window modes, one or a comma separated list of `windowed`, `borderless` and `fullscreen`. Several modes or resolutions run the same scenarios on each and compare them. |
| `--resolution <WxH,...>` | Resolutions, for example `1920x1080,2560x1440`. `--width` and `--height` set a single one. |
| `--headless` | No window. |
| `--vsync` | Present in FIFO order instead of as fast as possible. |
| `--width`, `--height` | Render size. 1600 by 900 when neither is given. `make benchmark 1080p` passes them for you; an explicit `--width` in `ARGS` wins. |
| `--budget-ms <ms>` | Frame budget a stage must meet. |
| `--stage-frames <n>` | Frames per stage. |
| `--max-stages <n>` | Stage cap. |
| `--threads <n>` | Physics worker threads, counting the calling thread. `0`, the default, lets the engine choose. |
| `--repeat <n>` | Run the list n times and score the median; see Comparing runs. |
| `--baseline <dir>` | Compare with the results in another directory. |
| `--threads-sweep` | Shorthand for `--mode threads`. |
| `--threads-sweep` | Run every selected scenario at 1, 2, 4 and 8 threads in the same window and show a scaling table instead of a score: the load reached at each thread count and the speedup from one thread to eight. Without `--scenario` it runs the physics scenarios only, since threads do not change the rendering ones. `sweep.json` holds the table and `<scenario>-t<N>.json` each run. |
| `--lanes <4\|8>` | Force the four-wide or eight-wide solver path. `0`, the default, picks the widest the CPU supports. The report shows the width the solver used. |
| `--no-sleep` | Turn sleeping off, so settled bodies stay in the solver. |
| `--no-continuous` | Turn continuous collision off. |
| `--out <dir>` | Where captures and reports go. |
| `--list` | Prints each scenario with its kind and unit. |
