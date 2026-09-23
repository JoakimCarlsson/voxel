# Profiling

The engine records where every frame goes, on the CPU and on the GPU, and
writes it to a capture file that the editor, the command line and Perfetto all
read. It is built into every build, costs one thread-local load and a branch
per zone when nothing is recording, and is what to reach for before optimising
anything: physics, lighting, the world volume, behaviours or the draw.

[Tracy](https://github.com/wolfpld/tracy) is still there for deep dives
(`make profile`). Every zone below is also a Tracy zone, so the two never
disagree about names.

## What is recorded

A capture is a sequence of frames. Each frame holds:

| Part | Meaning |
| --- | --- |
| CPU zones | A tree of named, nested scopes timed with `steady_clock`, in milliseconds from the start of the frame. |
| GPU zones | A tree of named scopes timed with Vulkan timestamp queries, in milliseconds from the first GPU timestamp of that frame. |
| Counters | Named values sampled once per frame: entities, grids, lights, voxel cells, bodies, contacts, islands, transforms, GPU memory. |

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

The GPU tree is one `frame` zone around the whole command buffer, holding
`world volume`, `prepare targets`, `primary`, `light clusters`, `lighting`,
`temporal`, `atrous`, `composite`, `debug lines` and `overlay`. Shadows are
traced inside the lighting shader, so their cost is part of `lighting`; a
dispatch cannot be divided by timestamps.

GPU results come back a frame late, because the renderer keeps one frame in
flight. The recorder holds a finished frame until its timestamps are read
after the next fence wait, then writes both halves together, so every frame in
a capture carries its own GPU zones.

## Recording

A game records when it is started with `--profile <path>`, which
[`parse_run_options`](api/engine.md) reads into `RunOptions::profile`.
`--profile-after <n>` skips the first `n` frames, which is where pipelines are
created and the world volume is first built. Nothing else changes: the same
binary, the same frame loop.

```sh
./build/game --headless --scene scenes/main.scene --frames 660 \
    --profile capture.vprof --profile-after 60
```

The editor passes `--profile` on every Play while **Profile on Play** is ticked
in the Profiler panel, writing to `<project>/.voxel-editor/profile/play.vprof`,
and [`voxel profile capture`](cli.md) wraps the headless form.

A game adds its own zones and counters through
[`voxel/profiler.hpp`](api/core/profiler.md):

```cpp
void Pathfinder::update(const voxel::FrameInfo&) {
    static const voxel::ProfileName name{"pathfinding"};
    const voxel::ProfileScope scope{name};
    rebuild_paths();
    voxel::profile_counter("ai/open nodes", static_cast<double>(open_.size()));
}
```

## The capture file

A `.vprof` file is newline-delimited JSON, written and flushed one frame at a
time so it can be read while it grows. The first line is the header; a name
record appears before the first frame that uses it; each frame is one line.

```text
{"format":"voxel-profile","version":1}
{"name":4,"text":"physics"}
{"frame":61,"begin":1016.5,"ms":2.41,"cpu":[[4,-1,0.01,0.04],...],"gpu":[...],"counters":[[31,188.0],...]}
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
