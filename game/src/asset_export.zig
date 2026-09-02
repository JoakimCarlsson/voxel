//! Temporary exporters from procedural demo fixtures to binary assets.
const std = @import("std");
const v = @import("engine");

const scenes = @import("scenes.zig");

pub const house_prefab_path = "assets/prefabs/house.prefab";
pub const demo_level_path = "assets/levels/demo.level";

pub fn writeDemoAssets(gpa: std.mem.Allocator, io: std.Io) !void {
    try writeHousePrefab(gpa, io);
    try writeDemoLevel(gpa, io);
}

pub fn writeHousePrefab(gpa: std.mem.Allocator, io: std.Io) !void {
    var world = try v.SimWorld.init(gpa);
    defer world.deinit();

    const id = try scenes.room(&world);
    const body = world.get(id).?;
    const chunks = try v.assets.writer.chunksFromGrid(gpa, &body.grid);
    defer v.assets.writer.freeChunks(gpa, chunks);

    const objects = [_]v.assets.Object{.{
        .name = "house",
        .first_body = 0,
        .body_count = 1,
    }};
    const bodies = [_]v.assets.Body{.{
        .kind = toAssetKind(body.kind),
        .policy = .detach,
        .anchor_below = body.anchor_below,
        .layer = body.layer,
        .hidden = body.hidden,
        .first_chunk = 0,
        .chunk_count = @intCast(chunks.len),
    }};
    const prefab: v.assets.Prefab = .{
        .objects = &objects,
        .bodies = &bodies,
        .chunks = chunks,
    };
    try v.assets.writer.writePrefab(gpa, io, house_prefab_path, prefab);
}

fn writeDemoLevel(gpa: std.mem.Allocator, io: std.Io) !void {
    const placed = [_]v.assets.PlacedPrefab{.{
        .prefab_path = house_prefab_path,
        .name = "house",
    }};
    const level: v.assets.Level = .{ .prefabs = &placed };
    try v.assets.writer.writeLevel(gpa, io, demo_level_path, level);
}

fn toAssetKind(kind: v.Body.Kind) v.assets.BodyKind {
    return switch (kind) {
        .static => .static,
        .dynamic => .dynamic,
        .kinematic => .kinematic,
        .sensor => .sensor,
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "house asset written in memory matches procedural house voxels" {
    const gpa = testing.allocator;
    var world = try v.SimWorld.init(gpa);
    defer world.deinit();

    const id = try scenes.room(&world);
    const body = world.get(id).?;
    const chunks = try v.assets.writer.chunksFromGrid(gpa, &body.grid);
    defer v.assets.writer.freeChunks(gpa, chunks);

    var solid: u64 = 0;
    for (chunks) |chunk| {
        for (chunk.materials) |mat| {
            if (mat != v.material.air) solid += 1;
        }
    }
    try testing.expectEqual(body.grid.solid, solid);
}

test "house prefab asset matches procedural house voxel materials" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    var procedural = try v.SimWorld.init(gpa);
    defer procedural.deinit();
    const procedural_id = try scenes.room(&procedural);
    const procedural_body = procedural.get(procedural_id).?;

    var scene = try v.SceneWorld(void).init(gpa);
    defer scene.deinit();
    const roots = try scene.loadLevel(io, demo_level_path, {});
    defer gpa.free(roots);
    try testing.expectEqual(@as(usize, 1), roots.len);

    const object = scene.getObject(roots[0]).?;
    try testing.expectEqual(@as(usize, 1), object.voxel_body.links.items.len);
    const asset_body = scene.sim.get(object.voxel_body.links.items[0].body).?;

    try testing.expectEqual(procedural_body.kind, asset_body.kind);
    try testing.expectEqual(procedural_body.anchor_below, asset_body.anchor_below);
    try testing.expectEqual(procedural_body.grid.solid, asset_body.grid.solid);
    try testing.expectEqual(procedural_body.grid.chunkCount(), asset_body.grid.chunkCount());

    var it = procedural_body.grid.solidIterator();
    while (it.next()) |item| {
        try testing.expectEqual(item.mat, asset_body.grid.at(item.coord));
    }
}
