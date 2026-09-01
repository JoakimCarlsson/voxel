//! The bounce pass, run once per frame after the relax pass.
//!
//! It works on the velocities the frame ends with, so the rebound it adds
//! survives into the next frame.
//!
//! A contact bounces only when it carries a non-zero restitution, was closing at
//! more than `config.restitution_threshold` when the frame's contacts were
//! generated, and actually took load during the solve. Everything else is
//! skipped.
//!
//! The rebound accumulates into the contact's normal impulse under the same
//! non-negative clamp as the solve, so it can add separation velocity but never
//! pull the bodies together.
//!
//! Units: metres, seconds. Allocation: none. Errors: none.
//!
//! Thread safety: writes the bodies and contacts of one island.
const std = @import("std");
const config = @import("core").constants;
const constraint = @import("../constraints/contact_constraint.zig");
const math = @import("core").math;
const Body = @import("../body/rigid_body.zig");
const Contact = @import("../collision/narrowphase/contact.zig");

const Mat3 = math.Mat3;
const Vec3 = math.Vec3;

/// Rebound the contacts of `order` that bounce.
///
///   order: contact list indices to visit, in the order to visit them
///
/// Complexity: O(contacts).
pub fn apply(bodies: *Body.Map, list: *Contact.List, order: []const u32) void {
    applyWith(false, bodies, list, order, &.{});
}

/// Apply restitution using tensors prepared for the current pose.
pub fn applyPrepared(bodies: *Body.Map, list: *Contact.List, order: []const u32, inertia: []const Mat3) void {
    applyWith(true, bodies, list, order, inertia);
}

fn applyWith(comptime prepared: bool, bodies: *Body.Map, list: *Contact.List, order: []const u32, inertia: []const Mat3) void {
    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const restitutions = slice.items(.restitution);
    const approaches = slice.items(.approach_velocity);
    const normal_impulses = slice.items(.normal_impulse);
    const peak_impulses = slice.items(.peak_normal_impulse);

    for (order) |i| {
        if (restitutions[i] == 0) continue;
        if (approaches[i] > -config.restitution_threshold) continue;
        if (normal_impulses[i] == 0) continue;

        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const ia = if (prepared) inertia[a_ids[i].index] else a.invInertiaWorld();
        const ib = if (b) |bb| if (prepared and bb.kind == .dynamic) inertia[b_ids[i].index] else bb.invInertiaWorld() else Mat3.zero;
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const arm_a = constraint.surfaceArm(a, ra, n);
        const arm_b = if (b == null) rb else constraint.surfaceArm(a, rb, n);
        const point_a = a.pos.add(arm_a);
        const point_b = if (b) |bb| bb.pos.add(arm_b) else rb;

        const va = a.vel.add(a.omega.cross(arm_a));
        const vb = if (b) |bb| bb.vel.add(bb.omega.cross(arm_b)) else Vec3.zero;
        const vn = va.sub(vb).dot(n);

        const m = constraint.effectiveMass(a, b, ia, ib, arm_a, arm_b, n);
        const delta = -m * (vn + restitutions[i] * approaches[i]);
        const total = @max(normal_impulses[i] + delta, 0);
        const applied = total - normal_impulses[i];
        normal_impulses[i] = total;
        peak_impulses[i] = @max(peak_impulses[i], total);

        const p = n.scale(applied);
        a.applyImpulseWith(p, point_a, ia);
        if (b) |bb| bb.applyImpulseWith(p.neg(), point_b, ib);
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;

/// One dynamic voxel body with a single loaded ground contact.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: Contact.List = .empty,
    order: [1]u32 = .{0},
    id: Body.Id = .none,

    fn init(self: *Fixture, restitution: f32, approach: f32) !void {
        var body = Body.init(&self.pool, .dynamic);
        _ = try body.fillBox(testing.allocator, IVec3.zero, IVec3.zero, material.concrete);
        try body.refresh(testing.allocator);
        body.pos = Vec3.zero;
        self.id = try self.bodies.add(testing.allocator, body);

        try self.list.append(testing.allocator, .{
            .a = self.id,
            .b = Contact.ground,
            .id = .{ .a = self.id, .b = Contact.ground, .face = Contact.ground_face, .voxel = IVec3.zero },
            .point = Vec3.zero,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = Vec3.zero,
            .anchor_b = Vec3.zero,
            .separation = -0.001,
            .friction = 0,
            .restitution = restitution,
            .approach_velocity = approach,
            .normal_impulse = 0.5,
        });
    }

    fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.list.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    fn held(self: *Fixture) *Body {
        return self.bodies.get(self.id).?;
    }
};

test "a bouncy contact rebounds in proportion to how fast it was closing" {
    const gentle = blk: {
        var f: Fixture = .{};
        defer f.deinit();
        try f.init(0.5, -2);
        apply(&f.bodies, &f.list, &f.order);
        break :blk f.held().vel.y;
    };

    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0.5, -8);
    apply(&f.bodies, &f.list, &f.order);
    try testing.expect(f.held().vel.y > gentle);
    try testing.expect(gentle > 0);
}

test "a dead material does not rebound at all" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0, -8);
    apply(&f.bodies, &f.list, &f.order);
    try testing.expectEqual(@as(f32, 0), f.held().vel.y);
}

test "a contact closing slower than the threshold does not rebound" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0.5, -config.restitution_threshold * 0.5);
    apply(&f.bodies, &f.list, &f.order);
    try testing.expectEqual(@as(f32, 0), f.held().vel.y);
}

test "a contact that took no load does not rebound" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0.5, -8);
    f.list.slice().items(.normal_impulse)[0] = 0;
    apply(&f.bodies, &f.list, &f.order);
    try testing.expectEqual(@as(f32, 0), f.held().vel.y);
}

test "a body already separating faster than the rebound keeps its accumulated impulse non-negative" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0.5, -8);
    f.held().vel = Vec3.init(0, 50, 0);
    apply(&f.bodies, &f.list, &f.order);
    try testing.expectEqual(@as(f32, 0), f.list.slice().items(.normal_impulse)[0]);
    try testing.expect(f.held().vel.y < 50);
}
