//! A device buffer: one Vulkan allocation, optionally persistently mapped.
//!
//! Created, grown and destroyed by `Device.ensureBuffer` and
//! `Device.destroyBuffer`. Growing destroys and recreates the allocation, so it
//! is only safe while nothing is reading the old one.
//!
//! Thread safety: none.
const vk = @import("vk.zig");

/// A device buffer, optionally persistently mapped.
pub const Buffer = struct {
    handle: vk.Buffer = vk.null_handle,
    memory: vk.DeviceMemory = vk.null_handle,
    size: vk.DeviceSize = 0,
    mapped: ?[*]u8 = null,

    pub fn bytes(self: Buffer) []u8 {
        const p = self.mapped orelse return &.{};
        return p[0..@intCast(self.size)];
    }
};
