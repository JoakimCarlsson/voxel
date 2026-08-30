//! The per-contact quantities every solver pass derives before it applies an
//! impulse: the friction basis, the effective masses, the lever arm, and the
//! compliance coefficients.
//!
//! All of them are re-derived from the bodies' *current* transforms rather than
//! cached at the start of the frame, so a constraint tracks its body through the
//! substeps.
//!
//! Units: metres, seconds, kilograms. An effective mass is in kg, an angular one
//! in kg m^2.
//!
//! Allocation: none. Errors: none. Thread safety: pure reads of the bodies.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const Body = @import("../body/rigid_body.zig");

const Mat3 = math.Mat3;
const Vec3 = math.Vec3;

/// Maximum speed the positional bias may impart, in m/s.
///
/// Bounds the correction applied to a deeply penetrating contact, so recovery
/// takes several frames instead of one large impulse.
pub const max_bias_velocity: f32 = 3.0;

/// Tilt at which a voxel's contact patch has narrowed to one corner, as the sine
/// of the angle between the contact normal and the voxel's nearest face.
///
/// Larger keeps a resting body steadier and makes it slower to tip; smaller
/// approaches a step, which does not settle at all.
const tip_tolerance: f32 = 0.25;

/// Coefficients of a compliant (spring-damper) contact constraint, derived for
/// one substep length.
pub const Soft = struct {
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
    pub fn make(hertz: f32, damping: f32, h: f32) Soft {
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
    pub const rigid: Soft = .{ .bias_rate = 0, .mass_scale = 1, .impulse_scale = 0 };
};

/// Orthonormal basis for the friction plane of a contact.
///
///   n: unit contact normal
///
/// Returns two unit vectors, mutually perpendicular and both perpendicular to
/// `n`, and the same pair for the same `n` on every call. Friction impulses
/// accumulate against these axes across substeps and frames.
pub fn tangentBasis(n: Vec3) [2]Vec3 {
    const a: Vec3 = if (@abs(n.x) < 0.9) Vec3.init(1, 0, 0) else Vec3.init(0, 1, 0);
    const t0 = a.sub(n.scale(a.dot(n))).normalize();
    return .{ t0, n.cross(t0) };
}

/// Effective mass of a contact along one direction, in kg.
///
///   a:   the dynamic body
///   b:   the other body, or null for the immovable ground plane
///   ia:  `a`'s world inverse inertia, from `Body.invInertiaWorld`
///   ib:  `b`'s, or `Mat3.zero` when there is no `b`
///   ra:  world offset from `a`'s centre of mass to the contact point
///   rb:  world offset from `b`'s centre of mass to the contact point
///   dir: unit direction the impulse will act along
///
/// Returns the mass an impulse along `dir` acts against, including the angular
/// term from both bodies, or 0 when neither body can move.
pub fn effectiveMass(
    a: *const Body,
    b: ?*const Body,
    ia: Mat3,
    ib: Mat3,
    ra: Vec3,
    rb: Vec3,
    dir: Vec3,
) f32 {
    var k = a.inv_mass;
    const ca = ra.cross(dir);
    k += ia.mulVec(ca).cross(ra).dot(dir);
    if (b) |bb| {
        k += bb.inv_mass;
        const cb = rb.cross(dir);
        k += ib.mulVec(cb).cross(rb).dot(dir);
    }
    return if (k > 0) 1.0 / k else 0;
}

/// Reciprocal of the pair's angular mass about `axis`, in 1/(kg m^2). Zero when
/// neither body can rotate.
///
/// Takes both world inverse inertia tensors; pass `Mat3.zero` for a side that is
/// the ground plane or cannot rotate.
pub fn effectiveAngularMass(ia: Mat3, ib: Mat3, axis: Vec3) f32 {
    const k = axis.dot(ia.mulVec(axis)) + axis.dot(ib.mulVec(axis));
    return if (k > 0) 1.0 / k else 0;
}

/// Lever arm from a body's centre of mass to the point a contact acts on.
///
///   body:       the body whose voxel produced the contact
///   center_arm: world-space arm to that voxel's centre
///   n:          contact normal
///
/// The offset is the contact patch's centre of pressure on the voxel's box: the
/// face centre while the box lies square against the surface, migrating towards
/// the corner as it tilts and reaching it at `tip_tolerance`. Re-derived from
/// `body`'s current rotation every substep. See `docs/physics.md`.
pub fn surfaceArm(body: *const Body, center_arm: Vec3, n: Vec3) Vec3 {
    const down = body.dirToLocal(n.neg());
    const half = config.voxel_size * 0.5;
    const offset = Vec3.init(
        half * std.math.clamp(down.x / tip_tolerance, -1, 1),
        half * std.math.clamp(down.y / tip_tolerance, -1, 1),
        half * std.math.clamp(down.z / tip_tolerance, -1, 1),
    );
    return center_arm.add(body.rot.rotate(offset));
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;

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

test "a rigid constraint has no bias and no compliance" {
    try testing.expectEqual(@as(f32, 0), Soft.rigid.bias_rate);
    try testing.expectEqual(@as(f32, 1), Soft.rigid.mass_scale);
    try testing.expectEqual(@as(f32, 0), Soft.rigid.impulse_scale);
}

test "a stiffer constraint pushes apart harder for the same penetration" {
    const h = config.dt / @as(f32, @floatFromInt(config.substeps));
    const soft = Soft.make(10, config.contact_damping, h);
    const stiff = Soft.make(60, config.contact_damping, h);
    try testing.expect(stiff.bias_rate > soft.bias_rate);
    try testing.expect(stiff.mass_scale > soft.mass_scale);
    try testing.expect(stiff.impulse_scale < soft.impulse_scale);
}

/// One refreshed body of `kind` filling `[lo, hi]`, drawing from `pool`.
fn boxBody(gpa: std.mem.Allocator, pool: *Chunk.Pool, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body {
    var body = Body.init(pool, kind);
    _ = try body.fillBox(gpa, lo, hi, material.concrete);
    try body.refresh(gpa);
    return body;
}

test "a static body contributes no mass to a contact" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);

    var dynamic = try boxBody(gpa, &pool, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    defer dynamic.deinit(gpa);
    var static = try boxBody(gpa, &pool, .static, IVec3.zero, IVec3.init(1, 1, 1));
    defer static.deinit(gpa);

    const up = Vec3.init(0, 1, 0);
    const arm = Vec3.init(0, -0.05, 0);
    const id = dynamic.invInertiaWorld();
    const is = static.invInertiaWorld();
    const alone = effectiveMass(&dynamic, null, id, Mat3.zero, arm, Vec3.zero, up);
    const against_static = effectiveMass(&dynamic, &static, id, is, arm, arm, up);
    try testing.expectApproxEqAbs(alone, against_static, 1e-6);

    const pair = effectiveMass(&dynamic, &dynamic, id, id, arm, arm, up);
    try testing.expect(pair < alone);
}

test "the surface arm sits at the face centre square on and at the corner tilted" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = try boxBody(gpa, &pool, .dynamic, IVec3.zero, IVec3.zero);
    defer body.deinit(gpa);

    const half = config.voxel_size * 0.5;
    const up = Vec3.init(0, 1, 0);

    const square = surfaceArm(&body, Vec3.zero, up);
    try testing.expect(square.eqlApprox(Vec3.init(0, -half, 0), 1e-6));

    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 4.0);
    const tilted = body.rot.rotateInv(surfaceArm(&body, Vec3.zero, up));
    try testing.expectApproxEqAbs(half, @abs(tilted.x), 1e-6);
    try testing.expectApproxEqAbs(half, @abs(tilted.y), 1e-6);
}
