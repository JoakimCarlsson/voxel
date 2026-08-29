//! A generational handle: a stable slot index plus the generation it was
//! issued for.
//!
//! Handles are 32 bits: 24-bit index, 8-bit generation. Removing the entry a
//! handle refers to bumps its slot's generation, so the handle stops resolving
//! rather than addressing the slot's next occupant. A slot must be reused 256
//! times before an old handle can alias a new one.
//!
//! See `slot_map.zig`.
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

// -- tests -------------------------------------------------------------------

test "handle none is distinguishable" {
    const H = Handle(u32);
    try std.testing.expect(H.none.isNone());
    try std.testing.expect(!(H{ .index = 0, .gen = 0 }).isNone());
}
