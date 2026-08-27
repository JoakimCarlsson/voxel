//! Contacts against the infinite ground plane at y = 0.
//!
//! The plane has no transform, no voxels and infinite mass, so a contact against
//! it names `Contact.ground` as its second body and the solver treats it as
//! one-sided. Every dynamic awake body is tested against it.
//!
//! The plane has no material, so each contact carries the coefficients of the
//! surface voxel of `a` that produced it, uncombined.
//!
//! Units: metres, world space. Thread safety: writes only the list it is given.
const std = @import("std");
const material = @import("../../voxel/material.zig");
const math = @import("../../core/math.zig");
const probe_mod = @import("probe.zig");
const Body = @import("../../voxel/Body.zig");
const Contact = @import("Contact.zig");

const Vec3 = math.Vec3;

/// Append `a`'s contacts against the ground plane at y = 0.
///
///   limit: contacts `out` may hold before the rest are counted as dropped
///
/// Against a fixed normal the voxel extent depends only on `a`'s rotation, so it
/// is found once here rather than per surface voxel.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
pub fn groundContacts(
    out: *Contact.List,
    gpa: std.mem.Allocator,
    stats: *Contact.Stats,
    limit: usize,
    id: Body.Id,
    a: *const Body,
) !void {
    const extent = probe_mod.voxelExtent(a, Vec3.init(0, 1, 0));
    for (a.surface.items) |v| {
        const p = a.voxelCenterWorld(v);
        const separation = p.y - extent;
        if (separation >= probe_mod.speculative_margin) continue;
        const mat = a.grid.at(v);
        try Contact.push(out, gpa, stats, limit, .{
            .a = id,
            .b = Contact.ground,
            .id = Contact.identity(id, Contact.ground, null, Contact.ground_face, p),
            .point = p,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
            .anchor_b = p,
            .separation = separation,
            .friction = material.get(mat).contact.friction,
            .restitution = material.get(mat).contact.restitution,
            .approach_velocity = a.velocityAt(p).y,
        });
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("../../core/config.zig");
const edit = @import("../../voxel/edit.zig");
const Chunk = @import("../../voxel/Chunk.zig");

const IVec3 = math.IVec3;
const half = probe_mod.half;

/// One dynamic single-voxel body turned `angle` about +Z, with its centre of
/// mass half a voxel above the plane, and the contacts it makes.
fn cornerAt(gpa: std.mem.Allocator, angle: f32, out: *Contact.List) !void {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .dynamic);
    defer body.deinit(gpa);
    _ = try edit.fillBox(gpa, &body, IVec3.zero, IVec3.zero, material.concrete);
    try body.refresh(gpa);
    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), angle);
    body.pos.y = half;

    var stats: Contact.Stats = .{};
    try groundContacts(out, gpa, &stats, config.budget.contacts, Contact.handle(1), &body);
}

test "a turned voxel meets the ground on its corner, not its centre" {
    const gpa = testing.allocator;
    var out: Contact.List = .empty;
    defer out.deinit(gpa);

    try cornerAt(gpa, std.math.pi / 4.0, &out);
    try testing.expect(out.len > 0);
    try testing.expectApproxEqAbs(half - half * @sqrt(2.0), out.slice().items(.separation)[0], 1e-6);
}

test "the ground separation follows the corner at every angle" {
    const gpa = testing.allocator;
    for ([_]f32{ 0.0, 0.2, 0.5, 0.9, std.math.pi / 4.0, 1.2 }) |angle| {
        var out: Contact.List = .empty;
        defer out.deinit(gpa);

        try cornerAt(gpa, angle, &out);
        const reach = half * (@abs(@sin(angle)) + @abs(@cos(angle)));
        try testing.expectApproxEqAbs(half - reach, out.slice().items(.separation)[0], 1e-6);
    }
}

test "a ground contact names the plane and points straight up" {
    const gpa = testing.allocator;
    var out: Contact.List = .empty;
    defer out.deinit(gpa);

    try cornerAt(gpa, 0, &out);
    const slice = out.slice();
    for (0..out.len) |i| {
        try testing.expect(slice.items(.b)[i].isNone());
        try testing.expect(slice.items(.normal)[i].eqlApprox(Vec3.init(0, 1, 0), 1e-6));
        try testing.expectEqual(@as(u8, Contact.ground_face), slice.items(.id)[i].face);
    }
}

test "a body clear of the plane makes no ground contact" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .dynamic);
    defer body.deinit(gpa);
    _ = try edit.fillBox(gpa, &body, IVec3.zero, IVec3.init(1, 1, 1), material.concrete);
    try body.refresh(gpa);
    body.pos.y = 10;

    var out: Contact.List = .empty;
    defer out.deinit(gpa);
    var stats: Contact.Stats = .{};
    try groundContacts(&out, gpa, &stats, config.budget.contacts, Contact.handle(1), &body);

    try testing.expectEqual(@as(usize, 0), out.len);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}
