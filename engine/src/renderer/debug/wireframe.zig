//! World-space line segments projected onto the debug layer.
//!
//! Nothing is stored: a caller redraws every frame what it wants to see.
//!
//! Segments are not depth tested, so a line behind a wall is drawn over it.
//!
//! The projection uses `target`'s own dimensions, so pass the canvas the scene
//! is composited into and the geometry lines up at any render scale. Segments
//! crossing behind the eye are clipped to the near plane; ones entirely behind
//! it are skipped.
//!
//! Allocation: none.
//!
//! Thread safety: none.
const std = @import("std");
const core = @import("core");
const canvas = @import("canvas.zig");
const view = @import("../camera.zig");

const Vec3 = core.math.Vec3;

/// Camera-space depth a point must reach to be projected, in metres.
const near: f32 = 0.02;

/// One world-space segment.
///
/// Draws nothing when the segment lies entirely behind the eye or the target
/// has no pixels.
pub fn line(target: *canvas.Canvas, cam: view.Camera, a: Vec3, b: Vec3, color: canvas.Color) void {
    if (target.width <= 0 or target.height <= 0) return;
    const p = Projection.of(target, cam);
    p.segment(target, a, b, color);
}

/// The twelve edges of an axis-aligned box.
///
///   min, max: opposite corners in world metres; `max` must be >= `min` per
///             axis or nothing is drawn
pub fn aabb(target: *canvas.Canvas, cam: view.Camera, min: Vec3, max: Vec3, color: canvas.Color) void {
    if (target.width <= 0 or target.height <= 0) return;
    if (max.x < min.x or max.y < min.y or max.z < min.z) return;

    const c = corners(min, max);
    const p = Projection.of(target, cam);
    for (edges) |e| p.segment(target, c[e[0]], c[e[1]], color);
}

/// Three axis-aligned segments meeting at `center`, each `radius` metres long
/// in both directions.
///
///   center: marker centre in world metres
///   radius: half-length of each arm in metres; <= 0 draws nothing
pub fn cross(target: *canvas.Canvas, cam: view.Camera, center: Vec3, radius: f32, color: canvas.Color) void {
    if (target.width <= 0 or target.height <= 0) return;
    if (radius <= 0) return;

    const p = Projection.of(target, cam);
    for (axes) |axis| {
        const arm = axis.scale(radius);
        p.segment(target, center.sub(arm), center.add(arm), color);
    }
}

/// The three world axes, as the arms of a `cross`.
const axes = [3]Vec3{
    Vec3.init(1, 0, 0),
    Vec3.init(0, 1, 0),
    Vec3.init(0, 0, 1),
};

/// Corner index pairs of a box's twelve edges, into `corners`.
const edges = [12][2]u3{
    .{ 0, 1 }, .{ 1, 3 }, .{ 3, 2 }, .{ 2, 0 },
    .{ 4, 5 }, .{ 5, 7 }, .{ 7, 6 }, .{ 6, 4 },
    .{ 0, 4 }, .{ 1, 5 }, .{ 2, 6 }, .{ 3, 7 },
};

/// The eight corners of a box, indexed by bit: x in bit 0, y in bit 1, z in
/// bit 2, set meaning `max`.
fn corners(min: Vec3, max: Vec3) [8]Vec3 {
    var out: [8]Vec3 = undefined;
    for (&out, 0..) |*corner, i| {
        corner.* = Vec3.init(
            if (i & 1 != 0) max.x else min.x,
            if (i & 2 != 0) max.y else min.y,
            if (i & 4 != 0) max.z else min.z,
        );
    }
    return out;
}

/// The camera basis and half-extents a group of segments share.
const Projection = struct {
    basis: view.Camera.Basis,
    eye: Vec3,
    half_w: f32,
    half_h: f32,

    fn of(target: *const canvas.Canvas, cam: view.Camera) Projection {
        const half_h = @tan(cam.fov * 0.5);
        const aspect = @as(f32, @floatFromInt(target.width)) /
            @as(f32, @floatFromInt(target.height));
        return .{
            .basis = cam.basis(),
            .eye = cam.pos,
            .half_w = half_h * aspect,
            .half_h = half_h,
        };
    }

    fn segment(p: Projection, target: *canvas.Canvas, a: Vec3, b: Vec3, color: canvas.Color) void {
        var va = p.viewSpace(a);
        var vb = p.viewSpace(b);
        if (!clipNear(&va, &vb)) return;
        const pa = p.project(va, target.width, target.height);
        const pb = p.project(vb, target.width, target.height);
        target.line(pa.x, pa.y, pb.x, pb.y, color);
    }

    fn viewSpace(p: Projection, point: Vec3) ViewPoint {
        const rel = point.sub(p.eye);
        return .{
            .x = rel.dot(p.basis.right),
            .y = rel.dot(p.basis.up),
            .z = rel.dot(p.basis.forward),
        };
    }

    fn project(p: Projection, point: ViewPoint, width: i32, height: i32) struct { x: i32, y: i32 } {
        const ndc_x = point.x / (point.z * p.half_w);
        const ndc_y = point.y / (point.z * p.half_h);
        const w: f32 = @floatFromInt(width);
        const h: f32 = @floatFromInt(height);
        return .{
            .x = clampToPixel((ndc_x * 0.5 + 0.5) * w, width),
            .y = clampToPixel((0.5 - ndc_y * 0.5) * h, height),
        };
    }
};

/// A point in camera space: x right, y up, z forward.
const ViewPoint = struct { x: f32, y: f32, z: f32 };

/// Clip a segment to the near plane in place. False when both ends are behind
/// it, which means there is nothing to draw.
fn clipNear(a: *ViewPoint, b: *ViewPoint) bool {
    if (a.z >= near and b.z >= near) return true;
    if (a.z < near and b.z < near) return false;
    if (a.z < near) a.* = atNear(a.*, b.*) else b.* = atNear(b.*, a.*);
    return true;
}

fn atNear(behind: ViewPoint, ahead: ViewPoint) ViewPoint {
    const t = (near - behind.z) / (ahead.z - behind.z);
    return .{
        .x = behind.x + (ahead.x - behind.x) * t,
        .y = behind.y + (ahead.y - behind.y) * t,
        .z = near,
    };
}

/// A projected coordinate as a pixel, clamped to eight times `extent` so a
/// segment nearly parallel to the view direction cannot overflow `i32`.
fn clampToPixel(value: f32, extent: i32) i32 {
    const limit: f32 = @floatFromInt(extent * 8);
    return @intFromFloat(std.math.clamp(value, -limit, limit));
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A canvas backed by `pixels`, with a coverage plane, for the tests below.
fn testCanvas(pixels: []canvas.Color, alpha: []u8, w: u32, h: u32) canvas.Canvas {
    @memset(pixels, 0);
    @memset(alpha, 0);
    return canvas.Canvas.initLayered(pixels, alpha, w, h);
}

fn litPixels(pixels: []const canvas.Color) usize {
    var n: usize = 0;
    for (pixels) |p| {
        if (p != 0) n += 1;
    }
    return n;
}

test "a box in front of the camera draws and one behind it does not" {
    var pixels: [64 * 64]canvas.Color = undefined;
    var alpha: [64 * 64]u8 = undefined;
    var target = testCanvas(&pixels, &alpha, 64, 64);
    const cam: view.Camera = .{ .pos = Vec3.zero };

    aabb(&target, cam, Vec3.init(-1, -1, -5), Vec3.init(1, 1, -3), 0xffffff);
    try testing.expect(litPixels(&pixels) > 0);

    @memset(&pixels, 0);
    aabb(&target, cam, Vec3.init(-1, -1, 3), Vec3.init(1, 1, 5), 0xffffff);
    try testing.expectEqual(@as(usize, 0), litPixels(&pixels));
}

test "a box straddling the eye is clipped rather than skipped" {
    var pixels: [64 * 64]canvas.Color = undefined;
    var alpha: [64 * 64]u8 = undefined;
    var target = testCanvas(&pixels, &alpha, 64, 64);
    const cam: view.Camera = .{ .pos = Vec3.zero };

    aabb(&target, cam, Vec3.init(-1, -1, -2), Vec3.init(1, 1, 2), 0xffffff);
    try testing.expect(litPixels(&pixels) > 0);
}

test "an inverted box draws nothing" {
    var pixels: [32 * 32]canvas.Color = undefined;
    var alpha: [32 * 32]u8 = undefined;
    var target = testCanvas(&pixels, &alpha, 32, 32);
    const cam: view.Camera = .{ .pos = Vec3.zero };

    aabb(&target, cam, Vec3.init(1, 1, -3), Vec3.init(-1, -1, -5), 0xffffff);
    try testing.expectEqual(@as(usize, 0), litPixels(&pixels));
}

test "a box centred ahead projects symmetrically about the centre" {
    var pixels: [64 * 64]canvas.Color = undefined;
    var alpha: [64 * 64]u8 = undefined;
    var target = testCanvas(&pixels, &alpha, 64, 64);
    const cam: view.Camera = .{ .pos = Vec3.zero };

    aabb(&target, cam, Vec3.init(-1, -1, -6), Vec3.init(1, 1, -4), 0xffffff);

    var min_x: i32 = 64;
    var max_x: i32 = -1;
    for (0..64) |y| {
        for (0..64) |x| {
            if (pixels[y * 64 + x] == 0) continue;
            min_x = @min(min_x, @as(i32, @intCast(x)));
            max_x = @max(max_x, @as(i32, @intCast(x)));
        }
    }
    try testing.expect(min_x < 32 and max_x > 32);
    try testing.expectApproxEqAbs(@as(f32, 32), @as(f32, @floatFromInt(min_x + max_x)) * 0.5, 2);
}

test "a segment behind the eye is skipped and one ahead is drawn" {
    var pixels: [32 * 32]canvas.Color = undefined;
    var alpha: [32 * 32]u8 = undefined;
    var target = testCanvas(&pixels, &alpha, 32, 32);
    const cam: view.Camera = .{ .pos = Vec3.zero };

    line(&target, cam, Vec3.init(-1, 0, 4), Vec3.init(1, 0, 6), 0xffffff);
    try testing.expectEqual(@as(usize, 0), litPixels(&pixels));

    line(&target, cam, Vec3.init(-1, 0, -4), Vec3.init(1, 0, -4), 0xffffff);
    try testing.expect(litPixels(&pixels) > 0);
}
