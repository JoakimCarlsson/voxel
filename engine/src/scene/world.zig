//! Scene world: authored objects and binary prefab instances over `SimWorld`.
const std = @import("std");
const assets = @import("assets");
const physics = @import("physics");
const simulation = @import("simulation");

const body_link = @import("body_link.zig");
const object_mod = @import("object.zig");
const instantiate = @import("instantiate.zig");

const Body = physics.Body;
const SimWorld = simulation.World;

pub fn SceneWorld(comptime PayloadType: type) type {
    return struct {
        const Self = @This();

        pub const Objects = object_mod.Objects(PayloadType);
        pub const Object = Objects.Object;
        pub const ObjectId = Objects.Id;
        pub const Instance = instantiate.Instance;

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

        pub fn instantiatePrefab(self: *Self, prefab: *const assets.Prefab, desc: Instance, payload: PayloadType) !?ObjectId {
            if (prefab.objects.len == 0) return null;

            var ids: std.ArrayList(ObjectId) = .empty;
            defer ids.deinit(self.gpa);
            try ids.ensureTotalCapacity(self.gpa, prefab.objects.len);
            errdefer self.cleanupInstantiated(ids.items);

            for (prefab.objects, 0..) |template, i| {
                const local = if (i == 0) object_mod.compose(desc.transform, template.local) else template.local;
                const name = if (i == 0 and desc.name.len > 0) desc.name else template.name;
                const id = (try self.createObject(.{
                    .payload = payload,
                    .name = name,
                    .local = local,
                    .active = template.active,
                    .layer = template.layer,
                    .tags = template.tags,
                    .prefab = prefab.source_path,
                })) orelse return null;
                ids.appendAssumeCapacity(id);
            }

            for (prefab.objects, 0..) |template, i| {
                if (template.parent) |parent| try self.setParent(ids.items[i], ids.items[parent]);
            }
            self.objects.updateWorldTransforms();

            for (prefab.bodies) |body_template| {
                const owner = ids.items[body_template.object];
                const object = self.getObject(owner).?;
                const chunks = prefab.chunks[body_template.first_chunk..][0..body_template.chunk_count];
                const body = try instantiate.placeBody(self, object.world, body_template, chunks);
                try self.attachBody(owner, body, instantiate.linkPolicy(body_template.policy));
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
                if (try self.instantiatePrefab(&prefab, .{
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

    const a = (try scene.instantiatePrefab(&prefab, .{ .name = "a" }, {})).?;
    const b = (try scene.instantiatePrefab(&prefab, .{ .name = "b" }, {})).?;

    try testing.expect(!a.eql(b));
    try testing.expect(!scene.getObject(a).?.voxel_body.links.items[0].body.eql(scene.getObject(b).?.voxel_body.links.items[0].body));
    try testing.expectEqual(@as(u32, 2), scene.sim.physics.bodies.count());
}
