//! A 2D device image with its view and current layout.
//!
//! Created, resized and destroyed by `Device.ensureImage` and
//! `Device.destroyImage`. `layout` is maintained by `Device.transition` and is
//! what the next barrier reads.
//!
//! Thread safety: none.
const vk = @import("vk.zig");

/// A 2D image with its view and current layout.
pub const Img = struct {
    handle: vk.Image = vk.null_handle,
    memory: vk.DeviceMemory = vk.null_handle,
    view: vk.ImageView = vk.null_handle,
    width: u32 = 0,
    height: u32 = 0,
    layout: vk.ImageLayout = .undefined,
};
