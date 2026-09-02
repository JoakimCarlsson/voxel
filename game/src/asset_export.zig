//! Temporary exporters from procedural demo fixtures to binary assets.
const std = @import("std");
const v = @import("engine");

const scenes = @import("scenes.zig");

pub const house_prefab_path = "assets/prefabs/house.prefab";
pub const crate_prefab_path = "assets/prefabs/crate.prefab";
pub const demo_prefab_path = "assets/prefabs/demo.prefab";
pub const demo_level_path = "assets/levels/demo.level";
pub const material_wall_prefab_paths = [_][]const u8{
    "assets/prefabs/material_wall_concrete.prefab",
    "assets/prefabs/material_wall_wood.prefab",
    "assets/prefabs/material_wall_stone.prefab",
    "assets/prefabs/material_wall_brick.prefab",
    "assets/prefabs/material_wall_glass.prefab",
    "assets/prefabs/material_wall_steel.prefab",
    "assets/prefabs/material_wall_ice.prefab",
    "assets/prefabs/material_wall_dirt.prefab",
    "assets/prefabs/material_wall_plaster.prefab",
    "assets/prefabs/material_wall_rubber.prefab",
    "assets/prefabs/material_wall_asphalt.prefab",
    "assets/prefabs/material_wall_leaves.prefab",
    "assets/prefabs/material_wall_grass.prefab",
    "assets/prefabs/material_wall_sand.prefab",
    "assets/prefabs/material_wall_copper.prefab",
    "assets/prefabs/material_wall_plastic.prefab",
    "assets/prefabs/material_wall_cloth.prefab",
};
pub const material_wall_object_names = [_][]const u8{
    "concrete_wall",
    "wood_wall",
    "stone_wall",
    "brick_wall",
    "glass_wall",
    "steel_wall",
    "ice_wall",
    "dirt_wall",
    "plaster_wall",
    "rubber_wall",
    "asphalt_wall",
    "leaves_wall",
    "grass_wall",
    "sand_wall",
    "copper_wall",
    "plastic_wall",
    "cloth_wall",
};

pub fn writeDemoAssets(gpa: std.mem.Allocator, io: std.Io) !void {
    try writeHousePrefab(gpa, io);
    try writeCratePrefab(gpa, io);
    try writeMaterialWallPrefabs(gpa, io);
    try writeComposedDemoPrefab(gpa, io);
    try writeDemoLevel(gpa, io);
}

pub fn writeHousePrefab(gpa: std.mem.Allocator, io: std.Io) !void {
    var world = try v.SimWorld.init(gpa);
    defer world.deinit();

    const id = try scenes.room(&world);
    const body = world.get(id).?;
    try writeBodyPrefab(gpa, io, house_prefab_path, "house", body);
}

pub fn writeCratePrefab(gpa: std.mem.Allocator, io: std.Io) !void {
    var world = try v.SimWorld.init(gpa);
    defer world.deinit();

    const id = try world.addBody(.dynamic);
    const body = world.get(id).?;
    _ = try body.fillBox(gpa, .zero, .init(scenes.crate_side - 1, scenes.crate_side - 1, scenes.crate_side - 1), v.material.wood);
    try body.refresh(gpa);
    body.dirty = false;
    try writeBodyPrefab(gpa, io, crate_prefab_path, "crate", body);
}

pub fn writeMaterialWallPrefabs(gpa: std.mem.Allocator, io: std.Io) !void {
    for (scenes.wall_materials, 0..) |mat, i| {
        var world = try v.SimWorld.init(gpa);
        defer world.deinit();

        const id = try scenes.materialWall(&world, mat);
        const body = world.get(id).?;
        try writeBodyPrefab(gpa, io, material_wall_prefab_paths[i], material_wall_object_names[i], body);
    }
}

fn writeBodyPrefab(gpa: std.mem.Allocator, io: std.Io, path: []const u8, name: []const u8, body: *const v.Body) !void {
    const chunks = try v.assets.writer.chunksFromGrid(gpa, &body.grid);
    defer v.assets.writer.freeChunks(gpa, chunks);

    const objects = [_]v.assets.Object{.{
        .name = name,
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
    try v.assets.writer.writePrefab(gpa, io, path, prefab);
}

fn writeComposedDemoPrefab(gpa: std.mem.Allocator, io: std.Io) !void {
    var nested: [13 + scenes.wall_materials.len]v.assets.NestedPrefab = undefined;
    nested[0] = .{ .prefab_path = house_prefab_path, .name = "house" };

    const size = v.config.voxel_size * @as(f32, @floatFromInt(scenes.crate_side));
    const base = v.config.voxel_size * @as(f32, @floatFromInt(scenes.wall));
    var index: usize = 1;
    var col: i32 = 0;
    while (col < 3) : (col += 1) {
        var row: i32 = 0;
        while (row < 2) : (row += 1) {
            var depth: i32 = 0;
            while (depth < 2) : (depth += 1) {
                nested[index] = .{
                    .prefab_path = crate_prefab_path,
                    .name = "crate",
                    .local = .{ .pos = v.math.Vec3.init(
                        0.4 + @as(f32, @floatFromInt(col)) * size,
                        base + @as(f32, @floatFromInt(row)) * size,
                        -1.6 + @as(f32, @floatFromInt(depth)) * size,
                    ) },
                };
                index += 1;
            }
        }
    }
    for (scenes.wall_materials, 0..) |_, i| {
        nested[index] = .{
            .prefab_path = material_wall_prefab_paths[i],
            .name = material_wall_object_names[i],
            .local = .{ .pos = scenes.materialWallOrigin(i) },
        };
        index += 1;
    }

    const objects = [_]v.assets.Object{.{ .name = "demo" }};
    const prefab: v.assets.Prefab = .{ .objects = &objects, .nested_prefabs = &nested };
    try v.assets.writer.writePrefab(gpa, io, demo_prefab_path, prefab);
}

fn writeDemoLevel(gpa: std.mem.Allocator, io: std.Io) !void {
    const placed = [_]v.assets.PlacedPrefab{.{
        .prefab_path = demo_prefab_path,
        .name = "demo",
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

test "material wall prefab paths match the scene material list" {
    try testing.expectEqual(scenes.wall_materials.len, material_wall_prefab_paths.len);
    try testing.expectEqual(scenes.wall_materials.len, material_wall_object_names.len);
    for (scenes.wall_materials, 0..) |mat, i| {
        try testing.expect(std.mem.indexOf(u8, material_wall_prefab_paths[i], v.material.get(mat).name) != null);
        try testing.expect(std.mem.indexOf(u8, material_wall_object_names[i], v.material.get(mat).name) != null);
    }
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

    var prefab = try v.assets.Prefab.load(gpa, io, house_prefab_path);
    defer prefab.deinit(gpa);
    var scene = try v.SceneWorld(void).init(gpa);
    defer scene.deinit();
    const root = (try scene.instantiatePrefab(io, &prefab, .{ .name = "house" }, {})).?;

    const object = scene.getObject(root).?;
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

test "demo level loads a composed prefab with nested house, crates and material walls" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    var scene = try v.SceneWorld(void).init(gpa);
    defer scene.deinit();
    const roots = try scene.loadLevel(io, demo_level_path, {});
    defer gpa.free(roots);

    try testing.expectEqual(@as(usize, 1), roots.len);
    const root = scene.getObject(roots[0]).?;
    try testing.expectEqualStrings("demo", root.name);
    try testing.expectEqual(@as(usize, 13 + scenes.wall_materials.len), root.children.items.len);
    try testing.expectEqual(@as(u32, 13 + scenes.wall_materials.len), scene.sim.physics.bodies.count());

    var seen = [_]bool{false} ** 256;
    var it = scene.sim.physics.bodies.iterator();
    while (it.next()) |entry| {
        const body = entry.ptr;
        if (body.anchor_below != scenes.material_wall_anchor_y) continue;
        var voxels = body.grid.solidIterator();
        const first = voxels.next() orelse continue;
        seen[first.mat] = true;
    }
    for (scenes.wall_materials) |mat| try testing.expect(seen[mat]);
}
