//! Scene object storage: stable authored identity and transform hierarchy.
const std = @import("std");
const core = @import("core");
const physics = @import("physics");
const simulation = @import("simulation");

const body_link = @import("body_link.zig");

const config = core.constants;
const handles = core.containers;
const math = core.math;
const profile = core.profile;
const Body = physics.Body;
const SimWorld = simulation.World;
const Transform = math.Transform;

pub fn Objects(comptime Payload: type) type {
    return struct {
        pub const Object = struct {
            payload: Payload,
            name: []const u8 = "",
            parent: Id = .none,
            children: std.ArrayList(Id) = .empty,
            local: Transform = .identity,
            world: Transform = .identity,
            active: bool = true,
            layer: u32 = 1,
            tags: u64 = 0,
            prefab: []const u8 = "",
            voxel_body: body_link.VoxelBody = .{},
            dead: bool = false,

            fn deinit(self: *Object, gpa: std.mem.Allocator) void {
                gpa.free(self.name);
                gpa.free(self.prefab);
                self.children.deinit(gpa);
                self.voxel_body.deinit(gpa);
                self.* = undefined;
            }
        };

        pub const Id = handles.Handle(Object);

        const Self = @This();
        const Map = handles.SlotMap(Object);

        map: Map,
        dropped: u32 = 0,

        pub fn init(gpa: std.mem.Allocator) !Self {
            return .{ .map = try Map.initCapacity(gpa, config.budget.entities) };
        }

        pub fn deinit(self: *Self, gpa: std.mem.Allocator) void {
            var it = self.map.iterator();
            while (it.next()) |entry| entry.ptr.deinit(gpa);
            self.map.deinit(gpa);
            self.* = undefined;
        }

        pub fn create(self: *Self, gpa: std.mem.Allocator, desc: Create) !?Id {
            if (self.map.count() >= config.budget.entities) return self.refuse();
            if (!desc.parent.isNone() and self.get(desc.parent) == null) return error.InvalidParent;

            var object = try desc.object(gpa);
            errdefer object.deinit(gpa);
            const id = self.map.addAssumeCapacity(object) orelse return self.refuseCreated(gpa, &object);
            errdefer if (self.map.remove(gpa, id)) |removed| {
                var owned = removed;
                owned.deinit(gpa);
            };
            try self.setParent(gpa, id, desc.parent);
            return id;
        }

        fn refuse(self: *Self) ?Id {
            self.dropped += 1;
            profile.count(.entities_dropped, 1);
            return null;
        }

        fn refuseCreated(self: *Self, gpa: std.mem.Allocator, object: *Object) ?Id {
            object.deinit(gpa);
            return self.refuse();
        }

        pub fn get(self: *Self, id: Id) ?*Object {
            return self.map.get(id);
        }

        pub fn count(self: *const Self) u32 {
            return self.map.count();
        }

        pub fn destroy(self: *Self, id: Id) void {
            const object = self.get(id) orelse return;
            object.dead = true;
        }

        pub fn setParent(self: *Self, gpa: std.mem.Allocator, child: Id, parent: Id) !void {
            const child_object = self.get(child) orelse return error.InvalidObject;
            if (parent.eql(child) or self.hasAncestor(parent, child)) return error.ParentCycle;
            if (!parent.isNone() and self.get(parent) == null) return error.InvalidParent;

            if (!child_object.parent.isNone()) self.removeChild(child_object.parent, child);
            child_object.parent = parent;
            if (!parent.isNone()) try self.get(parent).?.children.append(gpa, child);
            self.updateWorldTransforms();
        }

        fn hasAncestor(self: *Self, start: Id, needle: Id) bool {
            var id = start;
            while (!id.isNone()) {
                if (id.eql(needle)) return true;
                const object = self.get(id) orelse return false;
                id = object.parent;
            }
            return false;
        }

        fn removeChild(self: *Self, parent: Id, child: Id) void {
            const object = self.get(parent) orelse return;
            for (object.children.items, 0..) |id, i| {
                if (id.eql(child)) {
                    _ = object.children.orderedRemove(i);
                    return;
                }
            }
        }

        pub fn updateWorldTransforms(self: *Self) void {
            for (0..self.map.slotCount()) |i| {
                const object = self.map.atSlot(i) orelse continue;
                if (!object.parent.isNone()) continue;
                self.updateBranch(self.map.idAt(i), .identity);
            }
        }

        fn updateBranch(self: *Self, id: Id, parent: Transform) void {
            const object = self.get(id) orelse return;
            object.world = compose(parent, object.local);
            const world = object.world;
            const children = object.children.items;
            for (children) |child| self.updateBranch(child, world);
        }

        pub fn attachBody(self: *Self, gpa: std.mem.Allocator, id: Id, body: Body.Id, policy: body_link.BodyLostPolicy) !void {
            const object = self.get(id) orelse return error.InvalidObject;
            try object.voxel_body.attach(gpa, body, policy);
        }

        pub fn postStep(self: *Self, gpa: std.mem.Allocator, world: *SimWorld) void {
            for (0..self.map.slotCount()) |i| {
                const id = self.map.idAt(i);
                const object = self.map.atSlot(i) orelse continue;
                self.reconcileObject(id, object, world);
            }
            self.sweepDead(gpa);
        }

        fn reconcileObject(self: *Self, id: Id, object: *Object, world: *SimWorld) void {
            var i: usize = 0;
            while (i < object.voxel_body.links.items.len) {
                const link = &object.voxel_body.links.items[i];
                if (link.body.isNone() or world.get(link.body) != null) {
                    i += 1;
                    continue;
                }
                switch (link.policy) {
                    .detach => _ = object.voxel_body.links.orderedRemove(i),
                    .destroy_object => {
                        object.dead = true;
                        _ = object.voxel_body.links.orderedRemove(i);
                    },
                    .notify => {
                        link.body = .none;
                        link.lost = true;
                        i += 1;
                    },
                }
                if (object.dead) self.destroy(id);
            }
        }

        fn sweepDead(self: *Self, gpa: std.mem.Allocator) void {
            for (0..self.map.slotCount()) |i| {
                const object = self.map.atSlot(i) orelse continue;
                if (!object.dead) continue;
                const id = self.map.idAt(i);
                self.detachChildren(id);
                if (!object.parent.isNone()) self.removeChild(object.parent, id);
                if (self.map.remove(gpa, id)) |removed| {
                    var owned = removed;
                    owned.deinit(gpa);
                }
            }
        }

        fn detachChildren(self: *Self, parent: Id) void {
            const object = self.get(parent) orelse return;
            for (object.children.items) |child| {
                if (self.get(child)) |child_object| child_object.parent = .none;
            }
            object.children.clearRetainingCapacity();
        }

        pub const Iterator = struct {
            store: *Self,
            end: usize,
            i: usize = 0,

            pub const Entry = struct { id: Id, ptr: *Object };

            pub fn next(it: *Iterator) ?Entry {
                while (it.i < it.end) {
                    const i = it.i;
                    it.i += 1;
                    if (it.store.map.atSlot(i)) |object| {
                        return .{ .id = it.store.map.idAt(i), .ptr = object };
                    }
                }
                return null;
            }
        };

        pub fn iterator(self: *Self) Iterator {
            return .{ .store = self, .end = self.map.slotCount() };
        }

        pub const Create = struct {
            payload: Payload,
            name: []const u8 = "",
            parent: Id = .none,
            local: Transform = .identity,
            active: bool = true,
            layer: u32 = 1,
            tags: u64 = 0,
            prefab: []const u8 = "",

            fn object(self: Create, gpa: std.mem.Allocator) !Object {
                const name = try gpa.dupe(u8, self.name);
                errdefer gpa.free(name);
                const prefab = try gpa.dupe(u8, self.prefab);
                return .{
                    .payload = self.payload,
                    .name = name,
                    .local = self.local,
                    .world = self.local,
                    .active = self.active,
                    .layer = self.layer,
                    .tags = self.tags,
                    .prefab = prefab,
                };
            }
        };
    };
}

pub fn compose(parent: Transform, local: Transform) Transform {
    return .{
        .pos = parent.rot.rotate(local.pos).add(parent.pos),
        .rot = parent.rot.mul(local.rot).normalize(),
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

const TestPayload = union(enum) {
    marker: u32,
};

test "scene object handles do not resolve to recycled slots" {
    const gpa = testing.allocator;
    var world = try SimWorld.init(gpa);
    defer world.deinit();
    var objects = try Objects(TestPayload).init(gpa);
    defer objects.deinit(gpa);

    const a = (try objects.create(gpa, .{ .payload = .{ .marker = 1 } })).?;
    objects.destroy(a);
    objects.postStep(gpa, &world);
    const b = (try objects.create(gpa, .{ .payload = .{ .marker = 2 } })).?;

    try testing.expectEqual(a.index, b.index);
    try testing.expect(!a.eql(b));
    try testing.expect(objects.get(a) == null);
    try testing.expectEqual(@as(u32, 2), objects.get(b).?.payload.marker);
}

test "parent child transforms compose deterministically" {
    const gpa = testing.allocator;
    var objects = try Objects(TestPayload).init(gpa);
    defer objects.deinit(gpa);

    const parent = (try objects.create(gpa, .{
        .payload = .{ .marker = 1 },
        .local = .{ .pos = math.Vec3.init(10, 0, 0), .rot = math.Quat.fromAxisAngle(math.Vec3.init(0, 1, 0), std.math.pi * 0.5) },
    })).?;
    const child = (try objects.create(gpa, .{
        .payload = .{ .marker = 2 },
        .parent = parent,
        .local = .{ .pos = math.Vec3.init(1, 0, 0) },
    })).?;

    try testing.expect(objects.get(child).?.world.pos.eqlApprox(math.Vec3.init(10, 0, -1), 1e-5));
}

test "parent cycles are rejected" {
    const gpa = testing.allocator;
    var objects = try Objects(TestPayload).init(gpa);
    defer objects.deinit(gpa);

    const parent = (try objects.create(gpa, .{ .payload = .{ .marker = 1 } })).?;
    const child = (try objects.create(gpa, .{ .payload = .{ .marker = 2 }, .parent = parent })).?;

    try testing.expectError(error.ParentCycle, objects.setParent(gpa, parent, child));
}

test "a vanished body link can detach notify or destroy its object" {
    const gpa = testing.allocator;
    var world = try SimWorld.init(gpa);
    defer world.deinit();
    var objects = try Objects(TestPayload).init(gpa);
    defer objects.deinit(gpa);

    const detach = (try objects.create(gpa, .{ .payload = .{ .marker = 1 } })).?;
    const notify = (try objects.create(gpa, .{ .payload = .{ .marker = 2 } })).?;
    const die = (try objects.create(gpa, .{ .payload = .{ .marker = 3 } })).?;
    const a = try world.addBody(.dynamic);
    const b = try world.addBody(.dynamic);
    const c = try world.addBody(.dynamic);

    try objects.attachBody(gpa, detach, a, .detach);
    try objects.attachBody(gpa, notify, b, .notify);
    try objects.attachBody(gpa, die, c, .destroy_object);
    world.removeBody(a);
    world.removeBody(b);
    world.removeBody(c);

    objects.postStep(gpa, &world);

    try testing.expectEqual(@as(usize, 0), objects.get(detach).?.voxel_body.links.items.len);
    try testing.expect(objects.get(notify).?.voxel_body.links.items[0].lost);
    try testing.expect(objects.get(die) == null);
}
