//! The Vulkan context: loader, instance, surface, physical and logical device,
//! and the memory allocation every other renderer file builds on.
//!
//! # What it owns
//!
//! Everything whose lifetime is the whole renderer rather than one frame or one
//! resolution, the surface included: it must exist before the device, because
//! picking a physical device depends on which surface it has to present to.
//!
//! # Windowed and headless
//!
//! `open` with a null surface builds a device that requests no swapchain
//! extension and no present-capable queue. `surface` is then `null_handle`, and
//! `Swapchain` does nothing at all. This is the path `make bench` takes, and the
//! only one that works without a display.
//!
//! # Allocation
//!
//! `Buffer` and `Img` wrap one Vulkan allocation each; growing one destroys and
//! recreates it. `ensureBuffer` and `ensureImage` are therefore only safe while
//! nothing is reading the old one, which with one frame in flight means anywhere
//! after the frame's fence has been waited on.
//!
//! # Over 400 lines
//!
//! One responsibility, but Vulkan bring-up is verbose: instance, physical
//! device selection, logical device, memory types, buffers, images and
//! barriers are each a handful of structs to fill in, and every one of them
//! needs `self.dfns` and `self.device`.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const vk = @import("vk.zig");

const Device = @This();

pub const Error = vk.Error;

/// Native window handles to present into.
pub const Surface = struct {
    hinstance: *anyopaque,
    hwnd: *anyopaque,
};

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

/// A 2D image with its view and current layout.
pub const Img = struct {
    handle: vk.Image = vk.null_handle,
    memory: vk.DeviceMemory = vk.null_handle,
    view: vk.ImageView = vk.null_handle,
    width: u32 = 0,
    height: u32 = 0,
    layout: vk.ImageLayout = .undefined,
};

gpa: std.mem.Allocator,

lib: vk.Lib,
instance: *vk.Instance,
ifns: vk.InstanceFns,
/// `null_handle` in a headless renderer.
surface: vk.SurfaceKHR = vk.null_handle,

phys: *vk.PhysicalDevice,
mem_props: vk.PhysicalDeviceMemoryProperties,
device: *vk.Device,
dfns: vk.DeviceFns,
queue: *vk.Queue,
queue_family: u32,
/// Nanoseconds per timestamp tick. Zero when the queue cannot time anything.
timestamp_period: f32,
device_name_buf: [vk.max_physical_device_name_size]u8,

/// Open the loader, the instance, the surface and a device that can drive it.
///
///   surface: window to present into, or null for a headless device
///
/// Errors: `error.VulkanLoaderMissing` when the machine has no Vulkan at all,
/// `error.NoSuitableDevice` when no device exposes a compute queue that can also
/// present to the surface, `error.VulkanCall` for a failing driver call, and
/// `error.OutOfMemory`.
pub fn open(gpa: std.mem.Allocator, surface: ?Surface) Error!Device {
    var lib = try vk.Lib.open();
    errdefer lib.close();

    const want_surface = surface != null;
    const instance = try createInstance(lib, want_surface);
    const ifns = try vk.InstanceFns.load(lib, instance, want_surface);
    errdefer ifns.destroyInstance(instance, null);

    var self: Device = .{
        .gpa = gpa,
        .lib = lib,
        .instance = instance,
        .ifns = ifns,
        .phys = undefined,
        .mem_props = undefined,
        .device = undefined,
        .dfns = undefined,
        .queue = undefined,
        .queue_family = 0,
        .timestamp_period = 0,
        .device_name_buf = @splat(0),
    };

    if (surface) |s| {
        const info = vk.Win32SurfaceCreateInfoKHR{ .hinstance = s.hinstance, .hwnd = s.hwnd };
        const create = ifns.createWin32SurfaceKHR orelse return error.VulkanEntryPointMissing;
        try vk.check("vkCreateWin32SurfaceKHR", create(instance, &info, null, &self.surface));
    }
    errdefer if (self.surface != vk.null_handle) {
        ifns.destroySurfaceKHR.?(instance, self.surface, null);
    };

    try self.pickPhysical();
    try self.createLogical();
    return self;
}

/// Destroy the device, the surface and the instance, and close the loader.
///
/// The caller must have destroyed everything allocated from this device first.
pub fn close(self: *Device) void {
    self.dfns.destroyDevice(self.device, null);
    if (self.surface != vk.null_handle) {
        self.ifns.destroySurfaceKHR.?(self.instance, self.surface, null);
    }
    self.ifns.destroyInstance(self.instance, null);
    self.lib.close();
    self.* = undefined;
}

/// Name of the physical device in use, for a startup log line.
pub fn name(self: *const Device) []const u8 {
    return std.mem.sliceTo(&self.device_name_buf, 0);
}

/// Whether this device presents to a window, as opposed to rendering offscreen.
pub fn presents(self: *const Device) bool {
    return self.surface != vk.null_handle;
}

/// Block until every submitted command has completed.
pub fn waitIdle(self: *const Device) void {
    _ = self.dfns.deviceWaitIdle(self.device);
}

// -- setup -------------------------------------------------------------------

fn createInstance(lib: vk.Lib, want_surface: bool) Error!*vk.Instance {
    const app = vk.ApplicationInfo{
        .p_application_name = "voxel-destruction",
        .p_engine_name = "voxel-destruction",
        .api_version = vk.apiVersion(1, 1, 0),
    };
    const exts = [_][*:0]const u8{ "VK_KHR_surface", "VK_KHR_win32_surface" };
    const info = vk.InstanceCreateInfo{
        .p_application_info = &app,
        .enabled_extension_count = if (want_surface) exts.len else 0,
        .pp_enabled_extension_names = if (want_surface) &exts else null,
    };
    var instance: ?*vk.Instance = null;
    try vk.check("vkCreateInstance", lib.createInstance(&info, null, &instance));
    return instance.?;
}

/// Choose a physical device with a queue family that can compute and, when
/// presenting, present to the surface. Discrete GPUs win ties.
fn pickPhysical(self: *Device) Error!void {
    var count: u32 = 0;
    try vk.check("vkEnumeratePhysicalDevices", self.ifns.enumeratePhysicalDevices(self.instance, &count, null));
    if (count == 0) return error.NoSuitableDevice;

    const devices = try self.gpa.alloc(*vk.PhysicalDevice, count);
    defer self.gpa.free(devices);
    try vk.check("vkEnumeratePhysicalDevices", self.ifns.enumeratePhysicalDevices(self.instance, &count, devices.ptr));

    var best: ?struct { dev: *vk.PhysicalDevice, family: u32, score: u32 } = null;
    for (devices[0..count]) |dev| {
        const family = (try self.findQueueFamily(dev)) orelse continue;
        var props: vk.PhysicalDeviceProperties = undefined;
        self.ifns.getPhysicalDeviceProperties(dev, &props);
        const score: u32 = if (props.device_type == .discrete_gpu) 2 else 1;
        if (best == null or score > best.?.score) {
            best = .{ .dev = dev, .family = family, .score = score };
        }
    }
    const chosen = best orelse return error.NoSuitableDevice;

    self.phys = chosen.dev;
    self.queue_family = chosen.family;
    var props: vk.PhysicalDeviceProperties = undefined;
    self.ifns.getPhysicalDeviceProperties(self.phys, &props);
    self.device_name_buf = props.device_name;
    self.timestamp_period = props.limits.timestamp_period;
    self.ifns.getPhysicalDeviceMemoryProperties(self.phys, &self.mem_props);
}

fn findQueueFamily(self: *Device, dev: *vk.PhysicalDevice) Error!?u32 {
    var n: u32 = 0;
    self.ifns.getPhysicalDeviceQueueFamilyProperties(dev, &n, null);
    if (n == 0) return null;
    const families = try self.gpa.alloc(vk.QueueFamilyProperties, n);
    defer self.gpa.free(families);
    self.ifns.getPhysicalDeviceQueueFamilyProperties(dev, &n, families.ptr);

    for (families[0..n], 0..) |f, i| {
        const index: u32 = @intCast(i);
        if (f.queue_flags & vk.QueueFlags.compute == 0) continue;
        if (self.surface != vk.null_handle) {
            var supported: vk.Bool32 = 0;
            const q = self.ifns.getPhysicalDeviceSurfaceSupportKHR orelse return null;
            try vk.check("vkGetPhysicalDeviceSurfaceSupportKHR", q(dev, index, self.surface, &supported));
            if (supported == 0) continue;
        }
        return index;
    }
    return null;
}

fn createLogical(self: *Device) Error!void {
    const priority = [_]f32{1.0};
    const queues = [_]vk.DeviceQueueCreateInfo{.{
        .queue_family_index = self.queue_family,
        .queue_count = 1,
        .p_queue_priorities = &priority,
    }};
    const exts = [_][*:0]const u8{"VK_KHR_swapchain"};
    const want_swapchain = self.surface != vk.null_handle;
    const info = vk.DeviceCreateInfo{
        .queue_create_info_count = queues.len,
        .p_queue_create_infos = &queues,
        .enabled_extension_count = if (want_swapchain) exts.len else 0,
        .pp_enabled_extension_names = if (want_swapchain) &exts else null,
    };
    var device: ?*vk.Device = null;
    try vk.check("vkCreateDevice", self.ifns.createDevice(self.phys, &info, null, &device));
    self.device = device.?;
    self.dfns = try vk.DeviceFns.load(self.ifns, self.device, want_swapchain);

    var queue: ?*vk.Queue = null;
    self.dfns.getDeviceQueue(self.device, self.queue_family, 0, &queue);
    self.queue = queue.?;
}

// -- memory ------------------------------------------------------------------

fn memoryTypeIndex(self: *Device, type_bits: u32, want: vk.Flags) Error!u32 {
    for (0..self.mem_props.memory_type_count) |i| {
        if (type_bits & (@as(u32, 1) << @intCast(i)) == 0) continue;
        if (self.mem_props.memory_types[i].property_flags & want == want) return @intCast(i);
    }
    return error.NoSuitableDevice;
}

/// Grow `buf` to hold at least `size` bytes, recreating it if it is too small.
///
/// Growth is by half again, so a scene that grows steadily does not reallocate
/// every frame. The caller must guarantee the buffer is not in use: with one
/// frame in flight, that is true anywhere after the frame's fence has been
/// waited on.
pub fn ensureBuffer(
    self: *Device,
    buf: *Buffer,
    size: vk.DeviceSize,
    usage: vk.Flags,
    props: vk.Flags,
    map: bool,
) Error!void {
    if (buf.size >= size and buf.handle != vk.null_handle) return;
    self.destroyBuffer(buf);

    const want = @max(size + size / 2, 4096);
    const d = self.dfns;
    try vk.check("vkCreateBuffer", d.createBuffer(self.device, &.{
        .size = want,
        .usage = usage,
    }, null, &buf.handle));

    var req: vk.MemoryRequirements = undefined;
    d.getBufferMemoryRequirements(self.device, buf.handle, &req);
    try vk.check("vkAllocateMemory", d.allocateMemory(self.device, &.{
        .allocation_size = req.size,
        .memory_type_index = try self.memoryTypeIndex(req.memory_type_bits, props),
    }, null, &buf.memory));
    try vk.check("vkBindBufferMemory", d.bindBufferMemory(self.device, buf.handle, buf.memory, 0));
    buf.size = want;

    if (map) {
        var ptr: ?*anyopaque = null;
        try vk.check("vkMapMemory", d.mapMemory(self.device, buf.memory, 0, want, 0, &ptr));
        buf.mapped = @ptrCast(ptr);
    }
}

pub fn destroyBuffer(self: *Device, buf: *Buffer) void {
    if (buf.mapped != null) self.dfns.unmapMemory(self.device, buf.memory);
    if (buf.handle != vk.null_handle) self.dfns.destroyBuffer(self.device, buf.handle, null);
    if (buf.memory != vk.null_handle) self.dfns.freeMemory(self.device, buf.memory, null);
    buf.* = .{};
}

/// (Re)create `img` at the given size if it is not already that size.
pub fn ensureImage(self: *Device, img: *Img, width: u32, height: u32, usage: vk.Flags) Error!void {
    const w = @max(width, 1);
    const h = @max(height, 1);
    if (img.width == w and img.height == h and img.handle != vk.null_handle) return;
    self.destroyImage(img);

    const d = self.dfns;
    try vk.check("vkCreateImage", d.createImage(self.device, &.{
        .format = .r8g8b8a8_unorm,
        .extent = .{ .width = w, .height = h, .depth = 1 },
        .usage = usage,
    }, null, &img.handle));

    var req: vk.MemoryRequirements = undefined;
    d.getImageMemoryRequirements(self.device, img.handle, &req);
    try vk.check("vkAllocateMemory", d.allocateMemory(self.device, &.{
        .allocation_size = req.size,
        .memory_type_index = try self.memoryTypeIndex(req.memory_type_bits, vk.MemoryPropertyFlags.device_local),
    }, null, &img.memory));
    try vk.check("vkBindImageMemory", d.bindImageMemory(self.device, img.handle, img.memory, 0));

    try vk.check("vkCreateImageView", d.createImageView(self.device, &.{
        .image = img.handle,
        .format = .r8g8b8a8_unorm,
        .subresource_range = .{ .aspect_mask = vk.ImageAspectFlags.color },
    }, null, &img.view));

    img.width = w;
    img.height = h;
    img.layout = .undefined;
}

pub fn destroyImage(self: *Device, img: *Img) void {
    if (img.view != vk.null_handle) self.dfns.destroyImageView(self.device, img.view, null);
    if (img.handle != vk.null_handle) self.dfns.destroyImage(self.device, img.handle, null);
    if (img.memory != vk.null_handle) self.dfns.freeMemory(self.device, img.memory, null);
    img.* = .{};
}

// -- barriers ----------------------------------------------------------------

/// Record a layout transition for `img` into `cmd`, updating the layout this
/// renderer believes the image is in.
pub fn transition(
    self: *const Device,
    cmd: *vk.CommandBuffer,
    img: *Img,
    new_layout: vk.ImageLayout,
    src_stage: vk.Flags,
    dst_stage: vk.Flags,
    src_access: vk.Flags,
    dst_access: vk.Flags,
) void {
    const barrier = [_]vk.ImageMemoryBarrier{.{
        .src_access_mask = src_access,
        .dst_access_mask = dst_access,
        .old_layout = img.layout,
        .new_layout = new_layout,
        .image = img.handle,
        .subresource_range = .{ .aspect_mask = vk.ImageAspectFlags.color },
    }};
    self.dfns.cmdPipelineBarrier(cmd, src_stage, dst_stage, 0, 0, null, 0, null, 1, &barrier);
    img.layout = new_layout;
}

/// Transition a swapchain image, whose layout this renderer does not track:
/// it is `undefined` at every acquire, because nothing preserves its contents.
pub fn transitionRaw(
    self: *const Device,
    cmd: *vk.CommandBuffer,
    image: vk.Image,
    old_layout: vk.ImageLayout,
    new_layout: vk.ImageLayout,
    src_stage: vk.Flags,
    dst_stage: vk.Flags,
    src_access: vk.Flags,
    dst_access: vk.Flags,
) void {
    const barrier = [_]vk.ImageMemoryBarrier{.{
        .src_access_mask = src_access,
        .dst_access_mask = dst_access,
        .old_layout = old_layout,
        .new_layout = new_layout,
        .image = image,
        .subresource_range = .{ .aspect_mask = vk.ImageAspectFlags.color },
    }};
    self.dfns.cmdPipelineBarrier(cmd, src_stage, dst_stage, 0, 0, null, 0, null, 1, &barrier);
}

// -- tests -------------------------------------------------------------------

test "every device-only path compiles without a driver to call it" {
    _ = &open;
    _ = &close;
    _ = &ensureBuffer;
    _ = &destroyBuffer;
    _ = &ensureImage;
    _ = &destroyImage;
    _ = &memoryTypeIndex;
    _ = &transition;
    _ = &transitionRaw;
}
