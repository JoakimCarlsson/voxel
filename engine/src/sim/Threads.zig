//! How a frame's parallel phases fan out.
//!
//! `World.useThreads` opens one of these and keeps it for the world's lifetime.
//! It holds the task runner, the worker count, and the per-worker contact
//! scratch the narrowphase writes into, reserved up front so the frame loop does
//! not allocate.
//!
//! Each part holds its share of `config.budget.contacts`, so no worker generates
//! more than that share. The phases that use them are barriered at the
//! phase boundary and merge in a fixed order, so a threaded frame produces what a
//! single-threaded one produces, bit for bit; see AGENTS.md invariant 8.
//!
//! Thread safety: the struct is read by the workers and written only by
//! `open` and `close`, both of which run between frames.
const std = @import("std");
const config = @import("../core/config.zig");
const Contact = @import("../physics/narrowphase/Contact.zig");

const Threads = @This();

/// Task runner. `std.Io.Threaded` gives real threads.
io: std.Io,
/// Tasks per parallel phase, in [1, `config.max_workers`].
workers: u32,
/// Per-worker contact scratch, `workers` long. Each holds its share of
/// `config.budget.contacts`, which is the limit that worker generates up to.
parts: []Contact.List,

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

/// Reserve scratch for `workers` tasks, clamped to [1, `config.max_workers`].
///
/// Errors: `error.OutOfMemory`.
pub fn open(gpa: std.mem.Allocator, io: std.Io, workers: u32) !Threads {
    const n = @min(@max(workers, 1), config.max_workers);
    const parts = try gpa.alloc(Contact.List, n);
    errdefer gpa.free(parts);
    @memset(parts, .empty);
    for (parts) |*part| try part.ensureTotalCapacity(gpa, config.budget.contacts / n);
    return .{ .io = io, .workers = n, .parts = parts };
}

pub fn close(self: *Threads, gpa: std.mem.Allocator) void {
    for (self.parts) |*part| part.deinit(gpa);
    gpa.free(self.parts);
    self.* = undefined;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a requested worker count is clamped and zero asks the machine" {
    try testing.expectEqual(@as(u32, 1), workerCount(1));
    try testing.expectEqual(config.max_workers, workerCount(config.max_workers + 100));
    const automatic = workerCount(0);
    try testing.expect(automatic >= 1 and automatic <= config.max_workers);
}

test "every worker gets one part holding its share of the contact budget" {
    const gpa = testing.allocator;
    for ([_]u32{ 1, 3, config.max_workers }) |workers| {
        var threads = try open(gpa, undefined, workers);
        defer threads.close(gpa);

        try testing.expectEqual(workers, threads.workers);
        try testing.expectEqual(@as(usize, workers), threads.parts.len);
        for (threads.parts) |part| {
            try testing.expect(part.capacity >= config.budget.contacts / workers);
            try testing.expectEqual(@as(usize, 0), part.len);
        }
    }
}

test "zero workers still opens one part rather than none" {
    const gpa = testing.allocator;
    var threads = try open(gpa, undefined, 0);
    defer threads.close(gpa);
    try testing.expectEqual(@as(u32, 1), threads.workers);
}
