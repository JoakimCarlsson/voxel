//! Contact generation spread over worker tasks.
//!
//! Splits the first bodies across tasks by slot and concatenates the parts in
//! slot order, so it returns the list `narrowphase.generate` returns, bit for
//! bit; see AGENTS.md invariant 8. A task writes only its own part and its own
//! `Stats`, and the merge order comes from the slot ranges rather than from
//! which task finished first.
//!
//! # Splitting
//!
//! Ranges are balanced by surface-voxel count, not by body count. A frame whose
//! surface voxels do not amount to `min_surface_per_task` each runs on the
//! calling thread alone.
//!
//! # The budget
//!
//! The contact budget is per part rather than global, so a frame that overruns
//! it drops a different set of contacts than `generate` drops. `Stats.dropped`
//! counts them either way, and a full budget is not an error; see AGENTS.md
//! invariant 4.
//!
//! Thread safety: reads the bodies from several threads and writes only per-task
//! storage. Each task calls `profile.flushThread` before it exits, per AGENTS.md
//! invariant 10.
const std = @import("std");
const config = @import("core").constants;
const narrowphase = @import("narrowphase.zig");
const pairs = @import("../broadphase/pairs.zig");
const profile = @import("core").profile;
const Body = @import("../../body/rigid_body.zig");
const Bvh = @import("../broadphase/bvh.zig");
const Contact = @import("contact.zig");

const List = Contact.List;
const Stats = Contact.Stats;

/// Surface voxels a task must be given before it is worth starting.
const min_surface_per_task: usize = 128;

/// Per-worker contact storage, reserved once so the frame loop does not
/// allocate.
///
/// Each part holds its share of `config.budget.contacts`, which is the limit
/// that worker generates up to. Parts are concatenated in slot order.
pub const Scratch = struct {
    parts: []List,

    /// Reserve storage for `workers` tasks. `workers` must be at least 1.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn open(gpa: std.mem.Allocator, workers: u32) !Scratch {
        const parts = try gpa.alloc(List, workers);
        errdefer gpa.free(parts);
        @memset(parts, .empty);
        var created: usize = 0;
        errdefer for (parts[0..created]) |*part| part.deinit(gpa);
        for (parts) |*part| {
            try part.ensureTotalCapacity(gpa, config.budget.contacts / workers);
            created += 1;
        }
        return .{ .parts = parts };
    }

    pub fn close(self: *Scratch, gpa: std.mem.Allocator) void {
        for (self.parts) |*part| part.deinit(gpa);
        gpa.free(self.parts);
        self.* = undefined;
    }
};

/// Split of the first bodies across tasks, by slot.
const Split = struct {
    /// Slot range of task `i` is `[bounds[i], bounds[i + 1])`.
    bounds: [config.max_workers + 1]usize,
    /// Tasks worth starting, at least 1.
    tasks: usize,
};

/// `narrowphase.generate`, with the first bodies spread over `parts.len` tasks.
///
///   parts: per-task scratch lists, each cleared here; their capacities are the
///          per-task share of `config.budget.contacts`
///   io:    task runner; the calling thread fills `parts[0]` itself
///
/// Returns the contact list `generate` returns, in the same order.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
pub fn generateParallel(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
    io: std.Io,
    parts: []List,
) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};
    const split = splitSlots(bodies, parts.len);
    if (split.tasks <= 1) {
        try narrowphase.generateSlots(
            bodies,
            tree,
            out,
            gpa,
            config.budget.contacts,
            0,
            bodies.slotCount(),
            &stats,
        );
        return stats;
    }

    for (parts[0..split.tasks]) |*part| part.clearRetainingCapacity();
    var shares: [config.max_workers]Stats = @splat(.{});

    var group: std.Io.Group = .init;
    for (1..split.tasks) |i| {
        group.async(io, partTask, .{
            bodies,          tree,                &parts[i],  gpa,
            split.bounds[i], split.bounds[i + 1], &shares[i],
        });
    }
    partTask(bodies, tree, &parts[0], gpa, split.bounds[0], split.bounds[1], &shares[0]);
    group.await(io) catch {};

    for (parts[0..split.tasks], shares[0..split.tasks]) |*part, share| {
        stats.pairs_tested += share.pairs_tested;
        stats.dropped += share.dropped;
        try appendPart(out, gpa, &stats, part);
    }
    return stats;
}

/// One part's worth of generation, plus the profiler's thread-local merge.
///
/// The part's capacity is its contact limit, so it fills and counts the rest as
/// `dropped` instead of growing, and the allocator is never reached.
fn partTask(
    bodies: *Body.Map,
    tree: *const Bvh,
    part: *List,
    gpa: std.mem.Allocator,
    from: usize,
    to: usize,
    stats: *Stats,
) void {
    narrowphase.generateSlots(bodies, tree, part, gpa, part.capacity, from, to, stats) catch {};
    profile.flushThread();
}

/// Divide the slots into at most `max_tasks` ranges of roughly equal
/// surface-voxel count, the narrowphase's unit of cost.
///
/// The task count is also capped by the number of first bodies, since a range
/// cannot hold less than one, and by `min_surface_per_task`.
fn splitSlots(bodies: *Body.Map, max_tasks: usize) Split {
    const slots = bodies.slotCount();

    var total: usize = 0;
    var first_bodies: usize = 0;
    for (0..slots) |slot| {
        const a = bodies.atSlot(slot) orelse continue;
        if (!pairs.firstBody(a)) continue;
        total += a.surface.items.len;
        first_bodies += 1;
    }

    const tasks = @max(1, @min(@min(max_tasks, first_bodies), total / min_surface_per_task));
    var split: Split = .{ .bounds = @splat(slots), .tasks = tasks };
    split.bounds[0] = 0;

    var running: usize = 0;
    var next: usize = 1;
    for (0..slots) |slot| {
        if (next >= tasks) break;
        const a = bodies.atSlot(slot) orelse continue;
        if (!pairs.firstBody(a)) continue;
        running += a.surface.items.len;
        while (next < tasks and running * tasks >= total * next) : (next += 1) {
            split.bounds[next] = slot + 1;
        }
    }
    while (next <= tasks) : (next += 1) split.bounds[next] = slots;
    return split;
}

/// Move one part's contacts onto the end of `out`, dropping any past the
/// global budget.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
fn appendPart(out: *List, gpa: std.mem.Allocator, stats: *Stats, part: *const List) !void {
    const room = config.budget.contacts -| out.len;
    const take = @min(room, part.len);
    stats.dropped += @intCast(part.len - take);
    try out.ensureUnusedCapacity(gpa, take);
    for (0..take) |i| out.appendAssumeCapacity(part.get(i));
    stats.generated += @intCast(take);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

/// A pile of small dynamic bodies over a floor, enough surface voxels that the
/// split is worth making.
fn addPile(f: *narrowphase.Fixture, gpa: std.mem.Allocator) !void {
    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    for (0..12) |i| {
        const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(3, 3, 3));
        f.bodies.get(id).?.pos = Vec3.init(@as(f32, @floatFromInt(i)) * 0.35 + 1.0, 0.33, 1.0);
    }
}

/// `parts.len` per-task lists, each holding its share of the contact budget.
fn openParts(gpa: std.mem.Allocator, parts: []List) !void {
    for (parts) |*part| {
        part.* = .empty;
        try part.ensureTotalCapacity(gpa, config.budget.contacts / parts.len);
    }
}

fn closeParts(gpa: std.mem.Allocator, parts: []List) void {
    for (parts) |*part| part.deinit(gpa);
}

test "splitting covers every slot exactly once, in order" {
    const gpa = testing.allocator;
    var f: narrowphase.Fixture = .{};
    defer f.deinit(gpa);
    try addPile(&f, gpa);

    const split = splitSlots(&f.bodies, 4);
    try testing.expectEqual(@as(usize, 0), split.bounds[0]);
    try testing.expectEqual(f.bodies.slotCount(), split.bounds[split.tasks]);
    for (1..split.tasks + 1) |i| try testing.expect(split.bounds[i] >= split.bounds[i - 1]);
}

test "a world too small to be worth splitting runs on one task" {
    const gpa = testing.allocator;
    var f: narrowphase.Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.zero);
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    try testing.expectEqual(@as(usize, 1), splitSlots(&f.bodies, 8).tasks);
}

test "generating in parallel produces the single-threaded list, bit for bit" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();

    var f: narrowphase.Fixture = .{};
    defer f.deinit(gpa);
    try addPile(&f, gpa);

    _ = try f.run(gpa);
    var wanted: List = .empty;
    defer wanted.deinit(gpa);
    try wanted.ensureTotalCapacity(gpa, f.contacts.len);
    for (0..f.contacts.len) |i| wanted.appendAssumeCapacity(f.contacts.get(i));

    for ([_]usize{ 2, 3, 8 }) |workers| {
        var parts: [8]List = undefined;
        try openParts(gpa, parts[0..workers]);
        defer closeParts(gpa, parts[0..workers]);

        const stats = try generateParallel(
            &f.bodies,
            &f.tree,
            &f.contacts,
            gpa,
            threaded.io(),
            parts[0..workers],
        );
        try testing.expectEqual(@as(u32, 0), stats.dropped);
        try testing.expectEqual(wanted.len, f.contacts.len);
        for (0..wanted.len) |i| {
            const want = wanted.get(i);
            const got = f.contacts.get(i);
            try testing.expectEqualSlices(u8, std.mem.asBytes(&want), std.mem.asBytes(&got));
        }
    }
}

test "every worker gets one part holding its share of the contact budget" {
    const gpa = std.testing.allocator;
    for ([_]u32{ 1, 3, config.max_workers }) |workers| {
        var scratch = try Scratch.open(gpa, workers);
        defer scratch.close(gpa);

        try std.testing.expectEqual(@as(usize, workers), scratch.parts.len);
        for (scratch.parts) |part| {
            try std.testing.expect(part.capacity >= config.budget.contacts / workers);
            try std.testing.expectEqual(@as(usize, 0), part.len);
        }
    }
}
