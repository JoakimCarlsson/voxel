//! The interactive mode: a window, the room and its wooden crates, and a player
//! who can shoot them.
//!
//! `Demo` implements the five hooks `runtime.run` requires. The window, the
//! device, the timestep and the overlay are the engine's; see
//! `engine/src/runtime.zig`.
//!
//! `Demo` owns the entity store and hands the per-step hooks to `entities`,
//! which is where the dispatch over entity kinds lives.
//!
//! Windows only: `runtime` does not exist on other targets.
const std = @import("std");
const v = @import("voxel");

const entities = @import("../entities.zig");
const options = @import("../options.zig");
const scenes = @import("../scenes.zig");
const Player = @import("../Player.zig");

/// The game handed to `runtime.run`. See that module for when each hook runs.
const Demo = struct {
    gpa: std.mem.Allocator,
    /// Every entity in the scene. Borrowed: it outlives `runtime.run`.
    store: *entities.Store,
    /// The player, valid after `setup`.
    player: entities.Id = .none,
    /// The room, valid after `setup`. Held as an id, not a pointer: collapse
    /// creates and destroys bodies inside `World.step`.
    room: v.Body.Id = .none,

    pub fn setup(self: *Demo, world: *v.World) !void {
        self.room = try scenes.room(world);
        _ = try scenes.tree(world);
        try scenes.crates(world);
        self.player = self.store.create(.{ .player = .{} }) orelse return error.EntityBudgetFull;
    }

    pub fn input(
        self: *Demo,
        world: *v.World,
        cam: *v.view.Camera,
        frame: v.runtime.Frame,
    ) !void {
        const e = self.store.get(self.player) orelse return;
        switch (e.payload) {
            .player => |*p| try p.input(world, cam, frame),
            else => {},
        }
    }

    pub fn update(self: *Demo, world: *v.World, dt: f32) !void {
        entities.update(self.store, world, dt);
    }

    pub fn postStep(self: *Demo, world: *v.World) !void {
        self.store.postStep(self.gpa, world);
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
    log("  G             launch grenade   P                  pause", .{});
    log("  F1            toggle overlay   Esc                quit", .{});

    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var demo: Demo = .{ .gpa = gpa, .store = &store };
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
