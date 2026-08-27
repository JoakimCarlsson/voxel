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

pub const ray = @import("ray.zig");
pub const shapes = @import("shapes.zig");
pub const dda = @import("dda.zig");
pub const broadphase = @import("broadphase/broadphase.zig");
pub const narrowphase = @import("narrowphase/narrowphase.zig");
pub const manifold = @import("manifold/manifold.zig");
pub const island = @import("island.zig");
pub const solver = @import("solver/solver.zig");
pub const query = @import("query/query.zig");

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
    _ = std;
}
