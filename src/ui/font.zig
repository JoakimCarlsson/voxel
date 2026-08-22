//! Embedded 5x7 bitmap font.
//!
//! Fixed width: every glyph occupies `glyph_w` by `glyph_h` pixels and advances
//! by `advance`, so text width is exactly proportional to its length. `scale`
//! multiplies both axes by an integer factor.
//!
//! Coverage is uppercase letters, digits and common punctuation. Lowercase is
//! folded to uppercase. Any character with no glyph draws a hollow box, so a gap
//! in coverage is visible rather than silent; control characters draw nothing.
//!
//! Glyphs are authored as ASCII art and packed into a bit table at comptime, so
//! the data is reviewable and there is no runtime cost.
//!
//! Newlines are honoured by `draw` and `measure`; no other control character has
//! any effect.
const std = @import("std");
const canvas = @import("canvas.zig");

const Canvas = canvas.Canvas;
const Color = canvas.Color;

/// Glyph width in pixels at scale 1.
pub const glyph_w = 5;
/// Glyph height in pixels at scale 1.
pub const glyph_h = 7;
/// Horizontal step between glyph origins at scale 1, including the inter-glyph
/// gap.
pub const advance = glyph_w + 1;
/// Vertical step between lines at scale 1, including the inter-line gap.
pub const line_height = glyph_h + 2;

const Def = struct {
    ch: u8,
    art: [glyph_h][]const u8,
};

// Any character not listed renders as the fallback box, which makes a missing
// glyph obvious instead of silently invisible.
const defs = [_]Def{
    .{ .ch = ' ', .art = .{ ".....", ".....", ".....", ".....", ".....", ".....", "....." } },
    .{ .ch = 'A', .art = .{ ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#" } },
    .{ .ch = 'B', .art = .{ "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####." } },
    .{ .ch = 'C', .art = .{ ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###." } },
    .{ .ch = 'D', .art = .{ "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####." } },
    .{ .ch = 'E', .art = .{ "#####", "#....", "#....", "####.", "#....", "#....", "#####" } },
    .{ .ch = 'F', .art = .{ "#####", "#....", "#....", "####.", "#....", "#....", "#...." } },
    .{ .ch = 'G', .art = .{ ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###." } },
    .{ .ch = 'H', .art = .{ "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#" } },
    .{ .ch = 'I', .art = .{ "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####" } },
    .{ .ch = 'J', .art = .{ "..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.." } },
    .{ .ch = 'K', .art = .{ "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#" } },
    .{ .ch = 'L', .art = .{ "#....", "#....", "#....", "#....", "#....", "#....", "#####" } },
    .{ .ch = 'M', .art = .{ "#...#", "##.##", "#.#.#", "#...#", "#...#", "#...#", "#...#" } },
    .{ .ch = 'N', .art = .{ "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#" } },
    .{ .ch = 'O', .art = .{ ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###." } },
    .{ .ch = 'P', .art = .{ "####.", "#...#", "#...#", "####.", "#....", "#....", "#...." } },
    .{ .ch = 'Q', .art = .{ ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#" } },
    .{ .ch = 'R', .art = .{ "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#" } },
    .{ .ch = 'S', .art = .{ ".####", "#....", "#....", ".###.", "....#", "....#", "####." } },
    .{ .ch = 'T', .art = .{ "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.." } },
    .{ .ch = 'U', .art = .{ "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###." } },
    .{ .ch = 'V', .art = .{ "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.." } },
    .{ .ch = 'W', .art = .{ "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#" } },
    .{ .ch = 'X', .art = .{ "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#" } },
    .{ .ch = 'Y', .art = .{ "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.." } },
    .{ .ch = 'Z', .art = .{ "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####" } },
    .{ .ch = '0', .art = .{ ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###." } },
    .{ .ch = '1', .art = .{ "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###." } },
    .{ .ch = '2', .art = .{ ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####" } },
    .{ .ch = '3', .art = .{ "####.", "....#", "....#", ".###.", "....#", "....#", "####." } },
    .{ .ch = '4', .art = .{ "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#." } },
    .{ .ch = '5', .art = .{ "#####", "#....", "#....", "####.", "....#", "....#", "####." } },
    .{ .ch = '6', .art = .{ "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###." } },
    .{ .ch = '7', .art = .{ "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..." } },
    .{ .ch = '8', .art = .{ ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###." } },
    .{ .ch = '9', .art = .{ ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.." } },
    .{ .ch = '.', .art = .{ ".....", ".....", ".....", ".....", ".....", ".##..", ".##.." } },
    .{ .ch = ',', .art = .{ ".....", ".....", ".....", ".....", ".##..", ".##..", "..#.." } },
    .{ .ch = ':', .art = .{ ".....", ".##..", ".##..", ".....", ".##..", ".##..", "....." } },
    .{ .ch = ';', .art = .{ ".....", ".##..", ".##..", ".....", ".##..", ".##..", "..#.." } },
    .{ .ch = '/', .art = .{ "....#", "....#", "...#.", "..#..", ".#...", "#....", "#...." } },
    .{ .ch = '\\', .art = .{ "#....", "#....", ".#...", "..#..", "...#.", "....#", "....#" } },
    .{ .ch = '%', .art = .{ "#...#", "#..#.", "...#.", "..#..", ".#...", ".#..#", "#...#" } },
    .{ .ch = '-', .art = .{ ".....", ".....", ".....", "#####", ".....", ".....", "....." } },
    .{ .ch = '+', .art = .{ ".....", "..#..", "..#..", "#####", "..#..", "..#..", "....." } },
    .{ .ch = '=', .art = .{ ".....", ".....", "#####", ".....", "#####", ".....", "....." } },
    .{ .ch = '_', .art = .{ ".....", ".....", ".....", ".....", ".....", ".....", "#####" } },
    .{ .ch = '(', .art = .{ "..#..", ".#...", "#....", "#....", "#....", ".#...", "..#.." } },
    .{ .ch = ')', .art = .{ "..#..", "...#.", "....#", "....#", "....#", "...#.", "..#.." } },
    .{ .ch = '[', .art = .{ ".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###." } },
    .{ .ch = ']', .art = .{ ".###.", "...#.", "...#.", "...#.", "...#.", "...#.", ".###." } },
    .{ .ch = '<', .art = .{ "...#.", "..#..", ".#...", "#....", ".#...", "..#..", "...#." } },
    .{ .ch = '>', .art = .{ ".#...", "..#..", "...#.", "....#", "...#.", "..#..", ".#..." } },
    .{ .ch = '!', .art = .{ "..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#.." } },
    .{ .ch = '?', .art = .{ ".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.." } },
    .{ .ch = '*', .art = .{ ".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", "....." } },
    .{ .ch = '#', .art = .{ ".#.#.", "#####", ".#.#.", ".#.#.", "#####", ".#.#.", "....." } },
    .{ .ch = '\'', .art = .{ "..#..", "..#..", ".....", ".....", ".....", ".....", "....." } },
    .{ .ch = '"', .art = .{ ".#.#.", ".#.#.", ".....", ".....", ".....", ".....", "....." } },
};

/// Glyph drawn for any character without a definition: a hollow box.
const fallback: [glyph_h]u8 = .{ 0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111 };

/// Glyph bitmaps indexed by ASCII code: one byte per row, bit N meaning column
/// N is on. Built at comptime from `defs`.
const table = blk: {
    // 60-odd glyphs times 7 rows times 5 columns of comptime iteration.
    @setEvalBranchQuota(20_000);
    var t: [128][glyph_h]u8 = @splat(fallback);
    // Control characters render as nothing rather than as a box.
    for (0..32) |i| t[i] = @splat(0);
    for (defs) |d| {
        var rows: [glyph_h]u8 = @splat(0);
        for (d.art, 0..) |art, r| {
            if (art.len != glyph_w) @compileError("glyph row must be exactly glyph_w wide");
            for (art, 0..) |c, x| {
                if (c != '.') rows[r] |= @as(u8, 1) << @intCast(x);
            }
        }
        t[d.ch] = rows;
    }
    break :blk t;
};

/// Map a byte to the code point whose glyph should be drawn: lowercase folds to
/// uppercase, and anything non-ASCII maps to the fallback box.
fn fold(ch: u8) u8 {
    if (ch >= 'a' and ch <= 'z') return ch - 'a' + 'A';
    if (ch >= 128) return 0x7f; // non-ASCII shows the fallback box
    return ch;
}

/// Glyph bitmap rows for a character. Never fails; unknown characters give the
/// fallback box.
pub fn rowsFor(ch: u8) [glyph_h]u8 {
    return table[fold(ch)];
}

pub const Size = struct { w: i32, h: i32 };

/// Pixel size of `text` at `scale`, excluding the trailing inter-glyph gap and
/// the trailing inter-line gap.
///
/// Multi-line text is measured to its widest line. The width is one pixel less
/// than what `draw` returns, which includes the trailing gap.
pub fn measure(text: []const u8, scale: i32) Size {
    var widest: i32 = 0;
    var line_w: i32 = 0;
    var lines: i32 = 1;
    for (text) |ch| {
        if (ch == '\n') {
            widest = @max(widest, line_w);
            line_w = 0;
            lines += 1;
            continue;
        }
        line_w += advance * scale;
    }
    widest = @max(widest, line_w);
    // Trailing gap of the last glyph is not part of the visible width.
    if (widest > 0) widest -= scale;
    return .{ .w = widest, .h = lines * line_height * scale - 2 * scale };
}

/// Draw text with its top-left corner at (x, y).
///
///   scale: integer pixel multiplier; values below 1 are treated as 1
///
/// Returns the total advance width, including the trailing gap. Clipped by the
/// canvas, so drawing off-canvas is safe.
pub fn draw(target: *Canvas, x: i32, y: i32, text: []const u8, color: Color, scale: i32) i32 {
    const s = @max(scale, 1);
    var cx = x;
    var cy = y;

    for (text) |ch| {
        if (ch == '\n') {
            cx = x;
            cy += line_height * s;
            continue;
        }
        const rows = rowsFor(ch);
        for (rows, 0..) |bits, row| {
            if (bits == 0) continue;
            var col: u3 = 0;
            while (col < glyph_w) : (col += 1) {
                if (bits & (@as(u8, 1) << col) == 0) continue;
                target.fill(.init(
                    cx + @as(i32, col) * s,
                    cy + @as(i32, @intCast(row)) * s,
                    s,
                    s,
                ), color);
            }
        }
        cx += advance * s;
    }
    return cx - x;
}

/// Draw text twice: once offset by one pixel in `shadow`, then in `color`.
///
/// Keeps text legible over arbitrary content without a background fill. Returns
/// the same advance width as `draw`.
pub fn drawShadowed(
    target: *Canvas,
    x: i32,
    y: i32,
    text: []const u8,
    color: Color,
    shadow: Color,
    scale: i32,
) i32 {
    _ = draw(target, x + 1, y + 1, text, shadow, scale);
    return draw(target, x, y, text, color, scale);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "every defined glyph is exactly five columns wide" {
    // The comptime table build would reject a bad row, so reaching here means
    // the data is well formed. This asserts the invariant explicitly.
    inline for (defs) |d| {
        inline for (d.art) |art| {
            try testing.expectEqual(@as(usize, glyph_w), art.len);
        }
    }
}

test "glyph definitions are unique" {
    var seen: [128]bool = @splat(false);
    for (defs) |d| {
        try testing.expect(!seen[d.ch]);
        seen[d.ch] = true;
    }
}

test "space is blank and letters are not" {
    for (rowsFor(' ')) |r| try testing.expectEqual(@as(u8, 0), r);

    var any: u8 = 0;
    for (rowsFor('A')) |r| any |= r;
    try testing.expect(any != 0);
}

test "lowercase folds to uppercase" {
    try testing.expectEqualSlices(u8, &rowsFor('A'), &rowsFor('a'));
    try testing.expectEqualSlices(u8, &rowsFor('Z'), &rowsFor('z'));
}

test "unknown characters render the fallback box, control characters render nothing" {
    try testing.expectEqualSlices(u8, &fallback, &rowsFor('~'));
    for (rowsFor(0)) |r| try testing.expectEqual(@as(u8, 0), r);
}

test "measure matches what draw advances" {
    const gpa = testing.allocator;
    const pixels = try gpa.alloc(Color, 200 * 40);
    defer gpa.free(pixels);
    @memset(pixels, 0);
    var c = Canvas.init(pixels, 200, 40);

    const text = "FPS 60";
    const used = draw(&c, 2, 2, text, 0xffffff, 1);
    // draw returns the full advance; measure trims the trailing gap.
    try testing.expectEqual(measure(text, 1).w, used - 1);
}

test "draw stays inside the canvas and paints something" {
    const gpa = testing.allocator;
    const pixels = try gpa.alloc(Color, 64 * 16);
    defer gpa.free(pixels);
    @memset(pixels, 0);
    var c = Canvas.init(pixels, 64, 16);

    _ = draw(&c, 0, 0, "AB", 0xffffff, 1);
    var painted: u32 = 0;
    for (pixels) |p| {
        if (p != 0) painted += 1;
    }
    try testing.expect(painted > 10);

    // Drawing far off-canvas must not crash or write anywhere.
    @memset(pixels, 0);
    _ = draw(&c, -500, -500, "OFF", 0xffffff, 2);
    _ = draw(&c, 500, 500, "OFF", 0xffffff, 2);
    for (pixels) |p| try testing.expectEqual(@as(Color, 0), p);
}

test "scale multiplies glyph size" {
    try testing.expectEqual(measure("A", 1).w * 2 + 1, measure("A", 2).w + 1);
    const two = measure("A", 2);
    try testing.expectEqual(@as(i32, glyph_w * 2), two.w);
}

test "newline starts a new line" {
    const one = measure("AB", 1);
    const two = measure("AB\nCD", 1);
    try testing.expectEqual(one.w, two.w);
    try testing.expect(two.h > one.h);
}
