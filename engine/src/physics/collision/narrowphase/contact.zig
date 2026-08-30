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
/// Derived from the pair of bodies, the face of the *reference* body the
/// contact rests on, and the voxel cell of the reference lattice the contact
/// point falls in. The reference body is `b`, or the world lattice when `b` is
/// `ground`.
///
/// Nothing in it comes from a position in a list, so a point keeps its identity
/// across a reordered contact list, a body waking, and the destruction of a
/// voxel elsewhere on either surface. A contact point is a surface voxel
/// centre, so the pair may slide up to half a voxel before the cell changes
/// while the two lattices are aligned.
///
/// Two points of one manifold falling in the same cell share an identity;
/// `Cache.capture` keeps the first and both warm start from that one impulse.
pub const PointId = struct {
    a: Body.Id,
    b: Body.Id,
    /// Index into `Body.neighbours` of the reference body's face this contact
    /// rests on. 3, the +Y face, for a ground contact.
    face: u8,
    /// Voxel coordinate of the reference lattice holding the contact point.
    cell: IVec3,
};

/// The identity of a contact at world point `point` against face `face` of `b`.
///
///   other: the body `b` resolves to, or null for the ground plane
pub fn identity(a: Body.Id, b: Body.Id, other: ?*const Body, face: usize, point: Vec3) PointId {
    return .{
        .a = a,
        .b = b,
        .face = @intCast(face),
        .cell = if (other) |o|
            o.worldToVoxel(point)
        else
            point.scale(1.0 / config.voxel_size).floorToI(),
    };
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
pub fn synthetic(a: Body.Id, b: Body.Id, cell: IVec3, point: Vec3, normal: Vec3, separation: f32) Contact {
    return .{
        .a = a,
        .b = b,
        .id = .{ .a = a, .b = b, .face = ground_face, .cell = cell },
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

test "a ground contact identity falls in the world lattice, not a body's" {
    const a = handle(1);
    const at = Vec3.init(0.3, -0.1, 0.7);
    const id = identity(a, ground, null, ground_face, at);
    try testing.expect(id.b.isNone());
    try testing.expectEqual(@as(u8, ground_face), id.face);
    try testing.expectEqual(at.scale(1.0 / config.voxel_size).floorToI(), id.cell);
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
