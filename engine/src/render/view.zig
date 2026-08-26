//! Cameras, render settings, and the view that pairs them.
//!
//! All plain data handed to a renderer once per frame; none of it owns anything
//! and none of it touches Vulkan. They live apart from the renderer so the
//! demo, the benchmark harness and the debug overlay can talk about a view
//! without pulling in a device.
//!
//! A `Camera` carries no scene-specific defaults: where a camera starts is the
//! game's opinion, not the engine's. A default-constructed one sits at the
//! origin looking along -Z.
//!
//! Units: metres and radians. Right-handed, +Y up.
const std = @import("std");
const math = @import("../core/math.zig");

const Vec3 = math.Vec3;

/// A pinhole camera.
pub const Camera = struct {
    /// Eye position in world metres.
    pos: Vec3 = Vec3.zero,
    /// Rotation about +Y in radians. Zero looks along -Z.
    yaw: f32 = 0,
    /// Rotation above the horizon in radians, clamped by `look`.
    pitch: f32 = 0,
    /// Vertical field of view in radians.
    fov: f32 = 1.1,

    pub const Basis = struct { forward: Vec3, right: Vec3, up: Vec3 };

    /// Orthonormal camera basis derived from `yaw` and `pitch`.
    pub fn basis(c: Camera) Basis {
        const cp = @cos(c.pitch);
        const forward = Vec3.init(
            @sin(c.yaw) * cp,
            @sin(c.pitch),
            -@cos(c.yaw) * cp,
        ).normalize();
        const right = forward.cross(Vec3.init(0, 1, 0)).normalize();
        return .{ .forward = forward, .right = right, .up = right.cross(forward) };
    }

    /// Translate the camera, in metres.
    ///
    /// Forward and right are taken in the horizontal plane, so looking up or
    /// down does not change where forward motion goes. Up is world up.
    pub fn move(c: *Camera, forward_amount: f32, right_amount: f32, up_amount: f32) void {
        const b = c.basis();
        const flat = Vec3.init(b.forward.x, 0, b.forward.z).normalize();
        c.pos = c.pos
            .add(flat.scale(forward_amount))
            .add(b.right.scale(right_amount))
            .add(Vec3.init(0, up_amount, 0));
    }

    /// Rotate the camera by the given deltas in radians.
    ///
    /// Pitch is clamped just short of vertical, so the basis cannot degenerate.
    pub fn look(c: *Camera, dyaw: f32, dpitch: f32) void {
        c.yaw += dyaw;
        const limit = std.math.pi * 0.49;
        c.pitch = std.math.clamp(c.pitch + dpitch, -limit, limit);
    }
};

/// One camera, the settings it is rendered with, and the resolution it is
/// rendered at.
///
/// This is the unit a renderer's `draw` is given: a game owning several cameras
/// submits several views. Width and height are the raymarching resolution and
/// are independent of the window; see `docs/rendering.md`.
pub const View = struct {
    camera: Camera,
    settings: Settings = .default,
    /// Render target size in pixels. Both must be non-zero.
    width: u32,
    height: u32,

    /// Aspect ratio of the render target, width over height.
    pub fn aspect(v: View) f32 {
        return @as(f32, @floatFromInt(v.width)) / @as(f32, @floatFromInt(v.height));
    }
};

/// Render features, switchable at runtime.
///
/// Each one is separately measurable: disabling it and comparing frame times
/// gives its cost directly.
pub const Settings = struct {
    /// Cast one shadow ray towards the sun per lit hit. Roughly doubles ray
    /// count on surfaces facing the light, and the ground plane pays it too.
    shadows: bool = true,
    /// Draw the infinite checkered plane at y = 0. Analytic, so it costs almost
    /// nothing beyond the shadow ray each of its pixels then casts.
    ground_plane: bool = true,
    /// Darken voxel faces by the occupancy of the eight voxels around them.
    /// Eight occupancy lookups per shaded pixel, no rays.
    ambient_occlusion: bool = true,
    /// Trace one reflection ray from surfaces smooth enough for it to show:
    /// steel, glass and ice. Rougher materials cost nothing either way.
    reflections: bool = true,
    /// Distance a shadow ray travels before it is treated as unoccluded, in
    /// metres.
    shadow_distance: f32 = 40.0,
    /// Far clip for primary rays, in metres.
    max_distance: f32 = 200.0,

    pub const default: Settings = .{};

    /// Feature bits as the shader reads them from the push constants.
    pub fn flags(s: Settings) u32 {
        var f: u32 = 0;
        if (s.shadows) f |= 1;
        if (s.ground_plane) f |= 2;
        if (s.ambient_occlusion) f |= 4;
        if (s.reflections) f |= 8;
        return f;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "camera basis is orthonormal" {
    var cam: Camera = .{};
    cam.look(0.7, -0.3);
    const b = cam.basis();
    try testing.expectApproxEqAbs(@as(f32, 1), b.forward.len(), 1e-5);
    try testing.expectApproxEqAbs(@as(f32, 1), b.right.len(), 1e-5);
    try testing.expectApproxEqAbs(@as(f32, 1), b.up.len(), 1e-5);
    try testing.expectApproxEqAbs(@as(f32, 0), b.forward.dot(b.right), 1e-5);
    try testing.expectApproxEqAbs(@as(f32, 0), b.forward.dot(b.up), 1e-5);
}

test "pitch cannot reach vertical" {
    var cam: Camera = .{};
    cam.look(0, 100);
    try testing.expect(cam.pitch < std.math.pi * 0.5);
    cam.look(0, -100);
    try testing.expect(cam.pitch > -std.math.pi * 0.5);
}

test "forward motion ignores pitch" {
    var cam: Camera = .{ .pos = .zero, .yaw = 0, .pitch = -1.0 };
    cam.move(1, 0, 0);
    try testing.expectApproxEqAbs(@as(f32, 0), cam.pos.y, 1e-6);
    try testing.expectApproxEqAbs(@as(f32, -1), cam.pos.z, 1e-6);
}

test "a default camera carries no scene of its own" {
    const cam: Camera = .{};
    try testing.expect(cam.pos.eqlApprox(Vec3.zero, 0));
    try testing.expectEqual(@as(f32, 0), cam.yaw);
    try testing.expectEqual(@as(f32, 0), cam.pitch);
}

test "a view reports the aspect of its render target" {
    const v: View = .{ .camera = .{}, .width = 480, .height = 270 };
    try testing.expectApproxEqAbs(@as(f32, 16.0 / 9.0), v.aspect(), 1e-6);
}

test "settings flags match the shader's bit assignment" {
    try testing.expectEqual(@as(u32, 15), (Settings{}).flags());
    try testing.expectEqual(@as(u32, 14), (Settings{ .shadows = false }).flags());
    try testing.expectEqual(@as(u32, 13), (Settings{ .ground_plane = false }).flags());
    try testing.expectEqual(@as(u32, 11), (Settings{ .ambient_occlusion = false }).flags());
    try testing.expectEqual(@as(u32, 7), (Settings{ .reflections = false }).flags());
    try testing.expectEqual(@as(u32, 0), (Settings{
        .shadows = false,
        .ground_plane = false,
        .ambient_occlusion = false,
        .reflections = false,
    }).flags());
}
