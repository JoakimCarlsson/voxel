//! What happened to the window since the previous frame.
//!
//! Events carry window lifecycle: closing, resizing and focus. Keys and pointer
//! state are not events; they are sampled as a snapshot by `poll`, so every
//! reader in a frame sees the same input. See `input.zig`.
//!
//! Allocation: none. The queue is fixed capacity and lives on the backend.
//!
//! Thread safety: none.
const std = @import("std");

pub const Event = union(enum) {
    /// The user asked for the window to close. The runtime decides whether to.
    close_requested,
    /// The client area changed size. Zero in either dimension means minimised.
    resized: Resize,
    focus_gained,
    focus_lost,

    pub const Resize = struct {
        width: u32,
        height: u32,
    };
};

/// Fixed-capacity event queue: the backend pushes, the runtime drains once per
/// frame.
///
/// A push past `capacity` is dropped and counted in `dropped` rather than
/// growing the queue; a full budget is not an error. See AGENTS.md invariant 4.
pub const Queue = struct {
    buffer: [capacity]Event = undefined,
    len: usize = 0,
    dropped: u32 = 0,

    pub const capacity = 256;

    pub fn push(self: *Queue, event: Event) void {
        if (self.len == capacity) {
            self.dropped += 1;
            return;
        }
        self.buffer[self.len] = event;
        self.len += 1;
    }

    /// Events pushed since the previous drain. The slice is owned by the queue
    /// and is invalidated by the next `push`.
    pub fn drain(self: *Queue) []const Event {
        const events = self.buffer[0..self.len];
        self.len = 0;
        return events;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a drained queue is empty and its events are the ones pushed" {
    var queue: Queue = .{};
    queue.push(.focus_lost);
    queue.push(.{ .resized = .{ .width = 800, .height = 600 } });

    const events = queue.drain();
    try testing.expectEqual(@as(usize, 2), events.len);
    try testing.expect(events[0] == .focus_lost);
    try testing.expectEqual(@as(u32, 800), events[1].resized.width);
    try testing.expectEqual(@as(usize, 0), queue.drain().len);
}

test "the queue drops past capacity and counts it rather than growing" {
    var queue: Queue = .{};
    for (0..Queue.capacity) |_| queue.push(.close_requested);
    queue.push(.focus_gained);

    try testing.expectEqual(@as(u32, 1), queue.dropped);
    try testing.expectEqual(@as(usize, Queue.capacity), queue.drain().len);
}
