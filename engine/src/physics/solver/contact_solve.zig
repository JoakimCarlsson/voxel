//! The contact passes: warm starting, and one sequential-impulse solve.
//!
//! `warmStart` applies the load each contact was already carrying, so the solve
//! that follows computes only the correction. `solve` then visits every contact
//! once, in the order given, resolving the normal constraint, the two sliding
//! friction axes and rotation about all three.
//!
//! Both are called once per substep, and the order they visit a manifold's
//! points in is a simulation result; see AGENTS.md invariant 20.
//!
//! # Speculative contacts
//!
//! A contact that is not yet touching -- positive separation -- is resisted only
//! as far as the motion would close the remaining gap within this substep.
//!
//! # Stale handles
//!
//! A contact whose second body was destroyed since generation is skipped; a
//! stale handle resolves to null rather than to a dangling pointer, per
//! AGENTS.md invariant 1.
//!
//! Units: metres, seconds, kilograms. Impulses are N.s, angular ones kg m^2/s.
//!
//! Allocation: none. Errors: none.
//!
//! Thread safety: writes the bodies and contacts of one island. No other island
//! shares them.
const std = @import("std");
const config = @import("core").constants;
const constraint = @import("../constraints/contact_constraint.zig");
const math = @import("core").math;
const profile = @import("core").profile;
const solver = @import("solver.zig");
const Body = @import("../body/rigid_body.zig");
const Contact = @import("../collision/narrowphase/contact.zig");

const Soft = constraint.Soft;
const Stats = solver.Stats;
const Mat3 = math.Mat3;
const Vec3 = math.Vec3;

/// Refresh the world inverse inertia tensor of every dynamic island member.
pub fn prepareInertia(bodies: *Body.Map, members: []const Body.Id, inertia: []Mat3) void {
    for (members) |id| {
        const body = bodies.get(id) orelse continue;
        inertia[id.index] = body.invInertiaWorld();
    }
}

inline fn inertiaOf(comptime prepared: bool, id: Body.Id, body: *const Body, inertia: []const Mat3) Mat3 {
    return if (prepared)
        if (body.kind == .dynamic) inertia[id.index] else Mat3.zero
    else
        body.invInertiaWorld();
}

/// Apply the accumulated impulse of every contact in `order` to the body
/// velocities.
///
///   order: contact list indices to visit, in the order to visit them
///
/// Reads the accumulated impulses; does not modify them.
pub fn warmStart(bodies: *Body.Map, list: *Contact.List, order: []const u32) void {
    warmStartWith(false, bodies, list, order, &.{});
}

/// Apply warm-start impulses using tensors prepared for the current pose.
pub fn warmStartPrepared(bodies: *Body.Map, list: *Contact.List, order: []const u32, inertia: []const Mat3) void {
    warmStartWith(true, bodies, list, order, inertia);
}

fn warmStartWith(comptime prepared: bool, bodies: *Body.Map, list: *Contact.List, order: []const u32, inertia: []const Mat3) void {
    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const normal_impulses = slice.items(.normal_impulse);
    const tangent_impulses = slice.items(.tangent_impulse);
    const angular_impulses = slice.items(.angular_impulse);

    for (order) |i| {
        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const arm_a = constraint.surfaceArm(a, a.rot.rotate(anchor_as[i]), n);
        const basis = constraint.tangentBasis(n);
        const ia = inertiaOf(prepared, a_ids[i], a, inertia);

        const p = n.scale(normal_impulses[i])
            .add(basis[0].scale(tangent_impulses[i][0]))
            .add(basis[1].scale(tangent_impulses[i][1]));

        const l = n.scale(angular_impulses[i][0])
            .add(basis[0].scale(angular_impulses[i][1]))
            .add(basis[1].scale(angular_impulses[i][2]));

        a.applyImpulseWith(p, a.pos.add(arm_a), ia);
        a.applyAngularImpulseWith(l, ia);
        if (b) |bb| {
            const arm_b = constraint.surfaceArm(a, bb.rot.rotate(anchor_bs[i]), n);
            const ib = inertiaOf(prepared, b_ids[i], bb, inertia);
            bb.applyImpulseWith(p.neg(), bb.pos.add(arm_b), ib);
            bb.applyAngularImpulseWith(l.neg(), ib);
        }
    }
}

/// Solve every contact of `order` once, in the order given.
///
///   order:    contact list indices to visit, in the order to visit them
///   inv_h:    reciprocal of the substep length, in 1/s
///   soft:     constraint coefficients; `Soft.rigid` disables compliance
///   use_bias: apply the positional bias for penetrating contacts
///   stats:    `max_penetration` is updated in place
///
/// Recomputes each separation from the bodies' current transforms, then solves
/// the normal constraint and the friction axes, each clamped to the contact's
/// friction times the current normal impulse. Accumulated impulses are clamped
/// to be non-negative along the normal, so a contact can push but never pull.
///
/// Complexity: O(contacts).
pub fn solve(
    bodies: *Body.Map,
    list: *Contact.List,
    order: []const u32,
    inv_h: f32,
    soft: Soft,
    use_bias: bool,
    stats: *Stats,
) void {
    solveWith(false, bodies, list, order, inv_h, soft, use_bias, stats, &.{});
}

/// Solve using tensors prepared for the current pose.
pub fn solvePrepared(
    bodies: *Body.Map,
    list: *Contact.List,
    order: []const u32,
    inv_h: f32,
    soft: Soft,
    use_bias: bool,
    stats: *Stats,
    inertia: []const Mat3,
) void {
    solveWith(true, bodies, list, order, inv_h, soft, use_bias, stats, inertia);
}

fn solveWith(
    comptime prepared: bool,
    bodies: *Body.Map,
    list: *Contact.List,
    order: []const u32,
    inv_h: f32,
    soft: Soft,
    use_bias: bool,
    stats: *Stats,
    inertia: []const Mat3,
) void {
    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const base_seps = slice.items(.separation);
    const frictions = slice.items(.friction);
    const normal_impulses = slice.items(.normal_impulse);
    const peak_impulses = slice.items(.peak_normal_impulse);
    const tangent_impulses = slice.items(.tangent_impulse);
    const angular_impulses = slice.items(.angular_impulse);

    for (order) |i| {
        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const basis = constraint.tangentBasis(n);
        const ia = inertiaOf(prepared, a_ids[i], a, inertia);
        const ib = if (b) |bb| inertiaOf(prepared, b_ids[i], bb, inertia) else Mat3.zero;
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const pa = a.pos.add(ra);
        const pb = if (b) |bb| bb.pos.add(rb) else rb;

        const s = base_seps[i] + pa.sub(pb).dot(n);
        if (s < -stats.max_penetration) stats.max_penetration = -s;

        const arm_a = constraint.surfaceArm(a, ra, n);
        const arm_b = if (b == null) rb else constraint.surfaceArm(a, rb, n);
        const point_a = a.pos.add(arm_a);
        const point_b = if (b) |bb| bb.pos.add(arm_b) else pb;

        {
            const va = a.vel.add(a.omega.cross(arm_a));
            const vb = if (b) |bb| bb.vel.add(bb.omega.cross(arm_b)) else Vec3.zero;
            const vn = va.sub(vb).dot(n);

            var bias: f32 = 0;
            var mass_scale: f32 = 1;
            var impulse_scale: f32 = 0;
            if (s > 0) {
                bias = s * inv_h;
            } else if (use_bias) {
                bias = @max(soft.bias_rate * s, -constraint.max_bias_velocity);
                mass_scale = soft.mass_scale;
                impulse_scale = soft.impulse_scale;
            }

            const m = constraint.effectiveMass(a, b, ia, ib, arm_a, arm_b, n);
            const delta = -m * mass_scale * (vn + bias) - impulse_scale * normal_impulses[i];
            const total = @max(normal_impulses[i] + delta, 0);
            const applied = total - normal_impulses[i];
            normal_impulses[i] = total;
            peak_impulses[i] = @max(peak_impulses[i], total);
            profile.countFine(.solver_impulses, 1);

            const p = n.scale(applied);
            a.applyImpulseWith(p, point_a, ia);
            if (b) |bb| bb.applyImpulseWith(p.neg(), point_b, ib);
        }

        {
            const limit = frictions[i] * normal_impulses[i];
            for (basis, 0..) |t, k| {
                const va = a.vel.add(a.omega.cross(arm_a));
                const vb = if (b) |bb| bb.vel.add(bb.omega.cross(arm_b)) else Vec3.zero;
                const vt = va.sub(vb).dot(t);

                const m = constraint.effectiveMass(a, b, ia, ib, arm_a, arm_b, t);
                const delta = -m * vt;
                const total = std.math.clamp(tangent_impulses[i][k] + delta, -limit, limit);
                const applied = total - tangent_impulses[i][k];
                tangent_impulses[i][k] = total;

                const p = t.scale(applied);
                a.applyImpulseWith(p, point_a, ia);
                if (b) |bb| bb.applyImpulseWith(p.neg(), point_b, ib);
            }
        }

        {
            const limit = frictions[i] * config.angular_friction_radius * normal_impulses[i];
            for ([_]Vec3{ n, basis[0], basis[1] }, 0..) |axis, k| {
                const w = a.omega.sub(if (b) |bb| bb.omega else Vec3.zero);

                const m = constraint.effectiveAngularMass(ia, ib, axis);
                const delta = -m * w.dot(axis);
                const total = std.math.clamp(angular_impulses[i][k] + delta, -limit, limit);
                const applied = total - angular_impulses[i][k];
                angular_impulses[i][k] = total;

                const l = axis.scale(applied);
                a.applyAngularImpulseWith(l, ia);
                if (b) |bb| bb.applyAngularImpulseWith(l.neg(), ib);
            }
        }
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;

/// One dynamic voxel body over the ground plane, with one contact against it.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: Contact.List = .empty,
    order: [1]u32 = .{0},
    id: Body.Id = .none,

    fn init(self: *Fixture, separation: f32) !void {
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
            .separation = separation,
            .friction = 0.6,
            .restitution = 0,
            .approach_velocity = -1,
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

    fn solveOnce(self: *Fixture, use_bias: bool, stats: *Stats) void {
        const h = config.dt / @as(f32, @floatFromInt(config.substeps));
        const soft = Soft.make(config.contact_hertz, config.contact_damping, h);
        solve(&self.bodies, &self.list, &self.order, 1.0 / h, soft, use_bias, stats);
    }
};

test "a contact pushes an approaching body apart but never pulls it together" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(-0.01);
    f.held().vel = Vec3.init(0, -2, 0);

    var stats: Stats = .{};
    f.solveOnce(true, &stats);
    try testing.expect(f.held().vel.y > -2);
    try testing.expect(f.list.slice().items(.normal_impulse)[0] > 0);

    f.held().vel = Vec3.init(0, 5, 0);
    f.list.slice().items(.normal_impulse)[0] = 0;
    var away: Stats = .{};
    f.solveOnce(true, &away);
    try testing.expectApproxEqAbs(@as(f32, 5), f.held().vel.y, 1e-4);
}

test "the deepest penetration seen is reported back" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(-0.05);

    var stats: Stats = .{};
    f.solveOnce(true, &stats);
    try testing.expectApproxEqAbs(@as(f32, 0.05), stats.max_penetration, 1e-4);
}

test "a contact not yet touching resists only what would close the gap" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(0.02);

    var slow: Stats = .{};
    f.held().vel = Vec3.init(0, -0.01, 0);
    f.solveOnce(true, &slow);
    try testing.expectEqual(@as(f32, 0), f.list.slice().items(.normal_impulse)[0]);

    f.held().vel = Vec3.init(0, -50, 0);
    var fast: Stats = .{};
    f.solveOnce(true, &fast);
    try testing.expect(f.list.slice().items(.normal_impulse)[0] > 0);
    try testing.expect(f.held().vel.y > -50);
}

test "warm starting applies the load the contact was already carrying" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(-0.01);

    f.list.slice().items(.normal_impulse)[0] = 0.5;
    warmStart(&f.bodies, &f.list, &f.order);
    try testing.expect(f.held().vel.y > 0);
    try testing.expectEqual(@as(f32, 0.5), f.list.slice().items(.normal_impulse)[0]);
}

test "a contact whose body is gone is skipped rather than followed" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.init(-0.01);

    var removed = f.bodies.remove(testing.allocator, f.id).?;
    removed.deinit(testing.allocator);

    var stats: Stats = .{};
    warmStart(&f.bodies, &f.list, &f.order);
    f.solveOnce(true, &stats);
    try testing.expectEqual(@as(f32, 0), stats.max_penetration);
}
