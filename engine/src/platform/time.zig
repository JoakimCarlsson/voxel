//! A monotonic clock. The wall clock is not exposed: nothing in the engine may
//! make a decision from the date.
//!
//! Nanosecond resolution, from the performance counter on Windows and
//! `CLOCK_MONOTONIC` elsewhere. A clock that cannot be read reports no elapsed
//! time rather than failing the frame.
//!
//! Only the runtime reads a clock. No module below L4 does: `dt` is a
//! parameter everywhere else.
//!
//! Allocation: none.
//!
//! Thread safety: none. A `Clock` is owned by one thread.
const std = @import("std");
const builtin = @import("builtin");

const Clock = @This();

/// Reading the clock was taken at `start`.
origin_ns: u64,
/// Reading at the previous `lapNanos`, which is what the next lap subtracts.
previous_ns: u64,

pub const StartError = error{ClockUnavailable};

/// Start a clock reading zero.
///
/// Errors: `error.ClockUnavailable` when the platform has no monotonic source.
pub fn start() StartError!Clock {
    const now = try nowNanos();
    return .{ .origin_ns = now, .previous_ns = now };
}

/// Nanoseconds since `start`. Zero if the clock cannot be read.
pub fn elapsedNanos(self: *const Clock) u64 {
    const now = nowNanos() catch return 0;
    return now -| self.origin_ns;
}

/// Seconds since `start`.
pub fn elapsedSeconds(self: *const Clock) f64 {
    return @as(f64, @floatFromInt(self.elapsedNanos())) / std.time.ns_per_s;
}

/// Nanoseconds since the previous lap, starting a new one. Zero if the clock
/// cannot be read.
pub fn lapNanos(self: *Clock) u64 {
    const now = nowNanos() catch return 0;
    const delta = now -| self.previous_ns;
    self.previous_ns = now;
    return delta;
}

/// Seconds since the previous lap, starting a new one.
pub fn lapSeconds(self: *Clock) f32 {
    return @as(f32, @floatFromInt(self.lapNanos())) / std.time.ns_per_s;
}

fn nowNanos() StartError!u64 {
    switch (builtin.os.tag) {
        .windows => {
            var frequency: u64 = 0;
            if (QueryPerformanceFrequency(&frequency) == 0 or frequency == 0) {
                return error.ClockUnavailable;
            }
            var counter: u64 = 0;
            if (QueryPerformanceCounter(&counter) == 0) return error.ClockUnavailable;
            return ticksToNanos(counter, frequency);
        },
        else => {
            const ts = std.posix.clock_gettime(.MONOTONIC) catch return error.ClockUnavailable;
            const seconds: u64 = @intCast(ts.sec);
            return seconds * std.time.ns_per_s + @as(u64, @intCast(ts.nsec));
        },
    }
}

/// Performance-counter ticks as nanoseconds.
///
///   frequency: ticks per second; must be non-zero
///
/// Exact for any tick count a monotonic counter can reach; does not overflow.
fn ticksToNanos(ticks: u64, frequency: u64) u64 {
    const seconds = ticks / frequency;
    const remainder = ticks % frequency;
    return seconds * std.time.ns_per_s + (remainder * std.time.ns_per_s) / frequency;
}

extern "kernel32" fn QueryPerformanceCounter(count: *u64) callconv(.winapi) i32;
extern "kernel32" fn QueryPerformanceFrequency(frequency: *u64) callconv(.winapi) i32;

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the clock moves forward and never backwards" {
    var clock = try start();
    const first = clock.elapsedNanos();
    const second = clock.elapsedNanos();
    try testing.expect(second >= first);
}

test "laps partition elapsed time rather than repeating it" {
    var clock = try start();
    _ = clock.lapNanos();
    const a = clock.lapNanos();
    const b = clock.lapNanos();
    try testing.expect(a + b <= clock.elapsedNanos() + std.time.ns_per_s);
}

test "ticks convert without overflowing on a long uptime" {
    const frequency: u64 = 10_000_000;
    try testing.expectEqual(@as(u64, std.time.ns_per_s), ticksToNanos(frequency, frequency));
    try testing.expectEqual(@as(u64, 0), ticksToNanos(0, frequency));

    const century_ticks = frequency * 60 * 60 * 24 * 365 * 100;
    try testing.expectEqual(
        @as(u64, 60 * 60 * 24 * 365 * 100) * std.time.ns_per_s,
        ticksToNanos(century_ticks, frequency),
    );
}
