//! A task runner and a worker count: how a frame's parallel phases fan out.
//!
//! `jobs` is L1 and knows nothing about what the workers compute. Per-worker
//! scratch belongs to the phase that needs it.
//!
//! Worker count changes performance only. A threaded frame produces what a
//! single-threaded one produces, bit for bit; see AGENTS.md invariant 8.
//!
//! Allocation: none.
//!
//! Thread safety: read by the workers, written only when it is created or
//! replaced, both of which happen between frames.
const std = @import("std");
const config = @import("core").constants;

const Pool = @This();

/// Task runner. `std.Io.Threaded` gives real threads.
io: std.Io,
/// Tasks per parallel phase, in [1, `config.max_workers`].
workers: u32,

/// Workers to ask for, given a requested count.
///
///   requested: worker tasks, or 0 for one per logical CPU
///
/// Clamped to [1, `config.max_workers`], and 1 where the CPU count cannot be
/// read.
pub fn workerCount(requested: u32) u32 {
    if (requested > 0) return @min(requested, config.max_workers);
    const cpus = std.Thread.getCpuCount() catch return 1;
    return @min(@as(u32, @intCast(cpus)), config.max_workers);
}

/// A pool of `workers` tasks, clamped to [1, `config.max_workers`].
pub fn open(io: std.Io, workers: u32) Pool {
    return .{ .io = io, .workers = @min(@max(workers, 1), config.max_workers) };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a requested worker count is clamped and zero asks the machine" {
    try testing.expectEqual(@as(u32, 1), workerCount(1));
    try testing.expectEqual(config.max_workers, workerCount(config.max_workers + 100));
    const automatic = workerCount(0);
    try testing.expect(automatic >= 1 and automatic <= config.max_workers);
}

test "a pool never opens with fewer than one worker or more than the cap" {
    try testing.expectEqual(@as(u32, 1), open(undefined, 0).workers);
    try testing.expectEqual(@as(u32, 3), open(undefined, 3).workers);
    try testing.expectEqual(config.max_workers, open(undefined, config.max_workers + 100).workers);
}
