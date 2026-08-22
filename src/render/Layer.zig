//! A client-resolution UI layer with an alpha channel, composited over the
//! rendered scene by the GPU.
//!
//! The debug UI is still drawn on the CPU -- it is a few hundred rectangles and
//! 5x7 glyphs, and putting it on the GPU would buy nothing -- but it can no
//! longer be drawn *into* the scene, because the scene lives in device memory.
//! So it is drawn here instead and blended over the upscaled scene in
//! `composite.comp`.
//!
//! # Premultiplied by construction
//!
//! `clear` zeroes the colour buffer, and `Canvas.blend` mixes towards a colour
//! starting from that zero. That is exactly premultiplied alpha: a panel drawn
//! at 0.85 over an untouched pixel leaves `0.85 * colour` with coverage 0.85,
//! which the compositor adds to `scene * 0.15`. No un-premultiply step is
//! needed anywhere, and none should be added.
//!
//! Coverage lives in a parallel byte plane rather than the top byte of the
//! colour, so every existing `Canvas` call site keeps its `0x00RRGGBB` colours.
//!
//! Thread safety: none.
const std = @import("std");
const canvas = @import("../ui/canvas.zig");

const Layer = @This();

gpa: std.mem.Allocator,
/// `width * height` colours, row-major from the top, premultiplied by `alpha`.
pixels: []u32 = &.{},
/// Coverage per pixel, 0 transparent to 255 opaque.
alpha: []u8 = &.{},
width: u32 = 0,
height: u32 = 0,

pub fn init(gpa: std.mem.Allocator) Layer {
    return .{ .gpa = gpa };
}

pub fn deinit(self: *Layer) void {
    self.gpa.free(self.pixels);
    self.gpa.free(self.alpha);
    self.* = undefined;
}

/// Resize to `width` by `height`, reallocating only on an actual change.
///
/// The contents after a resize are undefined; call `clear` before drawing.
///
/// Errors: `error.OutOfMemory`.
pub fn resize(self: *Layer, width: u32, height: u32) !void {
    if (self.width == width and self.height == height) return;
    const n = @as(usize, width) * height;
    self.pixels = try self.gpa.realloc(self.pixels, n);
    self.alpha = try self.gpa.realloc(self.alpha, n);
    self.width = width;
    self.height = height;
}

/// Reset to fully transparent.
pub fn clear(self: *Layer) void {
    @memset(self.pixels, 0);
    @memset(self.alpha, 0);
}

/// A canvas that draws into this layer and records coverage as it goes.
pub fn canvasFor(self: *Layer) canvas.Canvas {
    return canvas.Canvas.initLayered(self.pixels, self.alpha, self.width, self.height);
}

/// Pack into the `R8G8B8A8_UNORM` bytes the compositor's overlay image expects.
///
/// `dst` must be `width * height * 4` bytes.
pub fn writeRgba(self: *const Layer, dst: []u8) void {
    std.debug.assert(dst.len >= self.pixels.len * 4);
    for (self.pixels, self.alpha, 0..) |p, a, i| {
        dst[i * 4 + 0] = @truncate(p >> 16);
        dst[i * 4 + 1] = @truncate(p >> 8);
        dst[i * 4 + 2] = @truncate(p);
        dst[i * 4 + 3] = a;
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "an untouched layer is fully transparent" {
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(4, 4);
    layer.clear();

    var buf: [4 * 4 * 4]u8 = undefined;
    layer.writeRgba(&buf);
    for (buf) |b| try testing.expectEqual(@as(u8, 0), b);
}

test "an opaque fill is fully covered and keeps its colour" {
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(4, 4);
    layer.clear();

    var c = layer.canvasFor();
    c.fill(.init(1, 1, 2, 2), 0x204080);

    var buf: [4 * 4 * 4]u8 = undefined;
    layer.writeRgba(&buf);
    const i = (1 * 4 + 1) * 4;
    try testing.expectEqualSlices(u8, &.{ 0x20, 0x40, 0x80, 0xff }, buf[i..][0..4]);
    // A pixel outside the fill stays clear.
    try testing.expectEqual(@as(u8, 0), buf[3]);
}

test "a blend leaves premultiplied colour and matching coverage" {
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(2, 2);
    layer.clear();

    var c = layer.canvasFor();
    c.blend(c.bounds(), 0xffffff, 0.5);

    // Premultiplied: half coverage of white leaves half-white, not white.
    const p = layer.pixels[0];
    try testing.expect((p >> 16 & 0xff) >= 126 and (p >> 16 & 0xff) <= 129);
    try testing.expect(layer.alpha[0] >= 126 and layer.alpha[0] <= 129);

    // Blending again accumulates coverage towards opaque without exceeding it.
    c.blend(c.bounds(), 0xffffff, 0.5);
    try testing.expect(layer.alpha[0] > 180 and layer.alpha[0] <= 255);
}

test "resize is a no-op at the same size" {
    var layer = Layer.init(testing.allocator);
    defer layer.deinit();
    try layer.resize(8, 8);
    const before = layer.pixels.ptr;
    try layer.resize(8, 8);
    try testing.expectEqual(before, layer.pixels.ptr);
}
