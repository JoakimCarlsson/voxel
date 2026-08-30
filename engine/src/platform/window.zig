//! The size a window reports.
//!
//! Thread safety: none.
const std = @import("std");

/// Client area size in pixels.
pub const Size = struct {
    w: u32,
    h: u32,

    /// True when either dimension is zero, which is what a minimised window
    /// reports and what the renderer treats as nothing to draw into.
    pub fn isEmpty(self: Size) bool {
        return self.w == 0 or self.h == 0;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a size with either dimension zero is empty" {
    try testing.expect(!(Size{ .w = 1280, .h = 720 }).isEmpty());
    try testing.expect((Size{ .w = 0, .h = 720 }).isEmpty());
    try testing.expect((Size{ .w = 1280, .h = 0 }).isEmpty());
}
