# Profiling

The engine records where every frame goes, on the CPU and on the GPU, and
writes it to a capture file that the editor, the command line and Perfetto all
read. It is built into every build, costs one thread-local load and a branch
per zone when nothing is recording, and is what to reach for before optimising
anything: physics, lighting, the world volume, behaviours or the draw.

[Tracy](https://github.com/wolfpld/tracy) is still there for deep dives
(`make profile`). Every zone below is also a Tracy zone, so the two never
disagree about names, except the physics phases under `rigid body step` and the
`physics worker N` streams: the Rust physics world reports those through a hook,
so they appear in captures only.

## What is recorded

A capture is a startup record followed by a sequence of frames. Each frame
holds:

| Part | Meaning |
| --- | --- |
| CPU zones | A tree of named, nested scopes on the thread running the frame loop, timed with `steady_clock`, in milliseconds from the start of the frame. |
| GPU zones | A tree of named scopes timed with wgpu timestamp queries, in milliseconds from the first GPU timestamp of that frame, under one `frame` root. Recorded only where the adapter supports timestamps inside command encoders. |
| Worker zones | Zones recorded on any other thread since the previous frame, one root per thread named after it, in milliseconds from the start of the frame; a zone that began before the frame starts at a negative time. |
| Counters | Named values sampled once per frame, grouped by the part before the `/`. |

The counters are:

| Group | Counters |
| --- | --- |
| `scene` | entities, inactive entities, groups, queued destroys, changes, behaviours, spawns |
| `physics` | steps, awake, sleeping, inactive and static bodies, broad phase pairs, contacts, contact points, islands |
| `transforms` | dirty, invalidated, resolved, synchronized, interpolated |
| `render` | grids, lights, voxel cells, pixels |
| `animation` | players, playing |
| `audio` | sources, voices, audible, virtual and stolen voices, obstruction queries |
| `ui` | controls, draw commands, vertices |
| `memory` | resident MB, allocations and allocated MB in the frame |
| `gpu` | device memory used (the memory blocks the allocator reserved) and allocated MB, where the backend reports them; shadow rays and shadow steps; ambient occlusion rays and steps |

The startup record times what happens before the first frame: `font`,
`window`, `renderer`, `voxel pipelines`, `user interface`, `asset library`,
`audio device`, `startup scene` (`read scene`, `realize scene`) and `game
start`. The first frames still pay for pipeline warm-up and the first world
build, so a game started with `--profile-warmup <n>` marks its first `n`
frames as warm-up: they are recorded, and shown by `voxel profile startup`,
but left out of every summary.

The CPU tree follows the frame loop described in
[architecture](architecture.md): `physics` with one `fixed step` per step
(`game fixed update`, `behaviour fixed update`, `physics step`, `physics
events`), `update` (`game update`, `behaviour update`, `animations`, `ui
layout`), `ui`, `structural boundary`, `resolve transforms`, `transform
interpolation`, `audio`, `build render frame`, `counters` and `draw`. Physics
and scene internals nest their own zones inside those: broad phase, box
collision, contact solve, islands and sleep, voxel colliders, voxel
destruction and so on.

Behaviours are attributed per type. Inside `behaviour update` and `behaviour
fixed update` there is one zone per behaviour type, such as
`game.fps_controller`, holding the summed time of every instance of it that
frame, and anything the behaviour calls, such as a ray cast into the broad
phase, nests beneath that type. A thousand instances cost one zone, not a
thousand.

The GPU tree is one `frame` zone around the world passes, holding
`world volume`, `cloud shadow`, `cover map`, `primary`, `light clusters`,
`lighting`, `visibility`, `temporal`, `atrous`, `fog` (with `fog sun shadows`,
`fog march` and `fog resolve` inside it), `clouds`, `particles`,
`reflections`, `composite hdr`, `taa`, `exposure meter`, `bloom`,
`sharp particles` and `composite`, each present only in frames that run it.
The interface and Dear ImGui overlay is not timed. Shadows and
ambient occlusion are traced inside the visibility shader, so their time is
part of `visibility`: a dispatch cannot be divided by timestamps. While a frame is
recorded the shader counts its shadow and occlusion rays and the traversal
steps each takes, summed per wave and added to a small buffer, so `gpu/shadow
steps` against `gpu/ao steps` is how the visibility time divides between them.

GPU results come back a frame late. The recorder holds a finished frame until
the renderer, before drawing the next profiled frame, waits for the GPU work of
the one before and hands its timestamps and counters back, then writes both
halves together, so every frame in a capture carries its own GPU zones. Tracy
sees the CPU zones only; there is no Tracy GPU context.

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

Memory is counted two ways. `memory/resident MB` is the process's resident
set, read from the operating system. `memory/allocations` and `memory/allocated
MB` count every `operator new` in the frame, from any thread, which is what
finds allocation churn. They come from the engine replacing the global
`operator new` and `operator delete` with thin wrappers over `malloc` that bump
two relaxed atomic counters; builds with AddressSanitizer keep the standard
operators, so ASan still checks them, and report no allocation counters.

A game adds its own zones and counters through
[`voxel/profiler.hpp`](api/core/profiler.md), on any thread:

```cpp
void Pathfinder::update(const voxel::FrameInfo&) {
    static const voxel::ProfileName name{"pathfinding"};
    const voxel::ProfileScope scope{name};
    rebuild_paths();
    voxel::profile_counter("ai/open nodes", static_cast<double>(open_.size()));
}

void JobPool::worker() {
    voxel::profile_thread_name("jobs");
    ...
}
```

The engine names its own audio thread `audio`, so the mixer's `audio callback`
and `mix` zones appear under it. The physics thread pool's workers are named
`physics worker N` and record one `worker job` zone per dispatch, which includes
any time the worker spends spinning at a stage barrier.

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
[`voxel/profile_capture.hpp`](api/core/profile-capture.md).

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
