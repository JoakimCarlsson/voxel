//! Impulses carried from one frame to the next, keyed by `Contact.PointId`.
//!
//! `reduce` seeds each manifold point it keeps from the matching entry. Raw
//! contacts are never warm started: only a point that survives reduction reaches
//! the solver, and only such a point is captured.
//!
//! A manifold whose supporting voxels are gone is not generated, so its entry is
//! not rewritten and disappears with the next `capture`. A fragment collapse
//! split off carries a new `Body.Id`, so every one of its points has a new
//! identity and it starts cold.
//!
//! Usage: `reduce` reads it; `capture` rewrites it after the solve. Both take an
//! allocator.
//!
//! Thread safety: none.
const std = @import("std");
const Contact = @import("../narrowphase/Contact.zig");

const Cache = @This();

const Key = struct {
    a: u32,
    b: u32,
    face: u8,
    cx: i32,
    cy: i32,
    cz: i32,
};

const Impulses = struct {
    normal: f32,
    tangent: [2]f32,
};

prev: std.AutoHashMapUnmanaged(Key, Impulses) = .empty,

pub fn deinit(self: *Cache, gpa: std.mem.Allocator) void {
    self.prev.deinit(gpa);
    self.* = undefined;
}

fn key(id: Contact.PointId) Key {
    return .{
        .a = @bitCast(id.a),
        .b = @bitCast(id.b),
        .face = id.face,
        .cx = id.cell.x,
        .cy = id.cell.y,
        .cz = id.cell.z,
    };
}

/// The impulses point `id` carried last frame, or null when it is new.
pub fn lookup(self: *const Cache, id: Contact.PointId) ?Impulses {
    return self.prev.get(key(id));
}

/// Record this frame's solved impulses for the next frame to warm start
/// from. Points that no longer exist simply fall out of the map, and the
/// first of two points sharing an identity is the one kept.
///
/// Errors: `error.OutOfMemory`.
pub fn capture(self: *Cache, gpa: std.mem.Allocator, list: *const Contact.List) !void {
    self.prev.clearRetainingCapacity();
    const slice = list.slice();
    const ids = slice.items(.id);
    const normals = slice.items(.normal_impulse);
    const tangents = slice.items(.tangent_impulse);
    for (0..list.len) |i| {
        if (normals[i] == 0 and tangents[i][0] == 0 and tangents[i][1] == 0) continue;
        const gop = try self.prev.getOrPut(gpa, key(ids[i]));
        if (gop.found_existing) continue;
        gop.value_ptr.* = .{ .normal = normals[i], .tangent = tangents[i] };
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("../../core/math.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

/// One captured contact with the impulses it solved to.
fn solved(cell: IVec3, normal_impulse: f32) Contact {
    var c = Contact.synthetic(
        Contact.handle(1),
        Contact.handle(2),
        cell,
        Vec3.zero,
        Vec3.init(0, 1, 0),
        -0.01,
    );
    c.normal_impulse = normal_impulse;
    c.tangent_impulse = .{ 0.5, -0.25 };
    return c;
}

test "a captured point is found again by its identity" {
    const gpa = testing.allocator;
    var cache: Cache = .{};
    defer cache.deinit(gpa);

    var list: Contact.List = .empty;
    defer list.deinit(gpa);
    try list.append(gpa, solved(IVec3.init(1, 2, 3), 7.5));
    try cache.capture(gpa, &list);

    const warm = cache.lookup(list.get(0).id).?;
    try testing.expectEqual(@as(f32, 7.5), warm.normal);
    try testing.expectEqual(@as(f32, 0.5), warm.tangent[0]);
    try testing.expect(cache.lookup(.{
        .a = Contact.handle(1),
        .b = Contact.handle(2),
        .face = Contact.ground_face,
        .cell = IVec3.init(9, 9, 9),
    }) == null);
}

test "a point that solved to nothing is not captured" {
    const gpa = testing.allocator;
    var cache: Cache = .{};
    defer cache.deinit(gpa);

    var list: Contact.List = .empty;
    defer list.deinit(gpa);
    var cold = solved(IVec3.zero, 0);
    cold.tangent_impulse = .{ 0, 0 };
    try list.append(gpa, cold);
    try cache.capture(gpa, &list);

    try testing.expect(cache.lookup(list.get(0).id) == null);
}

test "two points sharing an identity keep the first impulse" {
    const gpa = testing.allocator;
    var cache: Cache = .{};
    defer cache.deinit(gpa);

    var list: Contact.List = .empty;
    defer list.deinit(gpa);
    try list.append(gpa, solved(IVec3.zero, 3.0));
    try list.append(gpa, solved(IVec3.zero, 9.0));
    try cache.capture(gpa, &list);

    try testing.expectEqual(@as(f32, 3.0), cache.lookup(list.get(0).id).?.normal);
}

test "capturing a new frame forgets the points the old one had" {
    const gpa = testing.allocator;
    var cache: Cache = .{};
    defer cache.deinit(gpa);

    var first: Contact.List = .empty;
    defer first.deinit(gpa);
    try first.append(gpa, solved(IVec3.init(1, 0, 0), 4.0));
    try cache.capture(gpa, &first);

    var second: Contact.List = .empty;
    defer second.deinit(gpa);
    try second.append(gpa, solved(IVec3.init(2, 0, 0), 4.0));
    try cache.capture(gpa, &second);

    try testing.expect(cache.lookup(first.get(0).id) == null);
    try testing.expect(cache.lookup(second.get(0).id) != null);
}
