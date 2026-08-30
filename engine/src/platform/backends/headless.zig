//! The null platform: no window, no input, a fixed surface size.
//!
//! One implementation of the seam in `platform.zig`. It makes no
//! operating-system call, so it works on any target and on a machine with no
//! display.
//!
//! # Running for a fixed number of frames
//!
//! `pollEvents` counts down from `frames` and emits `close_requested` once it
//! reaches zero, which is how a headless `runtime.run` terminates. `frames` of
//! 0 means never quit, for a caller that stops the loop some other way.
//!
//! Allocation: one `Headless`, freed by `close`.
//!
//! Thread safety: none.
const std = @import("std");
const platform = @import("../platform.zig");

const Headless = @This();

/// Surface size reported to the renderer, in pixels.
width: u32,
height: u32,
/// Frames left before `pollEvents` reports quit. Zero means run forever.
remaining: u32,
gpa: std.mem.Allocator,
events: platform.EventQueue = .{},

pub const Error = std.mem.Allocator.Error;

/// Fixed surface size when `Config` does not give one, in pixels.
pub const default_size: platform.Size = .{ .w = 1280, .h = 720 };

/// Frames a headless run lasts unless `runFor` says otherwise.
pub const default_frames: u32 = 8;

/// Create a headless platform of `cfg`'s size, running for `default_frames`.
///
/// Errors: `error.OutOfMemory`.
pub fn open(gpa: std.mem.Allocator, cfg: platform.Config) Error!*Headless {
    return create(gpa, @max(cfg.width, 1), @max(cfg.height, 1), default_frames);
}

/// A headless platform of the default size that quits after `frames` frames.
///
/// `frames` of 0 never quits. Errors: `error.OutOfMemory`.
pub fn runFor(gpa: std.mem.Allocator, frames: u32) Error!*Headless {
    return create(gpa, default_size.w, default_size.h, frames);
}

fn create(gpa: std.mem.Allocator, width: u32, height: u32, frames: u32) Error!*Headless {
    const self = try gpa.create(Headless);
    self.* = .{ .width = width, .height = height, .remaining = frames, .gpa = gpa };
    return self;
}

pub fn close(self: *Headless) void {
    const gpa = self.gpa;
    self.* = undefined;
    gpa.destroy(self);
}

/// Count one frame off the budget, reporting `close_requested` once it is
/// spent.
///
/// The slice is owned by the platform and is invalidated by the next call.
pub fn pollEvents(self: *Headless) []const platform.Event {
    if (self.remaining > 0) {
        self.remaining -= 1;
        if (self.remaining == 0) self.events.push(.close_requested);
    }
    return self.events.drain();
}

/// No keys held, no pointer.
pub fn poll(self: *Headless, pointer_w: u32, pointer_h: u32) platform.Input {
    _ = self;
    _ = pointer_w;
    _ = pointer_h;
    return .{};
}

/// Ignored: there is no pointer to hold.
pub fn setPointerLock(self: *Headless, locked: bool) void {
    _ = self;
    _ = locked;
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
pub fn handle(self: *const Headless) ?platform.WindowHandle {
    _ = self;
    return null;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// Whether `events` contains a close request.
fn closed(events: []const platform.Event) bool {
    for (events) |e| {
        if (e == .close_requested) return true;
    }
    return false;
}

test "a headless platform asks to close after the frames it was given" {
    const p = try runFor(testing.allocator, 3);
    defer p.close();
    try testing.expect(!closed(p.pollEvents()));
    try testing.expect(!closed(p.pollEvents()));
    try testing.expect(closed(p.pollEvents()));
}

test "zero frames never asks to close" {
    const p = try runFor(testing.allocator, 0);
    defer p.close();
    for (0..64) |_| try testing.expect(!closed(p.pollEvents()));
}

test "a headless platform reports a surface but no window and no input" {
    const p = try open(testing.allocator, .{ .width = 320, .height = 180 });
    defer p.close();
    try testing.expectEqual(@as(u32, 320), p.surfaceSize().?.w);
    try testing.expectEqual(@as(u32, 180), p.surfaceSize().?.h);
    try testing.expect(p.handle() == null);

    const input = p.poll(320, 180);
    try testing.expect(input.mouse == null);
    for (std.enums.values(platform.Key)) |key| try testing.expect(!input.isDown(key));
}
