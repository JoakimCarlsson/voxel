//! The interactive mode: a window, the room and its wooden crates, the leaning
//! tower beside it, and a player who walks among them.
//!
//! `Demo` implements the seven hooks `runtime.run` requires. The window, the
//! device, the timestep and the overlay are the engine's; see
//! `runtime/runtime.zig`.
//!
//! `Demo` owns the entity store and hands the per-step hooks to `entities`,
//! which is where the dispatch over entity kinds lives.
//!
//! It also owns its camera: the player's eye. Its angles are the game's, turned
//! by the mouse; its position is written from the player's character each fixed
//! step.
//!
//! Windows only in practice. On a target with no window `runtime.native` is the
//! headless backend, which opens none.
const std = @import("std");
const v = @import("engine");
const runtime = @import("runtime");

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
    /// The tower, valid after `setup`. Held as an id for the same reason.
    tower: v.Body.Id = .none,
    /// The one camera this game owns: the player's eye. Its angles are the
    /// game's, written by `Player.look`; its position is written from the
    /// character's body every fixed step.
    eye_camera: v.view.Camera = options.interactive_camera,
    /// True while the topple key is held, so one press topples once.
    topple_edge: bool = false,

    pub fn setup(self: *Demo, world: *v.World) !void {
        self.room = try scenes.room(world);
        self.tower = try scenes.tower(world);
        _ = try scenes.tree(world);
        try scenes.crates(world);
        self.player = self.store.create(.{ .player = .{} }) orelse return error.EntityBudgetFull;

        const e = self.store.get(self.player).?;
        const body = try e.payload.player.spawn(world, options.player_spawn);
        try self.store.attach(self.gpa, self.player, body);
        e.on_body_lost = .orphan;
    }

    pub fn input(self: *Demo, world: *v.World, frame: runtime.Frame) !void {
        try self.topple(world, frame);
        const e = self.store.get(self.player) orelse return;
        switch (e.payload) {
            .player => |*p| try p.input(world, &self.eye_camera, frame),
        }
    }

    /// Where the player's character is looking from, or null before `setup`.
    fn eye(self: *Demo) ?v.math.Vec3 {
        const e = self.store.get(self.player) orelse return null;
        return switch (e.payload) {
            .player => |*p| p.eye(),
        };
    }

    pub fn cameras(self: *Demo) []const v.view.Camera {
        return (&self.eye_camera)[0..1];
    }

    pub fn update(self: *Demo, world: *v.World, dt: f32) !void {
        entities.update(self.store, world, dt);
        if (self.eye()) |at| self.eye_camera.pos = at;
    }

    pub fn postStep(self: *Demo, world: *v.World) !void {
        self.store.postStep(self.gpa, world);
    }

    pub fn drawUi(self: *Demo, target: *v.canvas.Canvas) void {
        const e = self.store.get(self.player);
        if (e) |ent| switch (ent.payload) {
            .player => |*p| p.drawBeam(target, self.eye_camera),
        };
        Player.drawCrosshair(target);
    }

    /// Cut the tower's base out on the press edge of `T`, so it comes down on
    /// the house.
    ///
    /// Errors: `error.OutOfMemory` from the cut.
    fn topple(self: *Demo, world: *v.World, frame: runtime.Frame) !void {
        if (!frame.input.isDown(.t)) {
            self.topple_edge = false;
            return;
        }
        if (self.topple_edge) return;
        self.topple_edge = true;
        _ = try scenes.toppleTower(world, self.tower);
    }
};

/// Open a window and run until it is closed or `Esc` is pressed.
///
/// Errors: platform and renderer open failures, and anything `World.step`
/// returns. A renderer failure is described on the way out.
pub fn run(gpa: std.mem.Allocator, io: std.Io, opts: options.Options) !void {
    log("controls", .{});
    log("  WASD          walk             mouse              look", .{});
    log("  arrows        look             space              jump", .{});
    log("  shift         run              left-click         throw a stone", .{});
    log("                                 right-click        cut with the beam", .{});
    log("                                 T                  topple the tower", .{});
    log("                                 P                  pause", .{});
    log("                                 F1                 toggle overlay", .{});
    log("                                 Esc                quit", .{});

    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var demo: Demo = .{ .gpa = gpa, .store = &store };
    var cfg: runtime.Config = .{
        .window = .{ .title = "voxel-destruction" },
        .ui_scale = opts.ui_scale,
        .vsync = opts.vsync,
        .pointer_lock = true,
    };
    if (opts.render_scale) |scale| cfg.render_scale = scale;
    try runtime.run(.native, Demo, &demo, gpa, io, cfg);
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
