//! Generational handles and a slot map keyed by them.
//!
//! `SlotMap(T)` stores values in stable slots and hands out `Handle(T)` values
//! that identify a slot plus the generation it was issued for. Removing an entry
//! bumps the slot's generation, so every handle to it stops resolving: `get`
//! returns null instead of the next occupant of that slot.
//!
//! That property is what lets the engine hold references across a frame in which
//! bodies are created and destroyed. Slot indices are stable, so an index kept
//! outside the map stays valid as the map grows.
//!
//! Handles are 32 bits: 24-bit index, 8-bit generation. A slot must therefore be
//! reused 256 times before an old handle can alias a new occupant.
//!
//! Thread safety: none.
const std = @import("std");

/// A handle to a `SlotMap(Tag)` entry: 24-bit slot index, 8-bit generation.
///
/// `Tag` participates only in the type, so handles to different value types
/// cannot be mixed up.
pub fn Handle(comptime Tag: type) type {
    return packed struct(u32) {
        index: u24,
        gen: u8,

        const Self = @This();
        pub const Target = Tag;
        pub const max_index = std.math.maxInt(u24);
        /// Reserved value meaning "nothing". Never returned by `add`, and never
        /// resolves through `get`.
        pub const none: Self = .{ .index = max_index, .gen = 0 };

        pub fn eql(a: Self, b: Self) bool {
            return a.index == b.index and a.gen == b.gen;
        }
        pub fn isNone(a: Self) bool {
            return a.index == max_index;
        }
    };
}

/// A map from generational handle to `T`.
///
/// Storage is one optional per slot plus a free list of vacated indices. Slots
/// are reused, so `count` is the live entry count while the backing arrays only
/// ever grow to the high-water mark.
///
/// Iteration order is slot order, which is not insertion order once slots have
/// been reused.
pub fn SlotMap(comptime T: type) type {
    return struct {
        slots: std.ArrayList(?T) = .empty,
        gens: std.ArrayList(u8) = .empty,
        free: std.ArrayList(u24) = .empty,
        live: u32 = 0,

        const Self = @This();
        pub const Id = Handle(T);

        pub const empty: Self = .{};

        /// Create a map with capacity for `n` entries already reserved, so that
        /// later `add` and `remove` calls do not allocate.
        ///
        /// Errors: `error.OutOfMemory`.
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

        /// Insert `value` and return a handle to it.
        ///
        /// Reuses a vacated slot when one exists, otherwise appends. Growing the
        /// backing arrays invalidates pointers previously returned by `get`, but
        /// never invalidates handles.
        ///
        /// Errors: `error.OutOfMemory`.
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

        /// Insert `value` without allocating, or return null if that is not
        /// possible.
        ///
        /// Null means the reserved capacity is exhausted, which callers in the
        /// frame loop treat as a budget decision rather than an error.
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

        /// Pointer to the entry `id` refers to, or null if it has been removed,
        /// the handle is `none`, or the generation no longer matches.
        ///
        /// The pointer is invalidated by any `add` that grows the map.
        pub fn get(self: *Self, id: Id) ?*T {
            if (id.isNone() or id.index >= self.slots.items.len) return null;
            if (self.gens.items[id.index] != id.gen) return null;
            if (self.slots.items[id.index]) |*v| return v;
            return null;
        }

        /// Whether `id` still resolves to a live entry.
        pub fn contains(self: *Self, id: Id) bool {
            return self.get(id) != null;
        }

        /// Remove the entry `id` refers to and return it by value, or null if
        /// it was already gone.
        ///
        /// The value is returned rather than dropped so the caller can release
        /// whatever it owns. Bumps the slot generation, so every handle to it
        /// stops resolving.
        ///
        /// The generation is one byte and wraps, so a stale handle can alias a
        /// live one again only after 256 reuses of the same slot -- far beyond
        /// the lifetime of a handle held across a frame.
        ///
        /// `gpa` is only used to push the freed index onto the free list; with
        /// capacity reserved by `initCapacity` this never allocates. If that push
        /// fails, the slot is simply never reused.
        pub fn remove(self: *Self, gpa: std.mem.Allocator, id: Id) ?T {
            if (id.isNone() or id.index >= self.slots.items.len) return null;
            if (self.gens.items[id.index] != id.gen) return null;
            const taken = self.slots.items[id.index] orelse return null;
            self.slots.items[id.index] = null;
            self.gens.items[id.index] +%= 1;
            self.free.append(gpa, id.index) catch {};
            self.live -= 1;
            return taken;
        }

        /// Number of live entries.
        pub fn count(self: *const Self) u32 {
            return self.live;
        }

        /// Number of slots, live and vacated. Every index below this is a legal
        /// argument to `atSlot` and `idAt`.
        pub fn slotCount(self: *const Self) usize {
            return self.slots.items.len;
        }

        /// Pointer to the value in slot `index`, or null if the slot is vacant.
        /// Asserts `index` is below `slotCount`.
        pub fn atSlot(self: *Self, index: usize) ?*T {
            if (self.slots.items[index]) |*v| return v;
            return null;
        }

        /// Handle for slot `index`, which resolves only while that slot is
        /// occupied. Asserts `index` is below `slotCount`.
        pub fn idAt(self: *const Self, index: usize) Id {
            return .{ .index = @intCast(index), .gen = self.gens.items[index] };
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

        /// Iterate live entries in slot order, yielding each handle and a
        /// pointer to its value.
        ///
        /// Adding or removing entries during iteration is not supported.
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

test "slot map exposes slots by index" {
    const gpa = std.testing.allocator;
    var map: SlotMap(u32) = .empty;
    defer map.deinit(gpa);

    const a = try map.add(gpa, 7);
    const b = try map.add(gpa, 8);
    _ = map.remove(gpa, a);

    try std.testing.expectEqual(@as(usize, 2), map.slotCount());
    try std.testing.expect(map.atSlot(a.index) == null);
    try std.testing.expectEqual(@as(u32, 8), map.atSlot(b.index).?.*);
    try std.testing.expect(map.idAt(b.index).eql(b));
}
