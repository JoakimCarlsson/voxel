//! The interactive mode: a window, the room and its wooden crates, and a player
//! who can shoot them.
//!
//! `Demo` implements the three hooks `runtime.run` requires. The window, the
//! device, the timestep and the overlay are the engine's; see
//! `engine/src/runtime.zig`.
//!
//! Windows only: `runtime` does not exist on other targets.
const std = @import("std");
const v = @import("voxel");

const options = @import("../options.zig");
const scenes = @import("../scenes.zig");
const Player = @import("../Player.zig");

/// The game handed to `runtime.run`. See that module for when each hook runs.
const Demo = struct {
    player: Player = .{},
    /// The room, valid after `setup`. Held as an id, not a pointer: collapse
    /// creates and destroys bodies inside `World.step`.
    room: v.Body.Id = .none,

    pub fn setup(self: *Demo, world: *v.World) !void {
        self.room = try scenes.room(world);
        _ = try scenes.tree(world);
        try scenes.crates(world);
    }

    pub fn input(
        self: *Demo,
        world: *v.World,
        cam: *v.view.Camera,
        frame: v.runtime.Frame,
    ) !void {
        try self.player.input(world, cam, frame);
    }

    pub fn drawUi(_: *Demo, target: *v.canvas.Canvas) void {
        Player.drawCrosshair(target);
    }
};

/// Open a window and run until it is closed or `Esc` is pressed.
///
/// Errors: `Window.open` and `Gpu.open` failures, and anything `World.step`
/// returns. A renderer failure is described on the way out.
pub fn run(gpa: std.mem.Allocator, io: std.Io, opts: options.Options) !void {
    log("controls", .{});
    log("  WASD          move             mouse (hold left)  look", .{});
    log("  arrows        look             space / ctrl       up / down", .{});
    log("  shift         move faster      F or right-click   shoot", .{});
    log("  F1            toggle overlay   P                  pause", .{});
    log("  Esc           quit", .{});

    var demo: Demo = .{};
    try v.runtime.run(Demo, &demo, gpa, io, .{
        .title = "voxel-destruction",
        .render_scale = opts.render_scale,
        .ui_scale = opts.ui_scale,
        .vsync = opts.vsync,
        .camera = options.interactive_camera,
    });
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
