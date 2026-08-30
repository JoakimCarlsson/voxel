//! The physics stack, bottom to top.
//!
//!   ray, shapes, dda    geometry: a ray and a box, a shape and a volume, and
//!                       the mip-skipping lattice walk both descend through
//!   broadphase          the BVH over body boxes, and the pairs it offers
//!   narrowphase         voxel against voxel, producing this frame's contacts
//!   manifold            coalescing those contacts per plane, and warm starting
//!   island              partitioning the manifold points into independent sets
//!   solver              substepped sequential impulses over those sets
//!   query               raycast, sweep and overlap, for everything else
//!
//! `sim/` drives the first six in that order once per fixed step; `query` is the
//! one part a game calls directly, through `World`.
//!
//! Nothing here owns a body registry: every entry point takes the bodies and the
//! broadphase tree as parameters.
//!
//! Units: metres, seconds, kilograms, radians. Right-handed, +Y up.
//!
//! Thread safety: none, unless a module's own header says otherwise. The
//! exceptions are `narrowphase.generateParallel`, `solver.stepThreaded` and the
//! `island.Set` they read.
const std = @import("std");

pub const ray = @import("core").ray;
pub const shapes = @import("collision/shapes.zig");
pub const dda = @import("voxel").dda;
pub const broadphase = @import("collision/broadphase/broadphase.zig");
pub const narrowphase = @import("collision/narrowphase/narrowphase.zig");
pub const manifold = @import("collision/manifold/manifold.zig");
pub const island = @import("dynamics/island.zig");
pub const solver = @import("solver/solver.zig");
pub const query = @import("world/queries.zig");
pub const index = @import("world/broadphase_index.zig");
pub const constraints = @import("constraints/contact_constraint.zig");

/// The body registry and the contact graph. See `world/world.zig`.
pub const World = @import("world/world.zig");
/// One rigid body: a voxel region plus transform, velocity and mass.
pub const Body = @import("body/rigid_body.zig");
pub const mass = @import("mass/mass.zig");

pub const Bvh = broadphase.Bvh;
pub const Contact = narrowphase.Contact;
pub const Ray = ray.Ray;
pub const Shape = shapes.Shape;

test "every physics module is referenced, so its tests are in the test binary" {
    _ = ray;
    _ = shapes;
    _ = dda;
    _ = broadphase;
    _ = narrowphase;
    _ = manifold;
    _ = island;
    _ = solver;
    _ = query;
    _ = index;
    _ = World;
    _ = Body;
    _ = mass;
    _ = constraints;
    _ = std;
}
