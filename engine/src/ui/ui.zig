//! Immediate-mode widgets, drawn through `Canvas`.
//!
//! There is no widget tree and no retained widget objects. Each frame declares
//! the entire UI by calling functions in order; widget-owned values live in the
//! caller's variables and are passed by pointer.
//!
//! # Frame structure
//!
//!     ui.beginFrame(canvas, input);
//!     ui.beginPanel("TITLE", rect);
//!     ui.label("{d} FPS", .{fps});
//!     if (ui.button("RESET")) reset();
//!     _ = ui.checkbox("SHADOWS", &settings.shadows);
//!     ui.endPanel();
//!     ui.endFrame();
//!
//! `beginFrame` and `endFrame` are both required: `endFrame` releases the
//! pressed widget, and a click is detected on the release edge, so skipping it
//! leaves the UI stuck.
//!
//! Widgets stack downwards inside the current panel and are clipped to it.
//! Exactly one panel may be open at a time.
//!
//! # Auto-sized panels
//!
//! A panel opened with `beginFitted` takes its size from the content the
//! previous frame drew, which the caller keeps in a `Panel`. Immediate mode has
//! no way to know the extent before the widgets run, so the first frame uses the
//! whole of the bounds it was given and every frame after it fits. Content that
//! still does not fit is clipped and counted in `Panel.clipped_rows`, so a
//! caller can say so instead of silently losing its bottom rows.
//!
//! # Interaction
//!
//! The caller polls the pointer and passes both the current and previous button
//! state in `Input`. A click is reported on release inside the widget that was
//! pressed, so dragging away cancels it. `hot` is non-zero when the pointer is
//! over a widget, which a caller can use to stop the pointer also driving a
//! camera.
//!
//! Widget identity is the label plus a per-frame sequence number, so two widgets
//! with the same label are still distinct, and a widget's identity changes if the
//! call order changes within a frame.
//!
//! # State
//!
//! The `Ui` struct must persist across frames: it carries hover and press
//! tracking. Everything else -- checkbox flags, section open flags, plot history
//! -- belongs to the caller.
//!
//! Text is uppercase-folded by the font. Formatted labels are limited to 512
//! bytes and truncate rather than fail.
//!
//! Thread safety: none.
const std = @import("std");
const canvas_mod = @import("canvas.zig");
const font = @import("font.zig");

const Canvas = canvas_mod.Canvas;
const Color = canvas_mod.Color;
const Rect = canvas_mod.Rect;
const rgb = canvas_mod.rgb;

/// Pointer state for one frame.
pub const Input = struct {
    /// Pointer position in canvas pixels. Any coordinate outside the canvas, for
    /// example -1, counts as "not over anything".
    x: i32 = 0,
    y: i32 = 0,
    /// Primary button held this frame.
    down: bool = false,
    /// Primary button held last frame. The caller keeps this; the UI needs both
    /// to detect edges.
    prev_down: bool = false,

    /// True on the frame the button goes down.
    pub fn pressed(self: Input) bool {
        return self.down and !self.prev_down;
    }
    /// True on the frame the button goes up.
    pub fn released(self: Input) bool {
        return !self.down and self.prev_down;
    }
};

/// Colours and metrics. `scale` multiplies every pixel dimension, including
/// text, so a caller can size the UI for the display it is on.
pub const Theme = struct {
    panel_bg: Color = rgb(12, 14, 18),
    panel_alpha: f32 = 0.82,
    panel_border: Color = rgb(60, 68, 82),
    title_bg: Color = rgb(28, 34, 44),
    text: Color = rgb(226, 230, 236),
    text_dim: Color = rgb(150, 158, 170),
    text_shadow: Color = rgb(0, 0, 0),
    accent: Color = rgb(96, 176, 255),
    good: Color = rgb(120, 210, 130),
    warn: Color = rgb(240, 190, 90),
    bad: Color = rgb(240, 110, 110),
    widget_bg: Color = rgb(34, 40, 50),
    widget_hot: Color = rgb(52, 62, 78),
    widget_active: Color = rgb(70, 100, 140),

    padding: i32 = 4,
    row_gap: i32 = 2,
    scale: i32 = 1,

    /// Height of a standard interactive row, including padding.
    pub fn rowHeight(t: Theme) i32 {
        return font.glyph_h * t.scale + t.row_gap * 2;
    }
};

/// Measurements of an auto-sized panel, kept by the caller between frames.
///
/// Zeroed means "not measured yet", which makes the next `beginFitted` fill its
/// bounds rather than collapse.
pub const Panel = struct {
    /// Content width the last frame needed, in pixels, excluding padding.
    width: i32 = 0,
    /// Content height the last frame needed, in pixels, excluding the title bar.
    height: i32 = 0,
    /// `Theme.scale` the measurements above were taken at, so a caller can
    /// project them onto a different scale. Zero until first measured.
    scale: i32 = 0,
    /// Standard rows that did not fit the last frame's clamped height, rounded
    /// up. Non-zero means the caller's content is being clipped.
    clipped_rows: i32 = 0,

    /// Content height this panel would need at `scale`, in pixels.
    ///
    /// Linear extrapolation from the last measurement. Row gaps and padding do
    /// not scale, so the estimate is high above the measured scale and low
    /// below it -- which is what keeps a caller that picks its scale from this
    /// off a two-frame oscillation. Zero when nothing has been measured.
    pub fn heightAt(self: Panel, scale: i32) i32 {
        if (self.scale <= 0 or self.height <= 0) return 0;
        return @divTrunc(self.height * scale, self.scale);
    }
};

/// Where an auto-sized panel goes and how large it may become.
pub const Bounds = struct {
    /// Top-left corner in canvas pixels.
    x: i32,
    y: i32,
    /// Largest the panel may become, in pixels. Content past it is clipped and
    /// counted in `Panel.clipped_rows`.
    max_w: i32,
    max_h: i32,
    /// Smallest the panel may become, in pixels, so a frame with little content
    /// does not shrink the bars and the sparkline to nothing.
    min_w: i32 = 0,
};

/// UI context. Must live across frames; only hover and press tracking persist.
pub const Ui = struct {
    canvas: Canvas = undefined,
    input: Input = .{},
    theme: Theme = .{},

    /// Content area of the open panel, excluding its title bar.
    content: Rect = .{ .x = 0, .y = 0, .w = 0, .h = 0 },
    /// Y coordinate the next widget will occupy.
    cursor_y: i32 = 0,
    /// Widest content any widget in the open panel asked for, in pixels. Reset
    /// by `beginPanel` and read by `endFitted`.
    content_extent: i32 = 0,
    /// Clip rectangle to restore when the panel closes.
    saved_clip: Rect = .{ .x = 0, .y = 0, .w = 0, .h = 0 },
    in_panel: bool = false,
    /// Widget counter within the frame, mixed into widget ids.
    seq: u32 = 0,

    /// Id of the widget under the pointer this frame, or 0.
    hot: u64 = 0,
    /// Id of the widget being pressed, or 0. Survives across frames until
    /// release.
    active: u64 = 0,

    /// Scratch for formatted text. Widgets format into it and draw immediately,
    /// so no allocation is involved and the contents do not outlive the call.
    buf: [512]u8 = undefined,

    /// Start a frame against `target`. Clears hover state; `active` persists.
    pub fn beginFrame(self: *Ui, target: Canvas, input: Input) void {
        self.canvas = target;
        self.input = input;
        self.seq = 0;
        self.hot = 0;
    }

    /// Must be called after the last widget of the frame.
    ///
    /// The pressed widget is released *here*, not in `beginFrame`: a click is
    /// detected on the release edge, so clearing `active` before the widgets run
    /// would destroy the very state the click test needs.
    pub fn endFrame(self: *Ui) void {
        if (!self.input.down) self.active = 0;
    }

    /// Widget id from a label and the frame's widget counter. Never 0.
    fn id(self: *Ui, name: []const u8) u64 {
        self.seq += 1;
        var h = std.hash.Wyhash.init(self.seq);
        h.update(name);
        return h.final() | 1;
    }

    /// Format into the shared scratch buffer.
    ///
    /// The result is valid until the next call on this `Ui`. Text longer than the
    /// buffer is truncated with a trailing marker rather than dropped.
    pub fn fmt(self: *Ui, comptime f: []const u8, args: anytype) []const u8 {
        return std.fmt.bufPrint(&self.buf, f, args) catch blk: {
            const tail = "..";
            @memcpy(self.buf[self.buf.len - tail.len ..], tail);
            break :blk &self.buf;
        };
    }

    // -- panels --------------------------------------------------------------

    /// Open a panel occupying `r`, drawing its background, border and title bar.
    ///
    /// Subsequent widgets stack downwards inside it and are clipped to it, so a
    /// panel too short for its contents simply hides the overflow. Asserts no
    /// panel is already open.
    pub fn beginPanel(self: *Ui, title: []const u8, r: Rect) void {
        std.debug.assert(!self.in_panel);
        self.in_panel = true;
        self.content_extent = 0;

        const t = self.theme;
        const title_h = t.rowHeight();

        self.canvas.blend(r, t.panel_bg, t.panel_alpha);
        self.canvas.fill(.init(r.x, r.y, r.w, title_h), t.title_bg);
        self.canvas.outline(r, t.panel_border);
        _ = font.draw(
            &self.canvas,
            r.x + t.padding,
            r.y + t.row_gap,
            title,
            t.accent,
            t.scale,
        );

        self.content = .init(
            r.x + t.padding,
            r.y + title_h,
            r.w - 2 * t.padding,
            r.h - title_h - t.padding,
        );
        self.cursor_y = self.content.y + t.row_gap;
        self.saved_clip = self.canvas.pushClip(.init(
            self.content.x,
            self.content.y,
            self.content.w,
            self.content.h,
        ));
    }

    /// Close the open panel and restore the previous clip.
    pub fn endPanel(self: *Ui) void {
        self.canvas.popClip(self.saved_clip);
        self.in_panel = false;
    }

    /// Open a panel sized to the content the previous frame drew.
    ///
    /// `panel` is caller-owned and must persist across frames; a zeroed one, so
    /// the first frame, fills `bounds`. Pair with `endFitted`, not `endPanel`.
    pub fn beginFitted(self: *Ui, title: []const u8, panel: *const Panel, bounds: Bounds) void {
        const t = self.theme;
        const measured = panel.width > 0 and panel.height > 0;
        const want_w = if (measured) panel.width + 2 * t.padding else bounds.max_w;
        const want_h = if (measured) panel.height + t.rowHeight() + t.padding else bounds.max_h;
        self.beginPanel(title, .init(
            bounds.x,
            bounds.y,
            std.math.clamp(want_w, @min(bounds.min_w, bounds.max_w), bounds.max_w),
            @min(want_h, bounds.max_h),
        ));
    }

    /// Close a panel opened with `beginFitted`, recording what it measured.
    ///
    /// Writes the content extent and the rows that did not fit into `panel`, for
    /// the next frame's size and for the caller to report.
    pub fn endFitted(self: *Ui, panel: *Panel) void {
        const used = self.cursor_y - self.content.y;
        const overflow = used - self.content.h;
        panel.width = self.content_extent;
        panel.height = used;
        panel.scale = self.theme.scale;
        panel.clipped_rows = if (overflow > 0)
            @divTrunc(overflow + self.theme.rowHeight() - 1, self.theme.rowHeight())
        else
            0;
        self.endPanel();
    }

    /// Claim the next `height` pixels of the panel and advance the cursor.
    fn nextRow(self: *Ui, height: i32) Rect {
        const r = Rect.init(self.content.x, self.cursor_y, self.content.w, height);
        self.cursor_y += height + self.theme.row_gap;
        return r;
    }

    /// Record that a widget wanted `width` pixels of content, for auto-sizing.
    fn noteWidth(self: *Ui, width: i32) void {
        self.content_extent = @max(self.content_extent, width);
    }

    // -- widgets -------------------------------------------------------------

    /// Draw a line of formatted text in the normal colour.
    pub fn label(self: *Ui, comptime f: []const u8, args: anytype) void {
        self.labelColored(self.theme.text, f, args);
    }

    /// Draw a line of formatted text in the muted colour.
    pub fn labelDim(self: *Ui, comptime f: []const u8, args: anytype) void {
        self.labelColored(self.theme.text_dim, f, args);
    }

    /// Draw a line of formatted text in a given colour.
    pub fn labelColored(self: *Ui, color: Color, comptime f: []const u8, args: anytype) void {
        const text = self.fmt(f, args);
        self.noteWidth(font.measure(text, self.theme.scale).w);
        const r = self.nextRow(font.glyph_h * self.theme.scale);
        _ = font.drawShadowed(
            &self.canvas,
            r.x,
            r.y,
            text,
            color,
            self.theme.text_shadow,
            self.theme.scale,
        );
    }

    /// Advance the cursor by `rows` standard row heights, drawing nothing.
    pub fn spacing(self: *Ui, rows: i32) void {
        self.cursor_y += rows * self.theme.rowHeight();
    }

    /// Draw a horizontal rule across the panel.
    pub fn separator(self: *Ui) void {
        const r = self.nextRow(self.theme.row_gap + 1);
        self.canvas.hline(r.x, r.y + @divTrunc(self.theme.row_gap, 2), r.w, self.theme.panel_border);
    }

    /// Draw a labelled proportion bar with a value printed at its right edge.
    ///
    ///   frac: fill fraction, clamped to `[0, 1]`
    ///
    /// The fill colour steps from good through warn to bad as `frac` rises, so a
    /// dominant cost is visible without reading the number.
    pub fn bar(self: *Ui, name: []const u8, frac: f32, comptime f: []const u8, args: anytype) void {
        const t = self.theme;
        const h = font.glyph_h * t.scale + 2;
        const r = self.nextRow(h);
        const clamped = std.math.clamp(frac, 0, 1);

        self.canvas.fill(r, t.widget_bg);
        const fill_w: i32 = @intFromFloat(@as(f32, @floatFromInt(r.w)) * clamped);
        const color = if (clamped > 0.66)
            t.bad
        else if (clamped > 0.33)
            t.warn
        else
            t.good;
        self.canvas.fill(.init(r.x, r.y, fill_w, r.h), color);

        _ = font.drawShadowed(&self.canvas, r.x + 2, r.y + 1, name, t.text, t.text_shadow, t.scale);

        const value = self.fmt(f, args);
        const w = font.measure(value, t.scale).w;
        self.noteWidth(font.measure(name, t.scale).w + w + 2 * t.padding + 4);
        _ = font.drawShadowed(
            &self.canvas,
            r.right() - w - 2,
            r.y + 1,
            value,
            t.text,
            t.text_shadow,
            t.scale,
        );
    }

    /// Draw a sparkline of `samples`, oldest on the left.
    ///
    ///   limit:  value to draw a reference line at, and a floor for the vertical
    ///           scale, so small variation does not fill the plot
    ///   height: plot height in pixels
    ///
    /// The vertical axis is scaled to the larger of `limit` and the peak sample.
    /// The reference line is drawn under the trace. Fewer than two samples draws
    /// just the label.
    pub fn plot(self: *Ui, name: []const u8, samples: []const f32, limit: f32, height: i32) void {
        const t = self.theme;
        self.noteWidth(font.measure(name, t.scale).w + 4);
        const r = self.nextRow(height);
        self.canvas.fill(r, t.widget_bg);

        if (samples.len >= 2) {
            var peak: f32 = limit;
            for (samples) |s| peak = @max(peak, s);
            if (peak <= 0) peak = 1;

            const ly = r.bottom() - 1 - @as(i32, @intFromFloat(
                @as(f32, @floatFromInt(r.h - 2)) * (limit / peak),
            ));
            self.canvas.hline(r.x, ly, r.w, t.panel_border);

            var prev_x: i32 = r.x;
            var prev_y: i32 = 0;
            for (samples, 0..) |s, i| {
                const fx = @as(f32, @floatFromInt(i)) / @as(f32, @floatFromInt(samples.len - 1));
                const x = r.x + @as(i32, @intFromFloat(fx * @as(f32, @floatFromInt(r.w - 1))));
                const y = r.bottom() - 1 - @as(i32, @intFromFloat(
                    @as(f32, @floatFromInt(r.h - 2)) * std.math.clamp(s / peak, 0, 1),
                ));
                if (i > 0) self.canvas.line(prev_x, prev_y, x, y, t.accent);
                prev_x = x;
                prev_y = y;
            }
            _ = font.drawShadowed(
                &self.canvas,
                r.x + 2,
                r.y + 1,
                self.fmt("{s} peak {d:.1}", .{ name, peak }),
                t.text_dim,
                t.text_shadow,
                t.scale,
            );
        } else {
            _ = font.drawShadowed(
                &self.canvas,
                r.x + 2,
                r.y + 1,
                name,
                t.text_dim,
                t.text_shadow,
                t.scale,
            );
        }
        self.canvas.outline(r, t.panel_border);
    }

    /// Hover and click state for a widget occupying `r`.
    ///
    /// Records hover in `hot` and press in `active`. A click is reported on
    /// release inside the same widget that was pressed, so dragging away first
    /// cancels it.
    fn interact(self: *Ui, widget_id: u64, r: Rect) struct { hovered: bool, clicked: bool } {
        const hovered = r.contains(self.input.x, self.input.y);
        if (hovered) self.hot = widget_id;
        if (hovered and self.input.pressed()) self.active = widget_id;

        const clicked = self.active == widget_id and hovered and self.input.released();
        return .{ .hovered = hovered, .clicked = clicked };
    }

    /// Draw a button. Returns true on the frame it is clicked.
    pub fn button(self: *Ui, name: []const u8) bool {
        const t = self.theme;
        self.noteWidth(font.measure(name, t.scale).w + 2 * t.padding);
        const r = self.nextRow(t.rowHeight());
        const widget_id = self.id(name);
        const s = self.interact(widget_id, r);

        const bg = if (self.active == widget_id)
            t.widget_active
        else if (s.hovered)
            t.widget_hot
        else
            t.widget_bg;
        self.canvas.fill(r, bg);
        self.canvas.outline(r, t.panel_border);
        _ = font.drawShadowed(
            &self.canvas,
            r.x + t.padding,
            r.y + t.row_gap,
            name,
            t.text,
            t.text_shadow,
            t.scale,
        );
        return s.clicked;
    }

    /// Draw a checkbox bound to `value`, toggling it when clicked.
    ///
    /// Returns true on the frame it was toggled.
    pub fn checkbox(self: *Ui, name: []const u8, value: *bool) bool {
        const t = self.theme;
        self.noteWidth(font.glyph_h * t.scale + t.padding + font.measure(name, t.scale).w);
        const r = self.nextRow(t.rowHeight());
        const widget_id = self.id(name);
        const s = self.interact(widget_id, r);
        if (s.clicked) value.* = !value.*;

        const box = Rect.init(r.x, r.y + t.row_gap, font.glyph_h * t.scale, font.glyph_h * t.scale);
        self.canvas.fill(box, if (s.hovered) t.widget_hot else t.widget_bg);
        self.canvas.outline(box, t.panel_border);
        if (value.*) self.canvas.fill(box.inset(2), t.accent);

        _ = font.drawShadowed(
            &self.canvas,
            box.right() + t.padding,
            r.y + t.row_gap,
            name,
            t.text,
            t.text_shadow,
            t.scale,
        );
        return s.clicked;
    }

    /// Draw a collapsible section header bound to `open`, toggling it when
    /// clicked.
    ///
    /// Returns the resulting state, so the section body can be skipped:
    ///
    ///     if (ui.header("ZONES", &state.zones_open)) { ... }
    pub fn header(self: *Ui, name: []const u8, open: *bool) bool {
        const t = self.theme;
        self.noteWidth(font.measure(name, t.scale).w + font.advance * t.scale + 2 * t.padding);
        const r = self.nextRow(t.rowHeight());
        const widget_id = self.id(name);
        const s = self.interact(widget_id, r);
        if (s.clicked) open.* = !open.*;

        self.canvas.fill(r, if (s.hovered) t.widget_hot else t.title_bg);
        _ = font.drawShadowed(
            &self.canvas,
            r.x + t.padding,
            r.y + t.row_gap,
            self.fmt("{s} {s}", .{ if (open.*) "-" else "+", name }),
            t.text,
            t.text_shadow,
            t.scale,
        );
        return open.*;
    }
};

/// A fixed-capacity ring of the last `n` samples, for `plot`.
///
/// Inline storage, so graphing a value over time needs no allocation. Costs
/// twice `n` floats: the ring plus a buffer `slice` unwraps into.
pub fn History(comptime n: usize) type {
    return struct {
        samples: [n]f32 = @splat(0),
        len: usize = 0,
        next: usize = 0,
        /// Chronological order, oldest first, so `plot` can draw it directly.
        ordered: [n]f32 = @splat(0),

        const Self = @This();

        /// Append a sample, evicting the oldest once full.
        pub fn push(self: *Self, value: f32) void {
            self.samples[self.next] = value;
            self.next = (self.next + 1) % n;
            if (self.len < n) self.len += 1;
        }

        /// Samples in order, oldest first.
        ///
        /// Rewrites an internal buffer, so the returned slice is valid until the
        /// next call. Takes a mutable pointer for that reason.
        pub fn slice(self: *Self) []const f32 {
            const start = if (self.len < n) 0 else self.next;
            for (0..self.len) |i| {
                self.ordered[i] = self.samples[(start + i) % n];
            }
            return self.ordered[0..self.len];
        }

        /// Most recent sample, or 0 when empty.
        pub fn latest(self: *const Self) f32 {
            if (self.len == 0) return 0;
            return self.samples[(self.next + n - 1) % n];
        }

        /// Mean of the retained samples, or 0 when empty.
        pub fn mean(self: *const Self) f32 {
            if (self.len == 0) return 0;
            var sum: f32 = 0;
            for (0..self.len) |i| sum += self.samples[i];
            return sum / @as(f32, @floatFromInt(self.len));
        }
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

const Harness = struct {
    pixels: []Color,
    ui: Ui = .{},

    fn init(gpa: std.mem.Allocator, w: u32, h: u32) !Harness {
        const pixels = try gpa.alloc(Color, w * h);
        @memset(pixels, 0);
        return .{ .pixels = pixels };
    }

    fn deinit(self: *Harness, gpa: std.mem.Allocator) void {
        gpa.free(self.pixels);
    }

    fn frame(self: *Harness, w: u32, h: u32, input: Input) void {
        self.ui.beginFrame(Canvas.init(self.pixels, w, h), input);
    }

    fn endFrame(self: *Harness) void {
        self.ui.endFrame();
    }

    fn painted(self: *const Harness) u32 {
        var n: u32 = 0;
        for (self.pixels) |p| {
            if (p != 0) n += 1;
        }
        return n;
    }
};

test "panel and label paint inside the panel only" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 200, 100);
    defer h.deinit(gpa);

    h.frame(200, 100, .{});
    h.ui.beginPanel("PROFILE", .init(10, 10, 120, 60));
    h.ui.label("FPS {d}", .{60});
    h.ui.endPanel();

    for (0..100) |y| {
        for (0..200) |x| {
            if (h.pixels[y * 200 + x] == 0) continue;
            try testing.expect(x >= 10 and x < 130 and y >= 10 and y < 70);
        }
    }
    try testing.expect(h.painted() > 100);
}

test "labels advance the cursor downwards" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 200, 200);
    defer h.deinit(gpa);

    h.frame(200, 200, .{});
    h.ui.beginPanel("P", .init(0, 0, 200, 200));
    const first = h.ui.cursor_y;
    h.ui.label("A", .{});
    const second = h.ui.cursor_y;
    h.ui.label("B", .{});
    const third = h.ui.cursor_y;
    h.ui.endPanel();

    try testing.expect(second > first);
    try testing.expectEqual(second - first, third - second);
}

test "button reports a click only on release inside it" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 120, 60);
    defer h.deinit(gpa);

    var probe = Ui{};
    probe.beginFrame(Canvas.init(h.pixels, 120, 60), .{});
    probe.beginPanel("P", .init(0, 0, 120, 60));
    const row = probe.nextRow(probe.theme.rowHeight());
    probe.endPanel();
    const inside_x = row.x + 2;
    const inside_y = row.y + 2;

    h.frame(120, 60, .{ .x = inside_x, .y = inside_y, .down = true, .prev_down = false });
    h.ui.beginPanel("P", .init(0, 0, 120, 60));
    try testing.expect(!h.ui.button("GO"));
    h.ui.endPanel();
    h.endFrame();

    h.frame(120, 60, .{ .x = inside_x, .y = inside_y, .down = false, .prev_down = true });
    h.ui.beginPanel("P", .init(0, 0, 120, 60));
    try testing.expect(h.ui.button("GO"));
    h.ui.endPanel();
    h.endFrame();
}

test "press then drag away cancels the click" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 120, 60);
    defer h.deinit(gpa);

    h.frame(120, 60, .{ .x = 5, .y = 15, .down = true, .prev_down = false });
    h.ui.beginPanel("P", .init(0, 0, 120, 60));
    _ = h.ui.button("GO");
    h.ui.endPanel();
    h.endFrame();

    h.frame(120, 60, .{ .x = 110, .y = 55, .down = false, .prev_down = true });
    h.ui.beginPanel("P", .init(0, 0, 120, 60));
    try testing.expect(!h.ui.button("GO"));
    h.ui.endPanel();
    h.endFrame();
}

test "checkbox toggles on click and header collapses" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 160, 80);
    defer h.deinit(gpa);

    var flag = false;
    var open = true;

    var probe = Ui{};
    probe.beginFrame(Canvas.init(h.pixels, 160, 80), .{});
    probe.beginPanel("P", .init(0, 0, 160, 80));
    const row = probe.nextRow(probe.theme.rowHeight());
    probe.endPanel();

    const press = Input{ .x = row.x + 2, .y = row.y + 2, .down = true, .prev_down = false };
    const release = Input{ .x = row.x + 2, .y = row.y + 2, .down = false, .prev_down = true };

    h.frame(160, 80, press);
    h.ui.beginPanel("P", .init(0, 0, 160, 80));
    _ = h.ui.checkbox("SHADOWS", &flag);
    h.ui.endPanel();
    h.endFrame();
    try testing.expect(!flag);

    h.frame(160, 80, release);
    h.ui.beginPanel("P", .init(0, 0, 160, 80));
    try testing.expect(h.ui.checkbox("SHADOWS", &flag));
    h.ui.endPanel();
    h.endFrame();
    try testing.expect(flag);

    h.frame(160, 80, press);
    h.ui.beginPanel("P", .init(0, 0, 160, 80));
    _ = h.ui.header("ZONES", &open);
    h.ui.endPanel();
    h.endFrame();
    h.frame(160, 80, release);
    h.ui.beginPanel("P", .init(0, 0, 160, 80));
    _ = h.ui.header("ZONES", &open);
    h.ui.endPanel();
    h.endFrame();
    try testing.expect(!open);
}

test "a fitted panel fills its bounds before it has measured anything" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 200, 200);
    defer h.deinit(gpa);

    var panel: Panel = .{};
    h.frame(200, 200, .{});
    h.ui.beginFitted("P", &panel, .{ .x = 4, .y = 4, .max_w = 180, .max_h = 180 });
    try testing.expectEqual(@as(i32, 180 - 2 * h.ui.theme.padding), h.ui.content.w);
    h.ui.label("SHORT", .{});
    h.ui.endFitted(&panel);

    try testing.expect(panel.width > 0);
    try testing.expect(panel.height > 0);
    try testing.expectEqual(@as(i32, 0), panel.clipped_rows);
}

test "a fitted panel shrinks to the content it measured" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 300, 300);
    defer h.deinit(gpa);

    const bounds: Bounds = .{ .x = 0, .y = 0, .max_w = 280, .max_h = 280 };
    var panel: Panel = .{};
    for (0..2) |_| {
        h.frame(300, 300, .{});
        h.ui.beginFitted("P", &panel, bounds);
        h.ui.label("ONE", .{});
        h.ui.label("TWO", .{});
        h.ui.endFitted(&panel);
    }

    h.frame(300, 300, .{});
    h.ui.beginFitted("P", &panel, bounds);
    const fitted_w = h.ui.content.w;
    const fitted_h = h.ui.content.h;
    h.ui.endFitted(&panel);

    try testing.expect(fitted_w < 280);
    try testing.expect(fitted_h < 280);
    try testing.expect(fitted_w >= font.measure("TWO", 1).w);
}

test "a fitted panel grows for the widest row, not the first" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 400, 200);
    defer h.deinit(gpa);

    const bounds: Bounds = .{ .x = 0, .y = 0, .max_w = 390, .max_h = 190 };
    var panel: Panel = .{};
    for (0..2) |_| {
        h.frame(400, 200, .{});
        h.ui.beginFitted("P", &panel, bounds);
        h.ui.label("A", .{});
        h.ui.label("A MUCH LONGER ROW THAN THE FIRST", .{});
        h.ui.endFitted(&panel);
    }
    try testing.expect(panel.width >= font.measure("A MUCH LONGER ROW THAN THE FIRST", 1).w);
}

test "a fitted panel honours its minimum width" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 300, 200);
    defer h.deinit(gpa);

    const bounds: Bounds = .{ .x = 0, .y = 0, .max_w = 280, .max_h = 180, .min_w = 200 };
    var panel: Panel = .{};
    for (0..2) |_| {
        h.frame(300, 200, .{});
        h.ui.beginFitted("P", &panel, bounds);
        h.ui.label("X", .{});
        h.ui.endFitted(&panel);
    }

    h.frame(300, 200, .{});
    h.ui.beginFitted("P", &panel, bounds);
    try testing.expectEqual(@as(i32, 200 - 2 * h.ui.theme.padding), h.ui.content.w);
    h.ui.endFitted(&panel);
}

test "content taller than the bounds is counted rather than silently clipped" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 200, 200);
    defer h.deinit(gpa);

    var panel: Panel = .{};
    const bounds: Bounds = .{ .x = 0, .y = 0, .max_w = 190, .max_h = 60 };
    for (0..2) |_| {
        h.frame(200, 200, .{});
        h.ui.beginFitted("P", &panel, bounds);
        for (0..40) |i| h.ui.label("ROW {d}", .{i});
        h.ui.endFitted(&panel);
    }
    try testing.expect(panel.clipped_rows > 0);
}

test "a fitted panel settles after one frame instead of oscillating" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 300, 300);
    defer h.deinit(gpa);

    const bounds: Bounds = .{ .x = 0, .y = 0, .max_w = 280, .max_h = 280, .min_w = 120 };
    var panel: Panel = .{};
    var seen: [4]Panel = undefined;
    for (&seen) |*s| {
        h.frame(300, 300, .{});
        h.ui.beginFitted("P", &panel, bounds);
        h.ui.label("STEADY CONTENT", .{});
        h.ui.bar("ZONE", 0.5, "{d:.2}", .{1.25});
        h.ui.endFitted(&panel);
        s.* = panel;
    }
    try testing.expectEqual(seen[1].width, seen[2].width);
    try testing.expectEqual(seen[1].height, seen[2].height);
    try testing.expectEqual(seen[2].width, seen[3].width);
    try testing.expectEqual(seen[2].height, seen[3].height);
}

test "widgets with the same label get different ids" {
    var ui = Ui{};
    const a = ui.id("SAME");
    const b = ui.id("SAME");
    try testing.expect(a != b);
    try testing.expect(a != 0 and b != 0);
}

test "bar clamps out of range fractions" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 120, 60);
    defer h.deinit(gpa);

    h.frame(120, 60, .{});
    h.ui.beginPanel("P", .init(0, 0, 120, 60));
    h.ui.bar("OVER", 5.0, "{d}", .{5});
    h.ui.bar("UNDER", -3.0, "{d}", .{-3});
    h.ui.endPanel();
    try testing.expect(h.painted() > 0);
}

test "plot handles empty, single and full sample sets" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 200, 100);
    defer h.deinit(gpa);

    var hist: History(8) = .{};
    h.frame(200, 100, .{});
    h.ui.beginPanel("P", .init(0, 0, 200, 100));
    h.ui.plot("MS", hist.slice(), 16.7, 20);
    hist.push(4);
    h.ui.plot("MS", hist.slice(), 16.7, 20);
    for (0..20) |i| hist.push(@floatFromInt(i));
    h.ui.plot("MS", hist.slice(), 16.7, 20);
    h.ui.endPanel();
}

test "history keeps chronological order and wraps" {
    var hist: History(4) = .{};
    try testing.expectEqual(@as(usize, 0), hist.slice().len);

    hist.push(1);
    hist.push(2);
    try testing.expectEqualSlices(f32, &.{ 1, 2 }, hist.slice());
    try testing.expectEqual(@as(f32, 2), hist.latest());

    hist.push(3);
    hist.push(4);
    hist.push(5);
    try testing.expectEqualSlices(f32, &.{ 2, 3, 4, 5 }, hist.slice());
    try testing.expectEqual(@as(f32, 5), hist.latest());
    try testing.expectEqual(@as(f32, 3.5), hist.mean());
}

test "overlong formatted labels are truncated, not dropped" {
    const gpa = testing.allocator;
    var h = try Harness.init(gpa, 64, 32);
    defer h.deinit(gpa);

    h.frame(64, 32, .{});
    h.ui.beginPanel("P", .init(0, 0, 64, 32));
    h.ui.label("{s}", .{"X" ** 600});
    h.ui.endPanel();
    try testing.expect(h.painted() > 0);
}
