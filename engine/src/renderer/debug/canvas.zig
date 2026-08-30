//! 2D drawing primitives over a pixel buffer.
//!
//! A `Canvas` borrows a pixel slice; it does not own or allocate. Pixels are
//! `0x00RRGGBB`, row-major from the top.
//!
//! Every drawing call is clipped twice: to the canvas bounds and to the current
//! clip rectangle. Drawing wholly or partly outside is legal and simply produces
//! nothing, so callers never need to bounds-check coordinates.
//!
//! Clip rectangles nest by save and restore:
//!
//!     const prev = canvas.pushClip(rect);
//!     defer canvas.popClip(prev);
//!
//! Coordinates are signed pixels, so a rectangle may start off-canvas.
//!
//! Thread safety: none.
const std = @import("std");

/// An axis-aligned rectangle in pixels. Covers `[x, x + w)` by `[y, y + h)`, so
/// the right and bottom edges are exclusive.
pub const Rect = struct {
    x: i32,
    y: i32,
    w: i32,
    h: i32,

    pub fn init(x: i32, y: i32, w: i32, h: i32) Rect {
        return .{ .x = x, .y = y, .w = w, .h = h };
    }

    pub fn right(r: Rect) i32 {
        return r.x + r.w;
    }
    pub fn bottom(r: Rect) i32 {
        return r.y + r.h;
    }
    pub fn isEmpty(r: Rect) bool {
        return r.w <= 0 or r.h <= 0;
    }

    pub fn contains(r: Rect, px: i32, py: i32) bool {
        return px >= r.x and px < r.right() and py >= r.y and py < r.bottom();
    }

    /// The overlapping region of `a` and `b`.
    ///
    /// Disjoint rectangles give one for which `isEmpty` is true; test that
    /// rather than the returned `w` and `h`, which may be negative.
    pub fn intersect(a: Rect, b: Rect) Rect {
        const x0 = @max(a.x, b.x);
        const y0 = @max(a.y, b.y);
        const x1 = @min(a.right(), b.right());
        const y1 = @min(a.bottom(), b.bottom());
        return .{ .x = x0, .y = y0, .w = x1 - x0, .h = y1 - y0 };
    }

    /// The rectangle shrunk by `by` pixels on every side. A negative `by`
    /// grows it; one past half the extent gives an `isEmpty` rectangle.
    pub fn inset(r: Rect, by: i32) Rect {
        return .{ .x = r.x + by, .y = r.y + by, .w = r.w - 2 * by, .h = r.h - 2 * by };
    }
};

/// A colour as `0x00RRGGBB`. The top byte is unused.
pub const Color = u32;

/// Pack 8-bit components into a `Color`.
pub fn rgb(r: u8, g: u8, b: u8) Color {
    return (@as(Color, r) << 16) | (@as(Color, g) << 8) | @as(Color, b);
}

/// Linearly interpolate two colours per channel.
///
/// `t` is clamped to `[0, 1]`; 0 gives `a` and 1 gives `b` exactly. Interpolates
/// in whatever space the values are in, with no gamma correction.
pub fn lerpColor(a: Color, b: Color, t: f32) Color {
    const k = std.math.clamp(t, 0, 1);
    const ar: f32 = @floatFromInt((a >> 16) & 0xff);
    const ag: f32 = @floatFromInt((a >> 8) & 0xff);
    const ab: f32 = @floatFromInt(a & 0xff);
    const br: f32 = @floatFromInt((b >> 16) & 0xff);
    const bg: f32 = @floatFromInt((b >> 8) & 0xff);
    const bb: f32 = @floatFromInt(b & 0xff);
    return rgb(
        @intFromFloat(ar + (br - ar) * k),
        @intFromFloat(ag + (bg - ag) * k),
        @intFromFloat(ab + (bb - ab) * k),
    );
}

pub const Canvas = struct {
    /// Borrowed pixel buffer, `width * height` entries.
    pixels: []Color,
    /// Optional parallel coverage plane, `width * height` bytes. Null means the
    /// canvas is opaque and nothing tracks coverage.
    ///
    /// Present only for a canvas that will be composited over something else --
    /// the debug UI layer over the rendered scene. See `renderer/debug/layer.zig`.
    alpha: ?[]u8 = null,
    width: i32,
    height: i32,
    /// Current clip rectangle. Nothing is drawn outside it. Manage with
    /// `pushClip` and `popClip` rather than assigning directly.
    clip: Rect,

    /// Wrap a pixel buffer. `pixels.len` must be at least `width * height`.
    /// The clip starts as the full canvas.
    pub fn init(pixels: []Color, width: u32, height: u32) Canvas {
        return .{
            .pixels = pixels,
            .width = @intCast(width),
            .height = @intCast(height),
            .clip = .init(0, 0, @intCast(width), @intCast(height)),
        };
    }

    /// Wrap a pixel buffer that also records per-pixel coverage.
    ///
    /// Both slices must hold at least `width * height` entries. Every drawing
    /// call updates coverage alongside colour, so the result composites
    /// correctly over an image this canvas cannot see.
    pub fn initLayered(pixels: []Color, alpha: []u8, width: u32, height: u32) Canvas {
        var c = init(pixels, width, height);
        c.alpha = alpha;
        return c;
    }

    /// Raise coverage at one index. Opaque drawing saturates it; a blend
    /// accumulates `a + old * (1 - a)`, which is the alpha half of the same
    /// "over" operator the colour goes through.
    inline fn cover(self: *Canvas, i: usize, a: f32) void {
        const plane = self.alpha orelse return;
        const old: f32 = @floatFromInt(plane[i]);
        const next = a * 255.0 + old * (1 - a);
        plane[i] = @intFromFloat(@min(next, 255.0));
    }

    /// The whole canvas as a rectangle.
    pub fn bounds(self: Canvas) Rect {
        return .init(0, 0, self.width, self.height);
    }

    /// Intersect the clip with `r` and return the previous clip, to be handed
    /// back to `popClip`. Clips only ever narrow.
    pub fn pushClip(self: *Canvas, r: Rect) Rect {
        const prev = self.clip;
        self.clip = self.clip.intersect(r);
        return prev;
    }

    /// Restore a clip returned by `pushClip`.
    pub fn popClip(self: *Canvas, prev: Rect) void {
        self.clip = prev;
    }

    /// Write one pixel, if it is inside both the clip and the canvas.
    pub inline fn set(self: *Canvas, x: i32, y: i32, color: Color) void {
        if (!self.clip.contains(x, y)) return;
        if (x < 0 or y < 0 or x >= self.width or y >= self.height) return;
        const i: usize = @intCast(y * self.width + x);
        self.pixels[i] = color;
        self.cover(i, 1.0);
    }

    /// Read one pixel. Returns 0 outside the canvas. Ignores the clip.
    pub fn get(self: Canvas, x: i32, y: i32) Color {
        if (x < 0 or y < 0 or x >= self.width or y >= self.height) return 0;
        return self.pixels[@intCast(y * self.width + x)];
    }

    /// Fill a rectangle with an opaque colour. Row-at-a-time.
    pub fn fill(self: *Canvas, r: Rect, color: Color) void {
        const c = r.intersect(self.clip).intersect(self.bounds());
        if (c.isEmpty()) return;
        var y = c.y;
        while (y < c.bottom()) : (y += 1) {
            const row: usize = @intCast(y * self.width);
            const start = row + @as(usize, @intCast(c.x));
            @memset(self.pixels[start..][0..@intCast(c.w)], color);
            if (self.alpha) |plane| @memset(plane[start..][0..@intCast(c.w)], 255);
        }
    }

    /// Blend a colour over a rectangle.
    ///
    /// `alpha` is clamped to `[0, 1]`; 1 is an opaque fill and 0 is a no-op.
    /// Per-pixel, so it is slower than `fill`.
    pub fn blend(self: *Canvas, r: Rect, color: Color, alpha: f32) void {
        const a = std.math.clamp(alpha, 0, 1);
        if (a >= 1.0) return self.fill(r, color);
        if (a <= 0) return;

        const c = r.intersect(self.clip).intersect(self.bounds());
        if (c.isEmpty()) return;

        var y = c.y;
        while (y < c.bottom()) : (y += 1) {
            var x = c.x;
            while (x < c.right()) : (x += 1) {
                const i: usize = @intCast(y * self.width + x);
                self.pixels[i] = lerpColor(self.pixels[i], color, a);
                self.cover(i, a);
            }
        }
    }

    /// Draw a one-pixel border inside the edges of a rectangle.
    pub fn outline(self: *Canvas, r: Rect, color: Color) void {
        if (r.isEmpty()) return;
        self.fill(.init(r.x, r.y, r.w, 1), color);
        self.fill(.init(r.x, r.bottom() - 1, r.w, 1), color);
        self.fill(.init(r.x, r.y, 1, r.h), color);
        self.fill(.init(r.right() - 1, r.y, 1, r.h), color);
    }

    /// Horizontal line of width `w` starting at (x, y).
    pub fn hline(self: *Canvas, x: i32, y: i32, w: i32, color: Color) void {
        self.fill(.init(x, y, w, 1), color);
    }

    /// Vertical line of height `h` starting at (x, y).
    pub fn vline(self: *Canvas, x: i32, y: i32, h: i32, color: Color) void {
        self.fill(.init(x, y, 1, h), color);
    }

    /// One-pixel line between two points, inclusive of both ends.
    ///
    /// Bresenham, so it is aliased. A zero-length line draws a single pixel.
    pub fn line(self: *Canvas, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) void {
        var x = x0;
        var y = y0;
        const dx = @abs(x1 - x0);
        const dy = @abs(y1 - y0);
        const sx: i32 = if (x1 >= x0) 1 else -1;
        const sy: i32 = if (y1 >= y0) 1 else -1;
        var err: i32 = @as(i32, @intCast(dx)) - @as(i32, @intCast(dy));

        while (true) {
            self.set(x, y, color);
            if (x == x1 and y == y1) break;
            const e2 = 2 * err;
            if (e2 > -@as(i32, @intCast(dy))) {
                err -= @intCast(dy);
                x += sx;
            }
            if (e2 < @as(i32, @intCast(dx))) {
                err += @intCast(dx);
                y += sy;
            }
        }
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

fn testCanvas(gpa: std.mem.Allocator, w: u32, h: u32) !struct { canvas: Canvas, pixels: []Color } {
    const pixels = try gpa.alloc(Color, w * h);
    @memset(pixels, 0);
    return .{ .canvas = Canvas.init(pixels, w, h), .pixels = pixels };
}

test "rect intersect and contains" {
    const a = Rect.init(0, 0, 10, 10);
    const b = Rect.init(5, 5, 10, 10);
    const c = a.intersect(b);
    try testing.expectEqual(@as(i32, 5), c.x);
    try testing.expectEqual(@as(i32, 5), c.w);

    try testing.expect(a.contains(0, 0));
    try testing.expect(!a.contains(10, 0));
    try testing.expect(Rect.init(0, 0, 10, 0).isEmpty());
    try testing.expect(a.intersect(Rect.init(100, 100, 5, 5)).isEmpty());
}

test "fill respects bounds and clip" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 8, 8);
    defer gpa.free(t.pixels);

    t.canvas.fill(.init(-4, -4, 100, 100), 0xffffff);
    for (t.pixels) |p| try testing.expectEqual(@as(Color, 0xffffff), p);

    @memset(t.pixels, 0);
    const prev = t.canvas.pushClip(.init(2, 2, 2, 2));
    t.canvas.fill(.init(0, 0, 8, 8), 0xff0000);
    t.canvas.popClip(prev);

    var painted: u32 = 0;
    for (0..8) |y| {
        for (0..8) |x| {
            const c = t.canvas.get(@intCast(x), @intCast(y));
            if (c != 0) {
                painted += 1;
                try testing.expect(x >= 2 and x < 4 and y >= 2 and y < 4);
            }
        }
    }
    try testing.expectEqual(@as(u32, 4), painted);
}

test "blend mixes towards the target colour" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 4, 4);
    defer gpa.free(t.pixels);

    t.canvas.fill(t.canvas.bounds(), 0x000000);
    t.canvas.blend(t.canvas.bounds(), 0xffffff, 0.5);
    const mid = t.canvas.get(1, 1);
    try testing.expect((mid >> 16 & 0xff) >= 126 and (mid >> 16 & 0xff) <= 129);

    t.canvas.blend(t.canvas.bounds(), 0xff0000, 1.0);
    try testing.expectEqual(@as(Color, 0xff0000), t.canvas.get(0, 0));
    t.canvas.blend(t.canvas.bounds(), 0x00ff00, 0.0);
    try testing.expectEqual(@as(Color, 0xff0000), t.canvas.get(0, 0));
}

test "outline draws only the border" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 6, 6);
    defer gpa.free(t.pixels);

    t.canvas.outline(.init(1, 1, 4, 4), 0xffffff);
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(1, 1));
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(4, 4));
    try testing.expectEqual(@as(Color, 0), t.canvas.get(2, 2));
}

test "line hits both endpoints" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 16, 16);
    defer gpa.free(t.pixels);

    t.canvas.line(1, 1, 14, 9, 0xffffff);
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(1, 1));
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(14, 9));

    t.canvas.line(3, 3, 3, 3, 0xff0000);
    try testing.expectEqual(@as(Color, 0xff0000), t.canvas.get(3, 3));
}

test "lerpColor endpoints are exact" {
    try testing.expectEqual(@as(Color, 0x102030), lerpColor(0x102030, 0xffffff, 0));
    try testing.expectEqual(@as(Color, 0xffffff), lerpColor(0x102030, 0xffffff, 1));
}
