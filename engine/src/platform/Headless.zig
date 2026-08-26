//! The null platform: no window, no input, a fixed surface size.
//!
//! One implementation of the seam in `platform.zig`, and the one that lets the
//! frame loop run in a test. It never blocks, never allocates and never touches
//! an operating system call, so it works on any target and on a machine with no
//! display.
//!
//! # Running for a fixed number of frames
//!
//! `pump` counts down from `frames` and returns false once it reaches zero,
//! which is how a headless `runtime.run` terminates. `frames` of 0 means never
//! quit, for a caller that stops the loop some other way.
//!
//! Allocation: none. Thread safety: none.
const std = @import("std");
const platform = @import("platform.zig");

const Headless = @This();

/// Surface size reported to the renderer, in pixels.
width: u32,
height: u32,
/// Frames left before `pump` reports quit. Zero means run forever.
remaining: u32,

pub const Error = error{};

/// Fixed surface size when `Config` does not give one, in pixels.
pub const default_size: platform.Size = .{ .w = 1280, .h = 720 };

/// Frames a headless run lasts unless `runFor` says otherwise.
pub const default_frames: u32 = 8;

/// Create a headless platform of `cfg`'s size, running for `default_frames`.
pub fn open(cfg: platform.Config) Error!Headless {
    return .{
        .width = @max(cfg.width, 1),
        .height = @max(cfg.height, 1),
        .remaining = default_frames,
    };
}

/// A headless platform of the default size that quits after `frames` frames.
///
/// `frames` of 0 never quits.
pub fn runFor(frames: u32) Headless {
    return .{ .width = default_size.w, .height = default_size.h, .remaining = frames };
}

pub fn close(self: *Headless) void {
    self.* = undefined;
}

/// Count one frame off the budget. False once it is spent.
pub fn pump(self: *Headless) bool {
    if (self.remaining == 0) return true;
    self.remaining -= 1;
    return self.remaining > 0;
}

/// No keys held, no pointer.
pub fn poll(self: *Headless, pointer_w: u32, pointer_h: u32) platform.Input {
    _ = self;
    _ = pointer_w;
    _ = pointer_h;
    return .{};
}

pub fn surfaceSize(self: *const Headless) ?platform.Size {
    return .{ .w = self.width, .h = self.height };
}

pub fn setTitle(self: *Headless, title: [*:0]const u8) void {
    _ = self;
    _ = title;
}

/// Null: there is no window to present into, so a renderer opened against this
/// platform renders offscreen.
pub fn handles(self: *const Headless) ?platform.Handles {
    _ = self;
    return null;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a headless platform quits after the frames it was given" {
    var p = runFor(3);
    defer p.close();
    try testing.expect(p.pump());
    try testing.expect(p.pump());
    try testing.expect(!p.pump());
}

test "zero frames never quits" {
    var p = runFor(0);
    defer p.close();
    for (0..64) |_| try testing.expect(p.pump());
}

test "a headless platform reports a surface but no window and no input" {
    var p = try open(.{ .width = 320, .height = 180 });
    defer p.close();
    try testing.expectEqual(@as(u32, 320), p.surfaceSize().?.w);
    try testing.expectEqual(@as(u32, 180), p.surfaceSize().?.h);
    try testing.expect(p.handles() == null);

    const input = p.poll(320, 180);
    try testing.expect(input.mouse == null);
    for (std.enums.values(platform.Key)) |key| try testing.expect(!input.isDown(key));
}
