//! The collapse phase: relabelling a dirty body and splitting off what no
//! longer holds itself up.
//!
//! Carving a body marks it dirty; the next step relabels its voxels into
//! 6-connected components -- see `destruction/connectivity.zig` -- and anything left
//! unanchored becomes a body of its own and falls.
//!
//! # Outcomes
//!
//! In order of precedence:
//!   - no components: the body is destroyed.
//!   - one component, unanchored, static, not settled: promoted to dynamic in
//!     place.
//!   - one component otherwise: nothing happens.
//!   - several components: the largest anchored one (or simply the largest, if
//!     none is anchored) keeps the body and its handle; each other becomes a
//!     new dynamic body, is deleted as dust, or is refused for budget. A static
//!     body whose kept component is unanchored is promoted in the same pass.
//!
//! Neither promotion touches a body with `Body.settled` set; see AGENTS.md
//! invariant 17.
//!
//! # Fragments
//!
//! A new fragment inherits the parent's orientation and voxel coordinates, and
//! its velocity is the parent's velocity at the fragment's centre of mass, so
//! nothing moves or accelerates at the moment of the split. It is refreshed
//! before the phase returns, so it leaves with every derived field populated,
//! including the bounds cache.
//!
//! The kept component keeps the parent's handle, so an entity follows its body
//! through a split; see `docs/entities.md`.
//!
//! Because collapse creates and destroys bodies mid-frame, a `*Body` taken
//! before a step may dangle after it; see AGENTS.md invariant 1.
//!
//! # Cohesion
//!
//! Before the relabel, `cohesion` decides what the body's materials can still
//! hold up at this distance from their support, and whatever they cannot comes
//! away as rubble. That is what makes foliage tear off a cut branch where stone
//! of the same reach holds; see `destruction/cohesion.zig`.
//!
//! Errors: `error.OutOfMemory`. Complexity: O(solid voxels of the body).
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("core").constants;
const cohesion = @import("cohesion.zig");
const connectivity = @import("connectivity.zig");
const material = @import("voxel").material;
const profile = @import("core").profile;
const Body = @import("physics").Body;
const Grid = @import("voxel").Grid;
const IVec3 = @import("core").math.IVec3;
const Stats = @import("core").Stats;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

/// Relabel one body's components and split off those that are unsupported.
pub fn collapse(world: *World, id: Body.Id, scratch: *Scratch, stats: *Stats) !void {
    const zone = profile.begin(.collapse);
    defer zone.end();

    try shed(world, id, scratch, stats);

    const body = world.bodies.get(id) orelse return;

    var labeling = try connectivity.label(
        world.gpa,
        &body.grid,
        connectivity.BelowHeight{ .y = body.anchor_below },
    );
    defer labeling.deinit(world.gpa);

    if (labeling.components.items.len == 0) {
        world.removeBody(id);
        return;
    }

    if (labeling.components.items.len == 1) {
        if (!labeling.components.items[0].anchored and body.kind == .static and !body.settled) {
            body.kind = .dynamic;
            body.dirty = true;
            body.wake();
            stats.splits += 1;
        }
        return;
    }

    stats.splits += 1;

    const keep = labeling.largestAnchored() orelse largest(&labeling);
    const keep_anchored = labeling.components.items[keep].anchored;

    for (labeling.components.items, 0..) |*comp, i| {
        if (i == keep) continue;

        if (comp.size() < dustThreshold(&body.grid, comp.voxels.items)) {
            for (comp.voxels.items) |v| _ = body.grid.clear(v);
            stats.dust_voxels += comp.size();
            body.dirty = true;
            continue;
        }

        if (world.dynamicCount() >= config.budget.fragments) {
            stats.fragments_dropped += 1;
            continue;
        }

        try splitOff(world, id, comp, stats);
    }

    const kept = world.bodies.get(id) orelse return;
    if (kept.grid.isEmpty()) {
        world.removeBody(id);
        return;
    }
    if (kept.kind == .static and !keep_anchored and !kept.settled) {
        kept.kind = .dynamic;
        kept.wake();
    }
}

/// Break off whatever `id`'s materials cannot hold where it is.
///
/// The shed voxels leave as one rubble body, marked dirty, so the relabel that
/// follows in this same call sees the hole and the next frame's collapse splits
/// the rubble into its own components. Too little to be a body, or no budget for
/// one, and they are dust instead.
///
/// A body with no anchored voxel sheds nothing; see `cohesion`.
///
/// Errors: `error.OutOfMemory`.
fn shed(world: *World, id: Body.Id, scratch: *Scratch, stats: *Stats) !void {
    const body = world.bodies.get(id) orelse return;
    try cohesion.unsupported(world.gpa, &body.grid, body.anchor_below, &scratch.shed);
    const loose = scratch.shed.items;
    if (loose.len == 0) return;

    stats.shed_voxels += @intCast(loose.len);

    const too_small = loose.len < dustThreshold(&body.grid, loose);
    if (too_small or world.dynamicCount() >= config.budget.fragments) {
        for (loose) |v| _ = body.grid.clear(v);
        body.dirty = true;
        stats.dust_voxels += @intCast(loose.len);
        return;
    }

    const rubble_id = try detach(world, id, loose);
    world.bodies.get(rubble_id).?.dirty = true;
    stats.fragments_created += 1;
}

/// Move `voxels` out of body `id` into a new dynamic body of their own.
///
///   id:     the body they currently belong to
///   voxels: coordinates in `id`'s lattice; any that are already air are skipped
///
/// The new body inherits the parent's orientation, lattice and centre-of-mass
/// reference, so nothing moves in the world, and leaves with the parent's
/// velocity at its own centre of mass. It is awake, refreshed, and clean.
///
/// Returns the new body's handle. The caller is responsible for the dynamic
/// budget: this does not check it, and does not touch `Stats`.
///
/// Re-resolves the parent after creating the body, because `World.addBody` may
/// move what a `*Body` points at; see AGENTS.md invariant 1.
///
/// Errors: `error.OutOfMemory`, growing the new body's grid.
pub fn detach(world: *World, id: Body.Id, voxels: []const IVec3) !Body.Id {
    const frag_id = try world.addBody(.dynamic);
    const frag = world.bodies.get(frag_id).?;
    const parent = world.bodies.get(id).?;
    frag.pos = parent.pos;
    frag.rot = parent.rot;
    frag.com = parent.com;

    for (voxels) |v| {
        const mat = parent.grid.at(v);
        if (mat == material.air) continue;
        _ = try frag.grid.set(world.gpa, v, mat);
        _ = parent.grid.clear(v);
    }

    frag.recomputeMass();
    frag.vel = parent.velocityAt(frag.pos);
    frag.omega = parent.omega;
    frag.wake();
    frag.dirty = true;
    try frag.refresh(world.gpa);

    parent.dirty = true;
    return frag_id;
}

/// Move `comp`'s voxels out of body `id` into a new dynamic body.
///
/// Errors: `error.OutOfMemory`.
fn splitOff(world: *World, id: Body.Id, comp: *const connectivity.Component, stats: *Stats) !void {
    _ = try detach(world, id, comp.voxels.items);
    stats.fragments_created += 1;
}

/// Voxel count below which a set of `voxels` of `grid` is dust rather than a
/// body of its own.
///
/// A set may mix materials, and the threshold is the smallest of those present,
/// so a set holding any wood survives at wood's threshold. The materials are
/// only inspected when the set is small enough for the answer to matter, so a
/// large one costs one comparison.
pub fn dustThreshold(grid: *const Grid, voxels: []const IVec3) u32 {
    if (voxels.len >= material.fracture.max_dust_threshold) return material.fracture.max_dust_threshold;
    var least: u32 = material.fracture.max_dust_threshold;
    for (voxels) |v| least = @min(least, material.fracture.dustThreshold(grid.at(v)));
    return least;
}

/// Index of the component with the most voxels. Asserts there is at least one.
fn largest(labeling: *const connectivity.Labeling) usize {
    var best: usize = 0;
    for (labeling.components.items, 0..) |c, i| {
        if (c.voxels.items.len > labeling.components.items[best].voxels.items.len) best = i;
    }
    return best;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;
const edit = @import("damage.zig");
const Contact = @import("physics").Contact;

const Vec3 = math.Vec3;
