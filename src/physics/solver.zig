//! Rigid body solver: substepping with soft constraints ("TGS Soft").
//!
//! Substeps rather than solver iterations. Catto's Solver2D study found this
//! family best overall, and it is what Box2D v3 ships and what Gustafsson moved
//! to for his newer voxel engine. The reason it matters here specifically: a
//! destruction engine ends up with high mass ratios (a slab resting on gravel)
//! and deep piles, which are exactly the cases where iterating a single step
//! goes soft and sinks.
//!
//! Each substep: integrate velocity, solve every contact once against the
//! *current* transforms, integrate position. A final relax pass solves once
//! more with the bias disabled, which removes the energy the bias injected --
//! without it, piles jitter and creep.
const std = @import("std");
const config = @import("../config.zig");
const contacts = @import("contacts.zig");
const math = @import("../math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");

const Vec3 = math.Vec3;

pub const Stats = struct {
    awake: u32 = 0,
    asleep: u32 = 0,
    contacts: u32 = 0,
    max_penetration: f32 = 0,
};

/// Soft-constraint coefficients, derived once per substep length.
/// `bias_rate` turns penetration into a target velocity; `mass_scale` and
/// `impulse_scale` are what make the constraint compliant rather than rigid.
const Soft = struct {
    bias_rate: f32,
    mass_scale: f32,
    impulse_scale: f32,

    fn make(hertz: f32, damping: f32, h: f32) Soft {
        const omega = 2.0 * std.math.pi * hertz;
        const a1 = 2.0 * damping + h * omega;
        const a2 = h * omega * a1;
        const a3 = 1.0 / (1.0 + a2);
        return .{
            .bias_rate = omega / a1,
            .mass_scale = a2 * a3,
            .impulse_scale = a3,
        };
    }

    const rigid: Soft = .{ .bias_rate = 0, .mass_scale = 1, .impulse_scale = 0 };
};

/// Cap on how fast the bias may push bodies apart, so a deeply buried fragment
/// is eased out over several frames instead of being launched.
const max_bias_velocity: f32 = 3.0;

/// Two unit vectors perpendicular to `n` and to each other.
fn tangentBasis(n: Vec3) [2]Vec3 {
    // Pick the axis least aligned with the normal to avoid a degenerate cross.
    const a: Vec3 = if (@abs(n.x) < 0.9) Vec3.init(1, 0, 0) else Vec3.init(0, 1, 0);
    const t0 = a.sub(n.scale(a.dot(n))).normalize();
    return .{ t0, n.cross(t0) };
}

/// Effective mass along `dir` for a contact anchored at `ra` on `a` and `rb` on
/// `b`. `b` may be null, meaning the immovable ground.
fn effectiveMass(a: *const Body, b: ?*const Body, ra: Vec3, rb: Vec3, dir: Vec3) f32 {
    var k = a.inv_mass;
    const ia = a.invInertiaWorld();
    const ca = ra.cross(dir);
    k += ia.mulVec(ca).cross(ra).dot(dir);
    if (b) |bb| {
        k += bb.inv_mass;
        const ib = bb.invInertiaWorld();
        const cb = rb.cross(dir);
        k += ib.mulVec(cb).cross(rb).dot(dir);
    }
    return if (k > 0) 1.0 / k else 0;
}

fn integrateVelocities(bodies: *Body.Map, h: f32) void {
    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic or body.asleep) continue;
        body.vel.y += config.gravity * h;
    }
}

fn integratePositions(bodies: *Body.Map, h: f32) void {
    const zone = profile.begin(.integrate);
    defer zone.end();

    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic or body.asleep) continue;
        body.pos = body.pos.add(body.vel.scale(h));
        body.rot = body.rot.integrate(body.omega, h);
    }
}

/// Re-apply the accumulated impulses to the velocities before solving.
///
/// This is what warm starting actually means: the resting force a settled
/// contact discovered last frame is applied immediately, so the solver only has
/// to compute the correction rather than rediscovering the whole load. Run once
/// per substep, matching the TGS Soft structure.
fn warmStartContacts(bodies: *Body.Map, list: *contacts.List) void {
    const zone = profile.begin(.warm_start);
    defer zone.end();

    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const normal_impulses = slice.items(.normal_impulse);
    const tangent_impulses = slice.items(.tangent_impulse);

    for (0..list.len) |i| {
        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const basis = tangentBasis(n);

        const p = n.scale(normal_impulses[i])
            .add(basis[0].scale(tangent_impulses[i][0]))
            .add(basis[1].scale(tangent_impulses[i][1]));

        a.applyImpulse(p, a.pos.add(ra));
        if (b) |bb| bb.applyImpulse(p.neg(), bb.pos.add(rb));
    }
}

fn solveContacts(
    bodies: *Body.Map,
    list: *contacts.List,
    inv_h: f32,
    soft: Soft,
    use_bias: bool,
    stats: *Stats,
) void {
    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const base_seps = slice.items(.separation);
    const normal_impulses = slice.items(.normal_impulse);
    const tangent_impulses = slice.items(.tangent_impulse);

    for (0..list.len) |i| {
        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        // The other body may have been destroyed since generation; a stale
        // handle resolves to null and the contact is simply skipped. This is
        // the reason bodies are addressed by handle and not by pointer.
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const pa = a.pos.add(ra);
        const pb = if (b) |bb| bb.pos.add(rb) else rb;

        // Separation tracks the bodies as they move through the substeps.
        const s = base_seps[i] + pa.sub(pb).dot(n);
        if (s < -stats.max_penetration) stats.max_penetration = -s;

        // -- normal -----------------------------------------------------------
        {
            const va = a.vel.add(a.omega.cross(ra));
            const vb = if (b) |bb| bb.vel.add(bb.omega.cross(rb)) else Vec3.zero;
            const vn = va.sub(vb).dot(n);

            var bias: f32 = 0;
            var mass_scale: f32 = 1;
            var impulse_scale: f32 = 0;
            if (s > 0) {
                // Speculative contact: not touching yet, so only stop motion
                // that would close the remaining gap this substep.
                bias = s * inv_h;
            } else if (use_bias) {
                bias = @max(soft.bias_rate * s, -max_bias_velocity);
                mass_scale = soft.mass_scale;
                impulse_scale = soft.impulse_scale;
            }

            const m = effectiveMass(a, b, ra, rb, n);
            const delta = -m * mass_scale * (vn + bias) - impulse_scale * normal_impulses[i];
            const total = @max(normal_impulses[i] + delta, 0);
            const applied = total - normal_impulses[i];
            normal_impulses[i] = total;
            profile.countFine(.solver_impulses, 1);

            const p = n.scale(applied);
            a.applyImpulse(p, pa);
            if (b) |bb| bb.applyImpulse(p.neg(), pb);
        }

        // -- friction ---------------------------------------------------------
        {
            const limit = config.friction * normal_impulses[i];
            const basis = tangentBasis(n);
            for (basis, 0..) |t, k| {
                const va = a.vel.add(a.omega.cross(ra));
                const vb = if (b) |bb| bb.vel.add(bb.omega.cross(rb)) else Vec3.zero;
                const vt = va.sub(vb).dot(t);

                const m = effectiveMass(a, b, ra, rb, t);
                const delta = -m * vt;
                const total = std.math.clamp(tangent_impulses[i][k] + delta, -limit, limit);
                const applied = total - tangent_impulses[i][k];
                tangent_impulses[i][k] = total;

                const p = t.scale(applied);
                a.applyImpulse(p, pa);
                if (b) |bb| bb.applyImpulse(p.neg(), pb);
            }
        }
    }
}

/// Advance the simulation by one frame. Allocation-free and error-free: the
/// contact list was sized in `World.init`.
pub fn step(bodies: *Body.Map, list: *contacts.List, dt: f32) Stats {
    const zone = profile.begin(.solve);
    defer zone.end();

    var stats: Stats = .{ .contacts = @intCast(list.len) };

    const h = dt / @as(f32, @floatFromInt(config.substeps));
    const inv_h = if (h > 0) 1.0 / h else 0;
    const soft = Soft.make(config.contact_hertz, config.contact_damping, h);

    for (0..config.substeps) |_| {
        integrateVelocities(bodies, h);
        warmStartContacts(bodies, list);
        solveContacts(bodies, list, inv_h, soft, true, &stats);
        integratePositions(bodies, h);
    }

    // Relax: solve once more with no bias, so the push-out velocity the bias
    // added does not survive into the next frame as bounce or creep.
    solveContacts(bodies, list, inv_h, Soft.rigid, false, &stats);

    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic) continue;
        if (body.updateSleep(dt)) stats.asleep += 1 else stats.awake += 1;
    }
    return stats;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const Chunk = @import("../voxel/Chunk.zig");
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");
const IVec3 = math.IVec3;

const Sim = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: contacts.List = .empty,
    cache: contacts.Cache = .{},
    gpa: std.mem.Allocator,

    fn deinit(self: *Sim) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(self.gpa);
        self.bodies.deinit(self.gpa);
        self.list.deinit(self.gpa);
        self.cache.deinit(self.gpa);
        self.pool.deinit(self.gpa);
    }

    fn addBox(self: *Sim, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(self.gpa, &body, lo, hi, material.concrete);
        try body.refresh(self.gpa);
        return try self.bodies.add(self.gpa, body);
    }

    fn frame(self: *Sim) !Stats {
        _ = try contacts.generate(&self.bodies, &self.list, &self.cache, self.gpa);
        const st = step(&self.bodies, &self.list, config.dt);
        try self.cache.capture(self.gpa, &self.list);
        return st;
    }

    fn run(self: *Sim, frames: usize) !Stats {
        var last: Stats = .{};
        for (0..frames) |_| last = try self.frame();
        return last;
    }
};

test "a free body falls at gravity" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    sim.bodies.get(id).?.pos.y = 50;
    const y0 = sim.bodies.get(id).?.pos.y;

    _ = try sim.run(60);

    const body = sim.bodies.get(id).?;
    // One second of free fall: about half g. Substepped integration lands a
    // little short of the closed form, so allow a loose tolerance.
    const drop = y0 - body.pos.y;
    try testing.expect(drop > 4.0 and drop < 5.5);
    try testing.expect(body.vel.y < -9.0);
}

test "a body dropped on the ground comes to rest above it and sleeps" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    sim.bodies.get(id).?.pos.y = 2.0;

    _ = try sim.run(400);

    const body = sim.bodies.get(id).?;
    const box = body.worldAabb().?;
    // Resting on the plane, not sunk through it and not floating above it.
    try testing.expect(box.min.y > -config.voxel_size);
    try testing.expect(box.min.y < config.voxel_size);
    try testing.expect(body.asleep);
}

test "a resting stack does not sink or drift" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    // Static slab, dynamic box resting on top of it.
    _ = try sim.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(19, 5, 19));
    const top = try sim.addBox(.dynamic, IVec3.init(6, 6, 6), IVec3.init(13, 9, 13));

    const start = sim.bodies.get(top).?.pos;
    _ = try sim.run(300);
    const body = sim.bodies.get(top).?;

    // It may settle a fraction of a voxel, but must not sink into the slab or
    // wander sideways.
    try testing.expect(@abs(body.pos.y - start.y) < config.voxel_size);
    try testing.expect(@abs(body.pos.x - start.x) < config.voxel_size);
    try testing.expect(@abs(body.pos.z - start.z) < config.voxel_size);
    try testing.expect(body.asleep);
}

test "static bodies never move" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5));
    const start = sim.bodies.get(id).?.pos;

    _ = try sim.run(120);

    const body = sim.bodies.get(id).?;
    try testing.expect(body.pos.eqlApprox(start, 0));
    try testing.expect(body.vel.eqlApprox(Vec3.zero, 0));
}

test "tangent basis is orthonormal for every axis normal" {
    for ([_]Vec3{
        Vec3.init(1, 0, 0),
        Vec3.init(-1, 0, 0),
        Vec3.init(0, 1, 0),
        Vec3.init(0, -1, 0),
        Vec3.init(0, 0, 1),
        Vec3.init(0, 0, -1),
    }) |n| {
        const t = tangentBasis(n);
        try testing.expectApproxEqAbs(@as(f32, 1), t[0].len(), 1e-5);
        try testing.expectApproxEqAbs(@as(f32, 1), t[1].len(), 1e-5);
        try testing.expectApproxEqAbs(@as(f32, 0), t[0].dot(n), 1e-5);
        try testing.expectApproxEqAbs(@as(f32, 0), t[1].dot(n), 1e-5);
        try testing.expectApproxEqAbs(@as(f32, 0), t[0].dot(t[1]), 1e-5);
    }
}

test "friction stops a sliding body" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    const body = sim.bodies.get(id).?;
    body.pos.y = 0.2;
    body.vel = Vec3.init(4, 0, 0);

    _ = try sim.run(300);

    const after = sim.bodies.get(id).?;
    try testing.expect(@abs(after.vel.x) < 0.2);
}
