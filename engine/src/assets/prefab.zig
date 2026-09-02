//! Binary prefab asset documents.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const format = @import("format.zig");
const Chunk = voxel.Chunk;
const IVec3 = core.math.IVec3;
const Transform = core.math.Transform;

pub const Object = struct {
    name: []const u8,
    parent: ?u32 = null,
    local: Transform = .identity,
    active: bool = true,
    layer: u32 = 1,
    tags: u64 = 0,
    first_body: u32 = 0,
    body_count: u32 = 0,
};

pub const Body = struct {
    object: u32 = 0,
    kind: format.BodyKind = .static,
    policy: format.BodyLostPolicy = .detach,
    anchor_below: i32 = std.math.minInt(i32),
    layer: u32 = 1,
    hidden: bool = false,
    local: Transform = .identity,
    first_chunk: u32 = 0,
    chunk_count: u32 = 0,
};

pub const ChunkData = struct {
    coord: IVec3,
    materials: []u8,
};

pub const NestedPrefab = struct {
    prefab_path: []const u8,
    name: []const u8 = "",
    parent_object: ?u32 = null,
    local: Transform = .identity,
};

pub const Prefab = struct {
    source_path: []const u8 = "",
    objects: []const Object = &.{},
    bodies: []const Body = &.{},
    chunks: []const ChunkData = &.{},
    nested_prefabs: []const NestedPrefab = &.{},

    pub fn deinit(self: *Prefab, gpa: std.mem.Allocator) void {
        gpa.free(self.source_path);
        for (self.objects) |object| gpa.free(object.name);
        for (self.chunks) |chunk| gpa.free(chunk.materials);
        for (self.nested_prefabs) |nested| {
            gpa.free(nested.prefab_path);
            gpa.free(nested.name);
        }
        gpa.free(self.objects);
        gpa.free(self.bodies);
        gpa.free(self.chunks);
        gpa.free(self.nested_prefabs);
        self.* = undefined;
    }

    pub fn load(gpa: std.mem.Allocator, io: std.Io, path: []const u8) !Prefab {
        const bytes = try std.Io.Dir.cwd().readFileAlloc(io, path, gpa, .limited(256 << 20));
        defer gpa.free(bytes);
        var loaded = try parse(gpa, bytes);
        errdefer loaded.deinit(gpa);
        loaded.source_path = try gpa.dupe(u8, path);
        return loaded;
    }
};

pub fn parse(gpa: std.mem.Allocator, bytes: []const u8) !Prefab {
    var asset = try format.readAsset(gpa, bytes, format.prefab_magic);
    defer asset.deinit(gpa);
    const header = asset.header;
    var reader = asset.reader;

    const objects = try gpa.alloc(Object, header.a);
    errdefer gpa.free(objects);
    const bodies = try gpa.alloc(Body, header.b);
    errdefer gpa.free(bodies);
    const chunks = try gpa.alloc(ChunkData, header.c);
    errdefer gpa.free(chunks);

    @memset(objects, .{ .name = "" });
    @memset(bodies, .{});
    @memset(chunks, .{ .coord = .zero, .materials = &.{} });
    var nested_prefabs: []NestedPrefab = &.{};
    var prefab: Prefab = .{ .objects = objects, .bodies = bodies, .chunks = chunks, .nested_prefabs = nested_prefabs };
    errdefer prefab.deinit(gpa);

    for (objects) |*object| {
        object.name = try reader.ownedString(gpa);
        const parent = try reader.readU32();
        object.parent = if (parent == format.no_parent) null else parent;
        object.local = try reader.transform();
        object.active = (try reader.readU8()) != 0;
        object.layer = try reader.readU32();
        object.tags = try reader.readU64();
        object.first_body = try reader.readU32();
        object.body_count = try reader.readU32();
    }

    for (bodies) |*body| {
        body.object = try reader.readU32();
        body.kind = try format.readEnum(format.BodyKind, try reader.readU8());
        body.policy = try format.readEnum(format.BodyLostPolicy, try reader.readU8());
        body.hidden = (try reader.readU8()) != 0;
        _ = try reader.readU8();
        body.anchor_below = try reader.readI32();
        body.layer = try reader.readU32();
        body.local = try reader.transform();
        body.first_chunk = try reader.readU32();
        body.chunk_count = try reader.readU32();
    }

    for (chunks) |*chunk| {
        chunk.coord = try reader.ivec3();
        chunk.materials = try gpa.alloc(u8, Chunk.voxel_count);
        const span_count = try reader.readU32();
        var written: usize = 0;
        var span: u32 = 0;
        while (span < span_count) : (span += 1) {
            const len = try reader.readU16();
            const mat = try reader.readU8();
            if (len == 0 or written + len > chunk.materials.len) return error.InvalidRle;
            @memset(chunk.materials[written..][0..len], mat);
            written += len;
        }
        if (written != chunk.materials.len) return error.InvalidRle;
    }

    const nested_count = try reader.readU32();
    nested_prefabs = try gpa.alloc(NestedPrefab, nested_count);
    prefab.nested_prefabs = nested_prefabs;
    @memset(nested_prefabs, .{ .prefab_path = "" });
    for (nested_prefabs) |*nested| {
        nested.prefab_path = try reader.ownedString(gpa);
        nested.name = try reader.ownedString(gpa);
        const parent = try reader.readU32();
        nested.parent_object = if (parent == format.no_parent) null else parent;
        nested.local = try reader.transform();
    }
    try reader.done();
    try validate(&prefab);
    return prefab;
}

pub fn validate(prefab: *const Prefab) format.Error!void {
    if (prefab.objects.len == 0) return error.InvalidParent;
    for (prefab.objects, 0..) |object, i| {
        if (object.parent) |parent| {
            if (parent >= prefab.objects.len or parent == i) return error.InvalidParent;
        }
        if (object.first_body + object.body_count > prefab.bodies.len) return error.InvalidBody;
    }
    for (prefab.bodies, 0..) |body, i| {
        if (body.object >= prefab.objects.len) return error.InvalidBody;
        const owner = prefab.objects[body.object];
        if (i < owner.first_body or i >= owner.first_body + owner.body_count) return error.InvalidBody;
        if (body.first_chunk + body.chunk_count > prefab.chunks.len) return error.InvalidChunk;
    }
    for (prefab.nested_prefabs) |nested| {
        if (nested.parent_object) |parent| {
            if (parent >= prefab.objects.len) return error.InvalidParent;
        }
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const writer = @import("writer.zig");

test "prefab binary round trips a chunk" {
    const gpa = testing.allocator;
    const materials = try gpa.alloc(u8, Chunk.voxel_count);
    defer gpa.free(materials);
    @memset(materials, 0);
    materials[0] = voxel.material.concrete;
    materials[Chunk.voxel_count - 1] = voxel.material.wood;

    const objects = [_]Object{.{
        .name = "root",
        .first_body = 0,
        .body_count = 1,
    }};
    const bodies = [_]Body{.{ .chunk_count = 1 }};
    const chunks = [_]ChunkData{.{ .coord = .zero, .materials = materials }};
    const nested = [_]NestedPrefab{.{ .prefab_path = "assets/prefabs/crate.prefab", .name = "crate" }};
    const source: Prefab = .{ .objects = &objects, .bodies = &bodies, .chunks = &chunks, .nested_prefabs = &nested };

    var bytes: std.ArrayList(u8) = .empty;
    defer bytes.deinit(gpa);
    try writer.writePrefabToBytes(gpa, &bytes, source);

    var parsed = try parse(gpa, bytes.items);
    defer parsed.deinit(gpa);
    try testing.expectEqual(@as(usize, 1), parsed.objects.len);
    try testing.expectEqualStrings("root", parsed.objects[0].name);
    try testing.expectEqualSlices(u8, materials, parsed.chunks[0].materials);
    try testing.expectEqual(@as(usize, 1), parsed.nested_prefabs.len);
    try testing.expectEqualStrings("assets/prefabs/crate.prefab", parsed.nested_prefabs[0].prefab_path);
    try testing.expectEqualStrings("crate", parsed.nested_prefabs[0].name);
}

test "prefab validation rejects invalid nested parent objects" {
    const objects = [_]Object{.{ .name = "root" }};
    const nested = [_]NestedPrefab{.{ .prefab_path = "assets/prefabs/crate.prefab", .parent_object = 1 }};
    const prefab: Prefab = .{ .objects = &objects, .nested_prefabs = &nested };

    try testing.expectError(error.InvalidParent, validate(&prefab));
}
