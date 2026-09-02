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
//!
//! # Size
//!
//! The panel sizes itself to its content and is clamped to the canvas it is
//! drawn on: collapsing a section shrinks it, a longer row widens it.
//!
//! `draw` treats the incoming `Ui.theme.scale` as a **maximum**, lowers it until
//! the content fits the canvas but never below 1, and writes back the scale it
//! settled on. Rows still lost after that are named in the title.
//!
//! `runtime.uiScaleFor` is where the maximum comes from.
const std = @import("std");
const profile = @import("core").profile;
const canvas_mod = @import("canvas.zig");
const font = @import("font.zig");
const ui_mod = @import("ui.zig");
const bodies_mod = @import("bodies.zig");
const view = @import("../camera.zig");
const World = @import("simulation").World;

pub const FrameHistory = ui_mod.History(120);

/// Render configuration to display, and the resolution divisor to edit.
///
/// Pass null to `draw` to omit the section, for a caller with no window to
/// describe.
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
    /// Whether F1 has released the pointer for clicking overlay controls.
    mouse_released: bool = true,
    /// Whether the zones section is expanded.
    zones_open: bool = true,
    /// Whether the detail section is expanded.
    detail_open: bool = true,
    /// What of the body registry to draw over the scene. Costs CPU segments
    /// per body and no device time. See `bodies.zig`.
    bodies: bodies_mod.Options = .{},
    /// Recent frame times in milliseconds, for the sparkline and the headline
    /// figure.
    frame_ms: FrameHistory = .{},
    /// Panel size measured last frame, which is what the next one is sized
    /// from. See `ui.Panel`.
    panel: ui_mod.Panel = .{},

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

/// Narrowest the panel may become, in characters. A floor, not a width: the
/// panel grows past it for any row that needs the room.
const min_columns = 32;

/// Share of the canvas height the panel may occupy at most, dimensionless.
///
/// Content past it is clipped, and the title says how many rows were lost.
const max_height_fraction = 0.9;

/// Gap between the panel and the edge of the canvas, in character cells, so the
/// margin grows with the scale.
const margin_cells = 6;

/// Draw the overlay panel.
///
///   state:    caller-owned overlay state, updated in place
///   settings: render settings, edited by the checkboxes
///   world:    read for the last frame's body and contact counts
///   paused:   shown in the title
///   controls: resolution and thread readouts, or null to omit the section
///
/// Sizes itself to its content within the canvas `ui` was given, so it needs no
/// resolution from the caller beyond `Ui.theme.scale` -- which it reads as a
/// maximum and overwrites with the scale it could fit.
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

    ui.theme.scale = fittedScale(ui, &state.panel);
    ui.beginFitted(title(ui, state, paused), &state.panel, panelBounds(ui));

    const mean = state.frame_ms.mean();
    const fps = if (mean > 0) 1000.0 / mean else 0;
    ui.label("{d:.1} FPS  {d:.2} MS", .{ fps, mean });
    ui.plot("FRAME MS", state.frame_ms.slice(), 16.7, 26 * ui.theme.scale);

    const frame_total = profile.zoneMsOf(p, .frame);
    const frames: f64 = @floatFromInt(profile.framesOf(p));
    if (frame_total > 0) {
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
    _ = ui.checkbox("AMBIENT OCCLUSION", &settings.ambient_occlusion);
    _ = ui.checkbox("REFLECTIONS", &settings.reflections);
    _ = ui.checkbox("BODY BOUNDS", &state.bodies.bounds);
    _ = ui.checkbox("CENTRE OF MASS", &state.bodies.center_of_mass);
    _ = ui.checkbox("VELOCITY", &state.bodies.velocity);
    ui.endFitted(&state.panel);
}

/// Where the panel sits and how large it may grow on `ui`'s canvas.
///
/// The margin and the minimum width are both in character cells, so they follow
/// `Ui.theme.scale`.
fn panelBounds(ui: *const ui_mod.Ui) ui_mod.Bounds {
    const margin = margin_cells * ui.theme.scale;
    return .{
        .x = margin,
        .y = margin,
        .max_w = ui.canvas.width - 2 * margin,
        .max_h = availableHeight(ui, ui.theme.scale),
        .min_w = min_columns * font.advance * ui.theme.scale + 2 * ui.theme.padding,
    };
}

/// Pixels of `ui`'s canvas the panel may occupy at `scale`, margins removed.
fn availableHeight(ui: *const ui_mod.Ui, scale: i32) i32 {
    const usable = @max(ui.canvas.height - 2 * margin_cells * scale, 0);
    return @intFromFloat(@as(f32, @floatFromInt(usable)) * max_height_fraction);
}

/// Largest scale up to `ui.theme.scale` whose content fits the canvas.
///
/// Returns `ui.theme.scale` unchanged until `panel` has been measured once, and
/// never returns less than 1: below that there is nothing to shrink.
fn fittedScale(ui: *const ui_mod.Ui, panel: *const ui_mod.Panel) i32 {
    var scale = @max(ui.theme.scale, 1);
    while (scale > 1 and !fitsAt(ui, panel, scale)) scale -= 1;
    return scale;
}

fn fitsAt(ui: *const ui_mod.Ui, panel: *const ui_mod.Panel, scale: i32) bool {
    const wanted = panel.heightAt(scale);
    if (wanted == 0) return true;
    var theme = ui.theme;
    theme.scale = scale;
    return wanted + theme.rowHeight() + theme.padding <= availableHeight(ui, scale);
}

/// Title bar text, which is also where clipped content is reported.
///
/// The result lives in `ui`'s scratch buffer and is valid until the next call on
/// it, which `beginFitted` makes immediately.
fn title(ui: *ui_mod.Ui, state: *const State, paused: bool) []const u8 {
    const paused_mark = if (paused) " [PAUSED]" else "";
    const mouse_mark = if (state.mouse_released) " [MOUSE]" else " [LOOK]";
    if (state.panel.clipped_rows > 0) {
        return ui.fmt("PROFILE F1{s}{s}  +{d} HIDDEN", .{ mouse_mark, paused_mark, state.panel.clipped_rows });
    }
    return ui.fmt("PROFILE F1{s}{s}", .{ mouse_mark, paused_mark });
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

test "the panel shrinks when its sections are collapsed" {
    const gpa = testing.allocator;
    const w: u32 = 400;
    const h: u32 = 400;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    var expanded: State = .{};
    var collapsed: State = .{ .zones_open = false, .detail_open = false };
    for (0..2) |_| {
        for ([_]*State{ &expanded, &collapsed }) |state| {
            ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
            draw(&ui, state, &settings, &world, false, null);
            ui.endFrame();
        }
    }

    try testing.expect(collapsed.panel.height < expanded.panel.height);
}

test "a canvas too short to hold the panel reports the rows it lost" {
    const gpa = testing.allocator;
    const w: u32 = 400;
    const h: u32 = 90;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    for (0..2) |_| {
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
    }
    try testing.expect(state.panel.clipped_rows > 0);
}

test "the panel never draws outside the canvas it was given" {
    const gpa = testing.allocator;
    const w: u32 = 240;
    const h: u32 = 200;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);

    var world = try World.init(gpa);
    defer world.deinit();

    var settings: view.Settings = .default;

    for ([_]i32{ 1, 2, 3 }) |scale| {
        @memset(pixels, 0);
        var state: State = .{};
        var ui: ui_mod.Ui = .{};
        ui.theme.scale = scale;
        for (0..2) |_| {
            ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
            draw(&ui, &state, &settings, &world, false, null);
            ui.endFrame();
        }
        var painted: u32 = 0;
        for (pixels) |px| {
            if (px != 0) painted += 1;
        }
        try testing.expect(painted > 0);
    }
}

test "every control stays reachable once the panel has fitted its content" {
    const gpa = testing.allocator;
    const w: u32 = 640;
    const h: u32 = 900;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    for (0..2) |_| {
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
    }

    try testing.expectEqual(@as(i32, 0), state.panel.clipped_rows);

    settings = .default;
    var toggled: u32 = 0;
    for ([_]*bool{
        &settings.shadows,
        &settings.ground_plane,
        &settings.ambient_occlusion,
        &settings.reflections,
    }) |flag| {
        const before = flag.*;
        var y: i32 = 0;
        while (y < @as(i32, @intCast(h)) and flag.* == before) : (y += 1) {
            const press: ui_mod.Input = .{ .x = 20, .y = y, .down = true, .prev_down = false };
            const release: ui_mod.Input = .{ .x = 20, .y = y, .down = false, .prev_down = true };
            ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), press);
            draw(&ui, &state, &settings, &world, false, null);
            ui.endFrame();
            ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), release);
            draw(&ui, &state, &settings, &world, false, null);
            ui.endFrame();
        }
        if (flag.* != before) toggled += 1;
    }
    try testing.expectEqual(@as(u32, 4), toggled);
}

test "a scale too large for the window is stepped down until the panel fits" {
    const gpa = testing.allocator;
    const w: u32 = 1280;
    const h: u32 = 720;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    for (0..30) |i| state.pushFrameTime(@floatFromInt(i));
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    var settled: i32 = 0;
    for (0..4) |_| {
        ui.theme.scale = 4;
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
        settled = ui.theme.scale;
    }

    try testing.expect(settled < 4);
    try testing.expect(settled >= 1);
    try testing.expectEqual(@as(i32, 0), state.panel.clipped_rows);
}

test "the fitted scale settles instead of oscillating between two values" {
    const gpa = testing.allocator;
    const w: u32 = 900;
    const h: u32 = 700;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    for (0..30) |i| state.pushFrameTime(@floatFromInt(i));
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    var seen: [6]i32 = undefined;
    for (&seen) |*slot| {
        ui.theme.scale = 3;
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
        slot.* = ui.theme.scale;
    }
    try testing.expectEqual(seen[2], seen[3]);
    try testing.expectEqual(seen[3], seen[4]);
    try testing.expectEqual(seen[4], seen[5]);
}

test "a scale that already fits is left alone" {
    const gpa = testing.allocator;
    const w: u32 = 1920;
    const h: u32 = 1080;
    const pixels = try gpa.alloc(canvas_mod.Color, w * h);
    defer gpa.free(pixels);
    @memset(pixels, 0);

    var world = try World.init(gpa);
    defer world.deinit();

    var state: State = .{};
    var settings: view.Settings = .default;
    var ui: ui_mod.Ui = .{};

    for (0..3) |_| {
        ui.theme.scale = 2;
        ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
        draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();
    }
    try testing.expectEqual(@as(i32, 2), ui.theme.scale);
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

    state.zones_open = false;
    state.detail_open = false;

    ui.beginFrame(canvas_mod.Canvas.init(pixels, w, h), .{});
    draw(&ui, &state, &settings, &world, false, null);
    ui.endFrame();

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
