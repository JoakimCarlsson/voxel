//! Per-frame working storage the destruction phases reuse.
//!
//! Reserved once and reused every frame, so fracture and the debris phases do
//! not allocate inside the frame loop. Nothing here survives a frame: each
//! phase clears what it uses before filling it.
//!
//! Allocation: four lists in `init`, freed by `deinit`.
//!
//! Thread safety: none.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const config = core.constants;
const material = voxel.material;
const Body = @import("physics").Body;
const support_mod = @import("support.zig");
const rubble_mod = @import("rubble.zig");
const resample = @import("resample.zig");

const Scratch = @This();

/// Dirty body handles, snapshotted at the start of the fracture phase so a
/// fragment born this frame is not relabelled until the next.
dirty: std.ArrayList(Body.Id) = .empty,

/// Per-slot support state, rebuilt from the contact list at the start of the
/// debris phase.
support: std.ArrayList(support_mod.Support) = .empty,

/// The debris phase's merge candidates, in slot order.
rubble: std.ArrayList(rubble_mod.Rubble) = .empty,

/// One body's voxels resampled into another body's lattice.
resampled: std.ArrayList(resample.Voxel) = .empty,

/// Reserve every destruction budget.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !Scratch {
    var self: Scratch = .{};
    errdefer self.deinit(gpa);
    try self.dirty.ensureTotalCapacity(gpa, config.budget.bodies);
    try self.support.ensureTotalCapacity(gpa, config.budget.bodies);
    try self.rubble.ensureTotalCapacity(gpa, config.budget.fragments);
    try self.resampled.ensureTotalCapacity(gpa, material.fracture.max_rubble_threshold);
    return self;
}

pub fn deinit(self: *Scratch, gpa: std.mem.Allocator) void {
    self.dirty.deinit(gpa);
    self.support.deinit(gpa);
    self.rubble.deinit(gpa);
    self.resampled.deinit(gpa);
    self.* = undefined;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "scratch reserves every budget up front" {
    var s = try init(testing.allocator);
    defer s.deinit(testing.allocator);

    try testing.expect(s.dirty.capacity >= config.budget.bodies);
    try testing.expect(s.support.capacity >= config.budget.bodies);
    try testing.expect(s.rubble.capacity >= config.budget.fragments);
    try testing.expectEqual(@as(usize, 0), s.dirty.items.len);
}
