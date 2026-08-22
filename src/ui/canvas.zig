//! 2D drawing primitives over a software framebuffer.
//!
//! Everything the debug UI draws goes through here: rectangles, outlines,
//! lines, alpha blending and a clip rectangle. Kept separate from the UI layer
//! so the renderer, the UI and anything else that wants to scribble on a frame
//! share one implementation with one set of bounds checks.
const std = @import("std");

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

    pub fn intersect(a: Rect, b: Rect) Rect {
        const x0 = @max(a.x, b.x);
        const y0 = @max(a.y, b.y);
        const x1 = @min(a.right(), b.right());
        const y1 = @min(a.bottom(), b.bottom());
        return .{ .x = x0, .y = y0, .w = x1 - x0, .h = y1 - y0 };
    }

    pub fn inset(r: Rect, by: i32) Rect {
        return .{ .x = r.x + by, .y = r.y + by, .w = r.w - 2 * by, .h = r.h - 2 * by };
    }
};

/// 0x00RRGGBB, matching the framebuffer and the Windows DIB layout.
pub const Color = u32;

pub fn rgb(r: u8, g: u8, b: u8) Color {
    return (@as(Color, r) << 16) | (@as(Color, g) << 8) | @as(Color, b);
}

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
    pixels: []Color,
    width: i32,
    height: i32,
    /// Nothing is drawn outside this. Panels set it so their contents cannot
    /// spill, which is also what makes scrolling possible later.
    clip: Rect,

    pub fn init(pixels: []Color, width: u32, height: u32) Canvas {
        return .{
            .pixels = pixels,
            .width = @intCast(width),
            .height = @intCast(height),
            .clip = .init(0, 0, @intCast(width), @intCast(height)),
        };
    }

    pub fn bounds(self: Canvas) Rect {
        return .init(0, 0, self.width, self.height);
    }

    /// Narrow the clip to the intersection, returning the previous one so the
    /// caller can restore it.
    pub fn pushClip(self: *Canvas, r: Rect) Rect {
        const prev = self.clip;
        self.clip = self.clip.intersect(r);
        return prev;
    }

    pub fn popClip(self: *Canvas, prev: Rect) void {
        self.clip = prev;
    }

    pub inline fn set(self: *Canvas, x: i32, y: i32, color: Color) void {
        if (!self.clip.contains(x, y)) return;
        if (x < 0 or y < 0 or x >= self.width or y >= self.height) return;
        self.pixels[@intCast(y * self.width + x)] = color;
    }

    pub fn get(self: Canvas, x: i32, y: i32) Color {
        if (x < 0 or y < 0 or x >= self.width or y >= self.height) return 0;
        return self.pixels[@intCast(y * self.width + x)];
    }

    pub fn fill(self: *Canvas, r: Rect, color: Color) void {
        const c = r.intersect(self.clip).intersect(self.bounds());
        if (c.isEmpty()) return;
        var y = c.y;
        while (y < c.bottom()) : (y += 1) {
            const row: usize = @intCast(y * self.width);
            @memset(self.pixels[row + @as(usize, @intCast(c.x)) ..][0..@intCast(c.w)], color);
        }
    }

    /// Blend a colour over the existing contents. `alpha` is 0..1.
    /// Panels use this so the scene stays visible behind the UI.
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
            }
        }
    }

    pub fn outline(self: *Canvas, r: Rect, color: Color) void {
        if (r.isEmpty()) return;
        self.fill(.init(r.x, r.y, r.w, 1), color);
        self.fill(.init(r.x, r.bottom() - 1, r.w, 1), color);
        self.fill(.init(r.x, r.y, 1, r.h), color);
        self.fill(.init(r.right() - 1, r.y, 1, r.h), color);
    }

    pub fn hline(self: *Canvas, x: i32, y: i32, w: i32, color: Color) void {
        self.fill(.init(x, y, w, 1), color);
    }

    pub fn vline(self: *Canvas, x: i32, y: i32, h: i32, color: Color) void {
        self.fill(.init(x, y, 1, h), color);
    }

    /// Bresenham, for plot lines.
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
    // Disjoint rects give an empty intersection, not a negative-size one.
    try testing.expect(a.intersect(Rect.init(100, 100, 5, 5)).isEmpty());
}

test "fill respects bounds and clip" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 8, 8);
    defer gpa.free(t.pixels);

    // Overhanging fill must not write out of bounds or wrap to the next row.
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

    // Alpha 1 is an opaque fill, alpha 0 is a no-op.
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
    // Interior untouched.
    try testing.expectEqual(@as(Color, 0), t.canvas.get(2, 2));
}

test "line hits both endpoints" {
    const gpa = testing.allocator;
    var t = try testCanvas(gpa, 16, 16);
    defer gpa.free(t.pixels);

    t.canvas.line(1, 1, 14, 9, 0xffffff);
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(1, 1));
    try testing.expectEqual(@as(Color, 0xffffff), t.canvas.get(14, 9));

    // Degenerate line is a single pixel, and does not loop forever.
    t.canvas.line(3, 3, 3, 3, 0xff0000);
    try testing.expectEqual(@as(Color, 0xff0000), t.canvas.get(3, 3));
}

test "lerpColor endpoints are exact" {
    try testing.expectEqual(@as(Color, 0x102030), lerpColor(0x102030, 0xffffff, 0));
    try testing.expectEqual(@as(Color, 0xffffff), lerpColor(0x102030, 0xffffff, 1));
}
