//! What one `World.step` did, as counters.
//!
//! Every phase writes its own share, and `World.last` holds the most recent
//! one. `simulation/pipeline.zig` mirrors the counters worth watching over time into
//! `core/profile/profile.zig`.
//!
//! A "dropped" count is a budget decision surfaced as a number rather than an
//! error; see AGENTS.md invariant 4.
//!
//! Thread safety: plain data, written by the thread that owns the frame.
const std = @import("std");

const Stats = @This();

/// Frame index this describes.
frame: u64 = 0,
/// Live bodies after the step.
bodies: u32 = 0,
/// Of those, how many are dynamic.
dynamic: u32 = 0,
/// Dynamic bodies still simulating.
awake: u32 = 0,
/// Dynamic bodies asleep.
asleep: u32 = 0,
/// Manifold points solved, which is what reduction handed the solver.
contacts: u32 = 0,
/// Contacts generation produced, before reduction.
contacts_raw: u32 = 0,
/// Contacts discarded for exceeding `config.budget.contacts`.
contacts_dropped: u32 = 0,
/// Contact manifolds reduction produced.
manifolds: u32 = 0,
/// Of `contacts`, those on a plane group too small to reduce.
contacts_unreduced: u32 = 0,
/// Plane groups discarded, for exceeding `config.budget.manifolds` or for
/// having had every one of their points dropped. Not an error; see
/// AGENTS.md invariant 4.
manifolds_dropped: u32 = 0,
/// Manifold points discarded for exceeding
/// `config.budget.manifold_points`. Not an error; see AGENTS.md invariant 4.
manifold_points_dropped: u32 = 0,
/// Manifold points that inherited an impulse from the previous frame. A low
/// ratio on a settled scene means the contact set is unstable.
warm_started: u32 = 0,
/// Deepest penetration observed during the solve, in metres.
max_penetration: f32 = 0,
/// Bodies that came apart, including a static body promoted to dynamic.
splits: u32 = 0,
/// New dynamic bodies created by collapse.
fragments_created: u32 = 0,
/// Components that would have become bodies but were refused because
/// `config.budget.fragments` was reached. Their voxels stay attached to the
/// parent.
fragments_dropped: u32 = 0,
/// Voxels deleted rather than made into a body of their own, because the set
/// they belonged to was smaller than its material's
/// `fracture.min_fragment_voxels`. Collapse components and impact rubble both
/// count here.
dust_voxels: u32 = 0,
/// Contact sites the impact phase broke material at.
impact_sites: u32 = 0,
/// Voxels the impact phase removed across those sites.
impact_voxels: u32 = 0,
/// Sites that would have broken but were refused because
/// `config.budget.impacts` was reached. Their material stays intact. Not an
/// error; see AGENTS.md invariant 4.
impacts_dropped: u32 = 0,
/// Rubble bodies the impact phase threw off the material it broke.
debris_created: u32 = 0,
/// Chunks that came off the surface but were deleted rather than made into a
/// body, because `config.budget.impact_debris` or `config.budget.fragments`
/// was full. Their voxels are counted in `dust_voxels`. Not an error; see
/// AGENTS.md invariant 4.
debris_dropped: u32 = 0,
/// Voxels shed because their material cannot hold itself that far from
/// support. They leave as rubble, or as dust when too small for a body; see
/// `destruction/cohesion.zig`.
shed_voxels: u32 = 0,
/// Dynamic bodies the debris phase converted back to static geometry.
bodies_settled: u32 = 0,
/// Bodies absorbed into a sleeping neighbour and destroyed.
bodies_merged: u32 = 0,
/// Merge groups left for a later frame because `config.max_merges_per_frame`
/// was reached.
merges_deferred: u32 = 0,
/// Sensor overlap events recorded this frame, the length of
/// `World.sensor_events`.
sensor_events: u32 = 0,
/// Sensor overlaps that did not fit in `config.budget.sensor_events`. Not
/// an error; see AGENTS.md invariant 4.
sensor_events_dropped: u32 = 0,
/// Nodes in the BVH the index phase built.
bvh_nodes: u32 = 0,
/// Longest root-to-leaf path in that tree, in nodes.
bvh_depth: u32 = 0,

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a fresh frame's stats start at zero" {
    const stats: Stats = .{};
    try testing.expectEqual(@as(u64, 0), stats.frame);
    try testing.expectEqual(@as(u32, 0), stats.bodies);
    try testing.expectEqual(@as(u32, 0), stats.contacts);
    try testing.expectEqual(@as(f32, 0), stats.max_penetration);
}
