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
//! anchor, then walks the voxels in descending distance and pushes each one's
//! accumulated load onto its strictly nearer neighbours, split evenly.
//! Descending distance makes the flow acyclic, so one pass is exact.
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
//! "Sag" here means progressive failure, not deformation: nothing bends. A call
//! given an `Options.limit` fails that many voxels, most overloaded first, so a
//! structure comes apart over several frames as the load redistributes onto the
//! survivors. A call given null fails everything at once.
//!
//! There is no bending moment and no lateral spreading: two voxels the same
//! distance from an anchor never load each other, so load takes the shortest
//! route down and nothing else. `material.physical.strength` is calibrated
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

/// What is holding the body up for one `solve`.
pub const Anchors = union(enum) {
    /// Voxels at or below this local lattice height are sinks. Matches
    /// `Body.anchor_below` and `connectivity.BelowHeight`.
    below: i32,
    /// These voxel coordinates are the sinks. Coordinates that are not solid in
    /// the body are ignored, so a caller may pass contact points unchecked.
    voxels: []const IVec3,
};

/// One `solve` call's inputs beyond the body itself.
pub const Options = struct {
    /// What the load flows towards. Sinks never fail.
    anchors: Anchors,
    /// Load every voxel starts with, in weights of one voxel of its own
    /// material. 1 is the body standing still under gravity; 30 is a collision
    /// arresting it at thirty times that.
    scale: f32 = 1,
    /// Voxels this call may fail, worst first, or null for every voxel that is
    /// over its strength. A number is clamped to
    /// `config.stress_failures_per_step`.
    limit: ?usize,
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
    /// `failed` when `Options.limit` was the binding constraint.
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
    /// Search visit order, as indices into the other lists. Non-decreasing in
    /// `dist`.
    order: std.ArrayList(u32) = .empty,
    /// Coordinate to index into the lists above.
    index: std.AutoHashMapUnmanaged(IVec3, u32) = .empty,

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
///   opts:    what holds the body up, how hard it is loaded, and how many
///            voxels this call may take
///
/// Fails `opts.limit` voxels per call, the most overloaded relative to their own
/// strength first, or every overloaded voxel when it is null. Anchored voxels
/// never fail. Splitting the body along the resulting holes is
/// `World.collapse`'s job.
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

    spread(scratch);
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
        for (Body.neighbours) |off| {
            const wi = scratch.index.get(v.add(off)) orelse continue;
            if (scratch.dist.items[wi] != unreached) continue;
            scratch.dist.items[wi] = next;
            scratch.order.appendAssumeCapacity(wi);
        }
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

/// Push every voxel's accumulated load onto its strictly nearer neighbours,
/// walking `order` backwards. Voxels the search never reached are left alone.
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

/// Whether `a` should fail before `b`: higher ratio first, then lower y, then
/// lower z, then lower x. A total order, so the selection is deterministic.
fn worse(a: Overload, b: Overload) bool {
    if (a.ratio != b.ratio) return a.ratio > b.ratio;
    if (a.coord.y != b.coord.y) return a.coord.y < b.coord.y;
    if (a.coord.z != b.coord.z) return a.coord.z < b.coord.z;
    return a.coord.x < b.coord.x;
}

/// Worst-first list of the overloaded voxels, holding at most `cap` of them.
const Worst = struct {
    items: [config.stress_failures_per_step]Overload = undefined,
    len: usize = 0,
    /// Entries to keep, in [0, `items.len`].
    cap: usize,

    fn offer(self: *Worst, c: Overload) void {
        if (self.len < self.cap) {
            self.items[self.len] = c;
            self.len += 1;
        } else if (self.cap > 0 and worse(c, self.items[self.cap - 1])) {
            self.items[self.cap - 1] = c;
        } else return;

        var i = self.len - 1;
        while (i > 0 and worse(self.items[i], self.items[i - 1])) : (i -= 1) {
            std.mem.swap(Overload, &self.items[i], &self.items[i - 1]);
        }
    }
};

/// How many voxels one `fail` found over their limit and how many it took.
const Broke = struct {
    failed: u32 = 0,
    overloaded: u32 = 0,
};

/// Remove the overloaded voxels from the grid and mark the body dirty.
///
/// `opts.limit` keeps only that many, worst first; null keeps every one of them.
/// A voxel is judged on its load less `opts.scale` -- the part that passes
/// through it to a neighbour -- against what its material carries under
/// `opts.load`.
fn fail(scratch: *Scratch, body: *Body, opts: Options) Broke {
    var worst: Worst = .{ .cap = @min(opts.limit orelse 0, config.stress_failures_per_step) };
    var over: u32 = 0;
    var taken: u32 = 0;
    for (scratch.order.items) |vi| {
        if (scratch.dist.items[vi] == 0) continue;
        const strength = material.physical.strengthUnder(scratch.mats.items[vi], opts.load);
        if (strength <= 0) continue;
        const ratio = (scratch.load.items[vi] - opts.scale) / strength;
        if (ratio <= 1) continue;

        over += 1;
        if (opts.limit == null) {
            _ = body.grid.clear(scratch.coords.items[vi]);
            taken += 1;
        } else {
            worst.offer(.{ .coord = scratch.coords.items[vi], .ratio = ratio });
        }
    }

    for (worst.items[0..worst.len]) |c| _ = body.grid.clear(c.coord);
    taken += @intCast(worst.len);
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
            .limit = config.stress_failures_per_step,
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

test "the load scale multiplies what every voxel carries" {
    var f: Fixture = .{};
    try f.init(8192);
    defer f.deinit();

    const height = heightFor(material.wood, 0.5);
    try f.column(height, material.wood);

    const standing = f.solveWith(.{
        .anchors = .{ .below = 0 },
        .limit = config.stress_failures_per_step,
    });
    try testing.expectEqual(@as(u32, 0), standing.failed);

    const slammed = f.solveWith(.{
        .anchors = .{ .below = 0 },
        .scale = 4,
        .limit = null,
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
        .limit = null,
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
        .limit = null,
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
        .limit = null,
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
        .limit = null,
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
        .limit = null,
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
        .limit = null,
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
