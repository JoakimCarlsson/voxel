//! One frame's views: the game's cameras paired with the engine's render
//! settings and resolution.
//!
//! Fixed capacity: building a frame's view list does not allocate, and cameras
//! past `max_views` are dropped.
//!
//! Allocation: none. The caller owns the array.
//!
//! Thread safety: none.
const std = @import("std");
const engine = @import("engine");

const view = engine.view;

/// Cameras one frame may submit.
pub const max_views: usize = 4;

pub const Views = [max_views]view.View;

/// Pair each of the game's cameras with `settings` and the render resolution,
/// into `out`.
///
///   render_w, render_h: render target size in pixels
///
/// Returns the filled prefix of `out`, at most `max_views` long and never
/// empty: a game returning no camera gets a default one, since every renderer
/// asserts on an empty submission.
pub fn collect(
    comptime Game: type,
    game: *Game,
    out: *Views,
    settings: view.Settings,
    render_w: u32,
    render_h: u32,
) []const view.View {
    const cameras = game.cameras();
    if (cameras.len == 0) {
        out[0] = .{ .camera = .{}, .settings = settings, .width = render_w, .height = render_h };
        return out[0..1];
    }
    const count = @min(cameras.len, max_views);
    for (cameras[0..count], out[0..count]) |cam, *v| {
        v.* = .{ .camera = cam, .settings = settings, .width = render_w, .height = render_h };
    }
    return out[0..count];
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

const NoCameras = struct {
    pub fn cameras(self: *NoCameras) []const view.Camera {
        _ = self;
        return &.{};
    }
};

const ManyCameras = struct {
    all: [max_views + 3]view.Camera = @splat(.{}),
    pub fn cameras(self: *ManyCameras) []const view.Camera {
        return &self.all;
    }
};

test "a game with no camera still submits one view" {
    var game: NoCameras = .{};
    var views: Views = undefined;
    const submitted = collect(NoCameras, &game, &views, .default, 320, 180);
    try testing.expectEqual(@as(usize, 1), submitted.len);
    try testing.expectEqual(@as(u32, 320), submitted[0].width);
    try testing.expectEqual(@as(u32, 180), submitted[0].height);
}

test "cameras past the cap are dropped" {
    var game: ManyCameras = .{};
    var views: Views = undefined;
    const submitted = collect(ManyCameras, &game, &views, .default, 320, 180);
    try testing.expectEqual(max_views, submitted.len);
}
