//! The interactive mode: a window, the room and its wooden crates, and a player
//! who can shoot them.
//!
//! `Demo` implements the seven hooks `runtime.run` requires. The window, the
//! device, the timestep and the overlay are the engine's; see
//! `engine/src/runtime.zig`.
//!
//! `Demo` owns the entity store and hands the per-step hooks to `entities`,
//! which is where the dispatch over entity kinds lives.
//!
//! It also owns its cameras. The engine has no opinion about where a scene is
//! viewed from, so the free-flying eye and the fixed overview both live here,
//! and `C` switches between them.
//!
//! Windows only in practice: `runtime.native` falls back to the headless
//! backend on a target with no window, which would open no window at all.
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
    /// The cameras this game owns: the player's eye, then a fixed overview of
    /// the whole scene.
    eyes: [2]v.view.Camera = .{ options.interactive_camera, options.overview_camera },
    /// Which of `eyes` is submitted for rendering.
    active_eye: usize = 0,
    /// True while the camera-switch key is held, so one press switches once.
    switch_edge: bool = false,

    pub fn setup(self: *Demo, world: *v.World) !void {
        self.room = try scenes.room(world);
        _ = try scenes.tree(world);
        try scenes.crates(world);
        self.player = self.store.create(.{ .player = .{} }) orelse return error.EntityBudgetFull;
    }

    pub fn input(self: *Demo, world: *v.World, frame: v.runtime.Frame) !void {
        self.switchEye(frame);
        const e = self.store.get(self.player) orelse return;
        switch (e.payload) {
            .player => |*p| try p.input(world, &self.eyes[0], frame),
            else => {},
        }
    }

    pub fn cameras(self: *Demo) []const v.view.Camera {
        return self.eyes[self.active_eye..][0..1];
    }

    pub fn update(self: *Demo, world: *v.World, dt: f32) !void {
        entities.update(self.store, world, dt);
    }

    pub fn postStep(self: *Demo, world: *v.World) !void {
        self.store.postStep(self.gpa, world);
    }

    /// The room's world box, and the ray and crater of the last shot.
    pub fn drawDebug(self: *Demo, world: *v.World, debug: *v.DebugDraw) void {
        if (world.get(self.room)) |body| {
            if (body.worldAabb()) |box| debug.aabb(box.min, box.max, room_box_color);
        }
        const e = self.store.get(self.player) orelse return;
        switch (e.payload) {
            .player => |*p| p.drawDebug(self.eyes[0], debug),
            else => {},
        }
    }

    pub fn drawUi(_: *Demo, target: *v.canvas.Canvas) void {
        Player.drawCrosshair(target);
    }

    /// Advance to the next owned camera on the press edge of `C`.
    fn switchEye(self: *Demo, frame: v.runtime.Frame) void {
        if (!frame.input.isDown(.c)) {
            self.switch_edge = false;
            return;
        }
        if (self.switch_edge) return;
        self.switch_edge = true;
        self.active_eye = (self.active_eye + 1) % self.eyes.len;
    }
};

/// Colour of the room's debug box, `0x00RRGGBB`.
const room_box_color: v.canvas.Color = 0x40c0ff;

/// Open a window and run until it is closed or `Esc` is pressed.
///
/// Errors: platform and renderer open failures, and anything `World.step`
/// returns. A renderer failure is described on the way out.
pub fn run(gpa: std.mem.Allocator, io: std.Io, opts: options.Options) !void {
    log("controls", .{});
    log("  WASD          move             mouse (hold left)  look", .{});
    log("  arrows        look             space / ctrl       up / down", .{});
    log("  shift         move faster      F or right-click   shoot", .{});
    log("  G             launch grenade   P                  pause", .{});
    log("  C             switch camera    F1                 toggle overlay", .{});
    log("  Esc           quit", .{});

    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var demo: Demo = .{ .gpa = gpa, .store = &store };
    try v.runtime.run(.native, Demo, &demo, gpa, io, .{
        .title = "voxel-destruction",
        .render_scale = opts.render_scale,
        .ui_scale = opts.ui_scale,
        .vsync = opts.vsync,
    });
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
