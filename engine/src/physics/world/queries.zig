//! CPU spatial queries against a body registry.
//!
//! The five entry points -- `raycast`, `raycastAll`, `sweep`, `overlapAabb` and
//! `overlapSphere` -- are re-exported here; each contract is in the file that
//! implements it.
//!
//!   filter      what a query may hit, how closely, and what it reports
//!   candidates  the body-candidate step every query goes through
//!   raycast     nearest hit and all hits along a segment
//!   sweep       first time of impact of a shape pushed along a segment
//!   overlap     the bodies inside a volume, and whether two bodies touch
//!
//! `World` wraps all five and is what a game calls.
//!
//! Every entry point takes the broadphase tree beside the registry. It must
//! describe the bodies in their current pose; `World`'s wrappers rebuild it when
//! it does not.
//!
//! # When a query is legal
//!
//! Never inside a `World.step` phase; `World`'s wrappers assert it. Call one
//! from the game's `input` hook, from the entity update hook, or anywhere else
//! between steps. See AGENTS.md invariant 18.
//!
//! Units: metres, world space, right-handed with +Y up.
//!
//! Allocation: none. Single-hit queries return an optional by value; multi-hit
//! queries fill a caller-provided slice and report what did not fit in
//! `Results.dropped`, which is also counted as `query_results_dropped`. A full
//! slice is not an error; see AGENTS.md invariant 4.
//!
//! Thread safety: none.
const std = @import("std");

pub const filter = @import("filter.zig");
pub const candidates = @import("candidates.zig");
pub const raycast_mod = @import("raycast.zig");
pub const sweep_mod = @import("sweep.zig");
pub const overlap_mod = @import("overlap.zig");

pub const Filter = filter.Filter;
pub const Hit = filter.Hit;
pub const Kinds = filter.Kinds;
pub const Overlap = filter.Overlap;
pub const Precision = filter.Precision;
pub const Results = filter.Results;

pub const Ray = @import("core").ray.Ray;
pub const Shape = @import("../collision/shapes.zig").Shape;

pub const raycast = raycast_mod.raycast;
pub const raycastAll = raycast_mod.raycastAll;
pub const sweep = sweep_mod.sweep;
pub const overlapAabb = overlap_mod.overlapAabb;
pub const overlapSphere = overlap_mod.overlapSphere;
pub const bodiesOverlap = overlap_mod.bodiesOverlap;

test "every query module is referenced, so its tests are in the test binary" {
    _ = filter;
    _ = candidates;
    _ = raycast_mod;
    _ = sweep_mod;
    _ = overlap_mod;
    _ = std;
}
