//! The profiler overlay panel.
//!
//! `draw` renders one panel showing frame time, a frame-time sparkline, per-zone
//! bars, world and ray counters, and controls for render settings and
//! resolution.
//!
//! Zone and counter figures come from `profile.snapshot`, the last completed
//! measurement window, so the panel shows exactly the numbers `zig build bench`
//! would print rather than recomputing them. Frame times come from the caller's
//! `State.frame_ms` history instead, because they need per-frame resolution.
//!
//! Ray counters require a build with `-Dprofile=true`; without it the panel says
//! so rather than showing zeros.
//!
//! Draw it into a canvas at window resolution, not into the render target: in the
//! target it is magnified along with the scene.
const std = @import("std");
const profile = @import("../core/profile.zig");
const canvas_mod = @import("canvas.zig");
const font = @import("font.zig");
const ui_mod = @import("ui.zig");
const view = @import("../render/view.zig");
const World = @import("../World.zig");

pub const FrameHistory = ui_mod.History(120);

/// Render configuration to display, and the resolution divisor to edit.
///
/// Pass null to `draw` to omit the section, which is what the screenshot path
/// does since it has no window to describe.
pub const Controls = struct {
    /// Current render target size in pixels.
    render_w: u32,
    render_h: u32,
    /// Current window client size in pixels.
    client_w: u32,
    client_h: u32,
    /// Divisor from client to render resolution. The overlay cycles it from 1 to
    /// 4; the caller is responsible for reallocating the render target.
    scale: *u32,
    /// Name of the device doing the rendering, for display only.
    device: []const u8,
};

/// Overlay state the caller owns and keeps between frames.
pub const State = struct {
    /// Whether the caller should draw the panel at all. The overlay does not
    /// check this; it is here so the flag lives with the rest of the state.
    visible: bool = true,
    /// Whether the zones section is expanded.
    zones_open: bool = true,
    /// Whether the detail section is expanded.
    detail_open: bool = true,
    /// Recent frame times in milliseconds, for the sparkline and the headline
    /// figure.
    frame_ms: FrameHistory = .{},

    /// Record one frame's duration in milliseconds. Call once per frame.
    pub fn pushFrameTime(self: *State, ms: f32) void {
        self.frame_ms.push(ms);
    }
};

/// `a / b` as a float, or 0 when `b` is 0.
fn ratio(a: u64, b: u64) f64 {
    if (b == 0) return 0;
    return @as(f64, @floatFromInt(a)) / @as(f64, @floatFromInt(b));
}

/// Standard rows the panel reserves height for.
///
/// Overshooting is harmless; undershooting clips the bottom rows away, taking
/// the controls with them.
const rows = 30;

/// Widest line the panel expects to hold, in characters.
///
/// The panel is sized from this and the UI scale rather than a pixel constant,
/// so raising the scale widens the panel instead of clipping its text. A longer
/// line than this will be clipped.
const columns = 34;

/// Draw the overlay panel.
///
///   state:    caller-owned overlay state, updated in place
///   settings: render settings, edited by the checkboxes
///   world:    read for the last frame's body and contact counts
///   paused:   shown in the title
///   controls: resolution and thread readouts, or null to omit the section
///
/// Must be called between `Ui.beginFrame` and `Ui.endFrame`. Opens and closes
/// its own panel.
pub fn draw(
    ui: *ui_mod.Ui,
    state: *State,
    settings: *view.Settings,
    world: *World,
    paused: bool,
    controls: ?Controls,
) void {
    const p = &profile.snapshot;

    const margin = 6 * ui.theme.scale;
    const width = columns * font.advance * ui.theme.scale + 2 * ui.theme.padding;
    ui.beginPanel(
        if (paused) "PROFILE [PAUSED] F1" else "PROFILE F1",
        .init(margin, margin, width, ui.panelHeight(rows)),
    );

    const mean = state.frame_ms.mean();
    const fps = if (mean > 0) 1000.0 / mean else 0;
    ui.label("{d:.1} FPS  {d:.2} MS", .{ fps, mean });
    ui.plot("FRAME MS", state.frame_ms.slice(), 16.7, 26 * ui.theme.scale);

    const frame_total = profile.zoneMsOf(p, .frame);
    const frames: f64 = @floatFromInt(profile.framesOf(p));
    if (frame_total > 0) {
        // The render is on the device, so its bar is device time. The `render`
        // zone alongside it is what the CPU spent submitting and waiting, which
        // is a different question and a different clock.
        const gpu_ms = @as(f64, @floatFromInt(profile.getOf(p, .gpu_render_ns))) / 1e6;
        const render_ms = if (gpu_ms > 0) gpu_ms else profile.zoneMsOf(p, .render);
        const sim_ms = profile.zoneMsOf(p, .simulate);
        const present_ms = profile.zoneMsOf(p, .present);
        ui.bar("GPU", @floatCast(render_ms / frame_total), "{d:.2}", .{render_ms / frames});
        ui.bar("SIMULATE", @floatCast(sim_ms / frame_total), "{d:.2}", .{sim_ms / frames});
        ui.bar("PRESENT", @floatCast(present_ms / frame_total), "{d:.2}", .{present_ms / frames});
    } else {
        ui.labelDim("MEASURING...", .{});
    }

    ui.separator();
    if (ui.header("ZONES", &state.zones_open)) {
        for (std.enums.values(profile.Zone)) |z| {
            if (z == .frame) continue;
            if (p.zone_calls[@intFromEnum(z)] == 0) continue;
            const ms = profile.zoneMsOf(p, z);
            if (ms <= 0) continue;
            ui.bar(
                @tagName(z),
                @floatCast(if (frame_total > 0) ms / frame_total else 0),
                "{d:.3}",
                .{ms / frames},
            );
        }
    }

    ui.separator();
    if (ui.header("DETAIL", &state.detail_open)) {
        const last = world.last;
        ui.label("BODIES {d}  DYN {d}", .{ last.bodies, last.dynamic });
        ui.label("AWAKE {d}  CONTACT {d}", .{ last.awake, last.contacts });
        ui.label("PEN {d:.2} MM", .{last.max_penetration * 1000.0});

        if (profile.fine) {
            const rays = profile.getOf(p, .rays_primary) + profile.getOf(p, .rays_shadow);
            ui.label("RAYS/PX {d:.2}", .{ratio(rays, profile.getOf(p, .pixels))});
            ui.label("STEPS/RAY {d:.2}", .{ratio(profile.getOf(p, .dda_steps), rays)});
            // Both of these should be flat: rows above zero means a full grid
            // scan in a hot loop, aabb climbing with body count means rays need
            // a spatial index.
            ui.label("ROWS/RAY {d:.1}", .{ratio(profile.getOf(p, .grid_rows_scanned), rays)});
            ui.label("AABB/RAY {d:.1}", .{ratio(profile.getOf(p, .aabb_tests), rays)});
        } else {
            ui.labelDim("RAY COUNTERS OFF", .{});
            ui.labelDim("USE -DPROFILE=TRUE", .{});
        }
    }

    ui.separator();
    if (controls) |c| {
        ui.label("RENDER {d}X{d}", .{ c.render_w, c.render_h });
        ui.labelDim("WINDOW {d}X{d}", .{ c.client_w, c.client_h });
        ui.labelDim("{s}", .{c.device});
        if (ui.button(ui.fmt("SCALE 1/{d} - CLICK TO CYCLE", .{c.scale.*}))) {
            c.scale.* = if (c.scale.* >= 4) 1 else c.scale.* + 1;
        }
    }
    _ = ui.checkbox("SHADOWS", &settings.shadows);
    _ = ui.checkbox("GROUND PLANE", &settings.ground_plane);
    ui.endPanel();
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "overlay draws without a profiling run and without bodies" {
    const gpa = testing.allocator;
    const w: u32 = 320;
    const h: u32 = 240;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    profile.acc.reset();
    profile.snapshot.reset();

    var state: State = .{};
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
    draw(&ui, &state, &settings, &world, false, null);
    ui.endFrame();

    var painted: u32 = 0;
    for (pixels) |px| {
        if (px != 0) painted += 1;
    }
    try testing.expect(painted > 0);
}

test "overlay reflects a completed measurement window" {
    const gpa = testing.allocator;
    const w: u32 = 320;
    const h: u32 = 320;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    // Fabricate a window: 10 frames, some render time, some counters.
    profile.beginRun(0);
    profile.count(.frames, 10);
    profile.count(.pixels, 1000);
    profile.count(.rays_primary, 1000);
    profile.count(.dda_steps, 5000);
    {
        const z = profile.begin(.frame);
        z.end();
    }
    {
        const z = profile.begin(.render);
        z.end();
    }
    profile.roll(10_000_000);

    var state: State = .{};
    for (0..30) |i| state.pushFrameTime(@floatFromInt(i));
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
    draw(&ui, &state, &settings, &world, true, null);
    ui.endFrame();

    try testing.expectEqual(@as(u64, 10), profile.getOf(&profile.snapshot, .frames));
    // The panel painted and stayed inside its own rect.
    var painted: u32 = 0;
    for (0..h) |y| {
        for (0..w) |x| {
            if (pixels[y * w + x] == 0) continue;
            painted += 1;
            try testing.expect(x >= 6 and y >= 6);
        }
    }
    try testing.expect(painted > 100);
}

test "toggling a checkbox through the overlay changes render settings" {
    const gpa = testing.allocator;
    const w: u32 = 320;
    const h: u32 = 320;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    // Collapse both sections so the checkbox lands at a predictable row, then
    // find where it is by running a probe frame and recording the cursor.
    state.zones_open = false;
    state.detail_open = false;

    ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
    draw(&ui, &state, &settings, &world, false, null);
    ui.endFrame();

    // Walk rows to find the SHADOWS checkbox: it is the first widget after the
    // last separator, so search for the y where clicking flips the flag.
    var y: i32 = 6;
    var toggled = false;
    while (y < @as(i32, @intCast(h)) and !toggled) : (y += 1) {
        const press: ui_mod.Input = .{ .x = 20, .y = y, .down = true, .prev_down = false };
        const release: ui_mod.Input = .{ .x = 20, .y = y, .down = false, .prev_down = true };

        const before = settings.shadows;
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), press);
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), release);
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
        if (settings.shadows != before) toggled = true;
    }
    try testing.expect(toggled);
}
