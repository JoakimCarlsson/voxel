//! The benchmark harness: what the engine costs, and how much of it fits.
//!
//! This is a product, like `runtime` and `game`. It imports `engine` and
//! nothing else of it, and no file under `engine/` names this one.
//!
//! # Model
//!
//! A measured frame is one `World.step` at `config.dt`, the per-frame work the
//! case asks for, then scene packing and one draw. It is not a whole runtime
//! frame: there is no window, no input, no timestep accumulator and no overlay.
//!
//! Timings are per-frame distributions, not one average. Everything that is not
//! a timing is deterministic: two runs of one binary over the same frames
//! produce identical counters. `docs/profiling.md` says how to read them.
//!
//! # Layout
//!
//!   options       the command line
//!   cases         the fixed scenes and the axes a sweep scales
//!   fixtures      the worlds they are built from
//!   run           one case: build, warm up, measure, tear down
//!   capacity      the sweep that finds where the frame budget breaks
//!   series        per-frame zone times; distribution   the statistics off them
//!   document      the JSON a recorded run is written and read as
//!   report        the human-readable tables
//!   baseline      comparing two runs, and the exit code that follows
//!   counting_allocator   bytes live and peak
//!
//! Allocation: every stage takes an allocator; nothing here is global. Thread
//! safety: none. The engine's own worker tasks are configured by `run`.
const std = @import("std");

pub const options = @import("src/options.zig");
pub const cases = @import("src/cases.zig");
pub const fixtures = @import("src/fixtures.zig");
pub const run = @import("src/run.zig");
pub const capacity = @import("src/capacity.zig");
pub const document = @import("src/document.zig");
pub const report = @import("src/report.zig");
pub const baseline = @import("src/baseline.zig");
pub const Series = @import("src/series.zig");
pub const Distribution = @import("src/distribution.zig");
pub const CountingAllocator = @import("src/counting_allocator.zig");

pub const Options = options.Options;
pub const Mode = options.Mode;
pub const Case = cases.Case;
pub const Axis = cases.Axis;
pub const Result = run.Result;
pub const Plan = run.Plan;
pub const Sweep = capacity.Sweep;
pub const Document = document.Document;
pub const Comparison = baseline.Comparison;

test "every benchmark module is referenced, so its tests are in the test binary" {
    _ = options;
    _ = cases;
    _ = fixtures;
    _ = run;
    _ = capacity;
    _ = document;
    _ = report;
    _ = baseline;
    _ = Series;
    _ = Distribution;
    _ = CountingAllocator;
}
