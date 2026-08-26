//! Load propagation over one body's voxels, and the failures it produces.
//!
//! # The model
//!
//! Every solid voxel carries its own weight, in units of the weight of one
//! voxel of the same material -- the unit `material.physical.strength` is
//! stated in, so nothing here converts. Voxels at or below `Body.anchor_below`
//! are sinks: they take any load, pass none on, and never fail.
//!
//! `solve` computes each voxel's 6-connected graph distance to the nearest
//! anchor, then walks the voxels one distance band at a time, farthest first.
//! Each band is first levelled -- neighbours of equal distance even their load
//! out over `config.stress_share_passes` rounds -- and then poured onto the band
//! below, each voxel splitting its load evenly among its strictly nearer
//! neighbours. Descending distance makes the flow acyclic, so one pass is
//! exact.
//!
//! A voxel fails on what passes *through* it -- its accumulated load less its
//! own weight -- against what its material carries under `Options.load`, which
//! is `material.physical.strength` for a standing load and that times the
//! material's toughness for a sudden one. Carrying only itself never fails a
//! voxel, however hard the body is loaded.
//!
//! # Two callers, one solve
//!
//! `Options.anchors` says what is holding the body up and `Options.scale` says
//! how hard. `World` uses both combinations:
//!
//!   - standing: anchors are `Body.anchor_below`, scale 1, load `.standing`.
//!     What a static body carries under its own weight.
//!   - impact: anchors are the voxels the body landed on, scale the closing
//!     speed in multiples of what gravity adds in one step, load `.sudden`.
//!     What a body carries while a collision arrests it.
//!
//! A voxel the search never reaches carries only its own weight and never
//! fails; a body with no anchored voxel is not stressed at all. A material
//! whose strength is zero is never checked.
//!
//! # Limits
//!
//! "Sag" here means progressive failure, not deformation: nothing bends. An
//! `Options.extent` of `.worst` fails one band of comparably loaded voxels, so a
//! structure comes apart over several frames as the load redistributes onto the
//! survivors; `.all` fails everything over its limit at once.
//!
//! Levelling shares load across a section but only within one distance band, and
//! there is no bending moment. `material.physical.strength` is calibrated
//! against that; see `docs/physics.md`.
//!
//! `solve` produces fracture only. Splitting the body along the resulting holes
//! is `World.collapse`'s job.
//!
//! # Budget
//!
//! `Scratch` is reserved for a fixed voxel count -- `config.budget.stress_voxels`
//! in `World`. A body with more solid voxels than that is skipped and reported
//! in the result; see AGENTS.md invariant 4.
//!
//! Complexity: O(solid voxels). Allocation: none, given a reserved `Scratch`.
//!
//! Thread safety: none. `World` runs this on the thread that owns the frame.
const std = @import("std");
const config = @import("../core/config.zig");
const material = @import("material.zig");
const math = @import("../core/math.zig");
const Body = @import("Body.zig");

const IVec3 = math.IVec3;

/// Distance marking a voxel the anchor search never reached.
const unreached: u32 = std.math.maxInt(u32);

/// Voxel coordinate to index into `Scratch`'s per-voxel lists.
///
/// A hand-written hash rather than `AutoHashMap`'s: the solve does about six
/// lookups per voxel and this is the whole of its inner loop.
const Index = std.HashMapUnmanaged(IVec3, u32, Coord, std.hash_map.default_max_load_percentage);

/// Multiplicative mix of the three lattice coordinates.
const Coord = struct {
    pub fn hash(_: Coord, v: IVec3) u64 {
        const x: u64 = @bitCast(@as(i64, v.x));
        const y: u64 = @bitCast(@as(i64, v.y));
        const z: u64 = @bitCast(@as(i64, v.z));
        var h = x *% 0x9E3779B97F4A7C15;
        h = (h ^ (y *% 0xC2B2AE3D27D4EB4F)) *% 0x165667B19E3779F9;
        h = (h ^ (z *% 0xD6E8FEB86659FD93)) *% 0x9E3779B97F4A7C15;
        return h ^ (h >> 29);
    }

    pub fn eql(_: Coord, a: IVec3, b: IVec3) bool {
        return a.x == b.x and a.y == b.y and a.z == b.z;
    }
};

/// What is holding the body up for one `solve`.
pub const Anchors = union(enum) {
    /// Voxels at or below this local lattice height are sinks. Matches
    /// `Body.anchor_below` and `connectivity.BelowHeight`.
    below: i32,
    /// These voxel coordinates are the sinks. Coordinates that are not solid in
    /// the body are ignored, so a caller may pass contact points unchecked.
    voxels: []const IVec3,
};

/// Which of the voxels a `solve` found overloaded it removes.
pub const Extent = union(enum) {
    /// Every one of them.
    all,
    /// Only those within this fraction of the worst, in [0, 1]. Zero takes the
    /// worst alone.
    worst: f32,
};

/// One `solve` call's inputs beyond the body itself.
pub const Options = struct {
    /// What the load flows towards. Sinks never fail.
    anchors: Anchors,
    /// Load every voxel starts with, in weights of one voxel of its own
    /// material. 1 is the body standing still under gravity; 30 is a collision
    /// arresting it at thirty times that.
    scale: f32 = 1,
    /// Which of the overloaded voxels to take.
    extent: Extent,
    /// Which of a material's two limits to judge against; see
    /// `material.physical.Load`.
    load: material.physical.Load = .standing,
};

/// What one `solve` call did.
pub const Result = struct {
    /// Voxels the load walk visited. Zero for a body with no anchored voxel.
    examined: u32 = 0,
    /// Voxels removed from the grid for exceeding their strength.
    failed: u32 = 0,
    /// Voxels found over their strength, `failed` included. Larger than
    /// `failed` when `Options.extent` took only part of them.
    overloaded: u32 = 0,
    /// Whether the body held more solid voxels than the scratch was reserved
    /// for and was left untouched.
    skipped: bool = false,
};

/// Working storage for `solve`, reused for every body and every frame.
///
/// Holds one entry per solid voxel of the body being solved, so a `Scratch`
/// reserved for n voxels serves any body up to that size.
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
    /// One band's load part-way through `level`, so the round reads only what
    /// the previous one wrote.
    levelled: std.ArrayList(f32) = .empty,
    /// Search visit order, as indices into the other lists. Non-decreasing in
    /// `dist`.
    order: std.ArrayList(u32) = .empty,
    /// Coordinate to index into the lists above.
    index: Index = .empty,
    /// Neighbour indices, `Body.neighbours.len` slots per voxel. `flood` fills
    /// them and `classify` sorts each voxel's into strictly nearer ones first,
    /// then equal-distance ones, so nothing after that hashes a coordinate.
    nbrs: std.ArrayList(u32) = .empty,
    /// Solid neighbours a voxel has, which is how many of its slots are filled.
    degree: std.ArrayList(u8) = .empty,
    /// How many of those are strictly nearer to an anchor.
    nearer: std.ArrayList(u8) = .empty,
    /// How many are the same distance from one, counted after the nearer ones.
    alongside: std.ArrayList(u8) = .empty,

    /// Reserve room for `voxels` solid voxels. `solve` then allocates nothing
    /// and skips any body larger than that.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn reserve(self: *Scratch, gpa: std.mem.Allocator, voxels: usize) !void {
        const n = voxels;
        self.capacity = n;
        try self.coords.ensureTotalCapacity(gpa, n);
        try self.mats.ensureTotalCapacity(gpa, n);
        try self.dist.ensureTotalCapacity(gpa, n);
        try self.load.ensureTotalCapacity(gpa, n);
        try self.levelled.ensureTotalCapacity(gpa, n);
        try self.order.ensureTotalCapacity(gpa, n);
        try self.index.ensureTotalCapacity(gpa, @intCast(n));
        try self.nbrs.ensureTotalCapacity(gpa, n * Body.neighbours.len);
        try self.degree.ensureTotalCapacity(gpa, n);
        try self.nearer.ensureTotalCapacity(gpa, n);
        try self.alongside.ensureTotalCapacity(gpa, n);
    }

    pub fn deinit(self: *Scratch, gpa: std.mem.Allocator) void {
        self.coords.deinit(gpa);
        self.mats.deinit(gpa);
        self.dist.deinit(gpa);
        self.load.deinit(gpa);
        self.levelled.deinit(gpa);
        self.order.deinit(gpa);
        self.index.deinit(gpa);
        self.nbrs.deinit(gpa);
        self.degree.deinit(gpa);
        self.nearer.deinit(gpa);
        self.alongside.deinit(gpa);
        self.* = undefined;
    }

    fn clear(self: *Scratch) void {
        self.coords.clearRetainingCapacity();
        self.mats.clearRetainingCapacity();
        self.dist.clearRetainingCapacity();
        self.load.clearRetainingCapacity();
        self.levelled.clearRetainingCapacity();
        self.order.clearRetainingCapacity();
        self.index.clearRetainingCapacity();
        self.nbrs.clearRetainingCapacity();
        self.degree.clearRetainingCapacity();
        self.nearer.clearRetainingCapacity();
        self.alongside.clearRetainingCapacity();
    }
};

/// Solve `body`'s load and remove the voxels that failed under it.
///
///   scratch: working storage, already `reserve`d; contents are replaced
///   body:    body to stress; its grid is edited and `Body.dirty` is set when
///            anything failed
///
///   opts:    what holds the body up, how hard it is loaded, and how much of
///            the overload this call takes
///
/// Fails the voxels `opts.extent` selects. Anchored voxels never fail.
/// Splitting the body along the resulting holes is `World.collapse`'s job.
///
/// Deterministic: the same grid and the same options produce the same
/// failures.
///
/// Never returns an error. A body with more solid voxels than `scratch` was
/// reserved for is skipped and reported in the result. Opens no profiler zone
/// and touches no counter; the caller does both.
///
/// Complexity: O(solid voxels). Allocation: none.
pub fn solve(scratch: *Scratch, body: *Body, opts: Options) Result {
    if (body.grid.solid == 0) return .{};
    if (body.grid.solid > scratch.capacity) return .{ .skipped = true };

    scratch.clear();
    gather(scratch, body, opts.scale);
    flood(scratch, opts.anchors);
    if (scratch.order.items.len == 0) return .{};

    classify(scratch);
    spread(scratch, config.stress_share_passes);
    const broke = fail(scratch, body, opts);
    return .{
        .examined = @intCast(scratch.order.items.len),
        .failed = broke.failed,
        .overloaded = broke.overloaded,
    };
}

/// Enumerate the body's solid voxels into `scratch`, each at load `scale` and
/// distance `unreached`.
fn gather(scratch: *Scratch, body: *const Body, scale: f32) void {
    var it = body.grid.solidIterator();
    while (it.next()) |item| {
        const i: u32 = @intCast(scratch.coords.items.len);
        scratch.coords.appendAssumeCapacity(item.coord);
        scratch.mats.appendAssumeCapacity(item.mat);
        scratch.dist.appendAssumeCapacity(unreached);
        scratch.load.appendAssumeCapacity(scale);
        scratch.levelled.appendAssumeCapacity(scale);
        scratch.degree.appendAssumeCapacity(0);
        scratch.nearer.appendAssumeCapacity(0);
        scratch.alongside.appendAssumeCapacity(0);
        scratch.nbrs.appendNTimesAssumeCapacity(0, Body.neighbours.len);
        scratch.index.putAssumeCapacity(item.coord, i);
    }
}

/// Fill `dist` with the graph distance to the nearest anchor, and `order` with
/// the search's visit order.
///
/// Breadth-first over `Body.neighbours` in their declared order. `order` comes
/// out non-decreasing in `dist`, and is a function of the grid and `anchors`
/// alone.
fn flood(scratch: *Scratch, anchors: Anchors) void {
    seed(scratch, anchors);

    var head: usize = 0;
    while (head < scratch.order.items.len) : (head += 1) {
        const vi = scratch.order.items[head];
        const v = scratch.coords.items[vi];
        const next = scratch.dist.items[vi] + 1;
        const base = vi * Body.neighbours.len;
        var deg: u8 = 0;
        for (Body.neighbours) |off| {
            const wi = scratch.index.get(v.add(off)) orelse continue;
            scratch.nbrs.items[base + deg] = wi;
            deg += 1;
            if (scratch.dist.items[wi] != unreached) continue;
            scratch.dist.items[wi] = next;
            scratch.order.appendAssumeCapacity(wi);
        }
        scratch.degree.items[vi] = deg;
    }
}

/// Mark every anchor at distance 0 and put it at the head of `order`.
///
/// A `.voxels` coordinate that is not solid, or that is named twice, is
/// ignored.
fn seed(scratch: *Scratch, anchors: Anchors) void {
    switch (anchors) {
        .below => |y| for (scratch.coords.items, 0..) |v, i| {
            if (v.y > y) continue;
            scratch.dist.items[i] = 0;
            scratch.order.appendAssumeCapacity(@intCast(i));
        },
        .voxels => |list| for (list) |v| {
            const i = scratch.index.get(v) orelse continue;
            if (scratch.dist.items[i] == 0) continue;
            scratch.dist.items[i] = 0;
            scratch.order.appendAssumeCapacity(i);
        },
    }
}

/// Sort every reached voxel's neighbour slots into strictly nearer ones, then
/// equal-distance ones, and record how many of each there are.
///
/// Reads what `flood` recorded, so no coordinate is hashed again.
fn classify(scratch: *Scratch) void {
    const slots = Body.neighbours.len;
    for (scratch.order.items) |vi| {
        const d = scratch.dist.items[vi];
        const base = vi * slots;
        var sorted: [slots]u32 = undefined;
        var below: u8 = 0;
        var same: u8 = 0;

        for (scratch.nbrs.items[base..][0..scratch.degree.items[vi]]) |wi| {
            if (scratch.dist.items[wi] < d) {
                sorted[below] = wi;
                below += 1;
            }
        }
        for (scratch.nbrs.items[base..][0..scratch.degree.items[vi]]) |wi| {
            if (scratch.dist.items[wi] == d) {
                sorted[below + same] = wi;
                same += 1;
            }
        }

        @memcpy(scratch.nbrs.items[base..][0 .. below + same], sorted[0 .. below + same]);
        scratch.nearer.items[vi] = below;
        scratch.alongside.items[vi] = same;
    }
}

/// Carry every voxel's load down to the anchors, one distance band at a time.
///
/// `order` is non-decreasing in distance, so a band is a contiguous run of it.
/// Walking backwards, each band is levelled across itself and then emptied onto
/// the band below. Voxels the search never reached are left alone.
fn spread(scratch: *Scratch, passes: u32) void {
    var end = scratch.order.items.len;
    while (end > 0) {
        const start = bandStart(scratch, end);
        level(scratch, start, end, passes);
        pour(scratch, start, end);
        end = start;
    }
}

/// First index of the band of equal distance that ends at `end`.
fn bandStart(scratch: *const Scratch, end: usize) usize {
    const d = scratch.dist.items[scratch.order.items[end - 1]];
    var i = end;
    while (i > 0 and scratch.dist.items[scratch.order.items[i - 1]] == d) i -= 1;
    return i;
}

/// Even the load out across one band, `passes` rounds of it.
///
/// Each voxel exchanges a sixth of its difference with every equal-distance
/// neighbour, computed from the whole band before any of it is written back, so
/// the result is a function of the band and not of the order it is walked in.
/// The exchange is equal and opposite between any pair, so the band's total is
/// unchanged.
fn level(scratch: *Scratch, start: usize, end: usize, passes: u32) void {
    const slots = Body.neighbours.len;
    var pass: u32 = 0;
    while (pass < passes) : (pass += 1) {
        for (scratch.order.items[start..end]) |vi| {
            const base = vi * slots + scratch.nearer.items[vi];
            const mine = scratch.load.items[vi];
            var delta: f32 = 0;
            for (scratch.nbrs.items[base..][0..scratch.alongside.items[vi]]) |wi| {
                delta += scratch.load.items[wi] - mine;
            }
            scratch.levelled.items[vi] = mine + delta / @as(f32, slots);
        }
        for (scratch.order.items[start..end]) |vi| {
            scratch.load.items[vi] = scratch.levelled.items[vi];
        }
    }
}

/// Push one band's load onto the strictly nearer neighbours of each of its
/// voxels, split evenly.
fn pour(scratch: *Scratch, start: usize, end: usize) void {
    const slots = Body.neighbours.len;
    for (scratch.order.items[start..end]) |vi| {
        const n = scratch.nearer.items[vi];
        if (n == 0) continue;

        const each = scratch.load.items[vi] / @as(f32, @floatFromInt(n));
        for (scratch.nbrs.items[vi * slots ..][0..n]) |wi| scratch.load.items[wi] += each;
    }
}

/// How many voxels one `fail` found over their limit and how many it took.
const Broke = struct {
    failed: u32 = 0,
    overloaded: u32 = 0,
};

/// How much a voxel is over what its material carries, or 0 when it is not.
///
/// Judged on the load less `opts.scale`: the part that passes through the voxel
/// to a neighbour rather than being its own weight. An anchor and a material of
/// zero strength are never over.
fn overloadOf(scratch: *const Scratch, vi: u32, opts: Options) f32 {
    if (scratch.dist.items[vi] == 0) return 0;
    const strength = material.physical.strengthUnder(scratch.mats.items[vi], opts.load);
    if (strength <= 0) return 0;
    const ratio = (scratch.load.items[vi] - opts.scale) / strength;
    return if (ratio > 1) ratio else 0;
}

/// Remove the overloaded voxels `opts.extent` selects and mark the body dirty.
fn fail(scratch: *Scratch, body: *Body, opts: Options) Broke {
    var over: u32 = 0;
    var worst: f32 = 0;
    for (scratch.order.items) |vi| {
        const ratio = overloadOf(scratch, vi, opts);
        if (ratio == 0) continue;
        over += 1;
        worst = @max(worst, ratio);
    }
    if (over == 0) return .{};

    const floor = switch (opts.extent) {
        .all => 1,
        .worst => |band| @max(1, worst * (1 - band)),
    };

    var taken: u32 = 0;
    for (scratch.order.items) |vi| {
        const ratio = overloadOf(scratch, vi, opts);
        if (ratio == 0 or ratio < floor) continue;
        _ = body.grid.clear(scratch.coords.items[vi]);
        taken += 1;
    }
    if (taken > 0) body.dirty = true;
    return .{ .failed = taken, .overloaded = over };
}

const testing = std.testing;
const Chunk = @import("Chunk.zig");
const edit = @import("edit.zig");

/// A static body anchored at lattice height 0, with a reserved scratch.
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
    /// top. Only the column's foot is anchored.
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
        return self.solveWith(.{
            .anchors = .{ .below = self.body.anchor_below },
            .extent = .{ .worst = config.stress_failure_band },
        });
    }

    fn solveWith(self: *Fixture, opts: Options) Result {
        return stress.solve(&self.scratch, &self.body, opts);
    }
};

const stress = @This();

/// A column height of `mat` whose base carries `factor` times what `mat` can.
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
    try testing.expect(first.failed < first.overloaded);

    const second = f.solve();
    try testing.expect(second.failed > 0);
}

test "a cantilever fails at its loaded end, not at its free end" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    try f.cantilever(157, material.wood);

    var step: usize = 0;
    while (step < 4) : (step += 1) _ = f.solve();

    var near: u32 = 0;
    for (f.scratch.coords.items) |v| {
        if (f.body.grid.isSolid(v)) continue;
        try testing.expect(v.x < 40);
        near += 1;
    }
    try testing.expect(near > 0);

    var z: i32 = 0;
    while (z <= 3) : (z += 1) {
        var y: i32 = 37;
        while (y <= 40) : (y += 1) {
            try testing.expect(f.body.grid.isSolid(IVec3.init(160, y, z)));
        }
    }
}

test "the load scale multiplies what every voxel carries" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    const height = heightFor(material.wood, 0.5);
    try f.column(height, material.wood);

    const standing = f.solveWith(.{
        .anchors = .{ .below = 0 },
        .extent = .{ .worst = config.stress_failure_band },
    });
    try testing.expectEqual(@as(u32, 0), standing.failed);

    const slammed = f.solveWith(.{
        .anchors = .{ .below = 0 },
        .scale = 4,
        .extent = .all,
    });
    try testing.expect(slammed.failed > 0);
}

test "named voxels are the sinks, and they never fail" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    const height = heightFor(material.wood, 1.5);
    try f.column(height, material.wood);

    const foot = IVec3.init(0, 0, 0);
    const r = f.solveWith(.{
        .anchors = .{ .voxels = &.{foot} },
        .extent = .all,
    });

    try testing.expectEqual(@as(u32, @intCast(height)), r.examined);
    try testing.expect(r.failed > 0);
    try testing.expect(f.body.grid.isSolid(foot));
    try testing.expect(!f.body.grid.isSolid(IVec3.init(0, 1, 0)));
}

test "a body lands on whichever end the sinks name" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    const height = heightFor(material.wood, 1.5);
    try f.column(height, material.wood);

    const head = IVec3.init(0, height - 1, 0);
    _ = f.solveWith(.{
        .anchors = .{ .voxels = &.{head} },
        .extent = .all,
    });

    try testing.expect(f.body.grid.isSolid(head));
    try testing.expect(!f.body.grid.isSolid(IVec3.init(0, height - 2, 0)));
    try testing.expect(f.body.grid.isSolid(IVec3.init(0, 0, 0)));
}

test "an anchor coordinate that is not solid is ignored" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    try f.column(20, material.wood);

    const air = IVec3.init(9, 9, 9);
    const r = f.solveWith(.{
        .anchors = .{ .voxels = &.{air} },
        .extent = .all,
    });
    try testing.expectEqual(@as(u32, 0), r.examined);
    try testing.expectEqual(@as(u32, 0), r.failed);
    try testing.expectEqual(@as(u64, 20), f.body.grid.solid);
}

test "a sink named twice is still one sink" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    try f.column(20, material.wood);

    const foot = IVec3.init(0, 0, 0);
    const r = f.solveWith(.{
        .anchors = .{ .voxels = &.{ foot, foot, foot } },
        .extent = .all,
    });
    try testing.expectEqual(@as(u32, 20), r.examined);
}

test "carrying only itself never destroys a voxel, however hard the load" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    _ = try edit.fillBox(
        testing.allocator,
        &f.body,
        IVec3.init(0, 0, 0),
        IVec3.init(1, 0, 0),
        material.leaves,
    );

    const r = f.solveWith(.{
        .anchors = .{ .voxels = &.{IVec3.init(0, 0, 0)} },
        .scale = material.physical.strength(material.leaves) * 1000,
        .extent = .all,
    });

    try testing.expectEqual(@as(u32, 0), r.failed);
    try testing.expectEqual(@as(u64, 2), f.body.grid.solid);
}

test "a neck fails before what hangs off it does" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();
    f.body.anchor_below = std.math.minInt(i32);

    _ = try edit.fillBox(
        testing.allocator,
        &f.body,
        IVec3.init(0, 0, 0),
        IVec3.init(4, 0, 0),
        material.leaves,
    );
    _ = try edit.fillBox(
        testing.allocator,
        &f.body,
        IVec3.init(5, -3, -3),
        IVec3.init(9, 3, 3),
        material.leaves,
    );

    const r = f.solveWith(.{
        .anchors = .{ .voxels = &.{IVec3.init(0, 0, 0)} },
        .scale = 30,
        .extent = .all,
    });

    try testing.expect(r.failed > 0);
    try testing.expect(!f.body.grid.isSolid(IVec3.init(1, 0, 0)));
    try testing.expect(f.body.grid.isSolid(IVec3.init(9, 3, 3)));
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
