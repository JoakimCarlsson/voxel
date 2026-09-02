//! Scene world: authored objects and binary prefab instances over `SimWorld`.
const std = @import("std");
const assets = @import("assets");
const core = @import("core");
const physics = @import("physics");
const simulation = @import("simulation");

const body_link = @import("body_link.zig");
const object_mod = @import("object.zig");
const instantiate = @import("instantiate.zig");

const Body = physics.Body;
const SimWorld = simulation.World;
const prefab_depth_limit: usize = 16;
const test_asset_prefix = if (core.profile.fine) ".zig-cache/test-profiled-" else ".zig-cache/test-plain-";

pub fn SceneWorld(comptime PayloadType: type) type {
    return struct {
        const Self = @This();

        pub const Objects = object_mod.Objects(PayloadType);
        pub const Object = Objects.Object;
        pub const ObjectId = Objects.Id;
        pub const Instance = instantiate.Instance;
        pub const max_prefab_depth = prefab_depth_limit;

        gpa: std.mem.Allocator,
        sim: SimWorld,
        objects: Objects,

        pub fn init(gpa: std.mem.Allocator) !Self {
            var self: Self = .{
                .gpa = gpa,
                .sim = try SimWorld.init(gpa),
                .objects = undefined,
            };
            errdefer self.sim.deinit();
            self.objects = try Objects.init(gpa);
            return self;
        }

        pub fn deinit(self: *Self) void {
            self.objects.deinit(self.gpa);
            self.sim.deinit();
            self.* = undefined;
        }

        pub fn simWorld(self: *Self) *SimWorld {
            return &self.sim;
        }

        pub fn useThreads(self: *Self, io: std.Io, workers: u32) !void {
            try self.sim.useThreads(io, workers);
        }

        pub fn step(self: *Self) !SimWorld.Stats {
            const stats = try self.sim.step();
            self.postStep();
            return stats;
        }

        pub fn postStep(self: *Self) void {
            self.objects.postStep(self.gpa, &self.sim);
        }

        pub fn createObject(self: *Self, desc: Objects.Create) !?ObjectId {
            return self.objects.create(self.gpa, desc);
        }

        pub fn getObject(self: *Self, id: ObjectId) ?*Object {
            return self.objects.get(id);
        }

        pub fn destroyObject(self: *Self, id: ObjectId) void {
            self.objects.destroy(id);
        }

        pub fn setParent(self: *Self, child: ObjectId, parent: ObjectId) !void {
            try self.objects.setParent(self.gpa, child, parent);
        }

        pub fn attachBody(self: *Self, object: ObjectId, body: Body.Id, policy: body_link.BodyLostPolicy) !void {
            try self.objects.attachBody(self.gpa, object, body, policy);
        }

        pub fn instantiatePrefab(self: *Self, io: std.Io, prefab: *const assets.Prefab, desc: Instance, payload: PayloadType) !?ObjectId {
            var created: std.ArrayList(ObjectId) = .empty;
            defer created.deinit(self.gpa);
            var stack: std.ArrayList([]const u8) = .empty;
            defer stack.deinit(self.gpa);
            errdefer self.cleanupInstantiated(created.items);
            return try self.instantiatePrefabRecursive(io, prefab, desc, payload, .none, &created, &stack);
        }

        fn instantiatePrefabRecursive(
            self: *Self,
            io: std.Io,
            prefab: *const assets.Prefab,
            desc: Instance,
            payload: PayloadType,
            parent: ObjectId,
            created: *std.ArrayList(ObjectId),
            stack: *std.ArrayList([]const u8),
        ) !?ObjectId {
            if (prefab.objects.len == 0) return null;
            if (stack.items.len >= max_prefab_depth) return error.PrefabCycle;
            if (prefab.source_path.len > 0) {
                if (containsPath(stack.items, prefab.source_path)) return error.PrefabCycle;
                try stack.append(self.gpa, prefab.source_path);
            }
            defer {
                if (prefab.source_path.len > 0) _ = stack.pop();
            }

            var ids: std.ArrayList(ObjectId) = .empty;
            defer ids.deinit(self.gpa);
            try ids.ensureTotalCapacity(self.gpa, prefab.objects.len);

            for (prefab.objects, 0..) |template, i| {
                const local = if (i == 0) object_mod.compose(desc.transform, template.local) else template.local;
                const name = if (i == 0 and desc.name.len > 0) desc.name else template.name;
                const id = (try self.createObject(.{
                    .payload = payload,
                    .name = name,
                    .parent = if (i == 0) parent else .none,
                    .local = local,
                    .active = template.active,
                    .layer = template.layer,
                    .tags = template.tags,
                    .prefab = prefab.source_path,
                })) orelse {
                    self.cleanupInstantiated(created.items);
                    created.clearRetainingCapacity();
                    return null;
                };
                ids.appendAssumeCapacity(id);
                try created.append(self.gpa, id);
            }

            for (prefab.objects, 0..) |template, i| {
                if (template.parent) |parent_index| try self.setParent(ids.items[i], ids.items[parent_index]);
            }
            self.objects.updateWorldTransforms();

            for (prefab.bodies) |body_template| {
                const owner = ids.items[body_template.object];
                const object = self.getObject(owner).?;
                const chunks = prefab.chunks[body_template.first_chunk..][0..body_template.chunk_count];
                const body = try instantiate.placeBody(self, object.world, body_template, chunks);
                try self.attachBody(owner, body, instantiate.linkPolicy(body_template.policy));
            }
            for (prefab.nested_prefabs) |nested| {
                if (containsPath(stack.items, nested.prefab_path)) return error.PrefabCycle;
                const nested_parent = if (nested.parent_object) |parent_index| ids.items[parent_index] else ids.items[0];
                var child_prefab = try assets.Prefab.load(self.gpa, io, nested.prefab_path);
                defer child_prefab.deinit(self.gpa);
                if (try self.instantiatePrefabRecursive(io, &child_prefab, .{
                    .name = nested.name,
                    .transform = nested.local,
                }, payload, nested_parent, created, stack) == null) return null;
            }
            return ids.items[0];
        }

        pub fn instantiateLevel(self: *Self, io: std.Io, level: *const assets.Level, payload: PayloadType) ![]ObjectId {
            var roots: std.ArrayList(ObjectId) = .empty;
            errdefer roots.deinit(self.gpa);
            try roots.ensureTotalCapacity(self.gpa, level.prefabs.len);
            for (level.prefabs) |placed| {
                var prefab = try assets.Prefab.load(self.gpa, io, placed.prefab_path);
                defer prefab.deinit(self.gpa);
                if (try self.instantiatePrefab(io, &prefab, .{
                    .name = placed.name,
                    .transform = placed.transform,
                }, payload)) |root| {
                    roots.appendAssumeCapacity(root);
                }
            }
            return try roots.toOwnedSlice(self.gpa);
        }

        pub fn loadLevel(self: *Self, io: std.Io, path: []const u8, payload: PayloadType) ![]ObjectId {
            var level = try assets.Level.load(self.gpa, io, path);
            defer level.deinit(self.gpa);
            return self.instantiateLevel(io, &level, payload);
        }

        fn cleanupInstantiated(self: *Self, ids: []const ObjectId) void {
            for (ids) |id| {
                const object = self.getObject(id) orelse continue;
                for (object.voxel_body.links.items) |link| {
                    if (!link.body.isNone()) self.sim.removeBody(link.body);
                }
                self.destroyObject(id);
            }
            self.postStep();
        }
    };
}

fn containsPath(stack: []const []const u8, path: []const u8) bool {
    for (stack) |item| {
        if (std.mem.eql(u8, item, path)) return true;
    }
    return false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const voxel = @import("voxel");

test "scene world steps simulation and reconciles object body links" {
    const gpa = testing.allocator;
    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();

    const object = (try scene.createObject(.{ .payload = {} })).?;
    const body = try scene.sim.addBody(.dynamic);
    try scene.attachBody(object, body, .detach);
    scene.sim.removeBody(body);

    _ = try scene.step();

    try testing.expectEqual(@as(usize, 0), scene.getObject(object).?.voxel_body.links.items.len);
}

test "prefab instantiation creates independent body links" {
    const gpa = testing.allocator;
    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();

    const materials = try gpa.alloc(u8, voxel.Chunk.voxel_count);
    defer gpa.free(materials);
    @memset(materials, 0);
    materials[0] = voxel.material.concrete;

    const objects = [_]assets.Object{.{ .name = "root", .body_count = 1 }};
    const bodies = [_]assets.Body{.{ .chunk_count = 1 }};
    const chunks = [_]assets.ChunkData{.{ .coord = .zero, .materials = materials }};
    const prefab: assets.Prefab = .{ .objects = &objects, .bodies = &bodies, .chunks = &chunks };

    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    const a = (try scene.instantiatePrefab(io, &prefab, .{ .name = "a" }, {})).?;
    const b = (try scene.instantiatePrefab(io, &prefab, .{ .name = "b" }, {})).?;

    try testing.expect(!a.eql(b));
    try testing.expect(!scene.getObject(a).?.voxel_body.links.items[0].body.eql(scene.getObject(b).?.voxel_body.links.items[0].body));
    try testing.expectEqual(@as(u32, 2), scene.sim.physics.bodies.count());
}

test "nested prefab creates child hierarchy and composes transforms" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    const child_path = test_asset_prefix ++ "nested-child.prefab";
    try writeTinyPrefab(gpa, io, child_path, null);

    const objects = [_]assets.Object{.{ .name = "parent" }};
    const nested = [_]assets.NestedPrefab{.{
        .prefab_path = child_path,
        .name = "child",
        .local = .{ .pos = .{ .x = 1, .y = 2, .z = 3 } },
    }};
    const prefab: assets.Prefab = .{ .objects = &objects, .nested_prefabs = &nested };

    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();
    const root = (try scene.instantiatePrefab(io, &prefab, .{ .transform = .{ .pos = .{ .x = 10, .y = 0, .z = 0 } } }, {})).?;
    const root_object = scene.getObject(root).?;
    try testing.expectEqual(@as(usize, 1), root_object.children.items.len);

    const child = root_object.children.items[0];
    const child_object = scene.getObject(child).?;
    try testing.expectEqualStrings("child", child_object.name);
    try testing.expect(child_object.world.pos.eqlApprox(.{ .x = 11, .y = 2, .z = 3 }, 1e-5));
    try testing.expectEqual(@as(u32, 1), scene.sim.physics.bodies.count());
}

test "two nested prefab instances create independent child bodies" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    const child_path = test_asset_prefix ++ "nested-copy-child.prefab";
    try writeTinyPrefab(gpa, io, child_path, null);

    const objects = [_]assets.Object{.{ .name = "parent" }};
    const nested = [_]assets.NestedPrefab{.{ .prefab_path = child_path, .name = "child" }};
    const prefab: assets.Prefab = .{ .objects = &objects, .nested_prefabs = &nested };

    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();
    const a = (try scene.instantiatePrefab(io, &prefab, .{ .name = "a" }, {})).?;
    const b = (try scene.instantiatePrefab(io, &prefab, .{ .name = "b" }, {})).?;
    const a_child = scene.getObject(a).?.children.items[0];
    const b_child = scene.getObject(b).?.children.items[0];
    const a_body = scene.getObject(a_child).?.voxel_body.links.items[0].body;
    const b_body = scene.getObject(b_child).?.voxel_body.links.items[0].body;

    try testing.expect(!a_child.eql(b_child));
    try testing.expect(!a_body.eql(b_body));
    try testing.expectEqual(@as(u32, 2), scene.sim.physics.bodies.count());
}

test "direct nested prefab cycle is rejected" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    const path = test_asset_prefix ++ "prefab-direct-cycle.prefab";
    try writeTinyPrefab(gpa, io, path, path);

    var prefab = try assets.Prefab.load(gpa, io, path);
    defer prefab.deinit(gpa);
    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();

    try testing.expectError(error.PrefabCycle, scene.instantiatePrefab(io, &prefab, .{}, {}));
    try testing.expectEqual(@as(u32, 0), scene.sim.physics.bodies.count());
}

test "indirect nested prefab cycle is rejected" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    const a_path = test_asset_prefix ++ "prefab-cycle-a.prefab";
    const b_path = test_asset_prefix ++ "prefab-cycle-b.prefab";
    try writeTinyPrefab(gpa, io, a_path, b_path);
    try writeTinyPrefab(gpa, io, b_path, a_path);

    var prefab = try assets.Prefab.load(gpa, io, a_path);
    defer prefab.deinit(gpa);
    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();

    try testing.expectError(error.PrefabCycle, scene.instantiatePrefab(io, &prefab, .{}, {}));
    try testing.expectEqual(@as(u32, 0), scene.sim.physics.bodies.count());
}

test "nested prefab depth is bounded" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const io = threaded.io();

    var paths: [prefab_depth_limit + 1][]const u8 = undefined;
    inline for (0..prefab_depth_limit + 1) |i| {
        paths[i] = test_asset_prefix ++ "prefab-depth-" ++ std.fmt.comptimePrint("{d}", .{i}) ++ ".prefab";
    }
    for (0..paths.len) |i| {
        const child = if (i + 1 < paths.len) paths[i + 1] else null;
        try writeTinyPrefab(gpa, io, paths[i], child);
    }

    var prefab = try assets.Prefab.load(gpa, io, paths[0]);
    defer prefab.deinit(gpa);
    var scene = try SceneWorld(void).init(gpa);
    defer scene.deinit();

    try testing.expectError(error.PrefabCycle, scene.instantiatePrefab(io, &prefab, .{}, {}));
    try testing.expectEqual(@as(u32, 0), scene.sim.physics.bodies.count());
}

fn writeTinyPrefab(gpa: std.mem.Allocator, io: std.Io, path: []const u8, nested_path: ?[]const u8) !void {
    const materials = try gpa.alloc(u8, voxel.Chunk.voxel_count);
    defer gpa.free(materials);
    @memset(materials, 0);
    materials[0] = voxel.material.concrete;

    const objects = [_]assets.Object{.{ .name = "root", .body_count = 1 }};
    const bodies = [_]assets.Body{.{ .chunk_count = 1 }};
    const chunks = [_]assets.ChunkData{.{ .coord = .zero, .materials = materials }};
    const nested = [_]assets.NestedPrefab{.{
        .prefab_path = nested_path orelse "",
        .name = "nested",
    }};
    const prefab: assets.Prefab = .{
        .objects = &objects,
        .bodies = &bodies,
        .chunks = &chunks,
        .nested_prefabs = if (nested_path == null) &.{} else &nested,
    };
    try assets.writer.writePrefab(gpa, io, path, prefab);
}
