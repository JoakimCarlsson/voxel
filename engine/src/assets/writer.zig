//! Binary asset writer helpers for tests and temporary export tooling.
const std = @import("std");
const voxel = @import("voxel");

const format = @import("format.zig");
const prefab_mod = @import("prefab.zig");
const level_mod = @import("level.zig");

const Chunk = voxel.Chunk;
const Grid = voxel.Grid;

pub fn writePrefab(gpa: std.mem.Allocator, io: std.Io, path: []const u8, prefab: prefab_mod.Prefab) !void {
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writePrefabToBytes(gpa, &bytes, prefab);
    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = bytes.items });
}

pub fn writeLevel(gpa: std.mem.Allocator, io: std.Io, path: []const u8, level: level_mod.Level) !void {
    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeLevelToBytes(gpa, &bytes, level);
    try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = path, .data = bytes.items });
}

pub fn writePrefabToBytes(gpa: std.mem.Allocator, out: *std.ArrayList(u8), prefab: prefab_mod.Prefab) !void {
    var payload: std.ArrayList(u8) = .empty;
    defer payload.deinit(gpa);
    try writePrefabPayload(gpa, &payload, prefab);
    try format.writeAsset(
        out,
        gpa,
        format.prefab_magic,
        .{
            .a = @intCast(prefab.objects.len),
            .b = @intCast(prefab.bodies.len),
            .c = @intCast(prefab.chunks.len),
        },
        payload.items,
    );
}

fn writePrefabPayload(gpa: std.mem.Allocator, out: *std.ArrayList(u8), prefab: prefab_mod.Prefab) !void {
    for (prefab.objects) |object| {
        try format.writeString(out, gpa, object.name);
        try format.writeU32(out, gpa, object.parent orelse format.no_parent);
        try format.writeTransform(out, gpa, object.local);
        try format.writeU8(out, gpa, if (object.active) 1 else 0);
        try format.writeU32(out, gpa, object.layer);
        try format.writeU64(out, gpa, object.tags);
        try format.writeU32(out, gpa, object.first_body);
        try format.writeU32(out, gpa, object.body_count);
    }

    for (prefab.bodies) |body| {
        try format.writeU32(out, gpa, body.object);
        try format.writeU8(out, gpa, @intFromEnum(body.kind));
        try format.writeU8(out, gpa, @intFromEnum(body.policy));
        try format.writeU8(out, gpa, if (body.hidden) 1 else 0);
        try format.writeU8(out, gpa, 0);
        try format.writeI32(out, gpa, body.anchor_below);
        try format.writeU32(out, gpa, body.layer);
        try format.writeTransform(out, gpa, body.local);
        try format.writeU32(out, gpa, body.first_chunk);
        try format.writeU32(out, gpa, body.chunk_count);
    }

    for (prefab.chunks) |chunk| {
        try format.writeIVec3(out, gpa, chunk.coord);
        try writeRle(out, gpa, chunk.materials);
    }

    try format.writeU32(out, gpa, @intCast(prefab.nested_prefabs.len));
    for (prefab.nested_prefabs) |nested| {
        try format.writeString(out, gpa, nested.prefab_path);
        try format.writeString(out, gpa, nested.name);
        try format.writeU32(out, gpa, nested.parent_object orelse format.no_parent);
        try format.writeTransform(out, gpa, nested.local);
    }
}

pub fn writeLevelToBytes(gpa: std.mem.Allocator, out: *std.ArrayList(u8), level: level_mod.Level) !void {
    var payload: std.ArrayList(u8) = .empty;
    defer payload.deinit(gpa);
    try writeLevelPayload(gpa, &payload, level);
    try format.writeAsset(
        out,
        gpa,
        format.level_magic,
        .{ .a = @intCast(level.prefabs.len), .b = 0, .c = 0 },
        payload.items,
    );
}

fn writeLevelPayload(gpa: std.mem.Allocator, out: *std.ArrayList(u8), level: level_mod.Level) !void {
    for (level.prefabs) |placed| {
        try format.writeString(out, gpa, placed.prefab_path);
        try format.writeString(out, gpa, placed.name);
        try format.writeTransform(out, gpa, placed.transform);
    }
}

pub fn chunksFromGrid(gpa: std.mem.Allocator, grid: *const Grid) ![]prefab_mod.ChunkData {
    var out: std.ArrayList(prefab_mod.ChunkData) = .empty;
    errdefer {
        for (out.items) |chunk| gpa.free(chunk.materials);
        out.deinit(gpa);
    }
    try out.ensureTotalCapacity(gpa, grid.chunkCount());

    var it = grid.chunks.iterator();
    while (it.next()) |entry| {
        const chunk = entry.value_ptr.*;
        if (chunk.isEmpty()) continue;
        const materials = try gpa.dupe(u8, &chunk.mat);
        out.appendAssumeCapacity(.{ .coord = entry.key_ptr.*, .materials = materials });
    }
    return try out.toOwnedSlice(gpa);
}

pub fn freeChunks(gpa: std.mem.Allocator, chunks: []prefab_mod.ChunkData) void {
    for (chunks) |chunk| gpa.free(chunk.materials);
    gpa.free(chunks);
}

fn writeRle(out: *std.ArrayList(u8), gpa: std.mem.Allocator, materials: []const u8) !void {
    std.debug.assert(materials.len == Chunk.voxel_count);
    const span_pos = out.items.len;
    try format.writeU32(out, gpa, 0);

    var spans: u32 = 0;
    var i: usize = 0;
    while (i < materials.len) {
        const mat = materials[i];
        var len: usize = 1;
        while (i + len < materials.len and materials[i + len] == mat and len < std.math.maxInt(u16)) : (len += 1) {}
        try format.writeU16(out, gpa, @intCast(len));
        try format.writeU8(out, gpa, mat);
        spans += 1;
        i += len;
    }
    std.mem.writeInt(u32, out.items[span_pos..][0..4], spans, .little);
}

test "grid chunks export as owned material arrays" {
    const testing = std.testing;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var grid = Grid.init(&pool);
    defer grid.deinit(testing.allocator);

    _ = try grid.set(testing.allocator, .zero, voxel.material.concrete);
    const chunks = try chunksFromGrid(testing.allocator, &grid);
    defer freeChunks(testing.allocator, chunks);

    try testing.expectEqual(@as(usize, 1), chunks.len);
    try testing.expectEqual(voxel.material.concrete, chunks[0].materials[0]);
}

test "tiny level payload stays raw" {
    const testing = std.testing;
    const gpa = testing.allocator;
    const placed = [_]level_mod.PlacedPrefab{.{
        .prefab_path = "assets/prefabs/house.prefab",
        .name = "house",
    }};
    const level: level_mod.Level = .{ .prefabs = &placed };

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeLevelToBytes(gpa, &bytes, level);

    try testing.expectEqual(@intFromEnum(format.AssetEncoding.raw), bytes.items[20]);
}

test "large repetitive level payload uses deflate" {
    const testing = std.testing;
    const gpa = testing.allocator;
    const placed = try gpa.alloc(level_mod.PlacedPrefab, 128);
    defer gpa.free(placed);
    @memset(placed, .{
        .prefab_path = "assets/prefabs/house.prefab",
        .name = "house",
    });
    const level: level_mod.Level = .{ .prefabs = placed };

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writeLevelToBytes(gpa, &bytes, level);

    try testing.expectEqual(@intFromEnum(format.AssetEncoding.deflate_zlib), bytes.items[20]);
}
