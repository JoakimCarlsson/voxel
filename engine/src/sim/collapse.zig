//! The collapse phase: relabelling a dirty body and splitting off what no
//! longer holds itself up.
//!
//! Carving a body marks it dirty; the next step relabels its voxels into
//! 6-connected components -- see `voxel/connectivity.zig` -- and anything left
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
//! Errors: `error.OutOfMemory`. Complexity: O(solid voxels of the body).
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("../core/config.zig");
const connectivity = @import("../voxel/connectivity.zig");
const material = @import("../voxel/material.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");
const Stats = @import("Stats.zig");
const World = @import("World.zig");

/// Relabel one body's components and split off those that are unsupported.
pub fn collapse(world: *World, id: Body.Id, stats: *Stats) !void {
    const zone = profile.begin(.collapse);
    defer zone.end();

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

        if (comp.size() < dustThreshold(body, comp)) {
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

/// Move `comp`'s voxels out of body `id` into a new dynamic body.
///
/// Errors: `error.OutOfMemory`.
fn splitOff(world: *World, id: Body.Id, comp: *const connectivity.Component, stats: *Stats) !void {
    const frag_id = try world.addBody(.dynamic);
    const frag = world.bodies.get(frag_id).?;
    const parent = world.bodies.get(id).?;
    frag.pos = parent.pos;
    frag.rot = parent.rot;
    frag.com = parent.com;

    for (comp.voxels.items) |v| {
        const mat = parent.grid.at(v);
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
    stats.fragments_created += 1;
}

/// Voxel count below which `comp` is dust rather than a fragment.
///
/// A component may mix materials, and the threshold is the smallest of those
/// present, so a component holding any wood survives at wood's threshold. The
/// materials are only inspected when the component is small enough for the
/// answer to matter, so a large fragment costs one comparison.
fn dustThreshold(body: *const Body, comp: *const connectivity.Component) u32 {
    if (comp.size() >= material.fracture.max_dust_threshold) return material.fracture.max_dust_threshold;
    var least: u32 = material.fracture.max_dust_threshold;
    for (comp.voxels.items) |v| least = @min(least, material.fracture.dustThreshold(body.grid.at(v)));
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
const math = @import("../core/math.zig");
const edit = @import("../voxel/edit.zig");
const Contact = @import("../physics/narrowphase/Contact.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "cutting a column in half drops the top as a new dynamic body" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }

    const body = w.get(id).?;
    const cut_at = body.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    const before_bodies = w.bodies.count();
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expectEqual(before_bodies + 1, w.bodies.count());

    const base = w.get(id).?;
    try testing.expectEqual(Body.Kind.static, base.kind);
    try testing.expect(base.grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!base.grid.isSolid(IVec3.init(0, 19, 0)));

    var found: ?*Body = null;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) found = e.ptr;
    }
    try testing.expect(found != null);
    try testing.expect(found.?.grid.isSolid(IVec3.init(0, 19, 0)));
    try testing.expect(found.?.inv_mass > 0);
}

test "the severed top actually falls" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }
    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 12, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);
    _ = try w.step();

    var frag: Body.Id = .none;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) frag = e.id;
    }
    try testing.expect(!frag.isNone());
    const start_y = w.get(frag).?.pos.y;

    for (0..60) |_| _ = try w.step();

    const end_y = w.get(frag).?.pos.y;
    try testing.expect(end_y < start_y - 0.1);
}

test "an unanchored body topples as a whole instead of hanging" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 30, 0), IVec3.init(5, 33, 5), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    _ = try w.step();
    try testing.expectEqual(Body.Kind.dynamic, w.get(id).?.kind);
    try testing.expect(w.get(id).?.inv_mass > 0);
}

test "tiny fragments become dust instead of bodies" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
        _ = try body.grid.set(w.gpa, IVec3.init(20, 20, 20), material.concrete);
        _ = try body.grid.set(w.gpa, IVec3.init(25, 25, 25), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 2), stats.dust_voxels);
    try testing.expectEqual(@as(u32, 0), stats.fragments_created);
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(20, 20, 20)));
    try testing.expect(w.get(id).?.grid.isSolid(IVec3.init(0, 0, 0)));
}

test "a material with a lower dust threshold survives where concrete does not" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(20, 20, 20), IVec3.init(21, 20, 20), material.concrete);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(30, 30, 30), IVec3.init(31, 30, 30), material.wood);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 2), stats.dust_voxels);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(20, 20, 20)));
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(30, 30, 30)));
}

test "a body carved to nothing is removed" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(2, 2, 2), material.concrete);
        try body.refresh(w.gpa);
    }

    _ = w.carveSphere(w.get(id).?.voxelCenterWorld(IVec3.init(1, 1, 1)), 1.0);
    _ = try w.step();

    try testing.expect(w.get(id) == null);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "splitting preserves total voxel count" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 25, 5), material.concrete);
        try body.refresh(w.gpa);
    }

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(3, 13, 3));
    const carved = w.carveSphere(cut_at, 5.0 * config.voxel_size);
    const before: u64 = 6 * 26 * 6;

    const stats = try w.step();

    var total: u64 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| total += e.ptr.grid.solid;

    try testing.expectEqual(before, total + carved + stats.dust_voxels);
}

test "fragments keep their world position across the split" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        body.pos = Vec3.init(4, 1, -2);
        body.rot = math.Quat.fromAxisAngle(Vec3.init(0.2, 1, 0.1), 0.6);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }

    const probe = IVec3.init(1, 18, 1);
    const before = w.get(id).?.voxelCenterWorld(probe);

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    var stats: Stats = .{};
    {
        var dirty_ids: std.ArrayList(Body.Id) = .empty;
        defer dirty_ids.deinit(w.gpa);
        var it = w.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try dirty_ids.append(w.gpa, e.id);
        }
        for (dirty_ids.items) |i| try collapse(&w, i, &stats);
    }
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);

    var frag: ?*Body = null;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) frag = e.ptr;
    }
    const after = frag.?.voxelCenterWorld(probe);
    try testing.expect(before.eqlApprox(after, 1e-4));
}

test "a fragment collapse split off carries no identity from before the split" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const bar = try w.addBody(.dynamic);
    _ = try edit.fillBox(w.gpa, w.get(bar).?, IVec3.init(0, 0, 0), IVec3.init(11, 1, 1), material.concrete);
    w.get(bar).?.pos = Vec3.init(0, 0.2, 0);

    for (0..20) |_| _ = try w.step();
    try testing.expect(w.last.warm_started > 0);

    var before: std.ArrayList(Contact.PointId) = .empty;
    defer before.deinit(testing.allocator);
    try before.appendSlice(testing.allocator, w.manifolds.points.slice().items(.id));
    try testing.expect(before.items.len > 0);

    const bodies_before = w.bodies.count();
    _ = w.carveSphere(w.get(bar).?.voxelCenterWorld(IVec3.init(6, 0, 0)), 0.16);
    const split = try w.step();
    try testing.expect(split.fragments_created > 0);
    try testing.expect(w.bodies.count() > bodies_before);

    var fresh: u32 = 0;
    for (w.manifolds.points.slice().items(.id)) |id| {
        if (id.a.eql(bar)) continue;
        fresh += 1;
        for (before.items) |was| try testing.expect(!std.meta.eql(was, id));
    }
    try testing.expect(fresh > 0);
}
