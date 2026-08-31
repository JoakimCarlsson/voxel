//! Per-frame zone times for one measured run.
//!
//! # Model
//!
//! A `frames * Zone.count` matrix of ticks, row-major by frame. `record` takes
//! the profiler's running zone totals and stores the difference from the
//! previous call, so each row is one frame's share rather than a running sum.
//! That is what turns `core/profile`'s single aggregate window into a series a
//! percentile can be read off.
//!
//! # Preconditions
//!
//! Zones are written by the thread that owns the frame, so `record` must be
//! called from it, once per frame, after the frame's outermost zone has ended.
//! Calls past `capacity` are dropped rather than growing the matrix, which
//! keeps the measured loop free of allocation.
//!
//! Allocation: `init` allocates the whole matrix and nothing after it grows.
//! Thread safety: none.
const std = @import("std");
const engine = @import("engine");

const Distribution = @import("distribution.zig");

const profile = engine.profile;
const Series = @This();

/// Zones a frame is decomposed into, which is every zone the profiler declares.
pub const zone_count = profile.Zone.count;

gpa: std.mem.Allocator,
/// Ticks per frame per zone, indexed `frame * zone_count + zone`.
ticks: []u64,
/// Zone totals as of the last `record`, differenced against by the next.
previous: [zone_count]u64 = @splat(0),
/// Frames recorded, never above `capacity`.
frames: u32 = 0,
capacity: u32,

/// Allocate room for `frames` frames.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator, frames: u32) !Series {
    const ticks = try gpa.alloc(u64, @as(usize, frames) * zone_count);
    @memset(ticks, 0);
    return .{ .gpa = gpa, .ticks = ticks, .capacity = frames };
}

pub fn deinit(self: *Series) void {
    self.gpa.free(self.ticks);
    self.* = undefined;
}

/// Adopt `totals` as the baseline for the next `record` without storing a frame.
///
/// Call once after the measurement window opens, so the first recorded frame
/// carries its own time and not whatever the warmup left behind.
pub fn rebase(self: *Series, totals: [zone_count]u64) void {
    self.previous = totals;
}

/// Store one frame's zone times, as the difference between `totals` and the
/// previous call.
///
///   totals: the profiler's running per-zone tick totals, `profile.acc.zone_ticks`
///
/// Differences wrap, matching the counter they come from. Dropped once
/// `capacity` frames are held.
pub fn record(self: *Series, totals: [zone_count]u64) void {
    if (self.frames == self.capacity) return;
    const row = self.ticks[@as(usize, self.frames) * zone_count ..][0..zone_count];
    for (row, totals, self.previous) |*out, now, before| out.* = now -% before;
    self.previous = totals;
    self.frames += 1;
}

/// One zone's series, one entry per recorded frame.
///
/// Invalidated by `deinit`. Costs one allocation, freed by the caller.
///
/// Errors: `error.OutOfMemory`.
pub fn zone(self: *const Series, gpa: std.mem.Allocator, z: profile.Zone) ![]u64 {
    const out = try gpa.alloc(u64, self.frames);
    const index = @intFromEnum(z);
    for (out, 0..) |*v, frame| v.* = self.ticks[frame * zone_count + index];
    return out;
}

/// One zone's distribution in milliseconds.
///
///   ns_per_tick: nanoseconds per tick, from `profile.nsPerTickOf`
///
/// Errors: `error.OutOfMemory`.
pub fn distribution(
    self: *const Series,
    gpa: std.mem.Allocator,
    z: profile.Zone,
    ns_per_tick: f64,
) !Distribution {
    const series = try self.zone(gpa, z);
    defer gpa.free(series);
    return Distribution.of(gpa, series, ns_per_tick);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// Running totals in which `.frame` and `.simulate` carry the given ticks and
/// every other zone stays at zero.
fn running(frame: u64, simulate: u64) [zone_count]u64 {
    var t: [zone_count]u64 = @splat(0);
    t[@intFromEnum(profile.Zone.frame)] = frame;
    t[@intFromEnum(profile.Zone.simulate)] = simulate;
    return t;
}

test "a recorded frame is the difference between two running totals" {
    var series = try init(testing.allocator, 4);
    defer series.deinit();

    series.record(running(10, 4));
    series.record(running(25, 9));

    const frames = try series.zone(testing.allocator, .frame);
    defer testing.allocator.free(frames);
    try testing.expectEqualSlices(u64, &.{ 10, 15 }, frames);

    const sim = try series.zone(testing.allocator, .simulate);
    defer testing.allocator.free(sim);
    try testing.expectEqualSlices(u64, &.{ 4, 5 }, sim);
}

test "rebasing discards what the warmup accumulated" {
    var series = try init(testing.allocator, 4);
    defer series.deinit();

    series.rebase(running(1000, 500));
    series.record(running(1010, 505));

    const frames = try series.zone(testing.allocator, .frame);
    defer testing.allocator.free(frames);
    try testing.expectEqualSlices(u64, &.{10}, frames);
}

test "recording past capacity drops the frame rather than growing" {
    var series = try init(testing.allocator, 2);
    defer series.deinit();

    series.record(running(1, 0));
    series.record(running(2, 0));
    series.record(running(3, 0));

    try testing.expectEqual(@as(u32, 2), series.frames);
}

test "a zone nothing entered has an unmeasured distribution" {
    var series = try init(testing.allocator, 2);
    defer series.deinit();

    series.record(running(10, 4));
    series.record(running(20, 8));

    const d = try series.distribution(testing.allocator, .render, 1e6);
    try testing.expect(!d.measured());
}
