//! Load propagation over one body's voxels, and the failures it produces.
//!
//! # The model
//!
//! Every solid voxel carries its own weight, in units of the weight of one
//! voxel of the same material -- the units `material.physical.strength` is
//! already stated in, so no quantity here needs converting. Voxels at or below
//! `Body.anchor_below` are sinks: they take any load and pass none on, and they
//! never fail.
//!
//! `solve` computes each voxel's 6-connected graph distance to the nearest
//! anchor by breadth-first search, then walks the voxels in descending distance
//! and pushes each one's accumulated load onto its strictly nearer neighbours,
//! split evenly among them. Descending distance makes the flow acyclic, so one
//! pass is the whole answer and there is no relaxation loop to converge. A
//! voxel whose accumulated load exceeds its material's strength has failed.
//!
//! A voxel the search never reaches is connected to no anchor, so nothing holds
//! it up and nothing loads it: it is left alone for `World.collapse` to turn
//! into a falling body. A body with no anchor at all is therefore not stressed.
//!
//! A material whose strength is zero is not checked, so a row that has not
//! opted into the stress model does not crumble under its own weight.
//!
//! # Sag is progressive failure, not deformation
//!
//! Bodies are rigid and voxels sit on a lattice, so nothing here bends and
//! nothing sags in the literal sense. One call fails at most
//! `config.stress_failures_per_step` voxels, the most overloaded first, and
//! marks the body dirty; the next frame's pass sees the load their removal
//! redistributed onto the survivors. A structure comes apart over several
//! frames, from its weakest point outwards, rather than in one event -- which
//! is what reads as sagging at 60 Hz. Making the lattice deform instead is a
//! different engine.
//!
//! # What it does not do
//!
//! `solve` produces fracture and nothing else. Removing voxels changes
//! connectivity; splitting the body along that change is `World.collapse`'s
//! job, which it does off the dirty flag this pass sets.
//!
//! There is no bending moment and no lateral spreading. Two voxels the same
//! distance from an anchor never load each other, so load takes the shortest
//! route down and nothing else: a wall is a stack of independent vertical
//! fibres, each carrying what stands directly on it, and the jambs beside a
//! doorway carry everything above the opening. That is a load path, not a
//! stiffness solve, and it concentrates far harder than a real structure does.
//! `material.physical.strength` is calibrated against it; see `docs/physics.md`.
//!
//! # Budget
//!
//! `Scratch` is reserved once, for as many voxels as the caller asks for --
//! `config.budget.stress_voxels` in `World`. A body with more solid voxels than
//! that is skipped and says so in the result, rather than growing the scratch or
//! failing; see AGENTS.md invariant 4.
//!
//! Complexity: O(solid voxels). Allocation: none, given a reserved `Scratch`.
//!
//! Thread safety: none. `World` runs this on the thread that owns the frame.
const std = @import("std");
const config = @import("../core/config.zig");
const material = @import("material.zig");
const math = @import("../core/math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("Body.zig");

const IVec3 = math.IVec3;

/// Distance marking a voxel the anchor search never reached.
const unreached: u32 = std.math.maxInt(u32);

/// What one `solve` call did.
pub const Result = struct {
    /// Voxels the load walk visited. Zero for a body with no anchored voxel.
    examined: u32 = 0,
    /// Voxels removed from the grid for exceeding their strength.
    failed: u32 = 0,
    /// Whether the body held more solid voxels than the scratch was reserved
    /// for and was left untouched.
    skipped: bool = false,
};

/// Working storage for `solve`, reserved once and reused for every body and
/// every frame.
///
/// One entry per solid voxel of the body being solved, so a `Scratch` reserved
/// for n voxels serves any body up to that size and skips anything larger.
pub const Scratch = struct {
    /// Solid voxels this scratch was reserved for. Zero until `reserve`.
    capacity: usize = 0,
    /// Voxel coordinates, in the order the grid enumerated them.
    coords: std.ArrayList(IVec3) = .empty,
    /// Material index of each voxel in `coords`.
    mats: std.ArrayList(u8) = .empty,
    /// Graph distance to the nearest anchor, or `unreached`.
    dist: std.ArrayList(u32) = .empty,
    /// Accumulated load, in voxel-weights of the voxel's own material.
    load: std.ArrayList(f32) = .empty,
    /// Search visit order, as indices into the other lists. Non-decreasing in
    /// `dist`, which is what lets the load walk run in descending distance with
    /// no sort.
    order: std.ArrayList(u32) = .empty,
    /// Coordinate to index into the lists above.
    index: std.AutoHashMapUnmanaged(IVec3, u32) = .empty,

    /// Reserve room for `voxels` solid voxels, so `solve` allocates nothing and
    /// skips any body larger than that.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn reserve(self: *Scratch, gpa: std.mem.Allocator, voxels: usize) !void {
        const n = voxels;
        self.capacity = n;
        try self.coords.ensureTotalCapacity(gpa, n);
        try self.mats.ensureTotalCapacity(gpa, n);
        try self.dist.ensureTotalCapacity(gpa, n);
        try self.load.ensureTotalCapacity(gpa, n);
        try self.order.ensureTotalCapacity(gpa, n);
        try self.index.ensureTotalCapacity(gpa, @intCast(n));
    }

    pub fn deinit(self: *Scratch, gpa: std.mem.Allocator) void {
        self.coords.deinit(gpa);
        self.mats.deinit(gpa);
        self.dist.deinit(gpa);
        self.load.deinit(gpa);
        self.order.deinit(gpa);
        self.index.deinit(gpa);
        self.* = undefined;
    }

    fn clear(self: *Scratch) void {
        self.coords.clearRetainingCapacity();
        self.mats.clearRetainingCapacity();
        self.dist.clearRetainingCapacity();
        self.load.clearRetainingCapacity();
        self.order.clearRetainingCapacity();
        self.index.clearRetainingCapacity();
    }
};

/// Solve `body`'s load and remove the voxels that failed under it.
///
///   scratch: working storage, already `reserve`d; contents are replaced
///   body:    body to stress; its grid is edited and `Body.dirty` is set when
///            anything failed
///
/// Fails at most `config.stress_failures_per_step` voxels, the most overloaded
/// relative to their own strength first, so repeated calls take a structure
/// apart progressively. Anchored voxels never fail. Splitting the body along
/// the resulting holes is `World.collapse`'s job, not this one's.
///
/// Deterministic: the same grid and the same anchor height produce the same
/// failures.
///
/// Never returns an error. A body with more solid voxels than `scratch` was
/// reserved for is skipped and reported in the result.
///
/// Complexity: O(solid voxels). Allocation: none.
pub fn solve(scratch: *Scratch, body: *Body) Result {
    const zone = profile.begin(.stress);
    defer zone.end();

    if (body.grid.solid == 0) return .{};
    if (body.grid.solid > scratch.capacity) {
        profile.count(.stress_bodies_skipped, 1);
        return .{ .skipped = true };
    }

    scratch.clear();
    gather(scratch, body);
    flood(scratch, body.anchor_below);
    if (scratch.order.items.len == 0) return .{};

    spread(scratch);
    const failed = fail(scratch, body);

    profile.count(.stress_bodies, 1);
    profile.count(.stress_voxels_examined, scratch.order.items.len);
    profile.count(.stress_failures, failed);
    return .{ .examined = @intCast(scratch.order.items.len), .failed = failed };
}

/// Enumerate the body's solid voxels into `scratch`, each starting at its own
/// weight and at `unreached`.
fn gather(scratch: *Scratch, body: *const Body) void {
    var it = body.grid.solidIterator();
    while (it.next()) |item| {
        const i: u32 = @intCast(scratch.coords.items.len);
        scratch.coords.appendAssumeCapacity(item.coord);
        scratch.mats.appendAssumeCapacity(item.mat);
        scratch.dist.appendAssumeCapacity(unreached);
        scratch.load.appendAssumeCapacity(1);
        scratch.index.putAssumeCapacity(item.coord, i);
    }
}

/// Fill `dist` with the graph distance to the nearest voxel at or below
/// `anchor_below`, and `order` with the search's visit order.
///
/// Breadth-first over `Body.neighbours` in their declared order, seeded with
/// every anchor in enumeration order, so `order` comes out non-decreasing in
/// `dist` and depends on nothing but the grid.
fn flood(scratch: *Scratch, anchor_below: i32) void {
    for (scratch.coords.items, 0..) |v, i| {
        if (v.y > anchor_below) continue;
        scratch.dist.items[i] = 0;
        scratch.order.appendAssumeCapacity(@intCast(i));
    }

    var head: usize = 0;
    while (head < scratch.order.items.len) : (head += 1) {
        const vi = scratch.order.items[head];
        const v = scratch.coords.items[vi];
        const next = scratch.dist.items[vi] + 1;
        for (Body.neighbours) |off| {
            const wi = scratch.index.get(v.add(off)) orelse continue;
            if (scratch.dist.items[wi] != unreached) continue;
            scratch.dist.items[wi] = next;
            scratch.order.appendAssumeCapacity(wi);
        }
    }
}

/// Push every voxel's accumulated load onto its strictly nearer neighbours,
/// walking `order` backwards so no voxel is visited before everything it
/// carries.
fn spread(scratch: *Scratch) void {
    var i = scratch.order.items.len;
    while (i > 0) {
        i -= 1;
        const vi = scratch.order.items[i];
        const d = scratch.dist.items[vi];
        if (d == 0) continue;

        var lower: [Body.neighbours.len]u32 = undefined;
        var n: usize = 0;
        const v = scratch.coords.items[vi];
        for (Body.neighbours) |off| {
            const wi = scratch.index.get(v.add(off)) orelse continue;
            if (scratch.dist.items[wi] >= d) continue;
            lower[n] = wi;
            n += 1;
        }
        if (n == 0) continue;

        const share = scratch.load.items[vi] / @as(f32, @floatFromInt(n));
        for (lower[0..n]) |wi| scratch.load.items[wi] += share;
    }
}

/// One voxel that is over its limit, and by how much.
const Overload = struct {
    coord: IVec3,
    /// Accumulated load divided by the material's strength; above 1 by
    /// definition.
    ratio: f32,
};

/// Whether `a` should fail before `b`: more overloaded first, then lowest,
/// which puts the failure at the base of a column rather than anywhere in it.
fn worse(a: Overload, b: Overload) bool {
    if (a.ratio != b.ratio) return a.ratio > b.ratio;
    if (a.coord.y != b.coord.y) return a.coord.y < b.coord.y;
    if (a.coord.z != b.coord.z) return a.coord.z < b.coord.z;
    return a.coord.x < b.coord.x;
}

/// Worst-first list of the overloaded voxels, capped at
/// `config.stress_failures_per_step`.
const Worst = struct {
    items: [config.stress_failures_per_step]Overload = undefined,
    len: usize = 0,

    fn offer(self: *Worst, c: Overload) void {
        if (self.len < self.items.len) {
            self.items[self.len] = c;
            self.len += 1;
        } else if (worse(c, self.items[self.items.len - 1])) {
            self.items[self.items.len - 1] = c;
        } else return;

        var i = self.len - 1;
        while (i > 0 and worse(self.items[i], self.items[i - 1])) : (i -= 1) {
            std.mem.swap(Overload, &self.items[i], &self.items[i - 1]);
        }
    }
};

/// Remove the worst `config.stress_failures_per_step` overloaded voxels from
/// the grid and mark the body dirty. Returns how many went.
fn fail(scratch: *Scratch, body: *Body) u32 {
    var worst: Worst = .{};
    for (scratch.order.items) |vi| {
        if (scratch.dist.items[vi] == 0) continue;
        const limit = material.physical.strength(scratch.mats.items[vi]);
        if (limit <= 0) continue;
        const ratio = scratch.load.items[vi] / limit;
        if (ratio <= 1) continue;
        worst.offer(.{ .coord = scratch.coords.items[vi], .ratio = ratio });
    }

    for (worst.items[0..worst.len]) |c| _ = body.grid.clear(c.coord);
    if (worst.len > 0) body.dirty = true;
    return @intCast(worst.len);
}

const testing = std.testing;
const Chunk = @import("Chunk.zig");
const edit = @import("edit.zig");

/// A static body anchored at lattice height 0, with a reserved scratch, for the
/// tests below.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    body: Body = undefined,
    scratch: Scratch = .{},

    fn init(self: *Fixture, capacity: usize) !void {
        self.body = Body.init(&self.pool, .static);
        self.body.anchor_below = 0;
        try self.scratch.reserve(testing.allocator, capacity);
    }

    fn deinit(self: *Fixture) void {
        self.body.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
        self.scratch.deinit(testing.allocator);
    }

    /// A column of `mat` from y = 0 to y = `height` - 1, one voxel square.
    fn column(self: *Fixture, height: i32, mat: u8) !void {
        _ = try edit.fillBox(
            testing.allocator,
            &self.body,
            IVec3.init(0, 0, 0),
            IVec3.init(0, height - 1, 0),
            mat,
        );
    }

    /// A support column of `mat` from y = 0 to y = 40, four voxels square, with
    /// a beam of the same section running `reach` voxels out along +x from its
    /// top. Anchored only under the column, so the beam is a cantilever.
    fn cantilever(self: *Fixture, reach: i32, mat: u8) !void {
        _ = try edit.fillBox(
            testing.allocator,
            &self.body,
            IVec3.init(0, 0, 0),
            IVec3.init(3, 40, 3),
            mat,
        );
        _ = try edit.fillBox(
            testing.allocator,
            &self.body,
            IVec3.init(4, 37, 0),
            IVec3.init(3 + reach, 40, 3),
            mat,
        );
    }

    fn solve(self: *Fixture) Result {
        return stress.solve(&self.scratch, &self.body);
    }
};

const stress = @This();

/// A column height of `mat` whose base carries `factor` times what `mat` can,
/// so a test says what it means rather than restating the strength table.
fn heightFor(mat: u8, factor: f32) i32 {
    return @intFromFloat(material.physical.strength(mat) * factor);
}

test "a short column carries its own weight and stands" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    const height = heightFor(material.concrete, 0.5);
    try f.column(height, material.concrete);
    const before = f.body.grid.solid;

    const r = f.solve();
    try testing.expectEqual(@as(u32, 0), r.failed);
    try testing.expectEqual(@as(u32, @intCast(height)), r.examined);
    try testing.expectEqual(before, f.body.grid.solid);
}

test "a column past its material's strength fails, and only at the base" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    const height = heightFor(material.wood, 1.5);
    try f.column(height, material.wood);

    const r = f.solve();
    try testing.expect(r.failed > 0);
    try testing.expect(f.body.dirty);

    try testing.expect(!f.body.grid.isSolid(IVec3.init(0, 1, 0)));
    try testing.expect(f.body.grid.isSolid(IVec3.init(0, height - 1, 0)));
}

test "anchored voxels are sinks and never fail" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    try f.column(heightFor(material.wood, 4), material.wood);

    var step: usize = 0;
    while (step < 40) : (step += 1) _ = f.solve();

    try testing.expect(f.body.grid.isSolid(IVec3.init(0, 0, 0)));
}

test "the same body twice gives the same failures" {
    var a: Fixture = .{};
    try a.init(8192);
    defer a.deinit();
    try a.column(heightFor(material.wood, 1.5), material.wood);

    var b: Fixture = .{};
    try b.init(8192);
    defer b.deinit();
    try b.column(heightFor(material.wood, 1.5), material.wood);

    const ra = a.solve();
    const rb = b.solve();
    try testing.expectEqual(ra.failed, rb.failed);
    try testing.expectEqual(ra.examined, rb.examined);
    try testing.expectEqual(a.body.grid.solid, b.body.grid.solid);

    var it = a.body.grid.solidIterator();
    while (it.next()) |item| try testing.expect(b.body.grid.isSolid(item.coord));
}

test "a body with no anchor is not stressed" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    try f.column(2000, material.wood);
    const before = f.body.grid.solid;

    const r = f.solve();
    try testing.expectEqual(@as(u32, 0), r.examined);
    try testing.expectEqual(@as(u32, 0), r.failed);
    try testing.expectEqual(before, f.body.grid.solid);
}

test "an over-length cantilever takes more than one step to come apart" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    try f.cantilever(157, material.wood);

    const first = f.solve();
    try testing.expect(first.failed > 0);
    try testing.expect(first.failed <= config.stress_failures_per_step);

    const second = f.solve();
    try testing.expect(second.failed > 0);
}

test "a cantilever fails where its load reaches the anchor, not at the free end" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    try f.cantilever(157, material.wood);

    var step: usize = 0;
    while (step < 4) : (step += 1) _ = f.solve();

    var y: i32 = 1;
    var lost: u32 = 0;
    while (y <= 40) : (y += 1) {
        var z: i32 = 0;
        while (z <= 3) : (z += 1) {
            var x: i32 = 0;
            while (x <= 3) : (x += 1) {
                if (!f.body.grid.isSolid(IVec3.init(x, y, z))) lost += 1;
            }
        }
    }
    try testing.expect(lost > 0);

    var z: i32 = 0;
    while (z <= 3) : (z += 1) {
        var yy: i32 = 37;
        while (yy <= 40) : (yy += 1) {
            try testing.expect(f.body.grid.isSolid(IVec3.init(160, yy, z)));
        }
    }
}

test "a body too large for the scratch budget is skipped, not grown into" {
    var f: Fixture = .{};
    try f.init(64);
    defer f.deinit();

    try f.column(200, material.wood);

    const r = f.solve();
    try testing.expect(r.skipped);
    try testing.expectEqual(@as(u32, 0), r.examined);
    try testing.expectEqual(@as(u32, 0), r.failed);
    try testing.expectEqual(@as(u64, 200), f.body.grid.solid);
    try testing.expectEqual(@as(u32, 0), f.solve().examined);
}
