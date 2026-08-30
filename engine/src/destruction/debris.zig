//! The debris phase: what becomes of rubble once it has stopped moving.
//!
//! Three steps, in this order:
//!
//!   support   read the frame's contacts for what is holding each body up
//!   merge     absorb each group of adjacent sleeping rubble into one body
//!   settle    convert sleeping, statically supported bodies back to static
//!
//! Merging runs before settling, so rubble coalesces before it leaves the
//! solver.
//!
//! # Where it sits in the frame
//!
//! Second to last. It reads which bodies the solve put to sleep, and the bodies
//! it destroys and converts are first seen by the next frame's collapse. Only
//! the sensor phase runs after it, so that every handle a sensor event names
//! still resolves; see AGENTS.md invariant 7.
//!
//! Errors: `error.OutOfMemory` from the phase's scratch lists or from growing a
//! merged body's grid.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const profile = @import("core").profile;
const Stats = @import("core").Stats;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

pub const support = @import("support.zig");
pub const rubble = @import("rubble.zig");
pub const resample = @import("resample.zig");
pub const merge = @import("merge.zig");
pub const settle = @import("settle.zig");

pub const Rubble = rubble.Rubble;
pub const Support = support.Support;
pub const Voxel = resample.Voxel;

/// Run the debris lifecycle for this frame.
pub fn run(world: *World, scratch: *Scratch, stats: *Stats) !void {
    const zone = profile.begin(.debris);
    defer zone.end();

    try support.update(world, scratch);
    try merge.all(world, scratch, stats);
    settle.bodies(world, stats);
}

test "every debris module is referenced, so its tests are in the test binary" {
    _ = support;
    _ = rubble;
    _ = resample;
    _ = merge;
    _ = settle;
    _ = std;
}
