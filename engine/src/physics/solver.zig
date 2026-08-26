//! Rigid body contact solver.
//!
//! Resolves a frame's contacts by applying impulses to body velocities, then
//! integrating transforms. Gravity is applied here, not by the caller.
//!
//! The contacts it is given are `contacts.reduce`'s manifold points, not the
//! raw per-voxel list. Nothing here knows that: a manifold point is an ordinary
//! `contacts.Contact`.
//!
//! Algorithm: substepped sequential impulses. One frame of `dt` is divided into
//! `config.substeps` substeps; each substep integrates velocity, warm starts
//! every contact from its accumulated impulse, solves every contact once
//! against the transforms as they are at that instant, then integrates position.
//! Normal constraints are compliant, parameterised by `config.contact_hertz`
//! and `config.contact_damping`. Friction is Coulomb, clamped to the contact's
//! own coefficient times the normal impulse. After the substeps, one relax pass
//! re-solves with the positional bias disabled, then one restitution pass
//! rebounds the contacts that bounce.
//!
//! Friction and restitution come from the contact, not from a global constant:
//! `contacts.generate` resolves the material pair once. See
//! `voxel/material.zig`.
//!
//! Units: metres, seconds, kilograms. Impulses are N.s.
//!
//! The substeps run per island rather than per frame: `islands.build` groups
//! the contacts into sets that share no body, and each set is carried through
//! the substep loop on its own, in any order.
//!
//! Preconditions:
//!   - `contacts.generate` has run for this frame, against these bodies.
//!   - `contacts.reduce` has coalesced that list; the solver is given its
//!     manifold points, and the order they arrive in is part of the result.
//!   - `islands.build` has run for that same list.
//!   - Every body's mass properties are current (`Body.refresh`).
//!
//! Mutates: `Body.vel`, `Body.omega`, `Body.pos`, `Body.rot`, `Body.asleep`,
//! `Body.sleep_timer`, and the accumulated impulses in the contact list.
//! Static bodies are never moved.
//!
//! Allocation: none. Errors: none.
//!
//! Thread safety: `step` is single-threaded. `stepThreaded` solves islands
//! concurrently; no dynamic body belongs to two islands, and a static body is
//! read by any number of them and written by none.
const std = @import("std");
const config = @import("../core/config.zig");
const contacts = @import("contacts.zig");
const islands = @import("islands.zig");
const math = @import("../core/math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");

const Vec3 = math.Vec3;

/// Per-frame solver results, for diagnostics and for the caller's frame stats.
pub const Stats = struct {
    /// Dynamic bodies still simulating after the sleep check.
    awake: u32 = 0,
    /// Dynamic bodies asleep after the sleep check.
    asleep: u32 = 0,
    /// Manifold points the solver was given.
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

/// Contacts a task must be given before it is worth starting.
const min_contacts_per_task: u32 = 64;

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
/// The seed axis is whichever of x or y is less aligned with `n`, so the cross
/// product that builds the pair is never near-degenerate.
fn tangentBasis(n: Vec3) [2]Vec3 {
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

/// Tilt at which a voxel's contact patch has narrowed to one corner, as the sine
/// of the angle between the contact normal and the voxel's nearest face.
///
/// Larger keeps a resting body steadier and makes it slower to tip; smaller
/// approaches a step, which does not settle at all.
const tip_tolerance: f32 = 0.25;

/// Lever arm from a body's centre of mass to the point a contact acts on.
///
///   body:       the body whose voxel produced the contact
///   center_arm: world-space arm to that voxel's centre
///   n:          contact normal
///
/// The offset is the contact patch's centre of pressure on the voxel's box: the
/// face centre while the box lies square against the surface, migrating towards
/// the corner as it tilts and reaching it at `tip_tolerance`. Re-derived from
/// `body`'s current rotation every substep.
///
/// Clamped rather than stepped; see `docs/physics.md`.
fn surfaceArm(body: *const Body, center_arm: Vec3, n: Vec3) Vec3 {
    const down = body.dirToLocal(n.neg());
    const half = config.voxel_size * 0.5;
    const offset = Vec3.init(
        half * std.math.clamp(down.x / tip_tolerance, -1, 1),
        half * std.math.clamp(down.y / tip_tolerance, -1, 1),
        half * std.math.clamp(down.z / tip_tolerance, -1, 1),
    );
    return center_arm.add(body.rot.rotate(offset));
}

/// Reciprocal of the pair's angular mass about `axis`, in 1/(kg m^2). Zero when
/// neither body can rotate.
fn effectiveAngularMass(a: *const Body, b: ?*const Body, axis: Vec3) f32 {
    var k = axis.dot(a.invInertiaWorld().mulVec(axis));
    if (b) |bb| k += axis.dot(bb.invInertiaWorld().mulVec(axis));
    return if (k > 0) 1.0 / k else 0;
}

/// Apply gravity to each awake body of `members` for a substep of `h` seconds.
fn integrateVelocities(bodies: *Body.Map, members: []const Body.Id, h: f32) void {
    for (members) |id| {
        const body = bodies.get(id) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.vel.y += config.gravity * h;
    }
}

/// Advance the transform of each awake body of `members` by `h` seconds.
///
/// Orientation is integrated from angular velocity and renormalised, so
/// repeated substeps cannot accumulate a non-unit quaternion.
fn integratePositions(bodies: *Body.Map, members: []const Body.Id, h: f32) void {
    for (members) |id| {
        const body = bodies.get(id) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.pos = body.pos.add(body.vel.scale(h));
        body.rot = body.rot.integrate(body.omega, h);
    }
}

/// Apply the accumulated impulse of every contact in `order` to the body
/// velocities.
///
///   order: contact list indices to visit, in the order to visit them
///
/// Called once per substep, before `solveContacts`. The accumulated impulse is
/// the load the contact was carrying, so applying it up front leaves the solve
/// to compute only the correction. Contacts whose bodies no longer resolve are
/// skipped.
///
/// Reads the accumulated impulses; does not modify them.
fn warmStartContacts(bodies: *Body.Map, list: *contacts.List, order: []const u32) void {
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
        const arm_a = surfaceArm(a, a.rot.rotate(anchor_as[i]), n);
        const basis = tangentBasis(n);

        const p = n.scale(normal_impulses[i])
            .add(basis[0].scale(tangent_impulses[i][0]))
            .add(basis[1].scale(tangent_impulses[i][1]));

        const l = n.scale(angular_impulses[i][0])
            .add(basis[0].scale(angular_impulses[i][1]))
            .add(basis[1].scale(angular_impulses[i][2]));

        a.applyImpulse(p, a.pos.add(arm_a));
        a.applyAngularImpulse(l);
        if (b) |bb| {
            const arm_b = surfaceArm(a, bb.rot.rotate(anchor_bs[i]), n);
            bb.applyImpulse(p.neg(), bb.pos.add(arm_b));
            bb.applyAngularImpulse(l.neg());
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
/// For each contact: recomputes the separation from the bodies' current
/// transforms, solves the normal constraint, then the two sliding friction axes,
/// then rotation about all three, every one of them clamped to the contact's
/// friction times the current normal impulse. Accumulated impulses are clamped
/// to be non-negative along the normal, so a contact can push but never pull.
///
/// A contact that is not yet touching (positive separation) is resisted only as
/// far as the motion would close the remaining gap within this substep.
///
/// Contacts whose second body has been destroyed since generation are skipped;
/// a stale handle resolves to null rather than a dangling pointer.
///
/// Complexity: O(contacts).
fn solveContacts(
    bodies: *Body.Map,
    list: *contacts.List,
    order: []const u32,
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
    const frictions = slice.items(.friction);
    const normal_impulses = slice.items(.normal_impulse);
    const tangent_impulses = slice.items(.tangent_impulse);
    const angular_impulses = slice.items(.angular_impulse);

    for (order) |i| {
        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const basis = tangentBasis(n);
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const pa = a.pos.add(ra);
        const pb = if (b) |bb| bb.pos.add(rb) else rb;

        const s = base_seps[i] + pa.sub(pb).dot(n);
        if (s < -stats.max_penetration) stats.max_penetration = -s;

        const arm_a = surfaceArm(a, ra, n);
        const arm_b = if (b == null) rb else surfaceArm(a, rb, n);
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
                bias = @max(soft.bias_rate * s, -max_bias_velocity);
                mass_scale = soft.mass_scale;
                impulse_scale = soft.impulse_scale;
            }

            const m = effectiveMass(a, b, arm_a, arm_b, n);
            const delta = -m * mass_scale * (vn + bias) - impulse_scale * normal_impulses[i];
            const total = @max(normal_impulses[i] + delta, 0);
            const applied = total - normal_impulses[i];
            normal_impulses[i] = total;
            profile.countFine(.solver_impulses, 1);

            const p = n.scale(applied);
            a.applyImpulse(p, point_a);
            if (b) |bb| bb.applyImpulse(p.neg(), point_b);
        }

        {
            const limit = frictions[i] * normal_impulses[i];
            for (basis, 0..) |t, k| {
                const va = a.vel.add(a.omega.cross(arm_a));
                const vb = if (b) |bb| bb.vel.add(bb.omega.cross(arm_b)) else Vec3.zero;
                const vt = va.sub(vb).dot(t);

                const m = effectiveMass(a, b, arm_a, arm_b, t);
                const delta = -m * vt;
                const total = std.math.clamp(tangent_impulses[i][k] + delta, -limit, limit);
                const applied = total - tangent_impulses[i][k];
                tangent_impulses[i][k] = total;

                const p = t.scale(applied);
                a.applyImpulse(p, point_a);
                if (b) |bb| bb.applyImpulse(p.neg(), point_b);
            }
        }

        {
            const limit = frictions[i] * config.angular_friction_radius * normal_impulses[i];
            for ([_]Vec3{ n, basis[0], basis[1] }, 0..) |axis, k| {
                const w = a.omega.sub(if (b) |bb| bb.omega else Vec3.zero);

                const m = effectiveAngularMass(a, b, axis);
                const delta = -m * w.dot(axis);
                const total = std.math.clamp(angular_impulses[i][k] + delta, -limit, limit);
                const applied = total - angular_impulses[i][k];
                angular_impulses[i][k] = total;

                const l = axis.scale(applied);
                a.applyAngularImpulse(l);
                if (b) |bb| bb.applyAngularImpulse(l.neg());
            }
        }
    }
}

/// Rebound the contacts of `order` that bounce, once per frame.
///
///   order: contact list indices to visit, in the order to visit them
///
/// Runs after the relax pass, on the velocities the frame ends with. A contact
/// bounces only when it carries a non-zero restitution, closed at more than
/// `config.restitution_threshold` when the frame's contacts were generated, and
/// actually took load during the solve; everything else is skipped, so a scene
/// of materials that do not bounce pays one pass of comparisons.
///
/// The rebound accumulates into the contact's normal impulse under the same
/// non-negative clamp as the solve, so it can add separation velocity but never
/// pull the bodies together.
///
/// Complexity: O(contacts).
fn applyRestitution(bodies: *Body.Map, list: *contacts.List, order: []const u32) void {
    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    const anchor_as = slice.items(.anchor_a);
    const anchor_bs = slice.items(.anchor_b);
    const restitutions = slice.items(.restitution);
    const approaches = slice.items(.approach_velocity);
    const normal_impulses = slice.items(.normal_impulse);

    for (order) |i| {
        if (restitutions[i] == 0) continue;
        if (approaches[i] > -config.restitution_threshold) continue;
        if (normal_impulses[i] == 0) continue;

        const a = bodies.get(a_ids[i]) orelse continue;
        const b: ?*Body = if (b_ids[i].isNone()) null else bodies.get(b_ids[i]);
        if (!b_ids[i].isNone() and b == null) continue;

        const n = normals[i];
        const ra = a.rot.rotate(anchor_as[i]);
        const rb = if (b) |bb| bb.rot.rotate(anchor_bs[i]) else anchor_bs[i];
        const arm_a = surfaceArm(a, ra, n);
        const arm_b = if (b == null) rb else surfaceArm(a, rb, n);
        const point_a = a.pos.add(arm_a);
        const point_b = if (b) |bb| bb.pos.add(arm_b) else rb;

        const va = a.vel.add(a.omega.cross(arm_a));
        const vb = if (b) |bb| bb.vel.add(bb.omega.cross(arm_b)) else Vec3.zero;
        const vn = va.sub(vb).dot(n);

        const m = effectiveMass(a, b, arm_a, arm_b, n);
        const delta = -m * (vn + restitutions[i] * approaches[i]);
        const total = @max(normal_impulses[i] + delta, 0);
        const applied = total - normal_impulses[i];
        normal_impulses[i] = total;

        const p = n.scale(applied);
        a.applyImpulse(p, point_a);
        if (b) |bb| bb.applyImpulse(p.neg(), point_b);
    }
}

/// Advance one island through the whole frame.
///
///   index: island to advance, into `set`
///   dt:    frame length in seconds, > 0
///   stats: `max_penetration` is raised in place
///
/// Runs `config.substeps` substeps over the island's own contacts and members,
/// then one relax pass with the bias disabled so the bias-injected separation
/// velocity does not survive into the next frame, then the restitution pass.
///
/// Touches no body outside the island, except to read a static one.
fn solveIsland(
    bodies: *Body.Map,
    list: *contacts.List,
    set: *const islands.Set,
    index: usize,
    dt: f32,
    stats: *Stats,
) void {
    const order = set.contactsOf(index);
    const members = set.membersOf(index);

    const h = dt / @as(f32, @floatFromInt(config.substeps));
    const inv_h = if (h > 0) 1.0 / h else 0;
    const soft = Soft.make(config.contact_hertz, config.contact_damping, h);

    for (0..config.substeps) |_| {
        integrateVelocities(bodies, members, h);
        warmStartContacts(bodies, list, order);
        solveContacts(bodies, list, order, inv_h, soft, true, stats);
        integratePositions(bodies, members, h);
    }

    solveContacts(bodies, list, order, inv_h, Soft.rigid, false, stats);
    applyRestitution(bodies, list, order);
}

/// Update every dynamic body's sleep state and count the outcome.
fn updateSleep(bodies: *Body.Map, dt: f32, stats: *Stats) void {
    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic) continue;
        if (body.updateSleep(dt)) stats.asleep += 1 else stats.awake += 1;
    }
}

/// Advance the bodies by one frame, one island at a time.
///
///   bodies: every body in the world; static bodies are read but not moved
///   list:   this frame's contacts, from `contacts.generate`
///   set:    the partition of `list`, from `islands.build`
///   dt:     frame length in seconds, > 0
///
/// Returns per-frame counts and the worst penetration observed.
///
/// Allocation-free and error-free: the contact list is sized in `World.init`.
///
/// Complexity: O(substeps * contacts + bodies).
pub fn step(bodies: *Body.Map, list: *contacts.List, set: *const islands.Set, dt: f32) Stats {
    const zone = profile.begin(.solve);
    defer zone.end();

    var stats: Stats = .{ .contacts = @intCast(list.len) };
    for (0..set.count()) |i| solveIsland(bodies, list, set, i, dt, &stats);
    updateSleep(bodies, dt, &stats);
    return stats;
}

/// Advance every `stride`-th island starting at `first`, then merge the
/// profiler's thread-local counters.
fn islandTask(
    bodies: *Body.Map,
    list: *contacts.List,
    set: *const islands.Set,
    first: u32,
    stride: u32,
    dt: f32,
    stats: *Stats,
) void {
    var i: usize = first;
    while (i < set.count()) : (i += stride) solveIsland(bodies, list, set, i, dt, stats);
    profile.flushThread();
}

/// `step`, with the islands spread over `workers` tasks.
///
///   io:      task runner; the calling thread runs one share itself
///   workers: tasks to fan out into, clamped to [1, `config.max_workers`]
///
/// Returns what `step` returns for the same inputs. The sleep pass stays on the
/// calling thread.
///
/// Uses fewer tasks than it was given, and runs on the calling thread alone,
/// unless each task gets an island of its own with `min_contacts_per_task`
/// contacts in it, and the islands beside the largest add up to that much
/// again. A frame whose contacts nearly all sit in one island therefore runs
/// serially however many workers it is given; `largest_island_fraction` reports
/// that case.
pub fn stepThreaded(
    bodies: *Body.Map,
    list: *contacts.List,
    set: *const islands.Set,
    dt: f32,
    io: std.Io,
    workers: u32,
) Stats {
    const zone = profile.begin(.solve);
    defer zone.end();

    const total: u32 = @intCast(list.len);
    const outside_largest = total - set.largest();
    const useful = @max(1, total / min_contacts_per_task);
    const n: u32 = @min(@min(@max(workers, 1), config.max_workers), @min(@as(u32, @intCast(set.count())), useful));
    var stats: Stats = .{ .contacts = total };
    if (n <= 1 or outside_largest < min_contacts_per_task) {
        for (0..set.count()) |i| solveIsland(bodies, list, set, i, dt, &stats);
        updateSleep(bodies, dt, &stats);
        return stats;
    }

    var shares: [config.max_workers]Stats = @splat(.{});
    var group: std.Io.Group = .init;
    for (1..n) |i| {
        group.async(io, islandTask, .{ bodies, list, set, @as(u32, @intCast(i)), n, dt, &shares[i] });
    }
    islandTask(bodies, list, set, 0, n, dt, &shares[0]);
    group.await(io) catch {};

    for (shares[0..n]) |share| {
        stats.max_penetration = @max(stats.max_penetration, share.max_penetration);
    }
    updateSleep(bodies, dt, &stats);
    return stats;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const Chunk = @import("../voxel/Chunk.zig");
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");
const Bvh = @import("Bvh.zig");
const IVec3 = math.IVec3;

const Sim = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: contacts.List = .empty,
    cache: contacts.Cache = .{},
    set: islands.Set = .empty,
    tree: Bvh = .{},
    manifolds: contacts.Manifolds = .empty,
    gpa: std.mem.Allocator,

    fn deinit(self: *Sim) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(self.gpa);
        self.bodies.deinit(self.gpa);
        self.list.deinit(self.gpa);
        self.manifolds.deinit(self.gpa);
        self.cache.deinit(self.gpa);
        self.set.deinit(self.gpa);
        self.tree.deinit(self.gpa);
        self.pool.deinit(self.gpa);
    }

    fn addBox(self: *Sim, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        return self.addBoxOf(kind, lo, hi, material.concrete);
    }

    fn addBoxOf(self: *Sim, kind: Body.Kind, lo: IVec3, hi: IVec3, mat: u8) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(self.gpa, &body, lo, hi, mat);
        try body.refresh(self.gpa);
        return try self.bodies.add(self.gpa, body);
    }

    fn frame(self: *Sim) !Stats {
        try self.tree.reserve(self.gpa);
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
        _ = try contacts.generate(&self.bodies, &self.tree, &self.list, self.gpa);
        try self.manifolds.reserve(self.gpa);
        _ = contacts.reduce(&self.list, &self.manifolds, &self.cache);
        try islands.build(&self.set, self.gpa, &self.bodies, &self.manifolds.points);
        const st = step(&self.bodies, &self.manifolds.points, &self.set, config.dt);
        try self.cache.capture(self.gpa, &self.manifolds.points);
        return st;
    }

    fn run(self: *Sim, frames: usize) !Stats {
        var last: Stats = .{};
        for (0..frames) |_| last = try self.frame();
        return last;
    }
};

/// Deepest point of `id`'s voxels below the ground plane, in metres. Zero when
/// nothing crosses it.
///
/// Measured from the eight corners of each surface voxel's cube, so the answer
/// does not depend on the collision model under test.
fn sunkBelowGround(sim: *Sim, id: Body.Id) f32 {
    const body = sim.bodies.get(id).?;
    const h = config.voxel_size * 0.5;
    var worst: f32 = 0;
    for (body.surface.items) |v| {
        const c = Body.voxelCenter(v);
        for (0..8) |i| {
            const corner = Vec3.init(
                if (i & 1 != 0) c.x + h else c.x - h,
                if (i & 2 != 0) c.y + h else c.y - h,
                if (i & 4 != 0) c.z + h else c.z - h,
            );
            worst = @min(worst, body.localToWorld(corner).y);
        }
    }
    return -worst;
}

/// How squarely `id` sits against the ground: 1 when one of its own axes points
/// straight up, falling off as it leans.
fn faceAlignment(sim: *Sim, id: Body.Id) f32 {
    const body = sim.bodies.get(id).?;
    const up = body.dirToLocal(Vec3.init(0, 1, 0));
    return @max(@abs(up.x), @max(@abs(up.y), @abs(up.z)));
}

test "a voxel dropped corner-down settles on a face, not on its corner" {
    const starts = [_]f32{ 0.2, 0.4, 0.6, std.math.pi / 4.0, 1.0, 1.1, 1.3, 1.5 };
    for (starts) |angle| {
        var sim = Sim{ .gpa = testing.allocator };
        defer sim.deinit();

        const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
        const body = sim.bodies.get(id).?;
        body.rot = math.Quat.fromAxisAngle(Vec3.init(1, 0, 1), angle);
        body.pos.y = 0.5;

        _ = try sim.run(400);

        try testing.expect(sim.bodies.get(id).?.asleep);
        try testing.expect(sunkBelowGround(&sim, id) < 0.002);
        try testing.expect(faceAlignment(&sim, id) > 0.96);
    }
}

test "a single voxel dropped spinning comes to rest and sleeps" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = 0.4;
    body.omega = Vec3.init(-6, -6, -6);

    _ = try sim.run(240);
    const settled = sim.bodies.get(id).?;
    try testing.expect(settled.asleep);
    try testing.expectEqual(@as(f32, 0), settled.omega.len());
}

test "a spinning voxel on the ground never spins itself up" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = config.voxel_size * 0.5;
    body.omega = Vec3.init(0, 8, 0);
    const started = body.omega.len();

    for (0..120) |_| {
        _ = try sim.frame();
        const now = sim.bodies.get(id).?;
        try testing.expect(now.omega.len() <= started + 1e-3);
        try testing.expect(now.vel.len() < 1.0);
    }
}

test "a rolling voxel is brought to a stop" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = config.voxel_size * 0.5;
    body.vel = Vec3.init(1.5, 0, 0);
    body.omega = Vec3.init(0, 0, -1.5 / (config.voxel_size * 0.5));

    _ = try sim.run(300);
    const settled = sim.bodies.get(id).?;
    try testing.expect(settled.asleep);
}

test "a free body falls at gravity" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    sim.bodies.get(id).?.pos.y = 50;
    const y0 = sim.bodies.get(id).?.pos.y;

    _ = try sim.run(60);

    const body = sim.bodies.get(id).?;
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
    try testing.expect(box.min.y > -config.voxel_size);
    try testing.expect(box.min.y < config.voxel_size);
    try testing.expect(body.asleep);
}

test "a resting stack does not sink or drift" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    _ = try sim.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(19, 5, 19));
    const top = try sim.addBox(.dynamic, IVec3.init(6, 6, 6), IVec3.init(13, 9, 13));

    const start = sim.bodies.get(top).?.pos;
    _ = try sim.run(300);
    const body = sim.bodies.get(top).?;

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

test "two bodies differing only in material settle differently" {
    const slid = struct {
        fn run(mat: u8) !f32 {
            var sim = Sim{ .gpa = testing.allocator };
            defer sim.deinit();

            const id = try sim.addBoxOf(.dynamic, IVec3.zero, IVec3.init(3, 3, 3), mat);
            const body = sim.bodies.get(id).?;
            body.pos.y = 0.2;
            body.vel = Vec3.init(4, 0, 0);
            const start = body.pos.x;

            _ = try sim.run(300);
            return sim.bodies.get(id).?.pos.x - start;
        }
    }.run;

    const concrete = try slid(material.concrete);
    const wood = try slid(material.wood);
    try testing.expect(wood > concrete + config.voxel_size);
}

test "a bouncy material rebounds harder than a dead one" {
    const rebound = struct {
        fn run(mat: u8) !f32 {
            var sim = Sim{ .gpa = testing.allocator };
            defer sim.deinit();

            const id = try sim.addBoxOf(.dynamic, IVec3.zero, IVec3.init(1, 1, 1), mat);
            sim.bodies.get(id).?.pos.y = 1.0;

            var best: f32 = 0;
            for (0..120) |_| {
                _ = try sim.frame();
                best = @max(best, sim.bodies.get(id).?.vel.y);
            }
            return best;
        }
    }.run;

    const concrete = try rebound(material.concrete);
    const wood = try rebound(material.wood);
    try testing.expect(wood > concrete + 0.2);
}
