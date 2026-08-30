//! One frame's input, and the closed set of keys a backend can report.
//!
//! `Input` is a snapshot: every reader in a frame sees the same keys, and
//! `delta` is the movement since the previous poll however many times it is
//! read.
//!
//! Thread safety: none.
const std = @import("std");

/// A point in the pointer space `poll` was given.
pub const Point = struct { x: i32, y: i32 };
/// Pointer movement since the previous `poll`, in screen pixels.
pub const Delta = struct { dx: f32 = 0, dy: f32 = 0 };
/// Every key and button the engine can be asked about.
///
/// A closed set. Each backend maps every member to its own scancode, so adding
/// one here without adding its code to each backend fails to compile.
pub const Key = enum {
    escape,
    space,
    left,
    up,
    right,
    down,
    shift,
    control,
    lmb,
    rmb,
    a,
    c,
    d,
    f,
    g,
    r,
    s,
    t,
    w,
    p,
    f1,
};
/// One frame's input, sampled once by `poll`.
///
/// A snapshot: every reader in a frame sees the same keys, and `delta` is the
/// movement since the previous `poll` however many times it is read.
pub const Input = struct {
    /// Keys and buttons held when the frame was polled.
    keys: std.EnumSet(Key) = .initEmpty(),
    /// Pointer position in the polled pointer space, or null when it is outside
    /// the window.
    mouse: ?Point = null,
    /// Pointer movement since the previous poll, in screen pixels.
    delta: Delta = .{},

    /// Whether `key` was held when this frame was polled.
    pub fn isDown(self: Input, key: Key) bool {
        return self.keys.contains(key);
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "an unpolled input reports nothing held" {
    const input: Input = .{};
    for (std.enums.values(Key)) |key| try testing.expect(!input.isDown(key));
    try testing.expect(input.mouse == null);
}

test "a key set reports only what was put in it" {
    var input: Input = .{};
    input.keys.insert(.w);
    input.keys.insert(.shift);
    try testing.expect(input.isDown(.w));
    try testing.expect(input.isDown(.shift));
    try testing.expect(!input.isDown(.s));
}
