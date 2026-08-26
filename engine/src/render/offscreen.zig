//! Rendering with no swapchain, and comparing the result against a reference
//! image.
//!
//! Single responsibility: the path from a device image to CPU pixels, and the
//! image format and comparison a golden-image test needs. It records and
//! submits one copy of its own; it does not drive a frame.
//!
//! Depends downwards only, on `Device`, `vk` and the standard library.
//!
//! # The scene, not the window
//!
//! What comes back is the raymarched scene image at render resolution, before
//! compositing: no debug UI, no upscale, no swapchain. A headless renderer has
//! no present image to read.
//!
//! # Pixel format
//!
//! `0x00RRGGBB` per pixel, row-major from the top -- what `Canvas` draws in, so
//! a captured frame can be annotated on the CPU.
//!
//! # Comparing
//!
//! Two runs of the same build on the same device are identical. Two devices are
//! not: the shading is floating point, and rounding differs between vendors. So
//! `compare` reports a mean and an outlier count rather than an equality, and a
//! caller picks a tolerance; see `docs/rendering.md`.
//!
//! Allocation: `Image` owns its pixels. `readImage` allocates one host-visible
//! staging buffer per call and frees it.
//!
//! Thread safety: none.
const std = @import("std");
const vk = @import("vk.zig");
const Device = @import("Device.zig");

pub const Error = vk.Error;

/// A captured frame: `width * height` `0x00RRGGBB` pixels, row-major from the
/// top.
pub const Image = struct {
    gpa: std.mem.Allocator,
    pixels: []u32,
    width: u32,
    height: u32,

    pub fn deinit(self: *Image) void {
        self.gpa.free(self.pixels);
        self.* = undefined;
    }
};

/// Per-channel difference between two images of the same size.
pub const Difference = struct {
    /// Mean absolute per-channel difference, 0 to 255.
    mean: f32,
    /// Largest per-channel difference at any pixel, 0 to 255.
    max: u32,
    /// Pixels where some channel differs by more than `outlier_threshold`.
    outliers: usize,
    /// Pixels compared.
    total: usize,

    /// Share of pixels that are outliers, 0 to 1.
    pub fn outlierFraction(self: Difference) f32 {
        if (self.total == 0) return 0;
        return @as(f32, @floatFromInt(self.outliers)) / @as(f32, @floatFromInt(self.total));
    }
};

/// Per-channel difference at which a pixel counts as an outlier rather than as
/// rounding, 0 to 255.
pub const outlier_threshold: u32 = 24;

/// Copy `img` back to CPU memory as `0x00RRGGBB` pixels.
///
///   cmd:   a command buffer this may reset and record into
///   fence: the fence `cmd`'s previous submission signalled
///   dst:   at least `img.width * img.height` pixels
///
/// Blocks until the copy completes, so this is for tests and offline capture,
/// not the frame loop. Leaves `img` in `transfer_src_optimal`.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn readImage(
    dev: *Device,
    cmd: *vk.CommandBuffer,
    fence: vk.Fence,
    img: *Device.Img,
    dst: []u32,
) Error!void {
    const w = img.width;
    const h = img.height;
    std.debug.assert(dst.len >= @as(usize, w) * h);

    var host: Device.Buffer = .{};
    try dev.ensureBuffer(
        &host,
        @as(usize, w) * h * 4,
        vk.BufferUsageFlags.transfer_dst,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    defer dev.destroyBuffer(&host);

    const d = dev.dfns;
    const device = dev.device;
    const fences = [_]vk.Fence{fence};
    try vk.check("vkWaitForFences", d.waitForFences(device, 1, &fences, 1, std.math.maxInt(u64)));
    try vk.check("vkResetFences", d.resetFences(device, 1, &fences));

    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));
    dev.transition(
        cmd,
        img,
        .transfer_src_optimal,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.transfer,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.transfer_read,
    );
    const region = [_]vk.BufferImageCopy{.{
        .image_subresource = .{ .aspect_mask = vk.ImageAspectFlags.color },
        .image_extent = .{ .width = w, .height = h, .depth = 1 },
    }};
    d.cmdCopyImageToBuffer(cmd, img.handle, .transfer_src_optimal, host.handle, 1, &region);
    try vk.check("vkEndCommandBuffer", d.endCommandBuffer(cmd));

    const cmds = [_]*vk.CommandBuffer{cmd};
    const info = [_]vk.SubmitInfo{.{ .command_buffer_count = 1, .p_command_buffers = &cmds }};
    try vk.check("vkQueueSubmit", d.queueSubmit(dev.queue, 1, &info, fence));
    try vk.check("vkWaitForFences", d.waitForFences(device, 1, &fences, 1, std.math.maxInt(u64)));

    unpack(host.bytes(), dst[0 .. @as(usize, w) * h]);
}

/// Turn `R8G8B8A8` bytes into `0x00RRGGBB` pixels, dropping alpha.
pub fn unpack(src: []const u8, dst: []u32) void {
    std.debug.assert(src.len >= dst.len * 4);
    for (dst, 0..) |*pixel, i| {
        pixel.* = (@as(u32, src[i * 4 + 0]) << 16) |
            (@as(u32, src[i * 4 + 1]) << 8) |
            @as(u32, src[i * 4 + 2]);
    }
}

// -- the reference image format ----------------------------------------------

/// Write `img` as a binary PPM (`P6`), which every image viewer and diff tool
/// already reads.
///
/// Errors: whatever `writer` returns.
pub fn writePpm(img: Image, writer: *std.Io.Writer) !void {
    try writer.print("P6\n{d} {d}\n255\n", .{ img.width, img.height });
    for (img.pixels) |p| {
        try writer.writeAll(&.{
            @truncate(p >> 16),
            @truncate(p >> 8),
            @truncate(p),
        });
    }
}

/// Parse a binary PPM (`P6`) with a maximum value of 255.
///
/// Accepts only the subset `writePpm` emits: three whitespace-separated header
/// fields after the magic, then raw bytes.
///
/// Errors: `error.BadPpm` for anything else, `error.OutOfMemory`.
pub fn parsePpm(gpa: std.mem.Allocator, bytes: []const u8) !Image {
    if (!std.mem.startsWith(u8, bytes, "P6")) return error.BadPpm;

    var cursor: usize = 2;
    const width = try nextField(bytes, &cursor);
    const height = try nextField(bytes, &cursor);
    const max = try nextField(bytes, &cursor);
    if (max != 255) return error.BadPpm;

    const count = @as(usize, width) * height;
    if (bytes.len - cursor < count * 3) return error.BadPpm;

    const pixels = try gpa.alloc(u32, count);
    errdefer gpa.free(pixels);
    for (pixels, 0..) |*p, i| {
        const rgb = bytes[cursor + i * 3 ..][0..3];
        p.* = (@as(u32, rgb[0]) << 16) | (@as(u32, rgb[1]) << 8) | rgb[2];
    }
    return .{ .gpa = gpa, .pixels = pixels, .width = width, .height = height };
}

/// Compare two images of the same size.
///
/// Asserts the sizes match; a size change is a test authoring error, not a
/// rendering difference.
pub fn compare(a: Image, b: Image) Difference {
    std.debug.assert(a.width == b.width and a.height == b.height);

    var sum: u64 = 0;
    var max: u32 = 0;
    var outliers: usize = 0;
    for (a.pixels, b.pixels) |x, y| {
        var worst: u32 = 0;
        inline for ([_]u5{ 16, 8, 0 }) |shift| {
            const dx = (x >> shift) & 0xff;
            const dy = (y >> shift) & 0xff;
            const diff = if (dx > dy) dx - dy else dy - dx;
            sum += diff;
            worst = @max(worst, diff);
        }
        max = @max(max, worst);
        if (worst > outlier_threshold) outliers += 1;
    }
    const channels = a.pixels.len * 3;
    return .{
        .mean = if (channels == 0) 0 else @as(f32, @floatFromInt(sum)) / @as(f32, @floatFromInt(channels)),
        .max = max,
        .outliers = outliers,
        .total = a.pixels.len,
    };
}

fn nextField(bytes: []const u8, cursor: *usize) !u32 {
    while (cursor.* < bytes.len and std.ascii.isWhitespace(bytes[cursor.*])) cursor.* += 1;
    const start = cursor.*;
    while (cursor.* < bytes.len and std.ascii.isDigit(bytes[cursor.*])) cursor.* += 1;
    if (cursor.* == start) return error.BadPpm;
    const value = std.fmt.parseInt(u32, bytes[start..cursor.*], 10) catch return error.BadPpm;
    if (cursor.* < bytes.len) cursor.* += 1;
    return value;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a written image parses back to the pixels it held" {
    var pixels = [_]u32{ 0xff0000, 0x00ff00, 0x0000ff, 0x123456 };
    const img: Image = .{ .gpa = testing.allocator, .pixels = &pixels, .width = 2, .height = 2 };

    var buf: [256]u8 = undefined;
    var writer = std.Io.Writer.fixed(&buf);
    try writePpm(img, &writer);

    var back = try parsePpm(testing.allocator, writer.buffered());
    defer back.deinit();
    try testing.expectEqual(@as(u32, 2), back.width);
    try testing.expectEqual(@as(u32, 2), back.height);
    try testing.expectEqualSlices(u32, &pixels, back.pixels);
}

test "an image is identical to itself" {
    var pixels = [_]u32{ 0x102030, 0x405060 };
    const img: Image = .{ .gpa = testing.allocator, .pixels = &pixels, .width = 2, .height = 1 };
    const diff = compare(img, img);
    try testing.expectEqual(@as(f32, 0), diff.mean);
    try testing.expectEqual(@as(u32, 0), diff.max);
    try testing.expectEqual(@as(usize, 0), diff.outliers);
}

test "rounding shows as a mean, a large change shows as an outlier" {
    var a = [_]u32{ 0x808080, 0x808080 };
    var rounded = [_]u32{ 0x818080, 0x808180 };
    var changed = [_]u32{ 0x808080, 0x80ff80 };
    const base: Image = .{ .gpa = testing.allocator, .pixels = &a, .width = 2, .height = 1 };

    const small = compare(base, .{ .gpa = testing.allocator, .pixels = &rounded, .width = 2, .height = 1 });
    try testing.expectEqual(@as(u32, 1), small.max);
    try testing.expectEqual(@as(usize, 0), small.outliers);

    const big = compare(base, .{ .gpa = testing.allocator, .pixels = &changed, .width = 2, .height = 1 });
    try testing.expectEqual(@as(u32, 0x7f), big.max);
    try testing.expectEqual(@as(usize, 1), big.outliers);
    try testing.expectApproxEqAbs(@as(f32, 0.5), big.outlierFraction(), 1e-6);
}

test "a truncated or wrongly typed file is rejected rather than half read" {
    try testing.expectError(error.BadPpm, parsePpm(testing.allocator, "P3\n2 2\n255\n"));
    try testing.expectError(error.BadPpm, parsePpm(testing.allocator, "P6\n2 2\n255\nabc"));
    try testing.expectError(error.BadPpm, parsePpm(testing.allocator, "P6\n2 2\n65535\n"));
}

test "unpacking drops alpha and keeps channel order" {
    const src = [_]u8{ 0x12, 0x34, 0x56, 0xff, 0x00, 0x80, 0xff, 0x00 };
    var dst: [2]u32 = undefined;
    unpack(&src, &dst);
    try testing.expectEqual(@as(u32, 0x123456), dst[0]);
    try testing.expectEqual(@as(u32, 0x0080ff), dst[1]);
}

test "the readback path compiles without a driver to call it" {
    _ = &readImage;
}
