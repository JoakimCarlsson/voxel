//! Immediate-mode debug geometry: lines, boxes, spheres and arrows in world
//! space.
//!
//! Single responsibility: collecting world-space line segments during a frame
//! and projecting them onto a 2D canvas. It holds no device resource and knows
//! nothing about Vulkan, so it sits above the renderer seam beside `Scene`, not
//! below it.
//!
//! # Immediate mode
//!
//! Nothing persists. `clear` empties the store at the top of every frame and
//! whatever was submitted since is drawn once; a primitive that should stay
//! visible is submitted again next frame.
//!
//! # Where it draws
//!
//! Onto the debug UI `Layer`, at client resolution, which the compositor blends
//! over the rendered scene. That means **debug geometry is not depth tested**:
//! a line behind a wall is drawn over it. Depth testing would need the scene's
//! depth, which only the device has.
//!
//! # Budget
//!
//! `config.budget.debug_lines` segments, allocated once by `init`. A submission
//! past that is dropped and counted in `debug_lines_dropped`; a full budget is
//! not an error. Every shape is expanded into segments as it is submitted, so a
//! sphere costs `sphere_segments * 3` of the budget.
//!
//! # Compiled out
//!
//! `-Ddebug_draw=false` makes `enabled` false, which sets the capacity to zero.
//! `init` then allocates nothing and every submission returns on a comptime
//! constant, so the calls and their arguments vanish from the binary rather
//! than sitting behind a runtime branch.
//!
//! Allocation: one slice of segments in `init`, freed by `deinit`. Nothing
//! after that allocates.
//!
//! Thread safety: none.
const std = @import("std");
const build_options = @import("build_options");
const config = @import("../core/config.zig");
const math = @import("../core/math.zig");
const profile = @import("../core/profile.zig");
const canvas = @import("../ui/canvas.zig");
const view = @import("view.zig");

const Vec3 = math.Vec3;

const DebugDraw = @This();

/// Whether debug geometry is compiled in at all. `-Ddebug_draw`.
pub const enabled: bool = build_options.debug_draw;

/// Segments the store can hold. Zero when debug drawing is compiled out.
pub const capacity: usize = if (enabled) config.budget.debug_lines else 0;

/// Segments per great circle of a `sphere`.
pub const sphere_segments: u32 = 24;

/// Length of an `arrow` head as a fraction of the shaft, dimensionless.
pub const arrow_head_fraction: f32 = 0.15;

/// A world-space line segment in `0x00RRGGBB`.
pub const Segment = struct {
    a: Vec3,
    b: Vec3,
    color: canvas.Color,
};

/// Distance in front of the eye a segment is clipped to, in metres. A vertex
/// nearer than this projects to nonsense.
const near: f32 = 0.02;

gpa: std.mem.Allocator,
/// Preallocated segment store, `capacity` long.
segments: []Segment = &.{},
/// Segments submitted since the last `clear`.
count: usize = 0,
/// Segments dropped by a full budget since the last `clear`.
dropped: usize = 0,

/// Allocate the segment store.
///
/// Allocates nothing when debug drawing is compiled out.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !DebugDraw {
    return .{ .gpa = gpa, .segments = try gpa.alloc(Segment, capacity) };
}

pub fn deinit(self: *DebugDraw) void {
    self.gpa.free(self.segments);
    self.* = undefined;
}

/// Drop everything submitted since the last call and report the frame's drops.
///
/// Counts `debug_lines_dropped`, so a budget that was hit shows up in the
/// profile rather than as silently missing geometry.
pub fn clear(self: *DebugDraw) void {
    if (!enabled) return;
    if (self.dropped > 0) profile.count(.debug_lines_dropped, self.dropped);
    self.count = 0;
    self.dropped = 0;
}

/// One segment from `a` to `b`, in world metres.
pub fn line(self: *DebugDraw, a: Vec3, b: Vec3, color: canvas.Color) void {
    if (!enabled) return;
    if (self.count == self.segments.len) {
        self.dropped += 1;
        return;
    }
    self.segments[self.count] = .{ .a = a, .b = b, .color = color };
    self.count += 1;
}

/// The twelve edges of an axis-aligned box, in world metres.
///
/// `min` and `max` are opposite corners; a degenerate box draws degenerate
/// edges rather than nothing.
pub fn aabb(self: *DebugDraw, min: Vec3, max: Vec3, color: canvas.Color) void {
    if (!enabled) return;
    const corners = [8]Vec3{
        .init(min.x, min.y, min.z), .init(max.x, min.y, min.z),
        .init(max.x, min.y, max.z), .init(min.x, min.y, max.z),
        .init(min.x, max.y, min.z), .init(max.x, max.y, min.z),
        .init(max.x, max.y, max.z), .init(min.x, max.y, max.z),
    };
    const edges = [12][2]u8{
        .{ 0, 1 }, .{ 1, 2 }, .{ 2, 3 }, .{ 3, 0 },
        .{ 4, 5 }, .{ 5, 6 }, .{ 6, 7 }, .{ 7, 4 },
        .{ 0, 4 }, .{ 1, 5 }, .{ 2, 6 }, .{ 3, 7 },
    };
    for (edges) |e| self.line(corners[e[0]], corners[e[1]], color);
}

/// Three great circles of `sphere_segments` segments each, in world metres.
///
/// A radius of zero draws three degenerate circles at `center`.
pub fn sphere(self: *DebugDraw, center: Vec3, radius: f32, color: canvas.Color) void {
    if (!enabled) return;
    const axes = [3][2]Vec3{
        .{ Vec3.init(1, 0, 0), Vec3.init(0, 1, 0) },
        .{ Vec3.init(0, 1, 0), Vec3.init(0, 0, 1) },
        .{ Vec3.init(0, 0, 1), Vec3.init(1, 0, 0) },
    };
    for (axes) |axis| {
        var prev = center.add(axis[0].scale(radius));
        for (1..sphere_segments + 1) |i| {
            const t = @as(f32, @floatFromInt(i)) / @as(f32, @floatFromInt(sphere_segments)) *
                std.math.tau;
            const next = center
                .add(axis[0].scale(@cos(t) * radius))
                .add(axis[1].scale(@sin(t) * radius));
            self.line(prev, next, color);
            prev = next;
        }
    }
}

/// A shaft from `from` to `to` plus four head segments, in world metres.
///
/// A zero-length arrow draws the shaft only, since it has no direction to build
/// a head from.
pub fn arrow(self: *DebugDraw, from: Vec3, to: Vec3, color: canvas.Color) void {
    if (!enabled) return;
    self.line(from, to, color);

    const along = to.sub(from);
    const length = along.len();
    if (length <= 0) return;

    const dir = along.scale(1.0 / length);
    const head = length * arrow_head_fraction;
    const side = perpendicular(dir).scale(head);
    const other = dir.cross(perpendicular(dir)).scale(head);
    const base = to.sub(dir.scale(head * 2));
    self.line(to, base.add(side), color);
    self.line(to, base.sub(side), color);
    self.line(to, base.add(other), color);
    self.line(to, base.sub(other), color);
}

/// Project everything submitted this frame onto `target` from `v`'s camera.
///
/// `target` must be the size `v` was rendered for as far as aspect goes; the
/// projection uses the canvas dimensions, so the debug geometry lines up with
/// the scene whatever the render scale is. Segments behind the eye are clipped
/// to the near plane, and a segment entirely behind it is skipped.
///
/// Draws nothing when debug drawing is compiled out.
pub fn render(self: *const DebugDraw, target: *canvas.Canvas, v: view.View) void {
    if (!enabled) return;
    if (target.width <= 0 or target.height <= 0) return;

    const basis = v.camera.basis();
    const half_h = @tan(v.camera.fov * 0.5);
    const half_w = half_h * (@as(f32, @floatFromInt(target.width)) /
        @as(f32, @floatFromInt(target.height)));

    for (self.segments[0..self.count]) |seg| {
        var a = viewSpace(seg.a, v.camera.pos, basis);
        var b = viewSpace(seg.b, v.camera.pos, basis);
        if (!clipNear(&a, &b)) continue;
        const pa = project(a, half_w, half_h, target.width, target.height);
        const pb = project(b, half_w, half_h, target.width, target.height);
        target.line(pa.x, pa.y, pb.x, pb.y, seg.color);
    }
}

// -- projection --------------------------------------------------------------

/// A point in camera space: x right, y up, z forward.
const ViewPoint = struct { x: f32, y: f32, z: f32 };

fn viewSpace(p: Vec3, eye: Vec3, basis: view.Camera.Basis) ViewPoint {
    const rel = p.sub(eye);
    return .{
        .x = rel.dot(basis.right),
        .y = rel.dot(basis.up),
        .z = rel.dot(basis.forward),
    };
}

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

fn project(p: ViewPoint, half_w: f32, half_h: f32, width: i32, height: i32) struct { x: i32, y: i32 } {
    const ndc_x = p.x / (p.z * half_w);
    const ndc_y = p.y / (p.z * half_h);
    const w: f32 = @floatFromInt(width);
    const h: f32 = @floatFromInt(height);
    return .{
        .x = clampToPixel((ndc_x * 0.5 + 0.5) * w, width),
        .y = clampToPixel((0.5 - ndc_y * 0.5) * h, height),
    };
}

/// Clamp a projected coordinate well outside the canvas rather than letting it
/// overflow `i32` on a segment nearly parallel to the view direction.
fn clampToPixel(value: f32, extent: i32) i32 {
    const limit: f32 = @floatFromInt(extent * 8);
    return @intFromFloat(std.math.clamp(value, -limit, limit));
}

/// Any unit vector perpendicular to `dir`, which must be unit length.
fn perpendicular(dir: Vec3) Vec3 {
    const axis = if (@abs(dir.y) < 0.9) Vec3.init(0, 1, 0) else Vec3.init(1, 0, 0);
    return dir.cross(axis).normalize();
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a box submits its twelve edges" {
    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.aabb(Vec3.init(0, 0, 0), Vec3.init(1, 1, 1), 0xff0000);
    try testing.expectEqual(@as(usize, if (enabled) 12 else 0), dd.count);
}

test "clearing empties the store" {
    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.line(Vec3.zero, Vec3.init(0, 1, 0), 0xffffff);
    dd.clear();
    try testing.expectEqual(@as(usize, 0), dd.count);
    try testing.expectEqual(@as(usize, 0), dd.dropped);
}

test "a full budget drops primitives instead of growing or failing" {
    if (!enabled) return;
    var dd = try init(testing.allocator);
    defer dd.deinit();
    for (0..capacity + 5) |_| dd.line(Vec3.zero, Vec3.init(1, 0, 0), 0xffffff);
    try testing.expectEqual(capacity, dd.count);
    try testing.expectEqual(@as(usize, 5), dd.dropped);
}

test "an arrow draws a shaft and four head segments" {
    if (!enabled) return;
    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.arrow(Vec3.zero, Vec3.init(0, 0, -2), 0x00ff00);
    try testing.expectEqual(@as(usize, 5), dd.count);
}

test "a zero-length arrow draws only its shaft" {
    if (!enabled) return;
    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.arrow(Vec3.init(1, 1, 1), Vec3.init(1, 1, 1), 0x00ff00);
    try testing.expectEqual(@as(usize, 1), dd.count);
}

test "a sphere submits three great circles" {
    if (!enabled) return;
    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.sphere(Vec3.zero, 1.0, 0x0000ff);
    try testing.expectEqual(@as(usize, sphere_segments * 3), dd.count);
}

test "a point straight ahead projects to the centre of the canvas" {
    const basis = (view.Camera{}).basis();
    const p = viewSpace(Vec3.init(0, 0, -5), Vec3.zero, basis);
    try testing.expectApproxEqAbs(@as(f32, 5), p.z, 1e-5);
    const px = project(p, 1.0, 1.0, 100, 100);
    try testing.expectEqual(@as(i32, 50), px.x);
    try testing.expectEqual(@as(i32, 50), px.y);
}

test "a segment entirely behind the eye is dropped, one crossing it is clipped" {
    var behind_a: ViewPoint = .{ .x = 0, .y = 0, .z = -1 };
    var behind_b: ViewPoint = .{ .x = 0, .y = 0, .z = -2 };
    try testing.expect(!clipNear(&behind_a, &behind_b));

    var a: ViewPoint = .{ .x = 0, .y = 0, .z = -1 };
    var b: ViewPoint = .{ .x = 0, .y = 0, .z = 1 };
    try testing.expect(clipNear(&a, &b));
    try testing.expectApproxEqAbs(near, a.z, 1e-6);
    try testing.expectEqual(@as(f32, 1), b.z);
}

test "drawing a line in front of the camera marks pixels on the layer" {
    if (!enabled) return;
    const Layer = @import("Layer.zig");
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(64, 64);
    layer.clear();

    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.line(Vec3.init(-1, 0, -3), Vec3.init(1, 0, -3), 0xff0000);

    var target = layer.canvasFor();
    dd.render(&target, .{ .camera = .{}, .width = 64, .height = 64 });

    var lit: usize = 0;
    for (layer.alpha) |a| {
        if (a > 0) lit += 1;
    }
    try testing.expect(lit > 0);
}

test "a box straight ahead lands where the projection says it should" {
    if (!enabled) return;
    const Layer = @import("Layer.zig");
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(128, 128);
    layer.clear();

    var dd = try init(testing.allocator);
    defer dd.deinit();
    dd.aabb(Vec3.init(-1, -1, -5), Vec3.init(1, 1, -3), 0xff0000);

    const v: view.View = .{ .camera = .{ .fov = 1.5708 }, .width = 128, .height = 128 };
    var target = layer.canvasFor();
    dd.render(&target, v);

    var min_x: i32 = 128;
    var max_x: i32 = -1;
    var min_y: i32 = 128;
    var max_y: i32 = -1;
    for (layer.alpha, 0..) |a, i| {
        if (a == 0) continue;
        const x: i32 = @intCast(i % 128);
        const y: i32 = @intCast(i / 128);
        min_x = @min(min_x, x);
        max_x = @max(max_x, x);
        min_y = @min(min_y, y);
        max_y = @max(max_y, y);
    }

    const near_face_half = 128.0 / 2.0 * (1.0 / 3.0);
    const far_face_half = 128.0 / 2.0 * (1.0 / 5.0);
    try testing.expectApproxEqAbs(@as(f32, 64 - near_face_half), @as(f32, @floatFromInt(min_x)), 2);
    try testing.expectApproxEqAbs(@as(f32, 64 + near_face_half), @as(f32, @floatFromInt(max_x)), 2);
    try testing.expectApproxEqAbs(@as(f32, 64 - near_face_half), @as(f32, @floatFromInt(min_y)), 2);
    try testing.expect(@as(f32, @floatFromInt(max_x - min_x)) > 2 * far_face_half);
}

test "a projected coordinate stays representable however grazing the segment" {
    const grazing: ViewPoint = .{ .x = 1e9, .y = -1e9, .z = near };
    const px = project(grazing, 1.0, 1.0, 320, 180);
    try testing.expect(px.x <= 320 * 8 and px.x >= -320 * 8);
    try testing.expect(px.y <= 180 * 8 and px.y >= -180 * 8);
}
