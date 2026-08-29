//! `gpu` is L2: a thin, engine-agnostic Vulkan resource layer. It knows
//! devices, memory, buffers, images and dispatches. It does not know what a
//! chunk, a body or a material is.
//!
//! Instance creation, the surface, the swapchain and pass recording are *not*
//! here: those belong to `renderer/vulkan/`.
//!
//! This file is the module's curated public surface.
//!
//! Thread safety: none. Call from the thread that created the device.
pub const vk = @import("vk.zig");
pub const Device = @import("device.zig");
pub const Staging = @import("staging.zig");
pub const Buffer = @import("buffers.zig").Buffer;
pub const Img = @import("images.zig").Img;

test "every gpu module is referenced, so its tests are in the test binary" {
    _ = vk;
    _ = Device;
    _ = Staging;
    _ = Buffer;
    _ = Img;
}
