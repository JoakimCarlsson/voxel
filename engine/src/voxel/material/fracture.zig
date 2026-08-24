//! What a material leaves behind when a body comes apart.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a
//! pure function of it.
const std = @import("std");
const material = @import("../material.zig");

pub const Fracture = struct {
    /// Smallest component of this material that `World.collapse` will turn into
    /// a body, in voxels. Smaller components become dust. Lowering it raises
    /// body count sharply, and small bodies are the ones that struggle to sleep.
    min_fragment_voxels: u32 = 0,
};

/// Dust threshold for a voxel index, in voxels. Air and unknown indices give 0.
pub fn dustThreshold(index: u8) u32 {
    return material.get(index).fracture.min_fragment_voxels;
}

/// Largest dust threshold in the table, in voxels.
///
/// A component with more voxels than this survives whatever it is made of, so
/// `World.collapse` can skip inspecting its materials.
pub const max_dust_threshold: u32 = blk: {
    var most: u32 = 0;
    for (material.table) |m| most = @max(most, m.fracture.min_fragment_voxels);
    break :blk most;
};

test "the maximum threshold covers every material" {
    for (material.table, 0..) |_, i| {
        try std.testing.expect(dustThreshold(@intCast(i)) <= max_dust_threshold);
    }
    try std.testing.expect(dustThreshold(material.wood) < dustThreshold(material.concrete));
    try std.testing.expectEqual(@as(u32, 0), dustThreshold(200));
}
