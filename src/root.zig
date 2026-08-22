//! voxel-destruction: a voxel destruction engine.
//!
//! Architecture notes that the code assumes and does not re-explain:
//!
//!  * The scene is a set of voxel `Body`s, each a sparse-chunked dense material
//!    grid with its own transform. There is no global octree.
//!  * All chunks are the same size, so they come from a `MemoryPool` free list.
//!    Sparsity is chunk allocation, not node structure.
//!  * References to bodies are generational `Handle`s, never pointers. Bodies
//!    are created and destroyed every frame by destruction; pointers would be
//!    stale within one frame.
//!  * Every frame-loop budget is preallocated in `World.init`. The frame loop
//!    does not allocate and does not return errors. Running out of fragments is
//!    a design decision (recycle/merge), not `error.OutOfMemory`.

pub const math = @import("math.zig");
pub const handle = @import("core/handle.zig");
pub const profile = @import("core/profile.zig");

pub const canvas = @import("ui/canvas.zig");
pub const font = @import("ui/font.zig");
pub const ui = @import("ui/ui.zig");
pub const overlay = @import("ui/overlay.zig");
pub const Handle = handle.Handle;
pub const SlotMap = handle.SlotMap;

pub const config = @import("config.zig");
pub const material = @import("voxel/material.zig");
pub const Chunk = @import("voxel/Chunk.zig");
pub const Grid = @import("voxel/Grid.zig");
pub const Body = @import("voxel/Body.zig");
pub const edit = @import("voxel/edit.zig");
pub const connectivity = @import("voxel/connectivity.zig");
pub const contacts = @import("physics/contacts.zig");
pub const solver = @import("physics/solver.zig");
pub const greedy = @import("mesh/greedy.zig");
pub const World = @import("World.zig");
pub const obj = @import("io/obj.zig");
pub const png = @import("io/png.zig");
pub const raymarch = @import("render/raymarch.zig");
/// Win32 only. `void` elsewhere, so the engine still builds on other targets.
pub const window = if (@import("builtin").os.tag == .windows)
    @import("render/window.zig")
else
    void;

test {
    // 0.16 dropped refAllDeclsRecursive; reference each module explicitly so
    // its tests are pulled into the test binary.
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
    _ = contacts;
    _ = solver;
    _ = greedy;
    _ = World;
    _ = obj;
    _ = png;
    _ = raymarch;
    _ = window;
}
