//! The host: brings the engine up, owns the frame loop, runs a game.
//!
//! `runtime` is a product, not part of the engine: it imports `engine` and
//! nothing else of it.
//!
//! This file is the module's curated public surface.
//!
//!   config       what to open and how to present
//!   backend      the platform and renderer types, chosen at compile time
//!   frame        what a game is handed each frame
//!   timestep     spending real time on fixed steps
//!   render_list  the game's cameras, paired with render settings
//!   ui_scale     the overlay's pixel scale for a window size
//!   loop         `run`, and the frame order it drives
//!
//! # Backends
//!
//! `run` takes a `Backend`, which names one platform type and one renderer
//! type. Both are comptime, so a backend missing a method is a compile error.
//! The two interfaces are in `platform/platform.zig` and
//! `renderer/renderer.zig`; both must stay comptime, per AGENTS.md invariant 23.
//!
//!     runtime.run(.native, Demo, &demo, gpa, io, cfg)     a window
//!     runtime.run(.headless, Demo, &demo, gpa, io, cfg)   no window, no driver
//!
//! # The game type
//!
//! `run` is generic over its `Game` parameter, which must declare six public
//! methods. They are resolved at compile time, so a missing or misspelled one is
//! a compile error rather than a silent no-op.
//!
//!     setup(*Game, *World) !void
//!         Called once, before the first frame, on a world with no bodies.
//!
//!     input(*Game, *World, Frame) !void
//!         Called once per frame, before any `World.step`. May move the game's
//!         cameras and edit voxels. Runs while paused.
//!
//!     cameras(*Game) []const view.Camera
//!         Called once per frame, after `input`. The cameras to render, in
//!         submission order; the last one is what reaches the window. Must
//!         return at least one. Views past `max_views` are dropped.
//!
//!     update(*Game, *World, f32) !void
//!         Called once per fixed step, immediately before that step. The `f32`
//!         is always `config.dt`. This is where entity update belongs: it runs
//!         at the simulation rate rather than the frame rate, and outside every
//!         `World.step` phase, so it may edit voxels and move bodies.
//!
//!     postStep(*Game, *World) !void
//!         Called once per fixed step, immediately after that step, for the
//!         bookkeeping a step forces: a body destroyed by fracture or absorbed
//!         by debris, and the entities that were pointing at it.
//!
//!     drawUi(*Game, *canvas.Canvas) void
//!         Called once per frame at window resolution, before the overlay. The
//!         canvas is premultiplied; see `Layer`.
//!
//! An unwanted hook still has to be declared; an empty body costs nothing.
//!
//! Thread safety: none.
const std = @import("std");

pub const config = @import("src/config.zig");
pub const backend = @import("src/backend.zig");
pub const frame = @import("src/frame.zig");
pub const timestep = @import("src/timestep.zig");
pub const render_list = @import("src/render_list.zig");
pub const ui_scale = @import("src/ui_scale.zig");
pub const loop = @import("src/loop.zig");

pub const Config = config.Config;
pub const Backend = backend.Backend;
pub const Frame = frame.Frame;

pub const max_frame_time = timestep.max_frame_time;
pub const max_steps_per_frame = timestep.max_steps_per_frame;
pub const max_views = render_list.max_views;

pub const run = loop.run;
pub const reportRendererError = loop.reportRendererError;

test "every runtime module is referenced, so its tests are in the test binary" {
    _ = config;
    _ = backend;
    _ = frame;
    _ = timestep;
    _ = render_list;
    _ = ui_scale;
    _ = loop;
    _ = std;
}
