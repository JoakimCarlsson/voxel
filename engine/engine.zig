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
//!   connectivity            component labelling, used by collapse
//!   Bvh                     the spatial index over body boxes
//!   contacts, solver        collision and the contact solver
//!   query                   CPU raycast, sweep and overlap queries
//!   renderer                the renderer seam: what is above it and below it
//!   view, Scene, Layer      above the seam: cameras, packing, the UI surface
//!   Device, Swapchain       below it: context, presentation, uploads,
//!   Staging, Pipelines      pipelines, pass recording, device counters,
//!   passes, Counters        offscreen readback, and the frame that drives them
//!   offscreen, Gpu, Null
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

pub const core = @import("core");
pub const voxel = @import("voxel");
pub const gpu = @import("gpu");
pub const jobs = @import("jobs");
pub const math = core.math;
pub const handle = @import("core").containers;
pub const profile = @import("core").profile;

pub const canvas = @import("src/renderer/debug/canvas.zig");
pub const font = @import("src/renderer/debug/font.zig");
pub const ui = @import("src/renderer/debug/ui.zig");
pub const overlay = @import("src/renderer/debug/overlay.zig");
/// World-space wireframes projected onto the debug layer.
pub const wireframe = @import("src/renderer/debug/wireframe.zig");
/// The body registry drawn over the scene: bounds, centres of mass, velocities.
pub const bodies = @import("src/renderer/debug/bodies.zig");
pub const Handle = handle.Handle;
pub const SlotMap = handle.SlotMap;

pub const config = @import("core").constants;
pub const material = @import("voxel").material;
pub const Chunk = @import("voxel").Chunk;
pub const Grid = @import("voxel").Grid;
pub const Body = @import("src/physics/body/rigid_body.zig");
pub const edit = @import("src/destruction/damage.zig");
pub const connectivity = @import("src/destruction/connectivity.zig");
pub const physics = @import("src/physics/physics.zig");
pub const broadphase = physics.broadphase;
pub const Bvh = physics.Bvh;
pub const ray = physics.ray;
pub const shapes = physics.shapes;
pub const dda = physics.dda;
pub const narrowphase = physics.narrowphase;
pub const manifold = physics.manifold;
pub const Contact = physics.Contact;
pub const query = physics.query;
pub const island = physics.island;
pub const solver = physics.solver;
pub const sim = @import("src/simulation/simulation.zig");
pub const World = sim.World;
pub const entities = @import("src/simulation/entities.zig");
pub const Entities = entities.Entities;
pub const vk = @import("gpu").vk;
pub const renderer = @import("src/renderer/renderer.zig");
pub const view = @import("src/renderer/camera.zig");
pub const Device = @import("gpu").Device;
pub const Swapchain = @import("src/renderer/vulkan/swapchain.zig");
pub const Staging = @import("gpu").Staging;
pub const Pipelines = @import("src/renderer/vulkan/pipelines.zig");
pub const passes = @import("src/renderer/vulkan/passes.zig");
pub const Counters = @import("src/renderer/debug/counters.zig");
pub const offscreen = @import("src/renderer/debug/offscreen.zig");
pub const Scene = @import("src/renderer/render_world.zig");
pub const Layer = @import("src/renderer/debug/layer.zig");
pub const Gpu = @import("src/renderer/vulkan/backend.zig");
pub const NullRenderer = @import("src/renderer/vulkan/null.zig");
pub const platform = @import("platform");
pub const Headless = platform.Headless;
pub const window = platform.Window;

test "every engine module is referenced, so its tests are in the test binary" {
    _ = core;
    _ = voxel;
    _ = gpu;
    _ = jobs;
    _ = math;
    _ = handle;
    _ = profile;
    _ = canvas;
    _ = font;
    _ = ui;
    _ = overlay;
    _ = wireframe;
    _ = bodies;
    _ = config;
    _ = material;
    _ = Chunk;
    _ = Grid;
    _ = Body;
    _ = edit;
    _ = connectivity;
    _ = physics;
    _ = Bvh;
    _ = narrowphase;
    _ = manifold;
    _ = Contact;
    _ = query;
    _ = island;
    _ = solver;
    _ = sim;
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
    _ = Scene;
    _ = Layer;
    _ = Gpu;
    _ = NullRenderer;
    _ = platform;
    _ = Headless;
    _ = window;
}
