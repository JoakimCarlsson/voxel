//! One contact point, the list they are collected into, and how one is appended.
//!
//! A `Contact` is what the narrowphase produces, what `collision/manifold/reduce.zig`
//! selects from, and what `solver/` applies impulses to. A manifold point is an
//! ordinary `Contact`.
//!
//! # Conventions
//!
//! Metres and seconds. A contact normal points out of body `b` and into body
//! `a`. Negative separation means penetrating. The ground plane at y = 0 is not
//! a body; contacts against it use `ground` as the second body.
//!
//! # Materials
//!
//! A contact carries combined coefficients rather than the two material
//! indices: friction is the geometric mean and restitution the larger of the
//! two, both resolved by `voxel/material.zig` when the contact is generated. The
//! ground plane has no material, so a ground contact carries the body's own
//! coefficients unchanged.
//!
//! Thread safety: plain data. A `List` is owned by whoever is filling it.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const Body = @import("../../body/rigid_body.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

const Contact = @This();

a: Body.Id,
b: Body.Id,
/// Identity of this contact point, from geometry alone. `reduce` warm
/// starts a point it keeps from the previous frame's impulse under this
/// key.
id: PointId,
/// World-space centre of the surface voxel of `a` that produced this
/// contact. The bodies touch `voxelExtent` from it along `-normal`, which
/// is where the solver applies the impulse.
point: Vec3,
/// World-space normal, pointing out of `b` and into `a`.
normal: Vec3,
/// Anchors from each body's centre of mass to the contact point, stored in
/// that body's *local* frame. The solver rotates them into world space
/// every substep and re-derives the separation from them, which is the
/// whole point of substepping: the constraint tracks the body as it moves
/// instead of being frozen at the start of the frame.
/// For ground contacts `anchor_b` is already a world point.
anchor_a: Vec3,
anchor_b: Vec3,
/// Separation at generation time, in metres. Negative means penetrating.
separation: f32,
/// Coulomb friction coefficient for this contact's material pair.
friction: f32,
/// Coefficient of restitution for this contact's material pair.
restitution: f32,
/// Relative normal velocity at generation time, in m/s. Negative means the
/// bodies are approaching. Sampled before this frame's gravity is
/// integrated, which is the speed the restitution pass rebounds from.
approach_velocity: f32,
/// Accumulated impulses, kept across substeps within a frame.
normal_impulse: f32 = 0,
/// Largest value `normal_impulse` reached during this frame, in N.s.
///
/// The solve's final relax pass drives the accumulated impulse back towards
/// zero, and reaches zero at a contact the frame ends separating, so the peak
/// rather than the final value is what the severity of a collision is read
/// from. `destruction/impact.zig` is what reads it. Reset every frame with the
/// rest of the point, and never warm started.
peak_normal_impulse: f32 = 0,
tangent_impulse: [2]f32 = .{ 0, 0 },
/// Accumulated angular impulses in kg m^2/s, about the normal and then the
/// two tangent axes. Not warm started: the cache carries the linear axes
/// only.
angular_impulse: [3]f32 = .{ 0, 0, 0 },

/// Sentinel second body meaning the infinite ground plane at y = 0.
///
/// The plane has infinite mass and no transform, so the solver treats a contact
/// against it as one-sided.
pub const ground = Body.Id.none;

/// Index into `Body.neighbours` of the ground plane's only face, +Y.
pub const ground_face: usize = 3;

/// Geometric identity of one contact point, stable from one frame to the next.
///
/// The pair of bodies, the face of the other body the contact rests on, and
/// **the surface voxel of `a` that produced it**. That voxel is a coordinate in
/// `a`'s own lattice, so it does not move while the bodies do: a contact keeps
/// its identity for as long as the same voxel touches the same face, however far
/// the pair slides or turns.
///
/// This used to key on the voxel cell of the *other* body that the contact point
/// fell in, which moves whenever the pair shifts. On a heap of small bodies that
/// churned 73% of identities every frame, so the warm-start cache missed, the
/// solve threw its accumulated impulses away every frame, and the penetration it
/// never worked out kept pushing the heap around. See `docs/physics.md`.
///
/// Nothing in it comes from a position in a list, so a point keeps its identity
/// across a reordered contact list, a body waking, and the destruction of a
/// voxel elsewhere on either surface.
///
/// `extern` with a `u32` face, so the struct has no padding. Several tests
/// compare these by their bytes, and undefined padding makes that comparison
/// report differences that are not there.
pub const PointId = extern struct {
    a: Body.Id,
    b: Body.Id,
    /// Index into `Body.neighbours` of the other body's face this contact rests
    /// on. 3, the +Y face, for a ground contact.
    face: u32,
    /// The surface voxel of `a` that produced this contact, in `a`'s lattice.
    voxel: IVec3,
};

/// The identity of the contact that voxel `voxel` of `a` makes against face
/// `face` of `b`.
pub fn identity(a: Body.Id, b: Body.Id, face: usize, voxel: IVec3) PointId {
    return .{ .a = a, .b = b, .face = @intCast(face), .voxel = voxel };
}

/// The frame's contacts, stored struct-of-arrays.
///
/// The solver walks the whole set once per substep touching a few fields at a
/// time, so a struct-of-arrays layout keeps each pass sequential in memory.
pub const List = std.MultiArrayList(Contact);

/// What one round of contact generation did.
pub const Stats = struct {
    generated: u32 = 0,
    /// Contacts that did not fit in the budget. Not an error: a design decision
    /// surfaced as a number, so silent truncation cannot masquerade as success.
    dropped: u32 = 0,
    pairs_tested: u32 = 0,
};

/// Append `c` to `out`, or count it as dropped once `out` holds `limit`.
///
/// A full list is a budget decision rather than an error; see AGENTS.md
/// invariant 4.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
pub fn push(out: *List, gpa: std.mem.Allocator, stats: *Stats, limit: usize, c: Contact) !void {
    if (out.len >= limit) {
        stats.dropped += 1;
        return;
    }
    try out.append(gpa, c);
    stats.generated += 1;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A contact carrying only what reduction and the solver read, for a test that
/// needs a contact list rather than a pair of bodies.
pub fn synthetic(a: Body.Id, b: Body.Id, voxel: IVec3, point: Vec3, normal: Vec3, separation: f32) Contact {
    return .{
        .a = a,
        .b = b,
        .id = .{ .a = a, .b = b, .face = ground_face, .voxel = voxel },
        .point = point,
        .normal = normal,
        .anchor_a = .zero,
        .anchor_b = .zero,
        .separation = separation,
        .friction = 0,
        .restitution = 0,
        .approach_velocity = 0,
    };
}

/// A handle standing for body number `i`, for synthetic contacts.
pub fn handle(i: u24) Body.Id {
    return .{ .index = i, .gen = 0 };
}

test "an identity names the voxel that made the contact, not where it landed" {
    const a = handle(1);
    const v = IVec3.init(3, -1, 7);
    const id = identity(a, ground, ground_face, v);
    try testing.expect(id.b.isNone());
    try testing.expectEqual(@as(u32, ground_face), id.face);
    try testing.expectEqual(v, id.voxel);
}

test "an identity has no padding, so comparing two by their bytes is meaningful" {
    var x: PointId = undefined;
    var y: PointId = undefined;
    @memset(std.mem.asBytes(&x), 0xaa);
    @memset(std.mem.asBytes(&y), 0x55);
    const made = identity(handle(2), handle(3), 4, IVec3.init(-5, 6, -7));
    x = made;
    y = made;
    try testing.expectEqualSlices(u8, std.mem.asBytes(&x), std.mem.asBytes(&y));
}

test "a full list drops rather than failing, and counts what it dropped" {
    const gpa = testing.allocator;
    var list: List = .empty;
    defer list.deinit(gpa);

    var stats: Stats = .{};
    const c = synthetic(handle(1), ground, IVec3.zero, Vec3.zero, Vec3.init(0, 1, 0), -0.01);
    try push(&list, gpa, &stats, 2, c);
    try push(&list, gpa, &stats, 2, c);
    try push(&list, gpa, &stats, 2, c);

    try testing.expectEqual(@as(usize, 2), list.len);
    try testing.expectEqual(@as(u32, 2), stats.generated);
    try testing.expectEqual(@as(u32, 1), stats.dropped);
}
