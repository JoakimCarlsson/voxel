//! The one committed reference image, the scene it renders, and the tolerance
//! it is compared at.
//!
//! Single responsibility: defining the golden-image regression. It is the only
//! module that both builds a world and opens a device, which is why it sits
//! apart from `offscreen.zig` -- that one knows nothing above the renderer
//! seam, and this one has to know both sides.
//!
//! # The scene
//!
//! Fixed and tiny: a concrete floor, a concrete block and a wooden block, seen
//! from a fixed camera at `size`. No RNG, no simulation, no game package. Two
//! runs of one build on one device produce identical pixels.
//!
//! # The tolerance
//!
//! Shading is floating point and rounds differently between vendors, so the
//! comparison is not equality. A frame passes when its mean per-channel
//! difference is at most `max_mean` and at most `max_outlier_fraction` of its
//! pixels differ by more than `offscreen.outlier_threshold` on any channel.
//! That admits vendor rounding and rejects a changed image: a shading or
//! traversal change moves entire surfaces, not a fraction of a percent of
//! pixels.
//!
//! # Regenerating
//!
//! `make golden` renders the scene and rewrites `testdata/reference.ppm`. Do
//! that only when the rendered image is *meant* to change, and say so in the
//! same commit.
//!
//! # Without a driver
//!
//! `capture` returns whatever `Gpu.open` returned on a machine with no Vulkan.
//! The test below skips itself in that case, so `make engine-test` still passes
//! there; it is a golden-image test, and there is no image without a device.
//!
//! Allocation: `capture` returns an `offscreen.Image` the caller frees.
//!
//! Thread safety: none.
const std = @import("std");
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");
const math = @import("../core/math.zig");
const offscreen = @import("offscreen.zig");
const view = @import("view.zig");
const Gpu = @import("Gpu.zig");
const Scene = @import("Scene.zig");
const World = @import("../World.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

/// The committed reference, as a binary PPM. Regenerate with `make golden`.
pub const reference_ppm = @embedFile("testdata/reference.ppm").*;

/// Render size of the reference, in pixels. Small on purpose: the file is
/// committed, and a regression shows at any resolution.
pub const size: struct { w: u32, h: u32 } = .{ .w = 96, .h = 54 };

/// The fixed view the reference is rendered from.
pub const reference_view: view.View = .{
    .camera = .{
        .pos = Vec3.init(3.0, 2.2, 6.0),
        .yaw = -0.35,
        .pitch = -0.22,
    },
    .settings = .default,
    .width = size.w,
    .height = size.h,
};

/// Largest mean per-channel difference that still counts as the same image,
/// 0 to 255.
pub const max_mean: f32 = 2.0;

/// Largest share of outlier pixels that still counts as the same image, 0 to 1.
pub const max_outlier_fraction: f32 = 0.02;

/// Build the reference scene into an empty world.
///
/// A concrete floor slab, a concrete block on it, and a wooden block beside
/// that. Every body is static and clean, so nothing here depends on the
/// solver.
///
/// Errors: `error.OutOfMemory`.
pub fn buildScene(world: *World) !void {
    try addBlock(world, IVec3.init(-20, -2, -20), IVec3.init(60, -1, 60), material.concrete);
    try addBlock(world, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    try addBlock(world, IVec3.init(14, 0, 2), IVec3.init(21, 13, 9), material.wood);
}

/// Render the reference scene offscreen and read the frame back.
///
/// Opens a headless device of its own, so this neither needs nor touches a
/// window. The caller frees the returned image.
///
/// Errors: whatever `Gpu.open` returns on a machine with no Vulkan driver,
/// `error.VulkanCall`, and `error.OutOfMemory`.
pub fn capture(gpa: std.mem.Allocator) !offscreen.Image {
    var world = try World.init(gpa);
    defer world.deinit();
    try buildScene(&world);

    var packed_scene = try Scene.init(gpa);
    defer packed_scene.deinit();
    _ = try packed_scene.update(&world);

    var gpu = try Gpu.open(gpa, .{ .surface = null, .counters = false });
    defer gpu.close();

    _ = try gpu.draw(&packed_scene, &.{reference_view}, null);

    const pixels = try gpa.alloc(u32, @as(usize, size.w) * size.h);
    errdefer gpa.free(pixels);
    try gpu.readScene(pixels);
    return .{ .gpa = gpa, .pixels = pixels, .width = size.w, .height = size.h };
}

fn addBlock(world: *World, lo: IVec3, hi: IVec3, mat: u8) !void {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 1;
    _ = try edit.fillBox(world.gpa, body, lo, hi, mat);
    try body.refresh(world.gpa);
    body.dirty = false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "an offscreen frame matches the committed reference image" {
    const gpa = testing.allocator;

    var rendered = capture(gpa) catch |err| switch (err) {
        error.OutOfMemory => return err,
        else => return error.SkipZigTest,
    };
    defer rendered.deinit();

    var expected = try offscreen.parsePpm(gpa, &reference_ppm);
    defer expected.deinit();

    try testing.expectEqual(expected.width, rendered.width);
    try testing.expectEqual(expected.height, rendered.height);

    const diff = offscreen.compare(expected, rendered);
    if (diff.mean > max_mean or diff.outlierFraction() > max_outlier_fraction) {
        std.debug.print(
            "golden image differs: mean {d:.3} (max {d:.3}), outliers {d}/{d} (max {d:.3})\n",
            .{ diff.mean, max_mean, diff.outliers, diff.total, max_outlier_fraction },
        );
        return error.GoldenImageChanged;
    }
}

test "the reference file is the size the scene is rendered at" {
    var expected = try offscreen.parsePpm(testing.allocator, &reference_ppm);
    defer expected.deinit();
    try testing.expectEqual(size.w, expected.width);
    try testing.expectEqual(size.h, expected.height);
}

test "the reference scene builds without a device" {
    const gpa = testing.allocator;
    var world = try World.init(gpa);
    defer world.deinit();
    try buildScene(&world);
    try testing.expectEqual(@as(u32, 3), world.bodies.count());
}
