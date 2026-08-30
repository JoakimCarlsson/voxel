//! Surface extraction: which of a region's voxels have a face exposed to air.
//!
//! Interior voxels can be neither seen nor touched, so contact generation only
//! ever iterates the surface. A region of n^3 voxels has O(n^2) of them.
//!
//! Connectivity is by face: a voxel is on the surface when at least one of its
//! six face neighbours is not solid.
//!
//! Allocation: `rebuild` grows the list it is given and retains its capacity.
//!
//! Thread safety: none.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const IVec3 = core.math.IVec3;
const Grid = voxel.Grid;

/// The six face directions, in the order every face index is taken in.
///
/// Contact identities, probe faces and the ground plane's face all index this
/// table, so reordering it changes simulation results. See
/// `physics/collision/narrowphase/`.
pub const neighbours = [6]IVec3{
    IVec3.init(-1, 0, 0),
    IVec3.init(1, 0, 0),
    IVec3.init(0, -1, 0),
    IVec3.init(0, 1, 0),
    IVec3.init(0, 0, -1),
    IVec3.init(0, 0, 1),
};

/// Refill `out` with every voxel of `grid` that has a face exposed to air.
///
/// Clears `out` first and retains its capacity, so steady-state rebuilds do not
/// allocate. Order is the grid's solid iteration order.
///
/// Errors: `error.OutOfMemory` when `out` must grow.
///
/// Complexity: O(solid voxels), six occupancy lookups each.
pub fn rebuild(gpa: std.mem.Allocator, grid: *const Grid, out: *std.ArrayList(IVec3)) !void {
    out.clearRetainingCapacity();
    var it = grid.solidIterator();
    while (it.next()) |item| {
        for (neighbours) |n| {
            if (!grid.isSolid(item.coord.add(n))) {
                try out.append(gpa, item.coord);
                break;
            }
        }
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const Chunk = voxel.Chunk;
const edit = voxel.edit;

test "a solid cube exposes its shell and hides its interior" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try edit.fillBox(gpa, &grid, IVec3.zero, IVec3.init(4, 4, 4), 1);

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(gpa);
    try rebuild(gpa, &grid, &out);

    try testing.expectEqual(@as(usize, 5 * 5 * 5 - 3 * 3 * 3), out.items.len);
    for (out.items) |v| {
        try testing.expect(v.x == 0 or v.x == 4 or v.y == 0 or v.y == 4 or v.z == 0 or v.z == 4);
    }
}

test "a single voxel is entirely surface" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try edit.fillBox(gpa, &grid, IVec3.zero, IVec3.zero, 1);

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(gpa);
    try rebuild(gpa, &grid, &out);
    try testing.expectEqual(@as(usize, 1), out.items.len);
}

test "an empty grid has no surface and a rebuild clears what was there" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(gpa);
    try out.append(gpa, IVec3.init(9, 9, 9));

    try rebuild(gpa, &grid, &out);
    try testing.expectEqual(@as(usize, 0), out.items.len);
}

test "the face table is six opposed unit directions" {
    try testing.expectEqual(@as(usize, 6), neighbours.len);
    for (0..3) |axis| {
        const negative = neighbours[axis * 2];
        const positive = neighbours[axis * 2 + 1];
        try testing.expect(negative.add(positive).eql(IVec3.zero));
    }
}
