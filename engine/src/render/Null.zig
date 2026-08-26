//! The null renderer: accepts submissions and discards them.
//!
//! One implementation of the seam in `renderer.zig`, and the one that lets the
//! frame loop run with no Vulkan driver and no display. It opens nothing, so
//! `make engine-test` exercises `runtime.run` on a machine that could not load
//! the loader.
//!
//! What it does keep is what a test wants to assert on: how many frames were
//! drawn, how many views the last one carried, and the size of the last overlay
//! it was handed. Nothing else survives a `draw`.
//!
//! Allocation: none. Thread safety: none.
const std = @import("std");
const profile = @import("../core/profile.zig");
const view = @import("view.zig");
const Layer = @import("Layer.zig");
const Scene = @import("Scene.zig");

const Null = @This();

/// Never fails, so callers need no error handling on this backend.
pub const Error = error{};

/// Nothing to configure. Present so the seam's shape is the same on every
/// backend.
pub const Options = struct {
    /// Ignored. A null renderer has nothing to present into.
    surface: ?Surface = null,
    /// Ignored. There is no shader to specialize.
    counters: bool = false,
    /// Ignored. There is no swapchain to pace.
    vsync: bool = true,
};

/// Placeholder for the native handles a presenting backend would take.
pub const Surface = struct {
    hinstance: *anyopaque,
    hwnd: *anyopaque,
};

pub const Frame = struct {
    /// Always false: nothing reaches a window.
    presented: bool,
};

/// Frames drawn since `open`.
frames: u64 = 0,
/// Views the most recent `draw` was given.
views: usize = 0,
/// Pixels of the most recent overlay, or 0 when there was none.
overlay_pixels: usize = 0,

pub fn open(gpa: std.mem.Allocator, opts: Options) Error!Null {
    _ = gpa;
    _ = opts;
    return .{};
}

pub fn close(self: *Null) void {
    self.* = undefined;
}

pub fn deviceName(self: *const Null) []const u8 {
    _ = self;
    return "null renderer";
}

/// Record what was submitted and discard it.
///
/// Counts `pixels` for every view, so the profiler's per-frame ratios still
/// describe the work a real renderer would have been asked for.
pub fn draw(
    self: *Null,
    scene: *Scene,
    views: []const view.View,
    overlay: ?*const Layer,
) Error!Frame {
    _ = scene;
    std.debug.assert(views.len > 0);

    const zone = profile.begin(.render);
    defer zone.end();

    for (views) |v| profile.count(.pixels, @as(u64, v.width) * v.height);
    self.frames += 1;
    self.views = views.len;
    self.overlay_pixels = if (overlay) |o| @as(usize, o.width) * o.height else 0;
    return .{ .presented = false };
}

/// Nothing is in flight, so there is nothing to wait for.
pub fn finish(self: *Null) void {
    _ = self;
}

pub fn describeError(err: anyerror, buf: []u8) []const u8 {
    _ = buf;
    return @errorName(err);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a null renderer accepts a scene and reports nothing presented" {
    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();

    var renderer = try open(testing.allocator, .{});
    defer renderer.close();

    const frame = try renderer.draw(&scene, &.{.{ .camera = .{}, .width = 64, .height = 36 }}, null);
    try testing.expect(!frame.presented);
    try testing.expectEqual(@as(u64, 1), renderer.frames);
    try testing.expectEqual(@as(usize, 1), renderer.views);
    try testing.expectEqual(@as(usize, 0), renderer.overlay_pixels);
}

test "a null renderer takes more than one view in a frame" {
    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();

    var renderer = try open(testing.allocator, .{});
    defer renderer.close();

    const views = [_]view.View{
        .{ .camera = .{}, .width = 64, .height = 36 },
        .{ .camera = .{ .yaw = 1.0 }, .width = 32, .height = 18 },
    };
    _ = try renderer.draw(&scene, &views, null);
    try testing.expectEqual(@as(usize, 2), renderer.views);
}

test "an overlay is measured and then discarded" {
    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();

    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(8, 4);
    layer.clear();

    var renderer = try open(testing.allocator, .{});
    defer renderer.close();

    _ = try renderer.draw(&scene, &.{.{ .camera = .{}, .width = 8, .height = 4 }}, &layer);
    try testing.expectEqual(@as(usize, 32), renderer.overlay_pixels);
}
