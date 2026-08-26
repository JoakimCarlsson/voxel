//! Presentation: the swapchain, its images, and the blit that puts a finished
//! frame onto one of them.
//!
//! # Headless
//!
//! A `Device` opened without a surface still gets a `Swapchain`: `create`
//! returns immediately, `handle` stays `null_handle`, and `acquire` and
//! `present` must not be called. The two semaphores exist either way.
//!
//! # Rebuilding
//!
//! `dirty` is set whenever the driver reports the chain is stale, and `acquire`
//! rebuilds before doing anything else. A minimised window has a zero-sized
//! surface, which nothing can be built against: `create` leaves `dirty` set and
//! `acquire` reports that there is nothing to present into this frame.
//!
//! # Format
//!
//! The chosen format need not match what the compositor writes, since the
//! frame arrives by blit rather than by copy. It must support `blit_dst`.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const vk = @import("vk.zig");
const Device = @import("Device.zig");

const Swapchain = @This();

pub const Error = vk.Error;

handle: vk.SwapchainKHR = vk.null_handle,
images: []vk.Image = &.{},
format: vk.Format = .undefined,
extent: vk.Extent2D = .{ .width = 0, .height = 0 },
/// Set when the chain must be rebuilt before the next acquire.
dirty: bool = false,
/// Wait for vertical blank. False uses the lowest-latency mode the surface
/// offers, which is what a frame-time measurement wants.
vsync: bool = true,

/// Signalled by `acquire`, waited on by the frame's submit.
image_available: vk.Semaphore = vk.null_handle,
/// Signalled by the frame's submit, waited on by `present`.
render_finished: vk.Semaphore = vk.null_handle,

/// Create the semaphores, and the chain itself when `dev` has a surface.
///
/// Errors: `error.VulkanCall`, `error.NoPresentableFormat`,
/// `error.SwapchainUnsupportedUsage`, `error.OutOfMemory`.
pub fn init(dev: *Device, vsync: bool) Error!Swapchain {
    var self: Swapchain = .{ .vsync = vsync };
    const sem_info = vk.SemaphoreCreateInfo{};
    try vk.check("vkCreateSemaphore", dev.dfns.createSemaphore(dev.device, &sem_info, null, &self.image_available));
    try vk.check("vkCreateSemaphore", dev.dfns.createSemaphore(dev.device, &sem_info, null, &self.render_finished));

    if (dev.presents()) try self.create(dev);
    return self;
}

pub fn deinit(self: *Swapchain, dev: *Device) void {
    const d = dev.dfns;
    if (self.image_available != vk.null_handle) d.destroySemaphore(dev.device, self.image_available, null);
    if (self.render_finished != vk.null_handle) d.destroySemaphore(dev.device, self.render_finished, null);
    if (self.handle != vk.null_handle) d.destroySwapchainKHR(dev.device, self.handle, null);
    dev.gpa.free(self.images);
    self.* = .{};
}

/// (Re)create the chain at the surface's current size.
///
/// A minimised window leaves `handle` as it was and `dirty` set, so the next
/// acquire tries again.
pub fn create(self: *Swapchain, dev: *Device) Error!void {
    if (!dev.presents()) return;

    const d = dev.dfns;
    var caps: vk.SurfaceCapabilitiesKHR = undefined;
    try vk.check("vkGetPhysicalDeviceSurfaceCapabilitiesKHR", dev.ifns
        .getPhysicalDeviceSurfaceCapabilitiesKHR.?(dev.phys, dev.surface, &caps));

    if (minimised(caps)) {
        self.extent = caps.current_extent;
        self.dirty = true;
        return;
    }
    if (caps.supported_usage_flags & vk.ImageUsageFlags.transfer_dst == 0) {
        return error.SwapchainUnsupportedUsage;
    }

    const format = try chooseFormat(dev);
    const present_mode = try self.choosePresentMode(dev);

    var image_count = caps.min_image_count + 1;
    if (caps.max_image_count > 0 and image_count > caps.max_image_count) {
        image_count = caps.max_image_count;
    }

    const old = self.handle;
    const info = vk.SwapchainCreateInfoKHR{
        .surface = dev.surface,
        .min_image_count = image_count,
        .image_format = format.format,
        .image_color_space = format.color_space,
        .image_extent = caps.current_extent,
        .image_usage = vk.ImageUsageFlags.transfer_dst,
        .pre_transform = caps.current_transform,
        .composite_alpha = if (caps.supported_composite_alpha & vk.CompositeAlphaFlagsKHR.opaque_khr != 0)
            vk.CompositeAlphaFlagsKHR.opaque_khr
        else
            vk.CompositeAlphaFlagsKHR.inherit_khr,
        .present_mode = present_mode,
        .old_swapchain = old,
    };
    var handle: vk.SwapchainKHR = vk.null_handle;
    try vk.check("vkCreateSwapchainKHR", d.createSwapchainKHR(dev.device, &info, null, &handle));
    if (old != vk.null_handle) d.destroySwapchainKHR(dev.device, old, null);

    self.handle = handle;
    self.format = format.format;
    self.extent = caps.current_extent;

    var n: u32 = 0;
    try vk.check("vkGetSwapchainImagesKHR", d.getSwapchainImagesKHR(dev.device, handle, &n, null));
    self.images = try dev.gpa.realloc(self.images, n);
    try vk.check("vkGetSwapchainImagesKHR", d.getSwapchainImagesKHR(dev.device, handle, &n, self.images.ptr));
    self.dirty = false;
}

/// Acquire an image, rebuilding the chain when it has gone stale.
///
/// Returns false when there is nothing to present into this frame, which is the
/// case while the window is minimised.
pub fn acquire(self: *Swapchain, dev: *Device, index: *u32) Error!bool {
    if (self.dirty or self.handle == vk.null_handle) {
        dev.waitIdle();
        try self.create(dev);
        if (self.handle == vk.null_handle or self.extent.width == 0) return false;
    }

    const r = dev.dfns.acquireNextImageKHR(
        dev.device,
        self.handle,
        std.math.maxInt(u64),
        self.image_available,
        vk.null_handle,
        index,
    );
    switch (r) {
        .success, .suboptimal_khr => return true,
        .error_out_of_date_khr => {
            self.dirty = true;
            return false;
        },
        else => {
            try vk.check("vkAcquireNextImageKHR", r);
            return false;
        },
    }
}

/// Queue the acquired image for presentation.
///
/// Returns whether it was actually presented; a chain reported out of date is
/// marked dirty and rebuilt at the next acquire.
pub fn present(self: *Swapchain, dev: *Device, image_index: u32) Error!bool {
    const wait = [_]vk.Semaphore{self.render_finished};
    const chains = [_]vk.SwapchainKHR{self.handle};
    const indices = [_]u32{image_index};
    const info = vk.PresentInfoKHR{
        .wait_semaphore_count = 1,
        .p_wait_semaphores = &wait,
        .swapchain_count = 1,
        .p_swapchains = &chains,
        .p_image_indices = &indices,
    };
    const r = dev.dfns.queuePresentKHR(dev.queue, &info);
    switch (r) {
        .success => return true,
        .suboptimal_khr, .error_out_of_date_khr => {
            self.dirty = true;
            return r == .suboptimal_khr;
        },
        else => {
            try vk.check("vkQueuePresentKHR", r);
            return false;
        },
    }
}

/// Blit `src` onto the acquired image and leave it in `present_src_khr`.
///
/// `src` is left in `transfer_src_optimal`.
pub fn recordBlit(
    self: *Swapchain,
    dev: *Device,
    cmd: *vk.CommandBuffer,
    src: *Device.Img,
    image_index: u32,
) void {
    dev.transition(
        cmd,
        src,
        .transfer_src_optimal,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.transfer,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.transfer_read,
    );
    const target = self.images[image_index];
    dev.transitionRaw(
        cmd,
        target,
        .undefined,
        .transfer_dst_optimal,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.transfer,
        0,
        vk.AccessFlags.transfer_write,
    );

    const layers = vk.ImageSubresourceLayers{ .aspect_mask = vk.ImageAspectFlags.color };
    const corner = vk.Offset3D{
        .x = @intCast(src.width),
        .y = @intCast(src.height),
        .z = 1,
    };
    const blit = [_]vk.ImageBlit{.{
        .src_subresource = layers,
        .src_offsets = .{ .{ .x = 0, .y = 0, .z = 0 }, corner },
        .dst_subresource = layers,
        .dst_offsets = .{ .{ .x = 0, .y = 0, .z = 0 }, .{
            .x = @intCast(self.extent.width),
            .y = @intCast(self.extent.height),
            .z = 1,
        } },
    }};
    dev.dfns.cmdBlitImage(
        cmd,
        src.handle,
        .transfer_src_optimal,
        target,
        .transfer_dst_optimal,
        1,
        &blit,
        .nearest,
    );

    dev.transitionRaw(
        cmd,
        target,
        .transfer_dst_optimal,
        .present_src_khr,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.bottom_of_pipe,
        vk.AccessFlags.transfer_write,
        0,
    );
}

// -- surface queries ---------------------------------------------------------

/// Prefer a plain UNORM format: the renderer does not shade for a transfer
/// function, so an sRGB surface renders visibly darker.
fn chooseFormat(dev: *Device) Error!vk.SurfaceFormatKHR {
    var n: u32 = 0;
    const q = dev.ifns.getPhysicalDeviceSurfaceFormatsKHR.?;
    try vk.check("vkGetPhysicalDeviceSurfaceFormatsKHR", q(dev.phys, dev.surface, &n, null));
    if (n == 0) return error.NoPresentableFormat;

    const formats = try dev.gpa.alloc(vk.SurfaceFormatKHR, n);
    defer dev.gpa.free(formats);
    try vk.check("vkGetPhysicalDeviceSurfaceFormatsKHR", q(dev.phys, dev.surface, &n, formats.ptr));

    for (formats[0..n]) |f| {
        if (f.format == .b8g8r8a8_unorm or f.format == .r8g8b8a8_unorm) {
            if (supportsBlitDst(dev, f.format)) return f;
        }
    }
    for (formats[0..n]) |f| {
        if (supportsBlitDst(dev, f.format)) return f;
    }
    return error.NoPresentableFormat;
}

/// Pick a present mode for the chain: `fifo_khr` when vsync is on, which every
/// implementation is required to support, otherwise `mailbox_khr`, then
/// `immediate_khr`, then `fifo_khr` again.
///
/// Errors: any failure querying the surface's present modes, plus
/// `error.OutOfMemory`.
fn choosePresentMode(self: *Swapchain, dev: *Device) Error!vk.PresentModeKHR {
    if (self.vsync) return .fifo_khr;

    var n: u32 = 0;
    const q = dev.ifns.getPhysicalDeviceSurfacePresentModesKHR.?;
    try vk.check("vkGetPhysicalDeviceSurfacePresentModesKHR", q(dev.phys, dev.surface, &n, null));
    const modes = try dev.gpa.alloc(vk.PresentModeKHR, n);
    defer dev.gpa.free(modes);
    try vk.check("vkGetPhysicalDeviceSurfacePresentModesKHR", q(dev.phys, dev.surface, &n, modes.ptr));

    for (modes[0..n]) |m| if (m == .mailbox_khr) return .mailbox_khr;
    for (modes[0..n]) |m| if (m == .immediate_khr) return .immediate_khr;
    return .fifo_khr;
}

/// Whether the window has no client area, which a zero-sized surface extent
/// reports and which nothing can be built against until it comes back.
fn minimised(caps: vk.SurfaceCapabilitiesKHR) bool {
    return caps.current_extent.width == 0 or caps.current_extent.height == 0;
}

fn supportsBlitDst(dev: *Device, format: vk.Format) bool {
    var props: vk.FormatProperties = undefined;
    dev.ifns.getPhysicalDeviceFormatProperties(dev.phys, format, &props);
    return props.optimal_tiling_features & vk.FormatFeatureFlags.blit_dst != 0;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "every surface-dependent path compiles without a driver to call it" {
    _ = &init;
    _ = &deinit;
    _ = &create;
    _ = &acquire;
    _ = &present;
    _ = &recordBlit;
    _ = &chooseFormat;
    _ = &choosePresentMode;
    _ = &supportsBlitDst;
}

test "a surface with a zero extent in either axis reads as minimised" {
    var caps: vk.SurfaceCapabilitiesKHR = std.mem.zeroes(vk.SurfaceCapabilitiesKHR);
    for ([_]vk.Extent2D{
        .{ .width = 0, .height = 0 },
        .{ .width = 1280, .height = 0 },
        .{ .width = 0, .height = 720 },
    }) |extent| {
        caps.current_extent = extent;
        try testing.expect(minimised(caps));
    }
    caps.current_extent = .{ .width = 1280, .height = 720 };
    try testing.expect(!minimised(caps));
}
