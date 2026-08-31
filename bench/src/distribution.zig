//! The distribution of one per-frame series.
//!
//! # Model
//!
//! A series of per-frame tick counts, sorted once and read as order statistics.
//! Percentiles use the nearest rank on that sorted copy, so every figure is a
//! frame that actually happened rather than an interpolation between two.
//!
//! Read `p95` before `mean`. A phase that spikes every tenth frame is what a
//! benchmark exists to catch, and a mean hides it behind ninety good frames.
//!
//! # Units
//!
//! Milliseconds throughout. The caller supplies nanoseconds per tick, which
//! `core/profile` measures for the window the series was recorded in.
//!
//! Allocation: `of` allocates one copy of the series and frees it before it
//! returns. Thread safety: none.
const std = @import("std");

const Distribution = @This();

/// Frames the figures were taken over. Zero means nothing was measured, and
/// every other field is then zero.
samples: u32 = 0,
min: f64 = 0,
/// The median.
p50: f64 = 0,
mean: f64 = 0,
p95: f64 = 0,
p99: f64 = 0,
max: f64 = 0,
/// Population standard deviation, over the frames present rather than an
/// estimate of a wider population.
stddev: f64 = 0,

/// Reduce a per-frame tick series to its distribution in milliseconds.
///
///   series:      one entry per frame, in timestamp-counter ticks
///   ns_per_tick: nanoseconds per tick, from `profile.nsPerTickOf`
///
/// An empty `series`, or an `ns_per_tick` of zero on a machine with no usable
/// timer, gives an all-zero distribution with `samples` set to the series
/// length, so an absent timer reads as "not measured" rather than "measured
/// zero".
///
/// Errors: `error.OutOfMemory`.
pub fn of(gpa: std.mem.Allocator, series: []const u64, ns_per_tick: f64) !Distribution {
    if (series.len == 0) return .{};
    if (ns_per_tick <= 0) return .{ .samples = @intCast(series.len) };

    const sorted = try gpa.dupe(u64, series);
    defer gpa.free(sorted);
    std.mem.sort(u64, sorted, {}, std.sort.asc(u64));

    const scale = ns_per_tick / 1e6;
    var total: f64 = 0;
    for (sorted) |t| total += @floatFromInt(t);
    const mean = total / @as(f64, @floatFromInt(sorted.len)) * scale;

    var variance: f64 = 0;
    for (sorted) |t| {
        const d = @as(f64, @floatFromInt(t)) * scale - mean;
        variance += d * d;
    }

    return .{
        .samples = @intCast(sorted.len),
        .min = @as(f64, @floatFromInt(sorted[0])) * scale,
        .p50 = rank(sorted, 50) * scale,
        .mean = mean,
        .p95 = rank(sorted, 95) * scale,
        .p99 = rank(sorted, 99) * scale,
        .max = @as(f64, @floatFromInt(sorted[sorted.len - 1])) * scale,
        .stddev = @sqrt(variance / @as(f64, @floatFromInt(sorted.len))),
    };
}

/// Whether anything was measured at all, which is what tells an absent phase
/// from one that ran and cost nothing.
pub fn measured(d: Distribution) bool {
    return d.samples > 0 and d.max > 0;
}

/// The `percent`th value of an ascending series by nearest rank.
///
///   sorted:  ascending, at least one element
///   percent: 1 to 100
fn rank(sorted: []const u64, percent: u32) f64 {
    const n = sorted.len;
    const position = (percent * n + 99) / 100;
    const index = @min(n, @max(1, position)) - 1;
    return @floatFromInt(sorted[index]);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// One tick is one millisecond, so a tick count reads directly as a time.
const ms_per_tick: f64 = 1e6;

test "an empty series measures nothing" {
    const d = try of(testing.allocator, &.{}, ms_per_tick);
    try testing.expectEqual(@as(u32, 0), d.samples);
    try testing.expect(!d.measured());
}

test "a single sample is its own median and its own extremes" {
    const d = try of(testing.allocator, &.{7}, ms_per_tick);
    try testing.expectEqual(@as(u32, 1), d.samples);
    try testing.expectApproxEqAbs(@as(f64, 7), d.min, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 7), d.p50, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 7), d.p95, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 7), d.max, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 0), d.stddev, 1e-9);
}

test "the standard deviation of a constant series is zero" {
    const d = try of(testing.allocator, &.{ 4, 4, 4, 4, 4 }, ms_per_tick);
    try testing.expectApproxEqAbs(@as(f64, 4), d.mean, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 0), d.stddev, 1e-9);
}

test "percentiles are order statistics of the sorted series" {
    var series: [100]u64 = undefined;
    for (&series, 0..) |*v, i| v.* = i + 1;

    const d = try of(testing.allocator, &series, ms_per_tick);
    try testing.expectApproxEqAbs(@as(f64, 1), d.min, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 50), d.p50, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 95), d.p95, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 99), d.p99, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 100), d.max, 1e-9);
}

test "input order does not change the distribution" {
    const ascending = try of(testing.allocator, &.{ 1, 2, 3, 4, 5 }, ms_per_tick);
    const shuffled = try of(testing.allocator, &.{ 4, 1, 5, 3, 2 }, ms_per_tick);
    try testing.expectEqual(ascending, shuffled);
}

test "one slow frame moves p95 and barely moves the mean" {
    var series: [100]u64 = @splat(1);
    series[0] = 500;

    const d = try of(testing.allocator, &series, ms_per_tick);
    try testing.expectApproxEqAbs(@as(f64, 1), d.p50, 1e-9);
    try testing.expectApproxEqAbs(@as(f64, 500), d.max, 1e-9);
    try testing.expect(d.mean < 7);
}

test "a machine with no timer reports the frames but no times" {
    const d = try of(testing.allocator, &.{ 3, 4, 5 }, 0);
    try testing.expectEqual(@as(u32, 3), d.samples);
    try testing.expectApproxEqAbs(@as(f64, 0), d.max, 1e-9);
    try testing.expect(!d.measured());
}
