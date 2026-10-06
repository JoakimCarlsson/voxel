# Profile capture

```rust
use voxel_diagnostic::capture::{self, Reader};
use voxel_diagnostic::{Capture, Frame, Track, Zone};
```

Reading, summarising and converting the `.vprof` captures a game writes with
`--profile`, in the `voxel_diagnostic` crate. The editor's Profiler panel and
`voxel profile` are built on these. The file format is described in
[Profiling](../../profiling.md).

## Data

| Type | Fields |
| --- | --- |
| `Zone` | `name: u32` (index into `Capture::names`), `parent: i32` (index of the enclosing zone in the same list, or `-1`), `begin_ms`, `duration_ms` (`f64`) |
| `Counter` | `name: u32`, `value: f64` |
| `Frame` | `index: u64`, `begin_ms` since the capture started, `duration_ms`, `cpu`, `gpu` and `workers` as `Vec<Zone>`, `counters: Vec<Counter>`, `warmup: bool`; `gpu_ms()` spans the frame's root GPU zones |
| `Capture` | `names: Vec<String>`, `startup: Option<Frame>` (the record of everything before the first frame, when the capture has one), `frames: VecDeque<Frame>` (oldest first); `name(id)` returns `"?"` for an unknown id |
| `Track` | `Cpu`, `Gpu` or `Worker` |

`voxel_diagnostic::recorder::CAPTURE_VERSION` is the version this build writes
and reads.

## `Reader`

```rust
Reader::new(frame_limit: usize, emit: bool) -> Reader;
fn feed(&mut self, bytes: &[u8]);
fn clear(&mut self);
fn capture(&self) -> &Capture;
fn into_capture(self) -> Capture;
fn error(&self) -> &str;
fn has_header(&self) -> bool;
fn take_events(&mut self) -> Vec<Event>;
```

Reads a capture incrementally: `feed` takes any amount of bytes, consumes the
complete lines and keeps a partial last line for the next call, which is how
the editor follows a capture the game is still writing. A nonzero
`frame_limit` drops the oldest frames beyond it. The first malformed line, a
missing header or a version mismatch sets `error`, which is empty otherwise,
and stops reading.

With `emit` set the reader also queues an `Event` for each change (`Name`,
`Startup`, `Frame`, `DropFront`), which `take_events` hands out, so a consumer
can mirror the capture without rescanning it.

## `capture::load`

```rust
pub fn load(path: &Path) -> Result<Capture, String>;
```

Reads a whole file. The error names the path and says whether it could not be
read, is not a capture, or has another version.

## `capture::summarize`

```rust
pub fn summarize(capture: &Capture, first: usize, count: usize) -> Summary;
```

Summarises `count` frames from `first`; zero counts every remaining frame.
Warm-up frames in that range are left out.

| Field | Meaning |
| --- | --- |
| `frames` | Frames summarised. |
| `frame`, `gpu` | `Distribution` of CPU frame time and of `gpu_ms()` over frames that have GPU zones: `mean_ms`, `stddev_ms` (sample standard deviation), `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`. |
| `zones` | One `Statistic` per zone path and track, depth first, heaviest child first, CPU, then GPU, then worker threads. |
| `counters` | One `CounterStatistic` per counter, sorted by name: `mean`, `min`, `max`, `last`. |

A `Statistic` has the `path` (names joined by `/`), the last `name`,
`track`, `depth`, `calls` per frame, and `mean_ms`, `self_ms`, `stddev_ms`, `p50_ms`,
`p95_ms`, `p99_ms` and `max_ms`. Each is taken over per-frame totals: a zone
that runs twice in a frame counts once at the sum of both, and a frame where
it does not run counts at zero. Percentiles are nearest-rank.

## `capture::trace_json`

```rust
pub fn trace_json(capture: &Capture) -> String;
```

The capture in Chrome trace event format, which
[Perfetto](https://ui.perfetto.dev) and `chrome://tracing` open: CPU zones on
one track, GPU zones on another placed at the start of their CPU frame,
worker zones on a third, the startup record at the start, and every counter
as a counter track.

See also: [Profiler](profiler.md), [Profiling](../../profiling.md).
