//! The world, flattened into the buffers the raymarching shader reads.
//!
//! The engine stores voxels as a hash map of chunk coordinate to chunk, which a
//! shader cannot walk. `update` rewrites that into four flat arrays:
//!
//!   bodies       one record per body: transform, voxel bounds, chunk table
//!   chunk_index  per body, a dense 3D table of chunk slots over its chunk span
//!   mips/rows    occupancy, `Chunk.mip` and `Chunk.rows` verbatim
//!   mats         one material byte per voxel, four packed per `u32`
//!   tree         a BVH over the bodies' world boxes, for the shader to walk
//!
//! Plus one array that does not come from the world at all: `materials`, the
//! appearance column of `voxel/material.zig` in index order, which is comptime
//! data the shader indexes with a voxel's material byte.
//!
//! The dense chunk table replaces the hash lookup: a body spans a handful of
//! chunks, so a small 3D array indexed by chunk coordinate is both cheaper and
//! branch-free. `no_chunk` marks an absent one, which the shader skips whole.
//!
//! # The tree
//!
//! `tree` is a `physics/collision/broadphase/bvh.zig` over the world box of each packed body,
//! indexed by position in `bodies`, rebuilt by every `update` from the same
//! extrapolated poses the shader is given.
//!
//! `Gpu` uploads `tree.nodes` and `tree.order` each frame and the shader walks
//! them instead of looping over every body. A frame packed with no tree leaves
//! the shader on its linear loop; see `shaders/raymarch.comp`.
//!
//! # Rebuild policy
//!
//! Transforms change every frame; voxels rarely do. `update` returns whether
//! the voxel arrays changed, so the caller re-uploads megabytes only when a
//! carve or a collapse actually happened.
//!
//! The change test is a signature over each body's handle, solid count, chunk
//! count and voxel bounds. **An edit that changes a voxel's material without
//! changing occupancy is invisible to it**; call `invalidate` after one. Nothing
//! in the frame loop does that -- material rewrites happen during scene setup --
//! but a future material-changing effect would need it.
//!
//! # Ownership
//!
//! The arrays are owned by the scene and freed by `deinit`. They are rebuilt in
//! place, so a slice returned by one of the accessors is valid only until the
//! next `update`.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const Body = @import("physics").Body;
const Bvh = @import("physics").Bvh;
const Chunk = @import("voxel").Chunk;
const material = @import("voxel").material;
const World = @import("simulation").World;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;
const Quat = math.Quat;

const Scene = @This();

/// Slot value meaning "no chunk here". Matches `NO_CHUNK` in the shader.
pub const no_chunk: u32 = 0xffff_ffff;

/// `u32`s of occupancy per chunk: one bit per voxel, `Chunk.row_count` rows.
pub const rows_per_chunk = Chunk.row_count;
/// `u32`s of material per chunk: one byte per voxel, four to a word.
pub const mat_words_per_chunk = Chunk.voxel_count / 4;

// The shader hardcodes the voxel layout, because it cannot read Zig
// constants. Changing one of these without changing `raymarch.comp` to match
// fails the build here rather than rendering garbage.
comptime {
    if (Chunk.dim != 32) @compileError("shaders/raymarch.comp assumes Chunk.dim == 32");
    if (Chunk.mip_block != 8) @compileError("shaders/raymarch.comp assumes Chunk.mip_block == 8");
    if (Chunk.Row != u32) @compileError("shaders/raymarch.comp assumes a u32 occupancy row");
    if (material.appearance.min_transmission != 0.5) {
        @compileError("shaders/raymarch.comp assumes MIN_TRANSMISSION == 0.5");
    }
    if (@sizeOf(Bvh.Node) != 32) @compileError("shaders/raymarch.comp assumes a 32-byte BvhNode");
    if (Bvh.max_stack != 62) @compileError("shaders/raymarch.comp assumes BVH_STACK == 62");
}

/// One body as the shader sees it. `std430` layout: every member is 16 bytes.
pub const GpuBody = extern struct {
    /// Orientation quaternion, xyzw.
    rot: [4]f32,
    /// xyz: world position of the centre of mass.
    pos: [4]f32,
    /// xyz: centre of mass in local metres.
    com: [4]f32,
    /// xyz: inclusive minimum solid voxel.
    bmin: [4]i32,
    /// xyz: inclusive maximum solid voxel.
    bmax: [4]i32,
    /// xyz: minimum chunk coordinate. w: offset of this body's table in
    /// `chunk_index`.
    cmin: [4]i32,
    /// xyz: chunk table dimensions in chunks.
    cdim: [4]i32,
};

comptime {
    if (@sizeOf(GpuBody) != 112) @compileError("GpuBody must stay std430-compatible");
}

/// One material's appearance as the shader sees it. `std430` layout: two
/// 16-byte vectors, matching `Mat` in `raymarch.comp`.
pub const GpuMaterial = extern struct {
    /// xyz: albedo. w: roughness.
    albedo: [4]f32,
    /// x: metalness. y: transmission. z: grain. w: unused.
    props: [4]f32,
};

comptime {
    if (@sizeOf(GpuMaterial) != 32) @compileError("GpuMaterial must stay std430-compatible");
}

/// The appearance of every material, indexed by voxel material byte.
///
/// Comptime data, so `Gpu` uploads it once per device. A voxel byte past the end
/// of it renders magenta.
pub const materials = blk: {
    var out: [material.table.len]GpuMaterial = undefined;
    for (material.table, 0..) |m, i| {
        const a = m.appearance;
        out[i] = .{
            .albedo = .{ a.albedo[0], a.albedo[1], a.albedo[2], a.roughness },
            .props = .{ a.metalness, a.transmission, a.grain, 0 },
        };
    }
    break :blk out;
};

/// Seconds of real time the newest physics pose is behind the frame being
/// drawn, i.e. what is left in the caller's fixed-step accumulator.
///
/// The solver only ever lands on `config.dt` boundaries, so at any other frame
/// rate the pose is stale by somewhere in `[0, config.dt)`. Transforms written
/// to the GPU are pushed this far forward along each body's own velocity, so
/// motion stays smooth instead of repeating a pose on frames that ran no step.
/// Physics state is untouched; only the shader's copy moves.
///
/// Left at zero the scene mirrors the solver exactly, which is what the tests
/// need.
render_lag: f32 = 0,

gpa: std.mem.Allocator,

bodies: std.ArrayList(GpuBody) = .empty,
/// Handle of each body in `bodies`, at the same index. This is how a shader-side
/// body index becomes something the engine can resolve; see `bodyId`.
ids: std.ArrayList(Body.Id) = .empty,
chunk_index: std.ArrayList(u32) = .empty,
/// `Chunk.mip` per chunk, split into two `u32`s because GLSL has no `uint64_t`
/// without an extension.
mips: std.ArrayList([2]u32) = .empty,
rows: std.ArrayList(u32) = .empty,
mats: std.ArrayList(u32) = .empty,
/// BVH over the world boxes of `bodies`, indexed by position in it. Rebuilt by
/// every `update`.
tree: Bvh = .{},

/// Signature of the voxel topology behind the current arrays. See the module
/// header for what it does and does not notice.
signature: u64 = 0,
/// Set by `invalidate`; forces the next `update` to rebuild.
stale: bool = true,

/// An empty scene with the tree's storage reserved.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !Scene {
    var scene: Scene = .{ .gpa = gpa };
    errdefer scene.deinit();
    try scene.tree.reserve(gpa);
    return scene;
}

pub fn deinit(self: *Scene) void {
    self.bodies.deinit(self.gpa);
    self.ids.deinit(self.gpa);
    self.chunk_index.deinit(self.gpa);
    self.mips.deinit(self.gpa);
    self.rows.deinit(self.gpa);
    self.mats.deinit(self.gpa);
    self.tree.deinit(self.gpa);
    self.* = undefined;
}

/// Force the next `update` to rebuild the voxel arrays.
pub fn invalidate(self: *Scene) void {
    self.stale = true;
}

/// Number of chunks in the packed arrays.
pub fn chunkCount(self: *const Scene) usize {
    return self.mips.items.len;
}

/// Resolve a shader-side body index back to a handle, or `.none` when the index
/// is out of range.
pub fn bodyId(self: *const Scene, index: usize) Body.Id {
    if (index >= self.ids.items.len) return .none;
    return self.ids.items[index];
}

/// Whether `body` is packed for the shader at all. A `.sensor` body is not:
/// its voxels never reach the device. Nor is one marked `Body.hidden`, which
/// is how a first-person character keeps its own voxels out of its own eye.
fn visible(body: *const Body) bool {
    return body.kind != .sensor and !body.hidden;
}

/// Rebuild the scene from `world`.
///
/// Returns true when the voxel arrays changed and must be re-uploaded; a false
/// return still means `bodies` was rewritten, because transforms move every
/// frame.
///
/// Bodies with no solid voxels are skipped: they have no bounds to clip a ray
/// against and nothing to hit. So are sensors; see `visible`.
///
/// Errors: `error.OutOfMemory`.
pub fn update(self: *Scene, world: *World) !bool {
    const sig = signatureOf(world);
    if (!self.stale and sig == self.signature) {
        self.refreshTransforms(world);
        self.reindex();
        return false;
    }

    self.bodies.clearRetainingCapacity();
    self.ids.clearRetainingCapacity();
    self.chunk_index.clearRetainingCapacity();
    self.mips.clearRetainingCapacity();
    self.rows.clearRetainingCapacity();
    self.mats.clearRetainingCapacity();

    var it = world.physics.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (!visible(body)) continue;
        const bounds = body.voxelBounds() orelse continue;

        const cmin = Chunk.chunkCoord(bounds.min);
        const cmax = Chunk.chunkCoord(bounds.max);
        const cdim = IVec3.init(cmax.x - cmin.x + 1, cmax.y - cmin.y + 1, cmax.z - cmin.z + 1);

        const table_offset = self.chunk_index.items.len;
        const cells: usize = @intCast(cdim.x * cdim.y * cdim.z);
        try self.chunk_index.appendNTimes(self.gpa, no_chunk, cells);

        var cz: i32 = 0;
        while (cz < cdim.z) : (cz += 1) {
            var cy: i32 = 0;
            while (cy < cdim.y) : (cy += 1) {
                var cx: i32 = 0;
                while (cx < cdim.x) : (cx += 1) {
                    const coord = IVec3.init(cmin.x + cx, cmin.y + cy, cmin.z + cz);
                    const chunk = body.grid.chunkAt(coord) orelse continue;
                    const slot = try self.appendChunk(chunk);
                    const cell: usize = @intCast(cx + cdim.x * (cy + cdim.y * cz));
                    self.chunk_index.items[table_offset + cell] = slot;
                }
            }
        }

        try self.ids.append(self.gpa, e.id);
        const pose = self.renderPose(body);
        try self.bodies.append(self.gpa, .{
            .rot = .{ pose.rot.x, pose.rot.y, pose.rot.z, pose.rot.w },
            .pos = .{ pose.pos.x, pose.pos.y, pose.pos.z, 0 },
            .com = .{ body.com.x, body.com.y, body.com.z, 0 },
            .bmin = .{ bounds.min.x, bounds.min.y, bounds.min.z, 0 },
            .bmax = .{ bounds.max.x, bounds.max.y, bounds.max.z, 0 },
            .cmin = .{ cmin.x, cmin.y, cmin.z, @intCast(table_offset) },
            .cdim = .{ cdim.x, cdim.y, cdim.z, 0 },
        });
    }

    self.signature = sig;
    self.stale = false;
    self.reindex();
    return true;
}

/// Rebuild `tree` over the packed bodies, in `bodies` order, from the poses
/// already written into `bodies`.
fn reindex(self: *Scene) void {
    self.tree.clear();
    for (self.bodies.items, 0..) |b, i| self.tree.add(bodyAabb(b), @intCast(i));
    _ = self.tree.build();
}

/// World-space bounding box of a packed body, in metres.
///
/// The eight corners of its voxel bounds under its packed pose. Conservative
/// for a rotated body, as `Body.worldAabb` is.
fn bodyAabb(b: GpuBody) Body.Aabb {
    const rot: Quat = .{ .x = b.rot[0], .y = b.rot[1], .z = b.rot[2], .w = b.rot[3] };
    const pos = Vec3.init(b.pos[0], b.pos[1], b.pos[2]);
    const com = Vec3.init(b.com[0], b.com[1], b.com[2]);
    const lo = Vec3.init(
        @as(f32, @floatFromInt(b.bmin[0])) * config.voxel_size,
        @as(f32, @floatFromInt(b.bmin[1])) * config.voxel_size,
        @as(f32, @floatFromInt(b.bmin[2])) * config.voxel_size,
    );
    const hi = Vec3.init(
        @as(f32, @floatFromInt(b.bmax[0] + 1)) * config.voxel_size,
        @as(f32, @floatFromInt(b.bmax[1] + 1)) * config.voxel_size,
        @as(f32, @floatFromInt(b.bmax[2] + 1)) * config.voxel_size,
    );

    var out_min = Vec3.splat(std.math.floatMax(f32));
    var out_max = Vec3.splat(-std.math.floatMax(f32));
    for (0..8) |i| {
        const corner = Vec3.init(
            if (i & 1 != 0) hi.x else lo.x,
            if (i & 2 != 0) hi.y else lo.y,
            if (i & 4 != 0) hi.z else lo.z,
        );
        const w = rot.rotate(corner.sub(com)).add(pos);
        out_min = Vec3.init(@min(out_min.x, w.x), @min(out_min.y, w.y), @min(out_min.z, w.z));
        out_max = Vec3.init(@max(out_max.x, w.x), @max(out_max.y, w.y), @max(out_max.z, w.z));
    }
    return .{ .min = out_min, .max = out_max };
}

/// Copy one chunk's occupancy and materials into the flat arrays, returning its
/// slot.
fn appendChunk(self: *Scene, chunk: Chunk.Ptr) !u32 {
    const slot: u32 = @intCast(self.mips.items.len);

    try self.mips.append(self.gpa, .{
        @truncate(chunk.mip),
        @truncate(chunk.mip >> 32),
    });
    try self.rows.appendSlice(self.gpa, &chunk.rows);

    try self.packMaterials(chunk);
    return slot;
}

/// Append one chunk's materials, four bytes to a word.
///
/// Byte `n` of a word is voxel index `word * 4 + n`, which is the order
/// `cellMaterial` in the shader unpacks them in.
fn packMaterials(self: *Scene, chunk: Chunk.Ptr) !void {
    const words = try self.mats.addManyAsSlice(self.gpa, mat_words_per_chunk);
    for (words, 0..) |*w, i| {
        const b = chunk.mat[i * 4 ..][0..4];
        w.* = @as(u32, b[0]) |
            (@as(u32, b[1]) << 8) |
            (@as(u32, b[2]) << 16) |
            (@as(u32, b[3]) << 24);
    }
}

/// Body transform as the shader should see it this frame: the solver's pose
/// advanced by `render_lag`.
///
/// Static bodies never move. Bodies the solver's sleep test already considers
/// still also stay at their solved pose, so extrapolation does not amplify
/// bounded resting jitter into visible back-and-forth motion.
fn renderPose(self: *const Scene, body: *const Body) struct { pos: Vec3, rot: Quat } {
    if (self.render_lag == 0 or body.kind == .static or body.isStill()) {
        return .{ .pos = body.pos, .rot = body.rot };
    }
    return .{
        .pos = body.pos.add(body.vel.scale(self.render_lag)),
        .rot = Quat.integrate(body.rot, body.omega, self.render_lag),
    };
}

/// Rewrite only the fields that move, leaving the chunk tables alone.
///
/// Iteration order over the slot map is stable while no body is added or
/// removed, and the signature covers exactly that, so index `i` here is the
/// same body as index `i` was during the last full build.
fn refreshTransforms(self: *Scene, world: *World) void {
    var i: usize = 0;
    var it = world.physics.bodies.iterator();
    while (it.next()) |e| {
        if (!visible(e.ptr)) continue;
        if (e.ptr.voxelBounds() == null) continue;
        if (i >= self.bodies.items.len) break;
        const dst = &self.bodies.items[i];
        const pose = self.renderPose(e.ptr);
        dst.rot = .{ pose.rot.x, pose.rot.y, pose.rot.z, pose.rot.w };
        dst.pos = .{ pose.pos.x, pose.pos.y, pose.pos.z, 0 };
        dst.com = .{ e.ptr.com.x, e.ptr.com.y, e.ptr.com.z, 0 };
        i += 1;
    }
}

/// Hash of everything about the world that changes the voxel arrays.
///
/// Order-sensitive, so adding or removing a body changes it even when the
/// totals happen to match.
fn signatureOf(world: *World) u64 {
    var h = std.hash.Wyhash.init(0x9e3779b97f4a7c15);
    var it = world.physics.bodies.iterator();
    while (it.next()) |e| {
        if (!visible(e.ptr)) continue;
        const bounds = e.ptr.voxelBounds();
        const record = extern struct {
            id: u32,
            chunks: u32,
            solid: u64,
            min: [3]i32,
            max: [3]i32,
        }{
            .id = @bitCast(e.id),
            .chunks = e.ptr.grid.chunkCount(),
            .solid = e.ptr.grid.solid,
            .min = if (bounds) |b| .{ b.min.x, b.min.y, b.min.z } else .{ 0, 0, 0 },
            .max = if (bounds) |b| .{ b.max.x, b.max.y, b.max.z } else .{ -1, -1, -1 },
        };
        h.update(std.mem.asBytes(&record));
    }
    return h.final();
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// Put one static 10x5x10 slab at the origin into `w`.
///
/// Takes the world by pointer: a world holding a body cannot be moved.
fn addSlab(w: *World) !void {
    const id = try w.addBody(.static);
    const body = w.get(id).?;
    _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(9, 4, 9), material.concrete);
    try body.refresh(w.gpa);
    body.dirty = false;
}

test "render extrapolation ignores resting jitter but follows real motion" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try w.addBody(.dynamic);
    const body = w.get(id).?;

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();
    scene.render_lag = config.dt * 0.5;

    body.pos.x = config.sleep_drift * 0.9;
    body.vel.x = config.sleep_linear * 2;
    const resting = scene.renderPose(body);
    try testing.expectEqual(body.pos, resting.pos);

    body.pos.x = config.sleep_drift * 2;
    const moving = scene.renderPose(body);
    try testing.expect(moving.pos.x > body.pos.x);
}

test "packing a 10x5x10 slab at the origin produces one body in one chunk" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addSlab(&w);

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();

    try testing.expect(try scene.update(&w));
    try testing.expectEqual(@as(usize, 1), scene.bodies.items.len);
    try testing.expectEqual(@as(usize, 1), scene.chunkCount());
    try testing.expectEqual(@as(usize, rows_per_chunk), scene.rows.items.len);
    try testing.expectEqual(@as(usize, mat_words_per_chunk), scene.mats.items.len);

    const b = scene.bodies.items[0];
    try testing.expectEqual([4]i32{ 0, 0, 0, 0 }, b.bmin);
    try testing.expectEqual([4]i32{ 9, 4, 9, 0 }, b.bmax);
    try testing.expectEqual([4]i32{ 1, 1, 1, 0 }, b.cdim);
    try testing.expectEqual(@as(u32, 0), scene.chunk_index.items[0]);
}

test "material bytes unpack the way the shader indexes them" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addSlab(&w);

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();
    _ = try scene.update(&w);

    const vi = Chunk.voxelIndex(3, 2, 1);
    const word = scene.mats.items[vi / 4];
    const byte: u8 = @truncate(word >> @intCast((vi % 4) * 8));
    try testing.expectEqual(material.concrete, byte);

    const row = scene.rows.items[Chunk.rowIndex(2, 1)];
    try testing.expect(row & (@as(u32, 1) << 3) != 0);
}

test "an unchanged world does not rebuild the voxel arrays" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addSlab(&w);

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();

    try testing.expect(try scene.update(&w));
    try testing.expect(!try scene.update(&w));

    var it = w.physics.bodies.iterator();
    const first = it.next().?;
    first.ptr.pos = math.Vec3.init(1, 2, 3);
    try testing.expect(!try scene.update(&w));
    try testing.expectEqual(@as(f32, 2), scene.bodies.items[0].pos[1]);

    _ = w.carveSphere(math.Vec3.init(1, 2, 3), 5.0);
    try testing.expect(try scene.update(&w));
}

test "the tree covers every packed body and bounds it where the shader draws it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addSlab(&w);
    {
        const id = try w.addBody(.dynamic);
        const body = w.get(id).?;
        _ = try body.fillBox(w.gpa, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), material.concrete);
        try body.refresh(w.gpa);
        body.pos = math.Vec3.init(4, 3, 2);
        body.rot = math.Quat.fromAxisAngle(math.Vec3.init(0, 1, 0), 0.6);
        body.dirty = false;
    }

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();
    _ = try scene.update(&w);

    try testing.expectEqual(@as(usize, 2), scene.bodies.items.len);
    try testing.expectEqual(scene.bodies.items.len, scene.tree.order.items.len);

    var seen: [2]bool = @splat(false);
    for (scene.tree.order.items) |index| {
        try testing.expect(!seen[index]);
        seen[index] = true;
    }
    for (seen) |s| try testing.expect(s);

    var out: [4]u32 = undefined;
    for (scene.bodies.items, 0..) |b, i| {
        const box = bodyAabb(b);
        const hits = scene.tree.overlapBox(box, .query_aabb_tests, &out);
        var found_it = false;
        for (hits.items) |index| found_it = found_it or index == i;
        try testing.expect(found_it);
    }
}

test "an empty body is skipped rather than packed with no bounds" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try w.addBody(.dynamic);

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();
    _ = try scene.update(&w);
    try testing.expectEqual(@as(usize, 0), scene.bodies.items.len);
}

test "a hidden body is not packed for the shader" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addSlab(&w);

    var scene = try Scene.init(testing.allocator);
    defer scene.deinit();
    _ = try scene.update(&w);
    try testing.expectEqual(@as(usize, 1), scene.bodies.items.len);

    var it = w.physics.bodies.iterator();
    while (it.next()) |e| e.ptr.hidden = true;

    _ = try scene.update(&w);
    try testing.expectEqual(@as(usize, 0), scene.bodies.items.len);
}
