# Profile capture

```cpp
#include <voxel/profile_capture.hpp>
```

Reading, summarising and converting the `.vprof` captures a game writes with
`--profile`. The editor's Profiler panel and `voxel profile` are built on
these. The file format is described in [Profiling](../../profiling.md).

## Data

| Type | Fields |
| --- | --- |
| `ProfileZone` | `name` (index into `ProfileCapture::names`), `parent` (index of the enclosing zone in the same array, or `-1`), `begin_ms`, `duration_ms` |
| `ProfileCounter` | `name`, `value` |
| `ProfileFrame` | `index`, `begin_ms` since the capture started, `duration_ms`, `cpu`, `gpu` and `workers` zones, `counters`, `warmup`; `gpu_ms()` spans the frame's root GPU zones |
| `ProfileCapture` | `names`, `startup` (the record of everything before the first frame, when the capture has one), `frames` (a `std::deque`, oldest first); `name(id)` returns `"?"` for an unknown id |
| `ProfileTrack` | `Cpu`, `Gpu` or `Worker` |

`profile_capture_version` is the version this build writes and reads.

## `ProfileCaptureReader`

```cpp
explicit ProfileCaptureReader(std::size_t frame_limit = 0);
void feed(std::string_view text);
void clear();
[[nodiscard]] const ProfileCapture& capture() const noexcept;
[[nodiscard]] const std::string& error() const noexcept;
[[nodiscard]] bool has_header() const noexcept;
```

Reads a capture incrementally: `feed` takes any amount of text, consumes the
complete lines and keeps a partial last line for the next call, which is how
the editor follows a capture the game is still writing. A nonzero
`frame_limit` drops the oldest frames beyond it. The first malformed line, a
missing header or a version mismatch sets `error` and stops reading.

## `load_profile_capture`

```cpp
[[nodiscard]] ProfileCapture load_profile_capture(const std::filesystem::path& path);
```

Reads a whole file. Throws `std::runtime_error` naming the path when it cannot
be read, is not a capture, or has another version.

## `summarize_profile`

```cpp
[[nodiscard]] ProfileSummary summarize_profile(const ProfileCapture& capture,
                                               std::size_t first = 0,
                                               std::size_t count = 0);
```

Summarises `count` frames from `first`; zero counts every remaining frame.
Warm-up frames in that range are left out.

| Field | Meaning |
| --- | --- |
| `frames` | Frames summarised. |
| `frame`, `gpu` | `ProfileDistribution` of CPU frame time and of `gpu_ms()` over frames that have GPU zones: `mean_ms`, `stddev_ms` (sample standard deviation), `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`. |
| `zones` | One `ProfileStatistic` per zone path and track, depth first, heaviest child first, CPU, then GPU, then worker threads. |
| `counters` | One `ProfileCounterStatistic` per counter, by name: `mean`, `min`, `max`, `last`. |

A `ProfileStatistic` has the `path` (names joined by `/`), the last `name`,
`track`, `depth`, `calls` per frame, and `mean_ms`, `self_ms`, `stddev_ms`, `p50_ms`,
`p95_ms`, `p99_ms` and `max_ms`. Each is taken over per-frame totals: a zone
that runs twice in a frame counts once at the sum of both, and a frame where
it does not run counts at zero. Percentiles are nearest-rank.

## `profile_trace_json`

```cpp
[[nodiscard]] std::string profile_trace_json(const ProfileCapture& capture);
```

The capture in Chrome trace event format, which
[Perfetto](https://ui.perfetto.dev) and `chrome://tracing` open: CPU zones on
one track, GPU zones on another placed at the start of their CPU frame,
worker zones on a third, the startup record at the start, and every counter
as a counter track.

See also: [Profiler](profiler.md), [Profiling](../../profiling.md).
