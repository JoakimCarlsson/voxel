//! The entity layer: the things in a scene that are not lumps of voxels.
//!
//! A `World` holds bodies, and a body is a voxel grid plus rigid state. An
//! entity is anything else a scene contains -- a player, a projectile in flight,
//! a trigger volume, a spawner -- and optionally the owner of one body.
//!
//! # Model
//!
//! `Entities(Payload)` is a dense array of entity records over a `Payload` type
//! the consumer supplies, indexed by generation-index handles. One record is a
//! world position, an optional `Body.Id`, two lifecycle flags and the payload.
//! See `docs/entities.md` for the shape of the layer.
//!
//! # Entities and bodies
//!
//! The two registries are separate and joined by id. A body may have no entity
//! and an entity may have no body. A record stores `Body.Id` and never `*Body`,
//! per AGENTS.md invariant 1. `forBody` is the reverse lookup, one entity handle
//! per body slot.
//!
//! # Collapse policy
//!
//! `World.step` splits and destroys bodies mid-frame. The policy, applied by
//! `postStep`:
//!
//!   - **Split.** The entity follows the body's handle, which `World.collapse`
//!     gives to the kept component -- the largest anchored one, or simply the
//!     largest. Every other fragment is a new body with no entity of its own.
//!   - **Destroyed.** The link is cleared, `Entity.orphaned` is set, and
//!     `Entity.on_body_lost` decides whether the entity dies with the body or
//!     lives on without one. A body absorbed by the debris phase counts as
//!     destroyed.
//!
//! # Frame order
//!
//! Per fixed step, driven by `runtime.zig`:
//!
//!   input -> entity update -> `World.step` -> `postStep`
//!
//! Entity code runs between steps and never inside one, so it may edit voxels
//! and move bodies freely. Never call into entity code from inside a
//! `World.step` phase.
//!
//! Destruction is deferred: `destroy` marks, and `postStep` is the single point
//! at which marked entities leave the store. Iteration is slot order, which is
//! insertion order until a slot is reused, and identical across runs.
//!
//! # Allocation
//!
//! `init` reserves `config.budget.entities` records and one reverse-lookup entry
//! per `config.budget.bodies`. `create` never allocates and never grows the
//! store: a full budget returns null and counts `entities_dropped`, per
//! AGENTS.md invariant 4. The record array never grows, so a pointer from `get`
//! stays valid until the entity is swept.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("../core/config.zig");
const handle = @import("../core/handle.zig");
const math = @import("../core/math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");
const World = @import("../sim/World.zig");

const Vec3 = math.Vec3;

/// What becomes of an entity whose body was destroyed during a step.
pub const OnBodyLost = enum {
    /// The entity is marked for destruction by the same `postStep`.
    die,
    /// The entity lives on with no body, `Entity.orphaned` set.
    orphan,
};

/// A store of entities carrying `Payload`.
///
/// `Payload` is the consumer's own per-entity data; the engine only stores it.
/// Two stores over different payloads have unrelated handle types, so a handle
/// from one does not resolve in the other.
pub fn Entities(comptime Payload: type) type {
    return struct {
        /// One entity: engine-owned lifecycle and link fields, plus the
        /// consumer's payload.
        pub const Entity = struct {
            /// Consumer data. The engine never reads it.
            payload: Payload,
            /// World position in metres, maintained by whoever updates the
            /// entity. The engine never writes it, and it is not synchronised
            /// with `body`: an entity that owns a body should read `Body.pos`.
            pos: Vec3 = .zero,
            /// The body this entity owns, or `.none`. Cleared when that body
            /// stops existing.
            body: Body.Id = .none,
            /// What `postStep` does when `body` is destroyed.
            on_body_lost: OnBodyLost = .orphan,
            /// Set once by `postStep` when a body link was lost, and never
            /// cleared, so an entity that outlived its body is told apart from
            /// one that never had one.
            orphaned: bool = false,
            /// Marked by `destroy`, acted on by the next `postStep`. A marked
            /// entity still resolves through `get` and is still iterated until
            /// then.
            dead: bool = false,
        };

        /// A generation-index handle. A handle to a destroyed entity resolves to
        /// null rather than to the slot's next occupant.
        pub const Id = handle.Handle(Entity);

        const Self = @This();
        const Map = handle.SlotMap(Entity);

        map: Map,
        /// One entity handle per body slot, `Id.none` where the body owns no
        /// entity. Indexed by `Body.Id.index`, and only trusted when the handle
        /// it holds resolves to an entity still pointing back.
        by_body: std.ArrayList(Id),
        /// Entities `create` refused because the budget was full, cumulative.
        /// Also counted as `entities_dropped` in the profile report.
        dropped: u32 = 0,

        /// Create a store with `config.budget.entities` records and one reverse
        /// lookup entry per `config.budget.bodies` reserved.
        ///
        /// Errors: `error.OutOfMemory`.
        pub fn init(gpa: std.mem.Allocator) !Self {
            var self: Self = .{
                .map = try Map.initCapacity(gpa, config.budget.entities),
                .by_body = .empty,
            };
            errdefer self.deinit(gpa);
            try self.by_body.appendNTimes(gpa, .none, config.budget.bodies);
            return self;
        }

        pub fn deinit(self: *Self, gpa: std.mem.Allocator) void {
            self.map.deinit(gpa);
            self.by_body.deinit(gpa);
            self.* = undefined;
        }

        /// Create an entity holding `payload` and return its handle, or null
        /// when `config.budget.entities` is already full.
        ///
        /// Null increments `dropped` and the `entities_dropped` counter; the
        /// caller decides what a scene with no room for another entity does. The
        /// cap is `config.budget.entities` itself, not the backing list's
        /// rounded-up capacity. Never allocates, and never invalidates a pointer
        /// from `get`.
        pub fn create(self: *Self, payload: Payload) ?Id {
            if (self.map.count() >= config.budget.entities) return self.refuse();
            return self.map.addAssumeCapacity(.{ .payload = payload }) orelse self.refuse();
        }

        /// Record a refused `create` and return null.
        fn refuse(self: *Self) ?Id {
            self.dropped += 1;
            profile.count(.entities_dropped, 1);
            return null;
        }

        /// Pointer to the entity `id` refers to, or null if it was swept, the
        /// handle is `none`, or the generation no longer matches.
        ///
        /// A marked-dead entity still resolves until the next `postStep`. The
        /// pointer stays valid until the entity is swept.
        pub fn get(self: *Self, id: Id) ?*Entity {
            return self.map.get(id);
        }

        /// Mark `id` for destruction at the next `postStep`. No-op for a stale
        /// handle or one already marked.
        pub fn destroy(self: *Self, id: Id) void {
            const e = self.map.get(id) orelse return;
            e.dead = true;
        }

        /// Give `id` ownership of `body`, replacing any body it already owned.
        ///
        /// The reverse lookup is updated, so `forBody(body)` returns `id`
        /// afterwards. No-op for a stale handle.
        ///
        /// Errors: `error.OutOfMemory`, only when `body`'s slot index is beyond
        /// the `config.budget.bodies` entries reserved by `init`.
        pub fn attach(self: *Self, gpa: std.mem.Allocator, id: Id, body: Body.Id) !void {
            const e = self.map.get(id) orelse return;
            self.clearLink(e.body, id);
            e.body = body;
            if (body.isNone()) return;
            try self.reserveBodySlot(gpa, body.index);
            self.by_body.items[body.index] = id;
        }

        /// Drop `id`'s body without destroying either. No-op for a stale handle
        /// or an entity that owns no body.
        pub fn detach(self: *Self, id: Id) void {
            const e = self.map.get(id) orelse return;
            self.clearLink(e.body, id);
            e.body = .none;
        }

        /// The entity owning `body`, or null if no entity does.
        ///
        /// Constant time. A slot whose body was destroyed and whose index was
        /// reused reads as null until the new body is attached to something.
        pub fn forBody(self: *Self, body: Body.Id) ?Id {
            if (body.isNone() or body.index >= self.by_body.items.len) return null;
            const id = self.by_body.items[body.index];
            const e = self.map.get(id) orelse return null;
            if (!e.body.eql(body)) return null;
            return id;
        }

        /// Live entities, including those marked for destruction.
        pub fn count(self: *const Self) u32 {
            return self.map.count();
        }

        /// Apply the collapse policy to every entity whose body disappeared
        /// during the last `World.step`, then sweep the entities marked dead.
        ///
        /// An entity keeps its body across a split, since collapse leaves the
        /// handle with the kept component. A destroyed body clears the link,
        /// sets `Entity.orphaned`, and marks the entity dead when its
        /// `on_body_lost` says `.die`.
        ///
        /// Call once per fixed step, after `World.step` and before the next
        /// entity update. Never allocates: the freed slots go on a free list
        /// reserved by `init`.
        ///
        /// Complexity: O(slots).
        pub fn postStep(self: *Self, gpa: std.mem.Allocator, world: *World) void {
            for (0..self.map.slotCount()) |i| {
                const e = self.map.atSlot(i) orelse continue;
                if (e.body.isNone() or world.get(e.body) != null) continue;
                self.clearLink(e.body, self.map.idAt(i));
                e.body = .none;
                e.orphaned = true;
                if (e.on_body_lost == .die) e.dead = true;
            }
            for (0..self.map.slotCount()) |i| {
                const e = self.map.atSlot(i) orelse continue;
                if (!e.dead) continue;
                const id = self.map.idAt(i);
                self.clearLink(e.body, id);
                _ = self.map.remove(gpa, id);
            }
        }

        /// Iterate live entities in slot order, which is identical across runs.
        ///
        /// The slot range is snapshotted, so an entity created during a pass is
        /// first visited by the next one. Destroying during a pass is safe: the
        /// entity is marked and stays iterable until `postStep`.
        pub const Iterator = struct {
            store: *Self,
            end: usize,
            i: usize = 0,

            pub const Entry = struct { id: Id, ptr: *Entity };

            pub fn next(it: *Iterator) ?Entry {
                while (it.i < it.end) {
                    const i = it.i;
                    it.i += 1;
                    if (it.store.map.atSlot(i)) |e| {
                        return .{ .id = it.store.map.idAt(i), .ptr = e };
                    }
                }
                return null;
            }
        };

        /// An `Iterator` over this store's live entities.
        pub fn iterator(self: *Self) Iterator {
            return .{ .store = self, .end = self.map.slotCount() };
        }

        /// Drop the reverse lookup entry for `body` when it still points at
        /// `owner`, and leave one another entity has since claimed alone.
        fn clearLink(self: *Self, body: Body.Id, owner: Id) void {
            if (body.isNone() or body.index >= self.by_body.items.len) return;
            if (!self.by_body.items[body.index].eql(owner)) return;
            self.by_body.items[body.index] = .none;
        }

        /// Grow the reverse lookup until `index` is addressable.
        ///
        /// Errors: `error.OutOfMemory`, only past `config.budget.bodies`.
        fn reserveBodySlot(self: *Self, gpa: std.mem.Allocator, index: u24) !void {
            if (index < self.by_body.items.len) return;
            try self.by_body.appendNTimes(gpa, .none, index + 1 - self.by_body.items.len);
        }
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");
const IVec3 = math.IVec3;

const Tagged = union(enum) { marker: u32, counter: struct { ticks: u32 } };
const Store = Entities(Tagged);

test "a stale entity handle does not resolve to the recycled slot" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const first = store.create(.{ .marker = 1 }).?;
    store.destroy(first);
    store.postStep(gpa, &world);

    const second = store.create(.{ .marker = 2 }).?;
    try testing.expectEqual(first.index, second.index);
    try testing.expect(store.get(first) == null);
    try testing.expectEqual(@as(u32, 2), store.get(second).?.payload.marker);
}

test "destruction is deferred to the sweep" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const id = store.create(.{ .marker = 7 }).?;
    store.destroy(id);
    try testing.expectEqual(@as(u32, 1), store.count());
    try testing.expect(store.get(id) != null);

    store.postStep(gpa, &world);
    try testing.expectEqual(@as(u32, 0), store.count());
    try testing.expect(store.get(id) == null);
}

test "an exhausted entity budget refuses the create and counts it" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    for (0..config.budget.entities) |_| try testing.expect(store.create(.{ .marker = 0 }) != null);
    try testing.expect(store.create(.{ .marker = 0 }) == null);
    try testing.expectEqual(@as(u32, 1), store.dropped);
    try testing.expectEqual(@as(u32, config.budget.entities), store.count());
}

test "the reverse lookup finds the entity owning a body" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const body = try world.addBody(.dynamic);
    const other = try world.addBody(.dynamic);
    const id = store.create(.{ .marker = 3 }).?;
    try store.attach(gpa, id, body);

    try testing.expect(store.forBody(body).?.eql(id));
    try testing.expect(store.forBody(other) == null);
    try testing.expect(store.forBody(.none) == null);

    store.detach(id);
    try testing.expect(store.forBody(body) == null);
    try testing.expect(store.get(id).?.body.isNone());
}

test "iteration order is the same on two identical runs" {
    const gpa = testing.allocator;
    var seen: [2][8]u32 = @splat(@splat(0));

    for (&seen) |*run| {
        var store = try Store.init(gpa);
        defer store.deinit(gpa);
        var world = try World.init(gpa);
        defer world.deinit();

        var ids: [6]Store.Id = undefined;
        for (&ids, 0..) |*id, i| id.* = store.create(.{ .counter = .{ .ticks = @intCast(i) } }).?;
        store.destroy(ids[1]);
        store.destroy(ids[4]);
        store.postStep(gpa, &world);
        _ = store.create(.{ .counter = .{ .ticks = 100 } }).?;
        _ = store.create(.{ .counter = .{ .ticks = 200 } }).?;

        var n: usize = 0;
        var it = store.iterator();
        while (it.next()) |e| {
            run[n] = e.ptr.payload.counter.ticks;
            n += 1;
        }
        try testing.expectEqual(@as(usize, 6), n);
    }
    try testing.expectEqualSlices(u32, &seen[0], &seen[1]);
}

test "an entity created during a pass is first visited by the next one" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    _ = store.create(.{ .marker = 1 }).?;
    var visited: u32 = 0;
    var it = store.iterator();
    while (it.next()) |_| {
        visited += 1;
        if (visited == 1) _ = store.create(.{ .marker = 2 }).?;
    }
    try testing.expectEqual(@as(u32, 1), visited);

    visited = 0;
    var again = store.iterator();
    while (again.next()) |_| visited += 1;
    try testing.expectEqual(@as(u32, 2), visited);
}

test "an entity follows the largest fragment when its body splits" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const id = try world.addBody(.static);
    {
        const body = world.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(gpa);
    }

    const entity = store.create(.{ .marker = 9 }).?;
    try store.attach(gpa, entity, id);

    const cut_at = world.get(id).?.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = world.carveSphere(cut_at, 4.0 * config.voxel_size);
    const stats = try world.step();
    store.postStep(gpa, &world);

    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    const kept = store.get(entity).?;
    try testing.expect(kept.body.eql(id));
    try testing.expect(!kept.orphaned);
    try testing.expect(store.forBody(id).?.eql(entity));
    try testing.expect(world.get(id).?.grid.isSolid(IVec3.init(0, 0, 0)));

    var fragments: u32 = 0;
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        if (e.id.eql(id)) continue;
        fragments += 1;
        try testing.expect(store.forBody(e.id) == null);
    }
    try testing.expectEqual(@as(u32, 1), fragments);
}

test "an entity set to die with its body dies when the body is destroyed" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const doomed = try world.addBody(.dynamic);
    const survivor = try world.addBody(.dynamic);
    for ([_]Body.Id{ doomed, survivor }) |b| {
        const body = world.get(b).?;
        _ = try edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), material.concrete);
        try body.refresh(gpa);
    }

    const dies = store.create(.{ .marker = 1 }).?;
    const lives = store.create(.{ .marker = 2 }).?;
    try store.attach(gpa, dies, doomed);
    try store.attach(gpa, lives, survivor);
    store.get(dies).?.on_body_lost = .die;

    world.removeBody(doomed);
    _ = try world.step();
    store.postStep(gpa, &world);

    try testing.expect(store.get(dies) == null);
    try testing.expect(store.forBody(doomed) == null);
    try testing.expectEqual(@as(u32, 1), store.count());
    try testing.expect(store.get(lives).?.body.eql(survivor));
}

test "an orphaned entity outlives its body" {
    const gpa = testing.allocator;
    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    var world = try World.init(gpa);
    defer world.deinit();

    const body = try world.addBody(.dynamic);
    const id = store.create(.{ .marker = 5 }).?;
    try store.attach(gpa, id, body);

    world.removeBody(body);
    store.postStep(gpa, &world);

    const e = store.get(id).?;
    try testing.expect(e.orphaned);
    try testing.expect(e.body.isNone());
    try testing.expectEqual(@as(u32, 5), e.payload.marker);
}
