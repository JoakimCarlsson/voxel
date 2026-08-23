//! Rigid body contact solver.
//!
//! Resolves a frame's contacts by applying impulses to body velocities, then
//! integrating transforms. Gravity is applied here, not by the caller.
//!
//! Algorithm: substepped sequential impulses. One frame of `dt` is divided into
//! `config.substeps` substeps; each substep integrates velocity, warm starts
//! every contact from its accumulated impulse, solves every contact once
//! against the transforms as they are at that instant, then integrates position.
//! Normal constraints are compliant, parameterised by `config.contact_hertz`
//! and `config.contact_damping`. Friction is Coulomb, clamped to
//! `config.friction` times the normal impulse. After the substeps, one relax
//! pass re-solves with the positional bias disabled.
//!
//! Units: metres, seconds, kilograms. Impulses are N.s.
//!
//! Preconditions:
//!   - `contacts.generate` has run for this frame, against these bodies.
//!   - Every body's mass properties are current (`Body.refresh`).
//!
//! Mutates: `Body.vel`, `Body.omega`, `Body.pos`, `Body.rot`, `Body.asleep`,
//! `Body.sleep_timer`, and the accumulated impulses in the contact list.
//! Static bodies are never moved.
//!
//! Allocation: none. Errors: none.
//!
//! Thread safety: single-threaded. Contacts touching a shared body are solved
//! in sequence, and the solve order determines the result.
const std = @import("std");
const config = @import("../config.zig");
const contacts = @import("contacts.zig");
const math = @import("../math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");

const Vec3 = math.Vec3;

/// Per-frame solver results, for diagnostics and for the caller's frame stats.
pub const Stats = struct {
    /// Dynamic bodies still simulating after the sleep check.
    awake: u32 = 0,
    /// Dynamic bodies asleep after the sleep check.
    asleep: u32 = 0,
    /// Contacts the solver was given.
    contacts: u32 = 0,
    /// Deepest penetration seen at any contact during any substep, in metres.
    /// Should stay near zero; a growing value means the solver is losing.
    max_penetration: f32 = 0,
};

/// Coefficients of a compliant (spring-damper) contact constraint, derived for
/// one substep length.
///
/// A rigid constraint drives penetration to zero as fast as the impulse allows,
/// which is unstable at high mass ratios. These three numbers turn it into a
/// damped spring instead.
const Soft = struct {
    /// Penetration to target-velocity gain, in 1/s. Multiplied by a negative
    /// separation to get the speed at which the constraint pushes apart.
    bias_rate: f32,
    /// Scales the computed impulse. 1 is rigid.
    mass_scale: f32,
    /// Fraction of the accumulated impulse subtracted each solve, which is what
    /// lets the constraint relax. 0 is rigid.
    impulse_scale: f32,

    /// Derive coefficients for a substep.
    ///
    ///   hertz:   constraint stiffness in Hz; must be well below 1/(2h)
    ///   damping: dimensionless damping ratio; 1 is critical
    ///   h:       substep length in seconds, > 0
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

    /// A fully rigid constraint: no bias, no compliance. Used by the relax pass.
    const rigid: Soft = .{ .bias_rate = 0, .mass_scale = 1, .impulse_scale = 0 };
};

/// Maximum speed the positional bias may impart, in m/s.
///
/// Bounds the correction applied to a deeply penetrating contact, so recovery
/// takes several frames instead of one large impulse.
const max_bias_velocity: f32 = 3.0;

/// Orthonormal basis for the friction plane of a contact.
///
///   n: unit contact normal
///
/// Returns two unit vectors, mutually perpendicular and both perpendicular to
/// `n`. The pair is deterministic for a given `n`, which matters because
/// friction impulses accumulate against these axes across substeps and frames.
fn tangentBasis(n: Vec3) [2]Vec3 {
    // Pick the axis least aligned with the normal to avoid a degenerate cross.
    const a: Vec3 = if (@abs(n.x) < 0.9) Vec3.init(1, 0, 0) else Vec3.init(0, 1, 0);
    const t0 = a.sub(n.scale(a.dot(n))).normalize();
    return .{ t0, n.cross(t0) };
}

/// Effective mass of a contact along one direction, in kg.
///
///   a:   the dynamic body
///   b:   the other body, or null for the immovable ground plane
///   ra:  world offset from `a`'s centre of mass to the contact point
///   rb:  world offset from `b`'s centre of mass to the contact point
///   dir: unit direction the impulse will act along
///
/// Returns the mass an impulse along `dir` acts against, including the angular
/// term from both bodies, or 0 when neither body can move.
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

/// Apply gravity to every awake dynamic body for a substep of `h` seconds.
fn integrateVelocities(bodies: *Body.Map, h: f32) void {
    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic or body.asleep) continue;
        body.vel.y += config.gravity * h;
    }
}

/// Advance transforms of every awake dynamic body by a substep of `h` seconds.
///
/// Orientation is integrated from angular velocity and renormalised, so
/// repeated substeps cannot accumulate a non-unit quaternion.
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

/// Apply each contact's accumulated impulse to the body velocities.
///
/// Called once per substep, before `solveContacts`. The accumulated impulse is
/// the load the contact was carrying, so applying it up front leaves the solve
/// to compute only the correction. Contacts whose bodies no longer resolve are
/// skipped.
///
/// Reads the accumulated impulses; does not modify them.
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

/// Solve every contact once, in list order.
///
///   inv_h:    reciprocal of the substep length, in 1/s
///   soft:     constraint coefficients; `Soft.rigid` disables compliance
///   use_bias: apply the positional bias for penetrating contacts
///   stats:    `max_penetration` is updated in place
///
/// For each contact: recomputes the separation from the bodies' current
/// transforms, solves the normal constraint, then the two friction axes clamped
/// to `config.friction` times the current normal impulse. Accumulated impulses
/// are clamped to be non-negative along the normal, so a contact can push but
/// never pull.
///
/// Contacts whose second body has been destroyed since generation are skipped;
/// a stale handle resolves to null rather than a dangling pointer.
///
/// Complexity: O(contacts).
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

/// Advance the bodies by one frame.
///
///   bodies: every body in the world; static bodies are read but not moved
///   list:   this frame's contacts, from `contacts.generate`
///   dt:     frame length in seconds, > 0
///
/// Returns per-frame counts and the worst penetration observed.
///
/// Runs `config.substeps` substeps, then one relax pass with the bias disabled
/// so the bias-injected separation velocity does not survive into the next
/// frame, then updates each dynamic body's sleep state.
///
/// Allocation-free and error-free: the contact list is sized in `World.init`.
///
/// Complexity: O(substeps * contacts + bodies).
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
