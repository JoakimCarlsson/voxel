//! Generational handles and the slot map behind them.
//!
//! Destruction creates and destroys bodies continuously, so a raw `*Body` goes
//! stale inside a single frame: a collapse can delete the body a queued job is
//! still holding. A handle carries a generation counter, so a stale lookup
//! returns null instead of corrupting memory.
const std = @import("std");

/// 32-bit handle: 24-bit slot index, 8-bit generation.
/// `Tag` exists only to make handles of different types incompatible.
pub fn Handle(comptime Tag: type) type {
    return packed struct(u32) {
        index: u24,
        gen: u8,

        const Self = @This();
        pub const Target = Tag;
        pub const max_index = std.math.maxInt(u24);
        /// Reserved value meaning "no object". Never returned by `add`.
        pub const none: Self = .{ .index = max_index, .gen = 0 };

        pub fn eql(a: Self, b: Self) bool {
            return a.index == b.index and a.gen == b.gen;
        }
        pub fn isNone(a: Self) bool {
            return a.index == max_index;
        }
    };
}

/// Slot map with generational handles and a free list.
///
/// Storage is `?T` per slot: freeing sets the slot to null and bumps the
/// generation, so any handle still pointing at it stops resolving. Slot indices
/// are stable for the lifetime of the entry, which is the whole point.
pub fn SlotMap(comptime T: type) type {
    return struct {
        slots: std.ArrayList(?T) = .empty,
        gens: std.ArrayList(u8) = .empty,
        free: std.ArrayList(u24) = .empty,
        live: u32 = 0,

        const Self = @This();
        pub const Id = Handle(T);

        pub const empty: Self = .{};

        /// Preallocate capacity so the frame loop never grows these.
        pub fn initCapacity(gpa: std.mem.Allocator, n: usize) !Self {
            var self: Self = .empty;
            try self.slots.ensureTotalCapacity(gpa, n);
            try self.gens.ensureTotalCapacity(gpa, n);
            try self.free.ensureTotalCapacity(gpa, n);
            return self;
        }

        pub fn deinit(self: *Self, gpa: std.mem.Allocator) void {
            self.slots.deinit(gpa);
            self.gens.deinit(gpa);
            self.free.deinit(gpa);
            self.* = undefined;
        }

        pub fn add(self: *Self, gpa: std.mem.Allocator, value: T) !Id {
            self.live += 1;
            if (self.free.pop()) |idx| {
                self.slots.items[idx] = value;
                return .{ .index = idx, .gen = self.gens.items[idx] };
            }
            const idx = self.slots.items.len;
            std.debug.assert(idx < Id.max_index);
            try self.slots.append(gpa, value);
            try self.gens.append(gpa, 0);
            return .{ .index = @intCast(idx), .gen = 0 };
        }

        /// Add without allocating. Fails if capacity is exhausted, which in a
        /// frame loop is a budget decision, not an error condition.
        pub fn addAssumeCapacity(self: *Self, value: T) ?Id {
            if (self.free.pop()) |idx| {
                self.live += 1;
                self.slots.items[idx] = value;
                return .{ .index = idx, .gen = self.gens.items[idx] };
            }
            if (self.slots.items.len >= self.slots.capacity) return null;
            const idx = self.slots.items.len;
            if (idx >= Id.max_index) return null;
            self.live += 1;
            self.slots.appendAssumeCapacity(value);
            self.gens.appendAssumeCapacity(0);
            return .{ .index = @intCast(idx), .gen = 0 };
        }

        pub fn get(self: *Self, id: Id) ?*T {
            if (id.isNone() or id.index >= self.slots.items.len) return null;
            if (self.gens.items[id.index] != id.gen) return null;
            if (self.slots.items[id.index]) |*v| return v;
            return null;
        }

        pub fn contains(self: *Self, id: Id) bool {
            return self.get(id) != null;
        }

        /// Remove and return the value, so the caller can release whatever it
        /// owns. Bumps the generation, invalidating every existing handle.
        /// Takes an allocator only to grow the free list; preallocate it via
        /// `initCapacity` and this never actually allocates.
        pub fn remove(self: *Self, gpa: std.mem.Allocator, id: Id) ?T {
            if (id.isNone() or id.index >= self.slots.items.len) return null;
            if (self.gens.items[id.index] != id.gen) return null;
            const taken = self.slots.items[id.index] orelse return null;
            self.slots.items[id.index] = null;
            // Wrapping is intentional: 256 reuses of one slot before a stale
            // handle can alias again, which is far beyond one frame's lifetime.
            self.gens.items[id.index] +%= 1;
            self.free.append(gpa, id.index) catch {
                // Free list full and out of memory: the slot is simply never
                // reused. Wastes a slot, cannot corrupt anything.
            };
            self.live -= 1;
            return taken;
        }

        pub fn count(self: *const Self) u32 {
            return self.live;
        }

        pub const Iterator = struct {
            map: *Self,
            i: usize = 0,

            pub const Entry = struct { id: Id, ptr: *T };

            pub fn next(it: *Iterator) ?Entry {
                while (it.i < it.map.slots.items.len) {
                    const i = it.i;
                    it.i += 1;
                    if (it.map.slots.items[i]) |*v| {
                        return .{
                            .id = .{ .index = @intCast(i), .gen = it.map.gens.items[i] },
                            .ptr = v,
                        };
                    }
                }
                return null;
            }
        };

        pub fn iterator(self: *Self) Iterator {
            return .{ .map = self };
        }
    };
}

test "handle none is distinguishable" {
    const H = Handle(u32);
    try std.testing.expect(H.none.isNone());
    try std.testing.expect(!(H{ .index = 0, .gen = 0 }).isNone());
}

test "slot map add get remove" {
    const gpa = std.testing.allocator;
    var map: SlotMap(u32) = .empty;
    defer map.deinit(gpa);

    const a = try map.add(gpa, 10);
    const b = try map.add(gpa, 20);
    try std.testing.expectEqual(@as(u32, 2), map.count());
    try std.testing.expectEqual(@as(u32, 10), map.get(a).?.*);
    try std.testing.expectEqual(@as(u32, 20), map.get(b).?.*);

    try std.testing.expectEqual(@as(u32, 10), map.remove(gpa, a).?);
    try std.testing.expectEqual(@as(u32, 1), map.count());
    // The stale handle no longer resolves.
    try std.testing.expect(map.get(a) == null);
    try std.testing.expect(map.remove(gpa, a) == null);
}

test "slot map reuses slots but invalidates old handles" {
    const gpa = std.testing.allocator;
    var map: SlotMap(u32) = .empty;
    defer map.deinit(gpa);

    const a = try map.add(gpa, 1);
    _ = map.remove(gpa, a);
    const b = try map.add(gpa, 2);

    // Same slot, different generation: this is the whole reason handles exist.
    try std.testing.expectEqual(a.index, b.index);
    try std.testing.expect(!a.eql(b));
    try std.testing.expect(map.get(a) == null);
    try std.testing.expectEqual(@as(u32, 2), map.get(b).?.*);
}

test "slot map iteration skips holes" {
    const gpa = std.testing.allocator;
    var map: SlotMap(u32) = .empty;
    defer map.deinit(gpa);

    const a = try map.add(gpa, 1);
    _ = try map.add(gpa, 2);
    const c = try map.add(gpa, 3);
    _ = map.remove(gpa, a);
    _ = map.remove(gpa, c);

    var sum: u32 = 0;
    var n: u32 = 0;
    var it = map.iterator();
    while (it.next()) |e| {
        sum += e.ptr.*;
        n += 1;
    }
    try std.testing.expectEqual(@as(u32, 1), n);
    try std.testing.expectEqual(@as(u32, 2), sum);
}
