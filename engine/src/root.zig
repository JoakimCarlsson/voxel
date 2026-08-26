//! voxel-destruction: a voxel destruction engine.
//!
//! This is the public surface of the engine. Everything below is re-exported
//! from here, so a consumer writes `@import("voxel").World` and nothing else.
//!
//! # Getting started
//!
//!     var world = try v.World.init(gpa);
//!     defer world.deinit();
//!
//!     const id = try world.addBody(.static);
//!     _ = try v.edit.fillBox(world.gpa, world.get(id).?, lo, hi, v.material.concrete);
//!     try world.get(id).?.refresh(world.gpa);
//!
//!     _ = world.carveSphere(point, radius);
//!     _ = try world.step();
//!
//! # Layout
//!
//!   config, math            constants and vector types
//!   handle, profile         generational handles, instrumentation
//!   Chunk, Grid, Body       voxel storage and rigid bodies
//!   material, edit          material table and its property groups, voxel edits
//!   connectivity, stress    component labelling and the load solve, both
//!                           used by collapse
//!   Bvh                     the spatial index over body boxes
//!   contacts, solver        collision and the contact solver
//!   query                   CPU raycast, sweep and overlap queries
//!   renderer                the renderer seam: what is above it and below it
//!   view, Scene, Layer      above the seam: cameras, packing, the UI surface
//!   DebugDraw               above the seam: world-space debug geometry
//!   Device, Swapchain       below it: context, presentation, uploads,
//!   Staging, Pipelines      pipelines, pass recording, device counters,
//!   passes, Counters        offscreen readback, and the frame that drives them
//!   offscreen, golden,
//!   Gpu, Null
//!   platform, window        the platform seam, and the Win32 window
//!   Headless                the null platform: no window, no input
//!   runtime                 the frame loop, which calls into a game
//!   canvas, font, ui, overlay   immediate-mode debug UI
//!   World                   owns the bodies and runs the frame
//!   entities                players, projectiles and triggers, above `World`
//!
//! # Conventions
//!
//! Metres, seconds, kilograms, radians. Right-handed, +Y up. Allocators are
//! passed explicitly and never stored globally, with one exception: `profile`,
//! which is process-wide instrumentation.
//!
//! Nothing here is thread-safe unless its own documentation says so.

pub const math = @import("core/math.zig");
pub const handle = @import("core/handle.zig");
pub const profile = @import("core/profile.zig");

pub const canvas = @import("ui/canvas.zig");
pub const font = @import("ui/font.zig");
pub const ui = @import("ui/ui.zig");
pub const overlay = @import("ui/overlay.zig");
pub const Handle = handle.Handle;
pub const SlotMap = handle.SlotMap;

pub const config = @import("core/config.zig");
pub const material = @import("voxel/material.zig");
pub const Chunk = @import("voxel/Chunk.zig");
pub const Grid = @import("voxel/Grid.zig");
pub const Body = @import("voxel/Body.zig");
pub const edit = @import("voxel/edit.zig");
pub const connectivity = @import("voxel/connectivity.zig");
pub const stress = @import("voxel/stress.zig");
pub const Bvh = @import("physics/Bvh.zig");
pub const contacts = @import("physics/contacts.zig");
pub const query = @import("physics/query.zig");
pub const islands = @import("physics/islands.zig");
pub const solver = @import("physics/solver.zig");
pub const World = @import("World.zig");
pub const entities = @import("entity/entities.zig");
pub const Entities = entities.Entities;
pub const vk = @import("render/vk.zig");
pub const renderer = @import("render/renderer.zig");
pub const view = @import("render/view.zig");
pub const Device = @import("render/Device.zig");
pub const Swapchain = @import("render/Swapchain.zig");
pub const Staging = @import("render/Staging.zig");
pub const Pipelines = @import("render/Pipelines.zig");
pub const passes = @import("render/passes.zig");
pub const Counters = @import("render/Counters.zig");
pub const offscreen = @import("render/offscreen.zig");
pub const golden = @import("render/golden.zig");
pub const Scene = @import("render/Scene.zig");
pub const Layer = @import("render/Layer.zig");
pub const DebugDraw = @import("render/DebugDraw.zig");
pub const Gpu = @import("render/Gpu.zig");
pub const NullRenderer = @import("render/Null.zig");
pub const platform = @import("platform/platform.zig");
pub const Headless = @import("platform/Headless.zig");
/// Win32 only. `void` elsewhere, so the engine still builds on other targets;
/// `Headless` is the platform that does exist everywhere.
pub const window = if (@import("builtin").os.tag == .windows)
    @import("platform/window.zig")
else
    void;
/// The frame loop. Portable: its platform and renderer are comptime
/// parameters, and `runtime.native` falls back to `runtime.headless` on a
/// target with no window.
pub const runtime = @import("runtime.zig");

test "every engine module is referenced, so its tests are in the test binary" {
    _ = math;
    _ = handle;
    _ = profile;
    _ = canvas;
    _ = font;
    _ = ui;
    _ = overlay;
    _ = config;
    _ = material;
    _ = Chunk;
    _ = Grid;
    _ = Body;
    _ = edit;
    _ = connectivity;
    _ = stress;
    _ = Bvh;
    _ = contacts;
    _ = query;
    _ = islands;
    _ = solver;
    _ = World;
    _ = entities;
    _ = vk;
    _ = renderer;
    _ = view;
    _ = Device;
    _ = Swapchain;
    _ = Staging;
    _ = Pipelines;
    _ = passes;
    _ = Counters;
    _ = offscreen;
    _ = golden;
    _ = Scene;
    _ = Layer;
    _ = DebugDraw;
    _ = Gpu;
    _ = NullRenderer;
    _ = platform;
    _ = Headless;
    _ = window;
    _ = runtime;
}
