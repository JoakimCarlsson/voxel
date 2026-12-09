# Profiling

The engine records where every frame goes, on the CPU and on the GPU, and
writes it to a capture file that the editor, the command line and Perfetto all
read. It is built into every build, costs one thread-local load and a branch
per zone when nothing is recording, and is what to reach for before optimising
anything: physics, lighting, the world volume, behaviours or the draw.

## What is recorded

A capture is a startup record followed by a sequence of frames. Each frame
holds:

| Part | Meaning |
| --- | --- |
| CPU zones | A tree of named, nested scopes on the thread running the frame loop, timed with a monotonic clock, in milliseconds from the start of the frame. |
| GPU zones | A tree of named scopes timed with wgpu timestamp queries, in milliseconds from the first GPU timestamp of that frame, under one `frame` root. Recorded only where the adapter supports timestamps inside command encoders. |
| Worker zones | Zones recorded on any other thread since the previous frame, one root per thread named after it, in milliseconds from the start of the frame; a zone that began before the frame starts at a negative time. |
| Counters | Named values sampled once per frame, grouped by the part before the `/`. |

The counters are:

| Group | Counters |
| --- | --- |
| `scene` | entities, inactive entities, groups, queued destroys, changes, behaviours, spawns |
| `physics` | steps, awake, sleeping, inactive and static bodies, broad phase pairs, contacts, contact points, islands, contact colours, overflow contacts, longest awake seconds, bodies awake over 10 seconds, moving bodies, fastest speed, largest island, the position, speed and cells of the busiest body, bodies that cannot sleep, islands awaiting a split |
| `transforms` | dirty, invalidated, resolved, synchronized, interpolated |
| `render` | grids, lights, voxel cells, pixels, voxel buffer MB and voxel buffer limit MB (the GPU buffer of every grid's voxels and the most it may hold), refused grids (grids that did not fit it and were not drawn) |
| `animation` | players, playing |
| `particles` | emitters, alive, collisions |
| `audio` | sources, voices, audible, virtual and stolen voices, obstruction queries |
| `ui` | controls, draw commands, vertices |
| `memory` | resident MB |
| `gpu` | device memory used (the memory blocks the allocator reserved) and allocated MB, where the backend reports them; shadow rays and shadow steps; ambient occlusion rays and steps |

The startup record times what happens before the first frame: `window`,
`renderer`, `asset library`, `audio device`, `startup scene` and `game start`.
The first frames still pay for pipeline warm-up and the first world
build, so a game started with `--profile-warmup <n>` marks its first `n`
frames as warm-up: they are recorded, and shown by `voxel profile startup`,
but left out of every summary.

The CPU tree follows the frame loop described in
[architecture](architecture.md): `events`, `physics` with one `fixed step` per
step (`game fixed update`, `behaviour fixed update`, `physics step`, `physics
events`), `update` (`game update`, `behaviour update`), `ui layout`, `ui`,
`structural boundary`, `audio`, `build render frame`, `counters` and `draw`.
`voxel colliders` and `voxel destruction` nest inside `physics step`. The
physics world's own phases are reported through a hook the stock engine does not
install, so they do not appear in a capture.

Behaviours are attributed per type. Inside `behaviour update` and `behaviour
fixed update` there is one zone per behaviour type, such as
`game.fps_controller`, holding the summed time of every instance of it that
frame, and anything the behaviour calls nests beneath that type. A thousand instances cost one zone, not a
thousand.

The GPU tree is one `frame` zone around the world passes, holding
`world volume`, `sky light`, `cloud shadow`, `cover map`, `primary`, `light clusters`,
`diffuse light`, `denoise`, `fog` (with `fog light` and
`fog denoise` inside it), `clouds`, `particles`,
`reflections`, `composite hdr`, `taa`, `motion blur`,
`depth of field`, `bloom`,
`sharp particles`, `composite` and `exposure meter`, each present only in frames that run it.
The meter reads the anti-aliased colour and is recorded last, once the
exposure of the frame before is known.
The interface overlay is not timed. Shadows and
ambient occlusion are traced inside the diffuse light shader, so their time is
part of `diffuse light`: a dispatch cannot be divided by timestamps. While a frame is
recorded the shader counts its shadow and ambient rays and the traversal
steps each takes, summed per wave and added to a small buffer, so `gpu/shadow
steps` against `gpu/ao steps` is how that time divides between them.

GPU results come back a frame late. The recorder holds a finished frame until
the renderer, before submitting the next profiled frame, waits for the GPU work of
the one before and hands its timestamps and counters back, then writes both
halves together, so every frame in a capture carries its own GPU zones.

The CPU `draw` zone holds that wait. A frame is uploaded and its passes are
recorded before it, while the GPU still draws the frame before, so `draw`
reads close to the GPU frame when the GPU is what the frame waits for and
close to the cost of recording when it is not.

## Recording

A game records when it is started with `--profile <path>`, which
[`parse_run_options`](api/engine.md) reads into `RunOptions::profile`.
`--profile-warmup <n>` marks the first `n` frames as warm-up. Nothing else
changes: the same binary, the same frame loop.

```sh
<game> --headless --scene scenes/main.scene --frames 660 \
    --profile capture.vprof --profile-warmup 60
```

The editor passes `--profile` on every Play while **Profile on Play** is ticked
in the Profiler panel, writing to `<project>/.voxel-editor/profile/play.vprof`,
and [`voxel profile capture`](cli.md) wraps the headless form.

`memory/resident MB` is the process's resident set, read from the operating
system. Allocations are not counted: that would take a global allocator.

A game adds its own zones and counters through `voxel_core::Zone` and
`voxel_diagnostic`, on any thread:

```rust
use voxel_core::Zone;
use voxel_diagnostic::{active, names};

fn rebuild_paths(&mut self) {
    let _zone = Zone::open(names::intern("pathfinding"));
    self.search();
    active::counter(names::intern("ai/open nodes"), self.open.len() as f64);
}

fn worker() {
    active::thread_name(names::intern("jobs"));
}
```

A `Zone` closes when it goes out of scope. Intern a name once and keep the
`u32` where a zone runs every frame.


## The capture file

A `.vprof` file is newline-delimited JSON, written and flushed one frame at a
time so it can be read while it grows. The first line is the header; a name
record appears before the first frame that uses it; each frame is one line.

```text
{"format":"voxel-profile","version":1}
{"name":4,"text":"physics"}
{"startup":0,"begin":0.0,"ms":608.2,"cpu":[...],"gpu":[],"workers":[],"counters":[]}
{"frame":0,"warmup":true,"begin":608.3,"ms":29.2,"cpu":[...],"gpu":[...],"workers":[...],"counters":[...]}
{"frame":61,"begin":1016.5,"ms":2.41,"cpu":[[4,-1,0.01,0.04],...],"gpu":[...],"workers":[...],"counters":[[31,188.0],...]}
```

A zone is `[name, parent, begin_ms, duration_ms]`, with `parent` the index of
the enclosing zone in the same array or `-1`, and parents always before their
children. A counter is `[name, value]`. A capture whose version is not the one
this build reads is rejected, naming both versions. The reader is
`voxel_diagnostic::capture` ([profile capture](api/core/profile-capture.md)).

## Reading a capture

The summary is per zone path, such as `physics/fixed step/physics step`, and
per frame: a zone that runs three times in a frame contributes the sum of the
three, and a frame where it does not run contributes zero. That makes the
mean the zone's real cost per frame, the figure to hold against a 16.7 ms
budget. `self` is the time not spent in child zones, which is where the work
actually is. `p95` and `p99` are what a player feels as hitches.

Frames per second are shown as the mean and the 1% low, which is the
frame rate at the p99 frame time. Frame time includes `draw/present wait`, so
under vsync the mean reads the display's refresh rate; the GPU frame's rate is
the ceiling the GPU allows. `voxel profile summary` puts both on its `frame`
and `gpu frame` rows as `fps` and `fps_1pct_low`.

In the editor the Profiler panel shows FPS above the frame graph, then the graph (CPU bars coloured
against 60 and 30 frames a second, GPU as a line), the selected frame's CPU and
GPU trees, a flame timeline of it, the summary across every buffered frame and
the counters. While following a running game the selected-frame views move to
the newest frame twice a second; click a spike to pin it, **Latest** to follow
again, and **Save As** to keep the whole capture. The frame tree keeps every zone path it has seen, so a zone that did
not run this frame, such as a physics step on a frame with none, stays in
place at zero, and repeated zones are summed into one row with a call
count.

From the command line:

```sh
voxel profile capture base.vprof --frames 600
voxel profile summary base.vprof --track gpu
voxel profile summary base.vprof --sort self --top 10
voxel profile counters base.vprof
voxel profile startup base.vprof
voxel profile compare base.vprof after.vprof --fail-on-regression
voxel profile trace base.vprof trace.json   # open in ui.perfetto.dev
```

`summary` lists zones in tree order; `--sort mean|self|p95|p99|max` lists
them heaviest first instead, and `--top <n>` keeps only the first `n`, so
`--sort self --top 10` is the ten places the frame actually spends its time.

`compare` lists every zone with its change in mean and p95, largest change
first, marking each `slower`, `faster`, `same`, `new` or `gone`. A change
counts only when it clears all three of a percentage threshold
(`--threshold`, 5), a millisecond floor (`--floor`, 0.05) and a noise band of
`--sigma` (3) standard errors of the two means, printed as `noise_ms`. Frame
times are correlated from one frame to the next, so the band is narrower than
a strict test would give; a longer `--frames` narrows it honestly. With
`--fail-on-regression` it exits nonzero when the whole frame got slower,
which is what a CI job or an agent checks.

An optimisation loop needs nothing but the shell: capture a baseline, change
the code, rebuild, capture again with the same `--frames`, `--width` and
`--height`, and compare. Two captures of unchanged code compare as `same`
throughout.

Headless captures step at a fixed sixtieth of a second, so two captures of the
same scene simulate the same thing and a comparison measures the code, not the
run.
