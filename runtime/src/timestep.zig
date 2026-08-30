//! Spending real time on fixed simulation steps.
//!
//! Real time accrues in an accumulator and is spent one whole `config.dt` at a
//! time, so the frame rate decides how many steps run and never how big they
//! are. After `spend` the accumulator holds only the unspent remainder, always
//! in `[0, config.dt)`, which is what the renderer interpolates by.
//!
//! Allocation: none.
//!
//! Thread safety: none.
const std = @import("std");
const engine = @import("engine");

const config = engine.config;

/// Longest real interval one frame may contribute, in seconds. Anything above
/// this is discarded, so a single long frame cannot become a burst of steps.
pub const max_frame_time: f32 = 0.25;

/// Fixed steps one frame may run. Worst-case frame cost is this times one step;
/// raising it lets a slow frame multiply its own cost.
///
/// Steps owed beyond this are dropped, not carried, so a machine that cannot
/// keep up runs slow rather than falling further behind every frame.
pub const max_steps_per_frame: u32 = 4;

pub const Accumulator = struct {
    /// Unspent real time, in seconds. Always in `[0, config.dt)` after `spend`.
    remainder: f32 = 0,

    /// Real seconds since the previous frame, clamped to `max_frame_time`.
    pub fn clampFrameTime(seconds: f32) f32 {
        return @min(seconds, max_frame_time);
    }

    /// Add `dt` seconds and return how many fixed steps to run now.
    ///
    ///   dt: real seconds, already clamped by `clampFrameTime`
    ///
    /// At most `max_steps_per_frame`; time owed beyond that is dropped rather
    /// than carried.
    pub fn spend(self: *Accumulator, dt: f32) u32 {
        self.remainder += dt;
        const owed: u32 = @intFromFloat(self.remainder / config.dt);
        self.remainder -= @as(f32, @floatFromInt(owed)) * config.dt;
        return @min(owed, max_steps_per_frame);
    }

    /// Drop the unspent remainder, so paused time is never owed to the solver.
    pub fn reset(self: *Accumulator) void {
        self.remainder = 0;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a frame worth one step spends exactly one" {
    var acc: Accumulator = .{};
    try testing.expectEqual(@as(u32, 1), acc.spend(config.dt));
    try testing.expectApproxEqAbs(@as(f32, 0), acc.remainder, 1e-6);
}

test "the remainder stays below one step and carries over" {
    var acc: Accumulator = .{};
    try testing.expectEqual(@as(u32, 0), acc.spend(config.dt * 0.6));
    try testing.expect(acc.remainder < config.dt);
    try testing.expectEqual(@as(u32, 1), acc.spend(config.dt * 0.6));
    try testing.expect(acc.remainder < config.dt);
}

test "steps owed past the cap are dropped rather than carried" {
    var acc: Accumulator = .{};
    const owed = max_steps_per_frame + 3;
    try testing.expectEqual(
        max_steps_per_frame,
        acc.spend(config.dt * @as(f32, @floatFromInt(owed))),
    );
    try testing.expect(acc.remainder < config.dt);
}

test "a long frame contributes at most max_frame_time" {
    try testing.expectEqual(max_frame_time, Accumulator.clampFrameTime(10.0));
    try testing.expectEqual(@as(f32, 0.008), Accumulator.clampFrameTime(0.008));
}

test "reset drops what was owed" {
    var acc: Accumulator = .{};
    _ = acc.spend(config.dt * 0.5);
    acc.reset();
    try testing.expectEqual(@as(f32, 0), acc.remainder);
}
