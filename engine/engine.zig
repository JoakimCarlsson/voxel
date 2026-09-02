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
//!   assets                  binary prefab and level documents
//!   scene                   authored objects and prefab instances over `World`
//!   entities                compatibility alias for scene entities
//!   Character               a walking box a game drives over the voxels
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

pub const canvas = renderer.canvas;
pub const font = renderer.font;
pub const ui = renderer.ui;
pub const overlay = renderer.overlay;
/// World-space wireframes projected onto the debug layer.
pub const wireframe = renderer.wireframe;
/// The body registry drawn over the scene: bounds, centres of mass, velocities.
pub const bodies = renderer.bodies;
pub const Handle = handle.Handle;
pub const SlotMap = handle.SlotMap;

pub const config = @import("core").constants;
pub const material = @import("voxel").material;
pub const Chunk = @import("voxel").Chunk;
pub const Grid = @import("voxel").Grid;
pub const Body = physics.Body;
pub const edit = destruction.damage;
pub const connectivity = destruction.connectivity;
pub const physics = @import("physics");
pub const destruction = @import("destruction");
pub const assets = @import("assets");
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
pub const sim = @import("simulation");
pub const World = sim.World;
pub const SimWorld = sim.World;
pub const scene = @import("scene");
pub const SceneWorld = scene.SceneWorld;
pub const entities = scene.entities;
pub const Entities = scene.Entities;
pub const Character = sim.Character;
pub const vk = @import("gpu").vk;
pub const renderer = @import("renderer");
pub const view = renderer.view;
pub const Device = @import("gpu").Device;
pub const Swapchain = renderer.Swapchain;
pub const Staging = @import("gpu").Staging;
pub const Pipelines = renderer.Pipelines;
pub const passes = renderer.passes;
pub const Counters = renderer.Counters;
pub const offscreen = renderer.offscreen;
pub const Scene = renderer.Scene;
pub const Layer = renderer.Layer;
pub const Gpu = renderer.Gpu;
pub const NullRenderer = renderer.Null;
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
    _ = assets;
    _ = Bvh;
    _ = narrowphase;
    _ = manifold;
    _ = Contact;
    _ = query;
    _ = island;
    _ = solver;
    _ = sim;
    _ = World;
    _ = SimWorld;
    _ = scene;
    _ = SceneWorld;
    _ = entities;
    _ = Character;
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
