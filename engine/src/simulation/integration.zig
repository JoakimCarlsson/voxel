//! Tests that drive a whole frame.
//!
//! A phase whose test needs `World.step` is testing the pipeline, not itself,
//! so it lives here: `simulation` is the layer that owns the frame, and a
//! phase module below it cannot reach back up to build a world.
//!
//! Thread safety: none.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const config = core.constants;
const math = core.math;
const material = voxel.material;
const Stats = core.Stats;

const World = @import("world.zig");
const Body = @import("physics").Body;
const index = @import("physics").index;
const collapse_mod = @import("destruction").fracture;
const merge_mod = @import("destruction").merge;
const settle_mod = @import("destruction").settle;
const support_mod = @import("destruction").support;
const rubble_mod = @import("destruction").rubble;
const Contact = @import("physics").Contact;

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;
const testing = std.testing;

test "a fast voxel body cannot cross a one voxel wall in one frame" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const wall = try w.addBody(.static);
    {
        const body = w.get(wall).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.init(-5, -5, 0), IVec3.init(5, 5, 0), material.steel);
        try body.refresh(w.gpa);
    }

    const stone = try w.addBody(.dynamic);
    {
        const body = w.get(stone).?;
        _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.stone);
        try body.refresh(w.gpa);
        body.pos = Vec3.init(0, 0, 0.55);
        body.vel = Vec3.init(0, 0, -22);
        body.anchorSleepTest();
    }

    const wall_front = w.get(wall).?.worldAabb().?.max.z;
    try testing.expect(w.get(stone).?.worldAabb().?.min.z > wall_front);
    _ = try w.step();
    try testing.expect(w.get(stone).?.worldAabb().?.min.z >= wall_front - 1e-4);
}

test "cutting a column in half drops the top as a new dynamic body" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }

    const body = w.get(id).?;
    const cut_at = body.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    const before_bodies = w.physics.bodies.count();
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expectEqual(before_bodies + 1, w.physics.bodies.count());

    const base = w.get(id).?;
    try testing.expectEqual(Body.Kind.static, base.kind);
    try testing.expect(base.grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!base.grid.isSolid(IVec3.init(0, 19, 0)));

    var found: ?*Body = null;
    var it = w.physics.bodies.iterator();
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }
    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 12, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);
    _ = try w.step();

    var frag: Body.Id = .none;
    var it = w.physics.bodies.iterator();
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 30, 0), IVec3.init(5, 33, 5), material.concrete);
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
        _ = try body.fillBox(w.gpa, IVec3.init(20, 20, 20), IVec3.init(21, 20, 20), material.concrete);
        _ = try body.fillBox(w.gpa, IVec3.init(30, 30, 30), IVec3.init(31, 30, 30), material.wood);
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(2, 2, 2), material.concrete);
        try body.refresh(w.gpa);
    }

    _ = w.carveSphere(w.get(id).?.voxelCenterWorld(IVec3.init(1, 1, 1)), 1.0);
    _ = try w.step();

    try testing.expect(w.get(id) == null);
    try testing.expectEqual(@as(u32, 0), w.physics.bodies.count());
}

test "splitting preserves total voxel count" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(5, 25, 5), material.concrete);
        try body.refresh(w.gpa);
    }

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(3, 13, 3));
    const carved = w.carveSphere(cut_at, 5.0 * config.voxel_size);
    const before: u64 = 6 * 26 * 6;

    const stats = try w.step();

    var total: u64 = 0;
    var it = w.physics.bodies.iterator();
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
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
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
        var it = w.physics.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try dirty_ids.append(w.gpa, e.id);
        }
        for (dirty_ids.items) |i| try collapse_mod.collapse(&w.physics, i, &w.scratch, &stats);
    }
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);

    var frag: ?*Body = null;
    var it = w.physics.bodies.iterator();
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
    _ = try w.get(bar).?.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(11, 1, 1), material.concrete);
    w.get(bar).?.pos = Vec3.init(0, 0.2, 0);

    for (0..20) |_| _ = try w.step();
    try testing.expect(w.last.warm_started > 0);

    var before: std.ArrayList(Contact.PointId) = .empty;
    defer before.deinit(testing.allocator);
    try before.appendSlice(testing.allocator, w.physics.manifolds.points.slice().items(.id));
    try testing.expect(before.items.len > 0);

    const bodies_before = w.physics.bodies.count();
    _ = w.carveSphere(w.get(bar).?.voxelCenterWorld(IVec3.init(6, 0, 0)), 0.16);
    const split = try w.step();
    try testing.expect(split.fragments_created > 0);
    try testing.expect(w.physics.bodies.count() > bodies_before);

    var fresh: u32 = 0;
    for (w.physics.manifolds.points.slice().items(.id)) |id| {
        if (id.a.eql(bar)) continue;
        fresh += 1;
        for (before.items) |was| try testing.expect(!std.meta.eql(was, id));
    }
    try testing.expect(fresh > 0);
}

test "adjacent sleeping rubble merges into the largest member" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    const before = w.get(big).?.mass + w.get(small).?.mass;
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.bodies_merged);
    try testing.expectEqual(@as(u32, 0), stats.merges_deferred);
    try testing.expect(w.get(small) == null);

    const merged = w.get(big).?;
    try testing.expectEqual(@as(u64, 63), merged.grid.solid);
    try testing.expect(merged.asleep);
    try testing.expectApproxEqAbs(before, merged.mass, material.physical.density(material.concrete) * config.voxelVolume());
}

test "a merged body does not come apart again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);
    _ = try w.step();

    for (0..30) |_| {
        const stats = try w.step();
        try testing.expectEqual(@as(u32, 0), stats.splits);
        try testing.expectEqual(@as(u32, 0), stats.fragments_created);
        try testing.expectEqual(@as(u32, 1), stats.bodies);
    }
    try testing.expect(w.get(big) != null);
}

test "rubble touching only at a corner does not merge" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1.35, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "a body too large for its material's rubble threshold never merges" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.45, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    try testing.expect(w.get(big).?.grid.solid > material.fracture.rubbleThreshold(material.concrete));
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "merging beyond the per-frame budget is deferred, not dropped" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const groups = config.max_merges_per_frame + 2;
    var pairs: [config.max_merges_per_frame + 2]Body.Id = undefined;
    for (0..groups) |i| {
        const y = 1.0 + @as(f32, @floatFromInt(i));
        pairs[i] = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, y, 0), material.concrete);
        const other = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, y, 0), material.concrete);
        World.testForceAsleep(&w, pairs[i], true);
        World.testForceAsleep(&w, other, true);
    }

    const first = try w.step();
    try testing.expectEqual(config.max_merges_per_frame, first.bodies_merged);
    try testing.expectEqual(@as(u32, 2), first.merges_deferred);

    const second = try w.step();
    try testing.expectEqual(@as(u32, 2), second.bodies_merged);
    try testing.expectEqual(@as(u32, 0), second.merges_deferred);
    try testing.expectEqual(@as(u32, groups), w.physics.bodies.count());
}

test "a body asleep on static ground becomes static and stays static" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);

    var settled_at: ?usize = null;
    for (0..300) |frame| {
        _ = try w.step();
        if (settled_at == null and w.get(id).?.kind == .static) settled_at = frame;
    }

    try testing.expect(settled_at != null);
    try testing.expect(w.get(id).?.settled);
    try testing.expectEqual(@as(f32, 0), w.get(id).?.inv_mass);

    w.get(id).?.dirty = true;
    const stats = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);
    try testing.expectEqual(@as(u32, 0), stats.splits);
}

test "a settled body that is shot relabels and falls again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(2, 4, 2), Vec3.init(0, 0.26, 0), material.concrete);
    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);

    const middle = w.get(id).?.voxelCenterWorld(IVec3.init(1, 2, 1));
    _ = w.carveSphere(middle, 1.8 * config.voxel_size);
    try testing.expect(!w.get(id).?.settled);

    const split = try w.step();
    try testing.expectEqual(@as(u32, 1), split.splits);
    try testing.expectEqual(@as(u32, 1), split.fragments_created);

    var it = w.physics.bodies.iterator();
    while (it.next()) |e| {
        try testing.expectEqual(Body.Kind.dynamic, e.ptr.kind);
        try testing.expect(!e.ptr.settled);
    }
}

test "a body resting on a dynamic body settles only after the one under it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const lower = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.26, 0), material.concrete);
    const upper = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.77, 0), material.concrete);

    var lower_at: ?usize = null;
    var upper_at: ?usize = null;
    for (0..900) |frame| {
        _ = try w.step();
        if (lower_at == null and w.get(lower).?.kind == .static) lower_at = frame;
        if (upper_at == null and w.get(upper).?.kind == .static) upper_at = frame;
    }

    try testing.expect(lower_at != null);
    try testing.expect(upper_at != null);
    try testing.expect(upper_at.? > lower_at.?);
}

test "shooting away its support drops settled debris" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const pillar = try w.addBody(.static);
    {
        const body = w.get(pillar).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(2, 19, 2), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    const top = w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 19, 1));
    const block = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(top.x, top.y + 0.2, top.z), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(block).?.kind);
    const y_settled = w.get(block).?.pos.y;

    _ = w.carveSphere(w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 10, 1)), 0.35);

    try testing.expectEqual(Body.Kind.dynamic, w.get(block).?.kind);
    try testing.expect(!w.get(block).?.asleep);
    try testing.expect(!w.get(block).?.settled);
    try testing.expect(w.get(block).?.inv_mass > 0);

    for (0..180) |_| _ = try w.step();
    try testing.expect(w.get(block).?.pos.y < y_settled - 0.5);
}

test "carving one body leaves settled debris elsewhere alone" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const near = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);
    const far = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(6, 0.16, 0), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(near).?.kind);
    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);

    _ = w.carveSphere(w.get(near).?.pos, 0.2);

    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);
    try testing.expect(w.get(far).?.settled);
}

test "every body with voxels is in the index, and nothing else is" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(3, 5, 0), material.concrete);
    _ = try w.addBody(.dynamic);

    _ = try w.step();

    var expected: u32 = 0;
    var it = w.physics.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.worldAabb() != null) expected += 1;
    }
    try testing.expectEqual(expected, @as(u32, @intCast(w.physics.bvh.order.items.len)));
    try testing.expect(w.physics.bvh.nodeCount() > 0);
}

test "the same bodies build a byte-identical tree twice" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(3, 5, 0), material.concrete);

    _ = index.rebuild(&w.physics);
    var first: std.ArrayList(u8) = .empty;
    defer first.deinit(testing.allocator);
    try first.appendSlice(testing.allocator, std.mem.sliceAsBytes(w.physics.bvh.nodes.items));

    _ = index.rebuild(&w.physics);
    try testing.expectEqualSlices(u8, first.items, std.mem.sliceAsBytes(w.physics.bvh.nodes.items));
}

test "an edit World cannot see leaves the index stale until it is invalidated" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    _ = try w.get(id).?.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try w.get(id).?.refresh(w.gpa);

    index.ensure(&w.physics);
    try testing.expect(!w.physics.index_stale);

    _ = try w.get(id).?.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.air);
    try w.get(id).?.refresh(w.gpa);
    try testing.expect(!w.physics.index_stale);

    w.invalidateIndex();
    try testing.expect(w.physics.index_stale);
    index.ensure(&w.physics);
    try testing.expectEqual(@as(usize, 0), w.physics.bvh.order.items.len);
}

test "adding, removing and carving all mark the index stale themselves" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    index.ensure(&w.physics);
    try testing.expect(!w.physics.index_stale);

    _ = try w.addBody(.dynamic);
    try testing.expect(w.physics.index_stale);

    index.ensure(&w.physics);
    _ = w.carveSphere(w.get(id).?.pos, config.voxel_size * 2);
    try testing.expect(w.physics.index_stale);

    index.ensure(&w.physics);
    w.removeBody(id);
    try testing.expect(w.physics.index_stale);
}

test "the tree the index phase built is what a query answers from" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    const at = w.get(id).?.pos;

    _ = try w.step();
    const before = w.physics.bvh.nodeCount();

    const hit = w.raycast(.{ .origin = at.sub(Vec3.init(10, 0, 0)), .dir = Vec3.init(1, 0, 0) }, .{});
    try testing.expect(hit != null);
    try testing.expectEqual(before, w.physics.bvh.nodeCount());
}

/// A static concrete slab filling `[0, 19] x [0, 1] x [0, 19]`, anchored to its
/// bottom course, plus a dynamic concrete block of `side` voxels centred over it
/// with its underside `height` metres above the slab.
///
/// Errors: `error.OutOfMemory`.
fn slabAndBlock(w: *World, side: i32, height: f32) !struct { slab: Body.Id, block: Body.Id } {
    const slab = try w.addBody(.static);
    {
        const body = w.get(slab).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(19, 1, 19), material.concrete);
        try body.refresh(w.gpa);
    }

    const block = try w.addBody(.dynamic);
    {
        const body = w.get(block).?;
        _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(side - 1, side - 1, side - 1), material.concrete);
        try body.refresh(w.gpa);
        const half = config.voxel_size * @as(f32, @floatFromInt(side)) * 0.5;
        const slab_top = config.voxel_size * 2.0;
        body.pos = Vec3.init(config.voxel_size * 10.0, slab_top + height + half, config.voxel_size * 10.0);
    }
    return .{ .slab = slab, .block = block };
}

/// Step `w` `frames` times, summing the impact counters over the whole run.
fn stepSummingImpacts(w: *World, frames: usize) !Stats {
    var total: Stats = .{};
    for (0..frames) |_| {
        const s = try w.step();
        total.impact_sites += s.impact_sites;
        total.impact_voxels += s.impact_voxels;
        total.impacts_dropped += s.impacts_dropped;
        total.splits += s.splits;
        total.fragments_created += s.fragments_created;
    }
    return total;
}

test "a block dropped onto a slab breaks both of them" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const pair = try slabAndBlock(&w, 6, 3.5);

    const slab_before = w.get(pair.slab).?.grid.solid;
    const block_before = w.get(pair.block).?.grid.solid;

    const total = try stepSummingImpacts(&w, 120);

    try testing.expect(total.impact_sites > 0);
    try testing.expect(total.impact_voxels > 0);
    try testing.expectEqual(@as(u32, 0), total.impacts_dropped);
    try testing.expect(w.get(pair.slab).?.grid.solid < slab_before);
    try testing.expect(w.get(pair.block).?.grid.solid < block_before);
}

test "a block set down gently breaks nothing at all" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const pair = try slabAndBlock(&w, 6, config.voxel_size);

    const slab_before = w.get(pair.slab).?.grid.solid;
    const block_before = w.get(pair.block).?.grid.solid;

    const total = try stepSummingImpacts(&w, 200);

    try testing.expectEqual(@as(u32, 0), total.impact_sites);
    try testing.expectEqual(@as(u32, 0), total.impact_voxels);
    try testing.expectEqual(slab_before, w.get(pair.slab).?.grid.solid);
    try testing.expectEqual(block_before, w.get(pair.block).?.grid.solid);
}

test "the frame that breaks material leaves it for the next frame to relabel" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const pair = try slabAndBlock(&w, 6, 3.5);

    var broke_on: ?u64 = null;
    for (0..120) |_| {
        const s = try w.step();
        if (s.impact_sites == 0) continue;
        broke_on = s.frame;
        try testing.expect(w.get(pair.slab).?.dirty);
        break;
    }
    try testing.expect(broke_on != null);

    _ = try w.step();
    try testing.expect(!w.get(pair.slab).?.dirty);
}

fn dropOnto(w: *World, faller: u8, ground: u8, side: i32, height: f32) !struct { slab: Body.Id, block: Body.Id } {
    const slab = try w.addBody(.static);
    {
        const body = w.get(slab).?;
        body.anchor_below = 0;
        _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(19, 1, 19), ground);
        try body.refresh(w.gpa);
    }
    const block = try w.addBody(.dynamic);
    {
        const body = w.get(block).?;
        _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(side - 1, side - 1, side - 1), faller);
        try body.refresh(w.gpa);
        const half = config.voxel_size * @as(f32, @floatFromInt(side)) * 0.5;
        body.pos = Vec3.init(config.voxel_size * 10.0, config.voxel_size * 2.0 + height + half, config.voxel_size * 10.0);
    }
    return .{ .slab = slab, .block = block };
}

/// Voxels each side lost after dropping a `faller` block onto a `ground` slab.
fn dropLosses(faller: u8, ground: u8) !struct { ground_lost: u32, faller_lost: u32 } {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const two = try dropOnto(&w, faller, ground, 6, 3.5);
    const slab_before = w.get(two.slab).?.grid.solid;
    const block_before = w.get(two.block).?.grid.solid;

    for (0..150) |_| _ = try w.step();

    const slab_now = if (w.get(two.slab)) |b| b.grid.solid else 0;
    const block_now = if (w.get(two.block)) |b| b.grid.solid else 0;
    return .{
        .ground_lost = @intCast(slab_before - slab_now),
        .faller_lost = @intCast(block_before - block_now),
    };
}

test "which side of a collision breaks is decided by the two materials, not by the impact" {
    const onto_leaves = try dropLosses(material.stone, material.leaves);
    try testing.expect(onto_leaves.ground_lost > onto_leaves.faller_lost);

    const onto_stone = try dropLosses(material.leaves, material.stone);
    try testing.expectEqual(@as(u32, 0), onto_stone.ground_lost);
    try testing.expect(onto_stone.faller_lost > 0);

    try testing.expect(onto_leaves.ground_lost > onto_stone.ground_lost);
}
