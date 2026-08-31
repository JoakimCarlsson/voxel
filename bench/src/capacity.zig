//! How many of a thing fit inside a frame budget.
//!
//! # The search
//!
//! One axis is scaled up a geometric ladder until a rung fails, then the
//! bracket between the last rung that passed and the first that did not is
//! narrowed by bisection. Both halves are reported: the ladder shows the shape
//! of the curve and the limit its endpoint, and a limit with no curve behind it
//! is easy to misread.
//!
//! # Why a rung fails
//!
//! Three reasons, and which one it was is part of the answer:
//!
//!   `time`     p95 frame time crossed the budget. The rung below is the limit.
//!   `budget:*` an engine budget filled, so the frame did less than it was
//!              asked for. Not an error -- see AGENTS.md invariant 4 -- but the
//!              scene is no longer the one that was asked for, so the figures
//!              past this point describe something else.
//!   `ceiling`  the axis ran out of scale. The engine never got slow enough,
//!              which is an answer too.
//!
//! # Cost
//!
//! Every rung builds a world and runs a full case, so a sweep is many runs.
//! Rungs are measured over fewer frames than a scene report for that reason;
//! `rung_frames` says how many.
//!
//! Allocation: `Sweep` owns its ladder. Thread safety: none.
const std = @import("std");
const v = @import("engine");

const cases = @import("cases.zig");
const options = @import("options.zig");
const run = @import("run.zig");

const Axis = cases.Axis;
const Options = options.Options;
const profile = v.profile;

/// Frames one ladder rung is measured over, before `--frames` lowers it.
///
/// Three seconds of simulation. Enough for a p95 to mean something, short
/// enough that a ladder and its bisection stay minutes rather than hours.
pub const rung_frames: u32 = 180;

/// Frames a rung discards before measuring, before a case asks for fewer.
pub const rung_warmup: u32 = 60;

/// Items a frame must drop, on average, before a budget counts as full.
///
/// A budget that overflows on one frame in a hundred is a landing transient,
/// not a limit: a stack hits the floor, the impact phase throws more rubble
/// than it has room for that frame, and the scene is otherwise exactly what was
/// asked for. A budget that overflows every frame means the scene being
/// measured is no longer the one that was asked for, which is the answer a
/// sweep should stop on.
pub const drops_per_frame: f64 = 1.0;

/// Bisection steps after the ladder brackets the limit.
///
/// Each one is a full case run, and five of them narrow a 1.5x bracket to
/// within about one percent of the scale -- past the point where the
/// measurement is the wider uncertainty.
pub const refinements: u32 = 5;

/// Why a sweep stopped.
pub const Stop = union(enum) {
    /// p95 frame time crossed the budget.
    time,
    /// An engine budget filled. Carries its name, which is stable across runs.
    budget: []const u8,
    /// The axis' ceiling was reached with every rung inside the budget.
    ceiling,

    /// The stable text a report and a recorded run both use.
    ///
    /// `out` must hold at least 32 bytes. A budget stop reads `budget:<name>`.
    pub fn write(self: Stop, out: []u8) []const u8 {
        return switch (self) {
            .time => "time",
            .ceiling => "ceiling",
            .budget => |name| std.fmt.bufPrint(out, "budget:{s}", .{name}) catch "budget",
        };
    }
};

/// One scale that was tried.
pub const Rung = struct {
    scale: u32,
    voxels: u64,
    bodies: u32,
    dynamic: u32,
    chunks: u32,
    bytes_peak: u64,
    /// The p95 frame time this scale cost, in milliseconds.
    p95_ms: f64,
    /// Whether it stayed inside the budget with no engine budget full.
    passed: bool,
};

/// What one axis reported.
pub const Sweep = struct {
    gpa: std.mem.Allocator,
    /// Borrowed from the axis table, which outlives every sweep.
    name: []const u8,
    measures: []const u8,
    /// The frame time a rung had to stay under, in milliseconds.
    budget_ms: f64,
    stopped_by: Stop,
    /// The largest scale that passed, or null when even the first did not.
    limit: ?Rung,
    /// Every rung tried, in the order they were tried.
    ladder: []Rung,

    pub fn deinit(self: *Sweep) void {
        self.gpa.free(self.ladder);
        self.* = undefined;
    }

    /// Bytes each voxel of the limit cost, or 0 when there is no limit.
    pub fn bytesPerVoxel(self: Sweep) f64 {
        const rung = self.limit orelse return 0;
        if (rung.voxels == 0) return 0;
        return @as(f64, @floatFromInt(rung.bytes_peak)) / @as(f64, @floatFromInt(rung.voxels));
    }
};

/// Push `axis` until the frame budget breaks and report where.
///
///   io:  task runner the simulation's parallel phases fan out over
///   gpu: an open device, or null to sweep the simulation alone
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, and `error.VulkanCall` from the renderer.
pub fn sweep(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    axis: Axis,
    gpu: ?*v.Gpu,
) !Sweep {
    var ladder: std.ArrayList(Rung) = .empty;
    errdefer ladder.deinit(gpa);

    var stop: Stop = .ceiling;
    var limit: ?Rung = null;
    var failed: ?u32 = null;

    var scale = axis.start;
    while (true) {
        const rung = try climb(gpa, io, opts, axis, scale, gpu, &stop);
        try ladder.append(gpa, rung);
        if (!rung.passed) {
            failed = scale;
            break;
        }
        limit = rung;
        if (scale >= axis.ceiling) break;
        scale = next(scale, axis.ceiling);
    }

    if (failed) |bad| {
        const low = if (limit) |rung| rung.scale else 0;
        try bisect(gpa, io, opts, axis, low, bad, gpu, &ladder, &limit, &stop);
    }

    return .{
        .gpa = gpa,
        .name = axis.name,
        .measures = axis.measures,
        .budget_ms = opts.budget_ms,
        .stopped_by = stop,
        .limit = limit,
        .ladder = try ladder.toOwnedSlice(gpa),
    };
}

/// Narrow the bracket between the largest passing scale and the smallest
/// failing one, appending every rung it tries.
///
///   low:  largest scale known to pass, or 0 when none does
///   high: smallest scale known to fail
///
/// Errors: `error.OutOfMemory`, whatever a case's `build` and `World.step`
/// return, and `error.VulkanCall` from the renderer.
fn bisect(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    axis: Axis,
    low: u32,
    high: u32,
    gpu: ?*v.Gpu,
    ladder: *std.ArrayList(Rung),
    limit: *?Rung,
    stop: *Stop,
) !void {
    var lo = low;
    var hi = high;
    for (0..refinements) |_| {
        if (hi <= lo + 1) return;
        const middle = lo + (hi - lo) / 2;
        const rung = try climb(gpa, io, opts, axis, middle, gpu, stop);
        try ladder.append(gpa, rung);
        if (rung.passed) {
            limit.* = rung;
            lo = middle;
        } else {
            hi = middle;
        }
    }
}

/// Measure one scale and say whether it stayed inside the budget.
///
/// Sets `stop` to why it failed, and leaves it alone when it passed.
///
/// Errors: `error.OutOfMemory`, whatever the case's `build` and `World.step`
/// return, and `error.VulkanCall` from the renderer.
fn climb(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    axis: Axis,
    scale: u32,
    gpu: ?*v.Gpu,
    stop: *Stop,
) !Rung {
    const case = axis.at(scale);
    const plan: run.Plan = .{
        .frames = @min(opts.frames, rung_frames),
        .warmup = @min(opts.warmupFor(case.warmup), rung_warmup),
    };

    var result = try run.measure(gpa, io, opts, case, plan, gpu);
    defer result.deinit();

    const p95 = result.frame().p95;
    const over_budget = p95 > opts.budget_ms;
    const full = fullBudget(result);

    if (full) |name| stop.* = .{ .budget = name } else if (over_budget) stop.* = .time;

    return .{
        .scale = scale,
        .voxels = result.scale.voxels,
        .bodies = result.scale.bodies,
        .dynamic = result.scale.dynamic,
        .chunks = result.scale.chunks,
        .bytes_peak = result.scale.bytes_peak,
        .p95_ms = p95,
        .passed = !over_budget and full == null,
    };
}

/// The name of an engine budget the run filled, or null when none did.
///
/// A full budget is a behaviour, not an error, so it is detected from the
/// counters that record it rather than from a failure, and only once it happens
/// at `drops_per_frame` or more -- see there for why one frame is not enough.
/// The two preallocation figures are checked directly, because outgrowing them
/// costs an allocation rather than dropping anything.
fn fullBudget(result: run.Result) ?[]const u8 {
    const dropped = [_]struct { profile.Counter, []const u8 }{
        .{ .contacts_dropped, "contacts" },
        .{ .manifolds_dropped, "manifolds" },
        .{ .manifold_points_dropped, "manifold_points" },
        .{ .impacts_dropped, "impacts" },
        .{ .impact_debris_dropped, "impact_debris" },
        .{ .bvh_overflows, "bvh_nodes" },
        .{ .query_results_dropped, "query_results" },
        .{ .entities_dropped, "entities" },
    };
    const frames: f64 = @floatFromInt(@max(1, result.frames));
    for (dropped) |entry| {
        const rate = @as(f64, @floatFromInt(result.counter(entry[0]))) / frames;
        if (rate >= drops_per_frame) return entry[1];
    }
    if (result.scale.bodies > @as(u64, v.config.budget.bodies)) return "bodies";
    if (result.scale.chunks > @as(u64, v.config.budget.chunks)) return "chunks";
    return null;
}

/// The next rung above `scale`, clamped to `ceiling`.
///
/// Half again as large, and never the same scale twice, so a small start still
/// climbs.
fn next(scale: u32, ceiling: u32) u32 {
    return @min(ceiling, @max(scale + 1, scale + scale / 2));
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the ladder grows by half and stops at the ceiling" {
    try testing.expectEqual(@as(u32, 48), next(32, 1000));
    try testing.expectEqual(@as(u32, 2), next(1, 1000));
    try testing.expectEqual(@as(u32, 100), next(80, 100));
}

test "a stop renders as the text a recorded run carries" {
    var buf: [32]u8 = undefined;
    try testing.expectEqualStrings("time", (Stop{ .time = {} }).write(&buf));
    try testing.expectEqualStrings("ceiling", (Stop{ .ceiling = {} }).write(&buf));
    try testing.expectEqualStrings("budget:chunks", (Stop{ .budget = "chunks" }).write(&buf));
}

test "bytes per voxel comes from the limit and is zero without one" {
    var empty: Sweep = .{
        .gpa = testing.allocator,
        .name = "a",
        .measures = "m",
        .budget_ms = 16,
        .stopped_by = .time,
        .limit = null,
        .ladder = try testing.allocator.alloc(Rung, 0),
    };
    defer empty.deinit();
    try testing.expectApproxEqAbs(@as(f64, 0), empty.bytesPerVoxel(), 1e-9);

    var found = empty;
    found.limit = .{
        .scale = 4,
        .voxels = 1000,
        .bodies = 1,
        .dynamic = 0,
        .chunks = 1,
        .bytes_peak = 40_000,
        .p95_ms = 1,
        .passed = true,
    };
    try testing.expectApproxEqAbs(@as(f64, 40), found.bytesPerVoxel(), 1e-9);
}

/// A result over `frames` frames whose only counter is `dropped` drops.
fn dropping(counters: []run.CounterTotal, frames: u32) run.Result {
    return .{
        .gpa = testing.allocator,
        .name = "t",
        .stresses = "t",
        .scale = .{},
        .frames = frames,
        .timer_ghz = 1,
        .rendered = false,
        .zones = &.{},
        .counters = counters,
        .derived = &.{},
    };
}

test "a budget dropping something every frame is full" {
    var counters = [_]run.CounterTotal{.{ .counter = .contacts_dropped, .total = 180 }};
    try testing.expectEqualStrings("contacts", fullBudget(dropping(&counters, 180)).?);
}

test "a budget that overflowed once while a stack landed is not full" {
    var counters = [_]run.CounterTotal{.{ .counter = .impact_debris_dropped, .total = 3 }};
    try testing.expect(fullBudget(dropping(&counters, 180)) == null);
}

test "outgrowing a preallocation counts as a full budget" {
    const result: run.Result = .{
        .gpa = testing.allocator,
        .name = "t",
        .stresses = "t",
        .scale = .{ .chunks = v.config.budget.chunks + 1 },
        .frames = 1,
        .timer_ghz = 1,
        .rendered = false,
        .zones = &.{},
        .counters = &.{},
        .derived = &.{},
    };
    try testing.expectEqualStrings("chunks", fullBudget(result).?);
}

test "a run inside every budget names none" {
    const result: run.Result = .{
        .gpa = testing.allocator,
        .name = "t",
        .stresses = "t",
        .scale = .{ .bodies = 4, .chunks = 8 },
        .frames = 1,
        .timer_ghz = 1,
        .rendered = false,
        .zones = &.{},
        .counters = &.{},
        .derived = &.{},
    };
    try testing.expect(fullBudget(result) == null);
}
