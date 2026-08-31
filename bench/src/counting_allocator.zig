//! An allocator that records how many bytes are live and the most that ever
//! were.
//!
//! # Model
//!
//! A pass-through wrapper: every request reaches the child unchanged, and both
//! totals are the sizes the caller asked for. A child allocator's own rounding,
//! arenas and free lists are not counted.
//!
//! Allocation: none of its own. Thread safety: none, so what it wraps must be
//! used from one thread.
const std = @import("std");

const Counting = @This();

child: std.mem.Allocator,
/// Bytes currently held, as the sizes the caller asked for.
live: usize = 0,
/// The largest `live` ever reached, since `init` or the last `resetPeak`.
peak: usize = 0,

pub fn init(child: std.mem.Allocator) Counting {
    return .{ .child = child };
}

pub fn allocator(self: *Counting) std.mem.Allocator {
    return .{
        .ptr = self,
        .vtable = &.{
            .alloc = alloc,
            .resize = resize,
            .remap = remap,
            .free = free,
        },
    };
}

/// Set `peak` back to `live`, so it describes what happens after this call
/// rather than everything since `init`.
pub fn resetPeak(self: *Counting) void {
    self.peak = self.live;
}

fn alloc(ctx: *anyopaque, len: usize, alignment: std.mem.Alignment, ret_addr: usize) ?[*]u8 {
    const self: *Counting = @ptrCast(@alignCast(ctx));
    const bytes = self.child.rawAlloc(len, alignment, ret_addr) orelse return null;
    self.take(len);
    return bytes;
}

fn resize(
    ctx: *anyopaque,
    memory: []u8,
    alignment: std.mem.Alignment,
    new_len: usize,
    ret_addr: usize,
) bool {
    const self: *Counting = @ptrCast(@alignCast(ctx));
    if (!self.child.rawResize(memory, alignment, new_len, ret_addr)) return false;
    self.give(memory.len);
    self.take(new_len);
    return true;
}

fn remap(
    ctx: *anyopaque,
    memory: []u8,
    alignment: std.mem.Alignment,
    new_len: usize,
    ret_addr: usize,
) ?[*]u8 {
    const self: *Counting = @ptrCast(@alignCast(ctx));
    const bytes = self.child.rawRemap(memory, alignment, new_len, ret_addr) orelse return null;
    self.give(memory.len);
    self.take(new_len);
    return bytes;
}

fn free(ctx: *anyopaque, memory: []u8, alignment: std.mem.Alignment, ret_addr: usize) void {
    const self: *Counting = @ptrCast(@alignCast(ctx));
    self.child.rawFree(memory, alignment, ret_addr);
    self.give(memory.len);
}

fn take(self: *Counting, len: usize) void {
    self.live += len;
    self.peak = @max(self.peak, self.live);
}

fn give(self: *Counting, len: usize) void {
    self.live -= len;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "live follows every allocation and free" {
    var counting: Counting = .init(testing.allocator);
    const gpa = counting.allocator();

    const first = try gpa.alloc(u8, 100);
    try testing.expectEqual(@as(usize, 100), counting.live);

    const second = try gpa.alloc(u8, 40);
    try testing.expectEqual(@as(usize, 140), counting.live);

    gpa.free(first);
    try testing.expectEqual(@as(usize, 40), counting.live);

    gpa.free(second);
    try testing.expectEqual(@as(usize, 0), counting.live);
}

test "the peak survives the free that brought live back down" {
    var counting: Counting = .init(testing.allocator);
    const gpa = counting.allocator();

    const block = try gpa.alloc(u8, 4096);
    gpa.free(block);

    try testing.expectEqual(@as(usize, 0), counting.live);
    try testing.expectEqual(@as(usize, 4096), counting.peak);
}

test "growing a list counts the size asked for, not the sizes passed through" {
    var counting: Counting = .init(testing.allocator);
    const gpa = counting.allocator();

    var list: std.ArrayList(u32) = .empty;
    defer list.deinit(gpa);
    for (0..1000) |i| try list.append(gpa, @intCast(i));

    try testing.expectEqual(list.capacity * @sizeOf(u32), counting.live);
    try testing.expect(counting.peak >= counting.live);
}

test "resetting the peak keeps what is still live" {
    var counting: Counting = .init(testing.allocator);
    const gpa = counting.allocator();

    const held = try gpa.alloc(u8, 64);
    defer gpa.free(held);

    const scratch = try gpa.alloc(u8, 1024);
    gpa.free(scratch);
    try testing.expectEqual(@as(usize, 1088), counting.peak);

    counting.resetPeak();
    try testing.expectEqual(@as(usize, 64), counting.peak);
}
