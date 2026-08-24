//! The Vulkan renderer: device, swapchain, and the two compute passes that
//! turn a `Scene` into pixels.
//!
//! # The two passes
//!
//! `raymarch.comp` marches one ray per pixel of the render target and writes
//! `scene_image`. `composite.comp` upscales that to client resolution, blends
//! the debug UI layer over it and writes `present_image`, which is blitted to
//! the acquired swapchain image. Nothing is rasterised: there is no render
//! pass, no framebuffer and no vertex data anywhere in this file.
//!
//! The composite is blitted onto the swapchain image rather than written into
//! it directly, so the shader always writes `R8G8B8A8_UNORM` whatever format the
//! surface offers. See `docs/decisions.md`.
//!
//! # Windowed and headless
//!
//! `open` with no surface builds a device with no swapchain and no present
//! queue requirement. `draw` then renders offscreen only, and `readScene`
//! copies the result back. This is the path `make bench` takes, and the only
//! one that works without a display.
//!
//! # One frame in flight
//!
//! `draw` waits on the previous frame's fence before recording the next, so
//! code here may assume no frame is in flight: descriptor sets are rewritten
//! every frame without double buffering, a buffer may be reallocated the moment
//! the scene outgrows it, and the pick and counter readbacks are valid without
//! a per-frame ring. See `docs/decisions.md`.
//!
//! # Readbacks
//!
//! Two things travel back from the GPU each frame, both one frame late:
//!
//!   pick      what the centre-of-frame ray hit, which is how shooting works
//!             now that there is no CPU tracer to ask
//!   counters  ray, DDA-step and chunk-lookup totals, present only in a build
//!             with `-Dprofile=true`
//!
//! Timestamps around the passes give GPU time, reported as the `gpu_render_ns`
//! counter; see `docs/profiling.md`.
//!
//! # Errors
//!
//! `error.VulkanCall` carries no detail by itself. `vk.lastFailure` names the
//! call and result behind the most recent one, and `describeError` formats
//! that for a user.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const builtin = @import("builtin");
const config = @import("../config.zig");
const profile = @import("../core/profile.zig");
const vk = @import("vk.zig");
const view = @import("view.zig");
const Layer = @import("Layer.zig");
const Scene = @import("Scene.zig");

const Gpu = @This();

const raymarch_spv align(4) = @embedFile("raymarch_spv").*;
const composite_spv align(4) = @embedFile("composite_spv").*;

/// Workgroup edge, matching `local_size_x`/`local_size_y` in both shaders.
const group = 8;

/// Counter slots in the shader's `counters` buffer. Order is part of the
/// contract with `raymarch.comp`.
const Counters = enum(u32) {
    rays_primary,
    rays_shadow,
    dda_steps,
    chunk_lookups,
    aabb_tests,

    const count = @typeInfo(Counters).@"enum".fields.len;
};

/// `u32`s the shader writes for the centre-of-frame hit: found, distance, body
/// index, material.
const pick_words = 4;

/// Native window handles to present into.
pub const Surface = struct {
    hinstance: *anyopaque,
    hwnd: *anyopaque,
};

pub const Options = struct {
    /// Window to present into. Null builds a headless device.
    surface: ?Surface = null,
    /// Compile the per-ray counters into the raymarching shader.
    ///
    /// Passed as the `COUNTERS` specialization constant, so the atomics vanish
    /// from the shipped shader entirely rather than sitting behind a uniform
    /// branch in the innermost loop. Follows `-Dprofile`.
    counters: bool = profile.fine,
    /// Wait for vertical blank. False uses the lowest-latency mode the surface
    /// offers, which is what a frame-time measurement wants.
    vsync: bool = true,
};

pub const Error = error{
    VulkanLoaderMissing,
    VulkanEntryPointMissing,
    VulkanCall,
    NoSuitableDevice,
    NoPresentableFormat,
    SwapchainUnsupportedUsage,
    OutOfMemory,
};

/// A device buffer, optionally persistently mapped.
const Buffer = struct {
    handle: vk.Buffer = vk.null_handle,
    memory: vk.DeviceMemory = vk.null_handle,
    size: vk.DeviceSize = 0,
    mapped: ?[*]u8 = null,

    fn bytes(self: Buffer) []u8 {
        const p = self.mapped orelse return &.{};
        return p[0..@intCast(self.size)];
    }
};

/// A 2D image with its view and current layout.
const Img = struct {
    handle: vk.Image = vk.null_handle,
    memory: vk.DeviceMemory = vk.null_handle,
    view: vk.ImageView = vk.null_handle,
    width: u32 = 0,
    height: u32 = 0,
    layout: vk.ImageLayout = .undefined,
};

const RaymarchPush = extern struct {
    cam_pos: [4]f32,
    cam_fwd: [4]f32,
    cam_right: [4]f32,
    cam_up: [4]f32,
    dims: [4]u32,
    misc: [4]f32,
};

const CompositePush = extern struct {
    dst: [4]u32,
    flags: [4]u32,
};

gpa: std.mem.Allocator,

lib: vk.Lib,
instance: *vk.Instance,
ifns: vk.InstanceFns,
phys: *vk.PhysicalDevice,
mem_props: vk.PhysicalDeviceMemoryProperties,
device: *vk.Device,
dfns: vk.DeviceFns,
queue: *vk.Queue,
queue_family: u32,
/// Nanoseconds per timestamp tick. Zero when the queue cannot time anything.
timestamp_period: f32,
device_name_buf: [vk.max_physical_device_name_size]u8,
counters_enabled: bool,
vsync: bool,

// Presentation. All `null_handle` in a headless renderer.
surface: vk.SurfaceKHR = vk.null_handle,
swapchain: vk.SwapchainKHR = vk.null_handle,
swap_images: []vk.Image = &.{},
swap_format: vk.Format = .undefined,
swap_extent: vk.Extent2D = .{ .width = 0, .height = 0 },
/// Set when the swapchain must be rebuilt before the next acquire.
swap_dirty: bool = false,

cmd_pool: vk.CommandPool = vk.null_handle,
cmd: *vk.CommandBuffer = undefined,
/// Signalled when the submitted frame completes.
///
/// Created already signalled, so the first frame's wait needs no special case.
fence: vk.Fence = vk.null_handle,
image_available: vk.Semaphore = vk.null_handle,
render_finished: vk.Semaphore = vk.null_handle,
queries: vk.QueryPool = vk.null_handle,
/// False until a frame has been submitted, so the first frame does not read
/// query results that were never written.
timed_once: bool = false,

desc_pool: vk.DescriptorPool = vk.null_handle,
raymarch_layout: vk.DescriptorSetLayout = vk.null_handle,
composite_layout: vk.DescriptorSetLayout = vk.null_handle,
raymarch_set: vk.DescriptorSet = vk.null_handle,
composite_set: vk.DescriptorSet = vk.null_handle,
raymarch_pipeline_layout: vk.PipelineLayout = vk.null_handle,
composite_pipeline_layout: vk.PipelineLayout = vk.null_handle,
raymarch_pipeline: vk.Pipeline = vk.null_handle,
composite_pipeline: vk.Pipeline = vk.null_handle,

scene_image: Img = .{},
present_image: Img = .{},
overlay_image: Img = .{},

// Device-local scene data, plus one staging buffer they are all copied from.
buf_bodies: Buffer = .{},
buf_chunk_index: Buffer = .{},
buf_mips: Buffer = .{},
buf_rows: Buffer = .{},
buf_mats: Buffer = .{},
buf_materials: Buffer = .{},
buf_counters: Buffer = .{},
buf_pick: Buffer = .{},
staging: Buffer = .{},
overlay_staging: Buffer = .{},
readback: Buffer = .{},

/// Copies queued into the current frame's staging buffer, drained when the
/// command buffer is recorded.
pending: std.ArrayList(Copy) = .empty,
staging_used: vk.DeviceSize = 0,

/// Bodies in the last uploaded scene, which is what the shader loops over.
body_count: u32 = 0,
/// Topology signature of the last uploaded voxel arrays, so the megabytes are
/// re-sent only when a carve or a collapse actually changed them.
uploaded_signature: u64 = 0,
/// False until the voxel buffers hold anything at all.
uploaded_any: bool = false,
/// False until the material appearance table has been sent. It is comptime
/// data, so once is all it ever needs.
uploaded_materials: bool = false,

/// Most recent centre-ray hit, or null when the ray missed.
pick: ?view.Pick = null,
/// GPU nanoseconds spent in the passes of the most recently completed frame.
gpu_ns: u64 = 0,

const Copy = struct {
    dst: vk.Buffer,
    src_offset: vk.DeviceSize,
    size: vk.DeviceSize,
};

// -- lifecycle ---------------------------------------------------------------

/// Bring up Vulkan and everything that does not depend on a resolution.
///
/// Errors: `error.VulkanLoaderMissing` when the machine has no Vulkan at all,
/// `error.NoSuitableDevice` when no device exposes a compute queue that can also
/// present to the surface, `error.VulkanCall` for a failing driver call, and
/// `error.OutOfMemory`.
pub fn open(gpa: std.mem.Allocator, opts: Options) Error!Gpu {
    var lib = try vk.Lib.open();
    errdefer lib.close();

    const want_surface = opts.surface != null;
    const instance = try createInstance(lib, want_surface);
    const ifns = try vk.InstanceFns.load(lib, instance, want_surface);
    errdefer ifns.destroyInstance(instance, null);

    var self: Gpu = .{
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
        .counters_enabled = opts.counters,
        .vsync = opts.vsync,
    };

    if (opts.surface) |s| {
        const info = vk.Win32SurfaceCreateInfoKHR{ .hinstance = s.hinstance, .hwnd = s.hwnd };
        const create = ifns.createWin32SurfaceKHR orelse return error.VulkanEntryPointMissing;
        try vk.check("vkCreateWin32SurfaceKHR", create(instance, &info, null, &self.surface));
    }
    errdefer if (self.surface != vk.null_handle) {
        ifns.destroySurfaceKHR.?(instance, self.surface, null);
    };

    try self.pickDevice();
    try self.createDevice();
    errdefer self.dfns.destroyDevice(self.device, null);

    try self.createCommandResources();
    try self.createPipelines();
    try self.createReadbackBuffers();

    if (self.surface != vk.null_handle) try self.createSwapchain();
    return self;
}

/// The counter, pick and host-readback buffers.
///
/// Their size is fixed by the shader's interface rather than by the scene, so
/// unlike every other buffer here they are created once and never grow.
fn createReadbackBuffers(self: *Gpu) Error!void {
    const device_storage = vk.BufferUsageFlags.storage_buffer |
        vk.BufferUsageFlags.transfer_src | vk.BufferUsageFlags.transfer_dst;
    const host_visible = vk.MemoryPropertyFlags.host_visible |
        vk.MemoryPropertyFlags.host_coherent;

    try self.ensureBuffer(
        &self.buf_counters,
        Counters.count * @sizeOf(u32),
        device_storage,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    try self.ensureBuffer(
        &self.buf_pick,
        pick_words * @sizeOf(u32),
        device_storage,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    try self.ensureBuffer(
        &self.readback,
        (Counters.count + pick_words) * @sizeOf(u32),
        vk.BufferUsageFlags.transfer_dst,
        host_visible,
        true,
    );
}

pub fn close(self: *Gpu) void {
    _ = self.dfns.deviceWaitIdle(self.device);

    self.pending.deinit(self.gpa);
    for ([_]*Buffer{
        &self.buf_bodies,      &self.buf_chunk_index, &self.buf_mips,
        &self.buf_rows,        &self.buf_mats,        &self.buf_materials,
        &self.buf_counters,    &self.buf_pick,        &self.staging,
        &self.overlay_staging, &self.readback,
    }) |b| self.destroyBuffer(b);
    for ([_]*Img{ &self.scene_image, &self.present_image, &self.overlay_image }) |i| {
        self.destroyImage(i);
    }

    const d = self.dfns;
    if (self.raymarch_pipeline != vk.null_handle) d.destroyPipeline(self.device, self.raymarch_pipeline, null);
    if (self.composite_pipeline != vk.null_handle) d.destroyPipeline(self.device, self.composite_pipeline, null);
    if (self.raymarch_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(self.device, self.raymarch_pipeline_layout, null);
    if (self.composite_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(self.device, self.composite_pipeline_layout, null);
    if (self.raymarch_layout != vk.null_handle) d.destroyDescriptorSetLayout(self.device, self.raymarch_layout, null);
    if (self.composite_layout != vk.null_handle) d.destroyDescriptorSetLayout(self.device, self.composite_layout, null);
    if (self.desc_pool != vk.null_handle) d.destroyDescriptorPool(self.device, self.desc_pool, null);
    if (self.queries != vk.null_handle) d.destroyQueryPool(self.device, self.queries, null);
    if (self.fence != vk.null_handle) d.destroyFence(self.device, self.fence, null);
    if (self.image_available != vk.null_handle) d.destroySemaphore(self.device, self.image_available, null);
    if (self.render_finished != vk.null_handle) d.destroySemaphore(self.device, self.render_finished, null);
    if (self.cmd_pool != vk.null_handle) d.destroyCommandPool(self.device, self.cmd_pool, null);
    if (self.swapchain != vk.null_handle) d.destroySwapchainKHR(self.device, self.swapchain, null);
    self.gpa.free(self.swap_images);
    d.destroyDevice(self.device, null);

    if (self.surface != vk.null_handle) self.ifns.destroySurfaceKHR.?(self.instance, self.surface, null);
    self.ifns.destroyInstance(self.instance, null);
    self.lib.close();
    self.* = undefined;
}

/// Name of the physical device in use, for a startup log line.
pub fn deviceName(self: *const Gpu) []const u8 {
    return std.mem.sliceTo(&self.device_name_buf, 0);
}

/// Human-readable form of an error from this module.
///
/// `error.VulkanCall` alone says nothing; this adds the call and result that
/// `vk.check` recorded.
pub fn describeError(err: anyerror, buf: []u8) []const u8 {
    if (err != error.VulkanCall) return @errorName(err);
    const f = vk.lastFailure();
    return std.fmt.bufPrint(buf, "{s} failed with VkResult {d}", .{
        f.call, @intFromEnum(f.result),
    }) catch @errorName(err);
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
fn pickDevice(self: *Gpu) Error!void {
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

fn findQueueFamily(self: *Gpu, dev: *vk.PhysicalDevice) Error!?u32 {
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

fn createDevice(self: *Gpu) Error!void {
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

fn createCommandResources(self: *Gpu) Error!void {
    const d = self.dfns;
    const pool_info = vk.CommandPoolCreateInfo{
        .flags = vk.CommandPoolCreateFlags.reset_command_buffer,
        .queue_family_index = self.queue_family,
    };
    try vk.check("vkCreateCommandPool", d.createCommandPool(self.device, &pool_info, null, &self.cmd_pool));

    const alloc_info = vk.CommandBufferAllocateInfo{
        .command_pool = self.cmd_pool,
        .command_buffer_count = 1,
    };
    var cmds: [1]*vk.CommandBuffer = undefined;
    try vk.check("vkAllocateCommandBuffers", d.allocateCommandBuffers(self.device, &alloc_info, &cmds));
    self.cmd = cmds[0];

    const fence_info = vk.FenceCreateInfo{ .flags = vk.FenceCreateFlags.signaled };
    try vk.check("vkCreateFence", d.createFence(self.device, &fence_info, null, &self.fence));

    const sem_info = vk.SemaphoreCreateInfo{};
    try vk.check("vkCreateSemaphore", d.createSemaphore(self.device, &sem_info, null, &self.image_available));
    try vk.check("vkCreateSemaphore", d.createSemaphore(self.device, &sem_info, null, &self.render_finished));

    if (self.timestamp_period > 0) {
        const q_info = vk.QueryPoolCreateInfo{ .query_type = .timestamp, .query_count = 2 };
        try vk.check("vkCreateQueryPool", d.createQueryPool(self.device, &q_info, null, &self.queries));
    }
}

fn createPipelines(self: *Gpu) Error!void {
    const d = self.dfns;
    const compute = vk.ShaderStageFlags.compute;

    const raymarch_bindings = [_]vk.DescriptorSetLayoutBinding{
        .{ .binding = 0, .descriptor_type = .storage_image, .stage_flags = compute },
        .{ .binding = 1, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 2, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 3, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 4, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 5, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 6, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 7, .descriptor_type = .storage_buffer, .stage_flags = compute },
        .{ .binding = 8, .descriptor_type = .storage_buffer, .stage_flags = compute },
    };
    const composite_bindings = [_]vk.DescriptorSetLayoutBinding{
        .{ .binding = 0, .descriptor_type = .storage_image, .stage_flags = compute },
        .{ .binding = 1, .descriptor_type = .storage_image, .stage_flags = compute },
        .{ .binding = 2, .descriptor_type = .storage_image, .stage_flags = compute },
    };

    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(self.device, &.{
        .binding_count = raymarch_bindings.len,
        .p_bindings = &raymarch_bindings,
    }, null, &self.raymarch_layout));
    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(self.device, &.{
        .binding_count = composite_bindings.len,
        .p_bindings = &composite_bindings,
    }, null, &self.composite_layout));

    const sizes = [_]vk.DescriptorPoolSize{
        .{ .type = .storage_image, .descriptor_count = 4 },
        .{ .type = .storage_buffer, .descriptor_count = 8 },
    };
    try vk.check("vkCreateDescriptorPool", d.createDescriptorPool(self.device, &.{
        .max_sets = 2,
        .pool_size_count = sizes.len,
        .p_pool_sizes = &sizes,
    }, null, &self.desc_pool));

    const layouts = [_]vk.DescriptorSetLayout{ self.raymarch_layout, self.composite_layout };
    var sets: [2]vk.DescriptorSet = undefined;
    try vk.check("vkAllocateDescriptorSets", d.allocateDescriptorSets(self.device, &.{
        .descriptor_pool = self.desc_pool,
        .descriptor_set_count = layouts.len,
        .p_set_layouts = &layouts,
    }, &sets));
    self.raymarch_set = sets[0];
    self.composite_set = sets[1];

    self.raymarch_pipeline_layout = try self.pipelineLayout(self.raymarch_layout, @sizeOf(RaymarchPush));
    self.composite_pipeline_layout = try self.pipelineLayout(self.composite_layout, @sizeOf(CompositePush));

    const counters: i32 = if (self.counters_enabled) 1 else 0;
    const entries = [_]vk.SpecializationMapEntry{
        .{ .constant_id = 0, .offset = 0, .size = @sizeOf(i32) },
    };
    const spec = vk.SpecializationInfo{
        .map_entry_count = entries.len,
        .p_map_entries = &entries,
        .data_size = @sizeOf(i32),
        .p_data = &counters,
    };

    self.raymarch_pipeline = try self.computePipeline(
        &raymarch_spv,
        self.raymarch_pipeline_layout,
        &spec,
    );
    self.composite_pipeline = try self.computePipeline(
        &composite_spv,
        self.composite_pipeline_layout,
        null,
    );
}

fn pipelineLayout(self: *Gpu, set: vk.DescriptorSetLayout, push_size: u32) Error!vk.PipelineLayout {
    const sets = [_]vk.DescriptorSetLayout{set};
    const ranges = [_]vk.PushConstantRange{
        .{ .stage_flags = vk.ShaderStageFlags.compute, .offset = 0, .size = push_size },
    };
    var out: vk.PipelineLayout = vk.null_handle;
    try vk.check("vkCreatePipelineLayout", self.dfns.createPipelineLayout(self.device, &.{
        .set_layout_count = sets.len,
        .p_set_layouts = &sets,
        .push_constant_range_count = ranges.len,
        .p_push_constant_ranges = &ranges,
    }, null, &out));
    return out;
}

fn computePipeline(
    self: *Gpu,
    spv: []align(4) const u8,
    layout: vk.PipelineLayout,
    spec: ?*const vk.SpecializationInfo,
) Error!vk.Pipeline {
    const d = self.dfns;
    var module: vk.ShaderModule = vk.null_handle;
    try vk.check("vkCreateShaderModule", d.createShaderModule(self.device, &.{
        .code_size = spv.len,
        .p_code = @ptrCast(spv.ptr),
    }, null, &module));
    defer d.destroyShaderModule(self.device, module, null);

    const info = [_]vk.ComputePipelineCreateInfo{.{
        .stage = .{
            .stage = vk.ShaderStageFlags.compute,
            .module = module,
            .p_name = "main",
            .p_specialization_info = spec,
        },
        .layout = layout,
    }};
    var pipeline: [1]vk.Pipeline = undefined;
    try vk.check("vkCreateComputePipelines", d.createComputePipelines(
        self.device,
        vk.null_handle,
        info.len,
        &info,
        null,
        &pipeline,
    ));
    return pipeline[0];
}

// -- swapchain ---------------------------------------------------------------

fn createSwapchain(self: *Gpu) Error!void {
    const d = self.dfns;
    var caps: vk.SurfaceCapabilitiesKHR = undefined;
    try vk.check("vkGetPhysicalDeviceSurfaceCapabilitiesKHR", self.ifns
        .getPhysicalDeviceSurfaceCapabilitiesKHR.?(self.phys, self.surface, &caps));

    if (minimised(caps)) {
        self.swap_extent = caps.current_extent;
        self.swap_dirty = true;
        return;
    }
    if (caps.supported_usage_flags & vk.ImageUsageFlags.transfer_dst == 0) {
        return error.SwapchainUnsupportedUsage;
    }

    const format = try self.chooseFormat();
    const present_mode = try self.choosePresentMode();

    var image_count = caps.min_image_count + 1;
    if (caps.max_image_count > 0 and image_count > caps.max_image_count) {
        image_count = caps.max_image_count;
    }

    const old = self.swapchain;
    const info = vk.SwapchainCreateInfoKHR{
        .surface = self.surface,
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
    var swapchain: vk.SwapchainKHR = vk.null_handle;
    try vk.check("vkCreateSwapchainKHR", d.createSwapchainKHR(self.device, &info, null, &swapchain));
    if (old != vk.null_handle) d.destroySwapchainKHR(self.device, old, null);

    self.swapchain = swapchain;
    self.swap_format = format.format;
    self.swap_extent = caps.current_extent;

    var n: u32 = 0;
    try vk.check("vkGetSwapchainImagesKHR", d.getSwapchainImagesKHR(self.device, swapchain, &n, null));
    self.swap_images = try self.gpa.realloc(self.swap_images, n);
    try vk.check("vkGetSwapchainImagesKHR", d.getSwapchainImagesKHR(self.device, swapchain, &n, self.swap_images.ptr));
    self.swap_dirty = false;
}

/// Prefer a plain UNORM format. An sRGB one would apply a transfer function the
/// renderer does not shade for, so the same colours would come out darker than
/// every screenshot and reference image the project has.
fn chooseFormat(self: *Gpu) Error!vk.SurfaceFormatKHR {
    var n: u32 = 0;
    const q = self.ifns.getPhysicalDeviceSurfaceFormatsKHR.?;
    try vk.check("vkGetPhysicalDeviceSurfaceFormatsKHR", q(self.phys, self.surface, &n, null));
    if (n == 0) return error.NoPresentableFormat;

    const formats = try self.gpa.alloc(vk.SurfaceFormatKHR, n);
    defer self.gpa.free(formats);
    try vk.check("vkGetPhysicalDeviceSurfaceFormatsKHR", q(self.phys, self.surface, &n, formats.ptr));

    for (formats[0..n]) |f| {
        if (f.format == .b8g8r8a8_unorm or f.format == .r8g8b8a8_unorm) {
            if (self.supportsBlitDst(f.format)) return f;
        }
    }
    for (formats[0..n]) |f| {
        if (self.supportsBlitDst(f.format)) return f;
    }
    return error.NoPresentableFormat;
}

/// Whether the window has no client area, which a zero-sized surface extent
/// reports and which nothing can be built against until it comes back.
fn minimised(caps: vk.SurfaceCapabilitiesKHR) bool {
    return caps.current_extent.width == 0 or caps.current_extent.height == 0;
}

fn supportsBlitDst(self: *Gpu, format: vk.Format) bool {
    var props: vk.FormatProperties = undefined;
    self.ifns.getPhysicalDeviceFormatProperties(self.phys, format, &props);
    return props.optimal_tiling_features & vk.FormatFeatureFlags.blit_dst != 0;
}

/// Pick a present mode for the swapchain: `fifo_khr` when vsync is on, which
/// every implementation is required to support, otherwise `mailbox_khr`, then
/// `immediate_khr`, then `fifo_khr` again.
///
/// Errors: any failure querying the surface's present modes, plus
/// `error.OutOfMemory`.
fn choosePresentMode(self: *Gpu) Error!vk.PresentModeKHR {
    if (self.vsync) return .fifo_khr;

    var n: u32 = 0;
    const q = self.ifns.getPhysicalDeviceSurfacePresentModesKHR.?;
    try vk.check("vkGetPhysicalDeviceSurfacePresentModesKHR", q(self.phys, self.surface, &n, null));
    const modes = try self.gpa.alloc(vk.PresentModeKHR, n);
    defer self.gpa.free(modes);
    try vk.check("vkGetPhysicalDeviceSurfacePresentModesKHR", q(self.phys, self.surface, &n, modes.ptr));

    for (modes[0..n]) |m| if (m == .mailbox_khr) return .mailbox_khr;
    for (modes[0..n]) |m| if (m == .immediate_khr) return .immediate_khr;
    return .fifo_khr;
}

// -- memory ------------------------------------------------------------------

fn memoryTypeIndex(self: *Gpu, type_bits: u32, want: vk.Flags) Error!u32 {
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
fn ensureBuffer(
    self: *Gpu,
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

fn destroyBuffer(self: *Gpu, buf: *Buffer) void {
    if (buf.mapped != null) self.dfns.unmapMemory(self.device, buf.memory);
    if (buf.handle != vk.null_handle) self.dfns.destroyBuffer(self.device, buf.handle, null);
    if (buf.memory != vk.null_handle) self.dfns.freeMemory(self.device, buf.memory, null);
    buf.* = .{};
}

/// (Re)create `img` at the given size if it is not already that size.
fn ensureImage(self: *Gpu, img: *Img, width: u32, height: u32, usage: vk.Flags) Error!void {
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

fn destroyImage(self: *Gpu, img: *Img) void {
    if (img.view != vk.null_handle) self.dfns.destroyImageView(self.device, img.view, null);
    if (img.handle != vk.null_handle) self.dfns.destroyImage(self.device, img.handle, null);
    if (img.memory != vk.null_handle) self.dfns.freeMemory(self.device, img.memory, null);
    img.* = .{};
}

// -- barriers ----------------------------------------------------------------

fn transition(
    self: *Gpu,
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
    self.dfns.cmdPipelineBarrier(self.cmd, src_stage, dst_stage, 0, 0, null, 0, null, 1, &barrier);
    img.layout = new_layout;
}

/// Transition a swapchain image, whose layout this renderer does not track:
/// it is `undefined` at every acquire, because nothing preserves its contents.
fn transitionRaw(
    self: *Gpu,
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
    self.dfns.cmdPipelineBarrier(self.cmd, src_stage, dst_stage, 0, 0, null, 0, null, 1, &barrier);
}

// -- uploads -----------------------------------------------------------------

/// Queue `data` for copying into `dst`, growing the staging buffer as needed.
fn stage(self: *Gpu, dst: *Buffer, data: []const u8, usage: vk.Flags) Error!void {
    try self.ensureBuffer(
        dst,
        @max(data.len, 4),
        usage | vk.BufferUsageFlags.transfer_dst,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    if (data.len == 0) return;

    const offset = std.mem.alignForward(vk.DeviceSize, self.staging_used, 16);
    try self.growStaging(offset + data.len);
    @memcpy(self.staging.bytes()[@intCast(offset)..][0..data.len], data);
    self.staging_used = offset + data.len;
    try self.pending.append(self.gpa, .{
        .dst = dst.handle,
        .src_offset = offset,
        .size = data.len,
    });
}

/// Grow the staging buffer, preserving what has already been written into it.
fn growStaging(self: *Gpu, need: vk.DeviceSize) Error!void {
    if (self.staging.size >= need and self.staging.handle != vk.null_handle) return;

    const old = self.staging;
    var fresh: Buffer = .{};
    self.staging = .{};
    try self.ensureBuffer(
        &fresh,
        need,
        vk.BufferUsageFlags.transfer_src,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    if (old.mapped != null and self.staging_used > 0) {
        @memcpy(fresh.bytes()[0..@intCast(self.staging_used)], old.bytes()[0..@intCast(self.staging_used)]);
    }
    var stale = old;
    self.destroyBuffer(&stale);
    self.staging = fresh;
}

/// Copy the scene into device memory.
///
/// Transforms move every frame and voxels rarely do, and `Scene.signature`
/// covers exactly the second, so comparing it here is what keeps a still scene
/// from re-sending its whole voxel set sixty times a second. The material
/// appearance table goes once and never again.
fn uploadScene(self: *Gpu, scene: *Scene) Error!void {
    const storage = vk.BufferUsageFlags.storage_buffer;
    self.body_count = @intCast(scene.bodies.items.len);
    try self.stage(&self.buf_bodies, std.mem.sliceAsBytes(scene.bodies.items), storage);

    if (!self.uploaded_materials) {
        try self.stage(&self.buf_materials, std.mem.sliceAsBytes(&Scene.materials), storage);
        self.uploaded_materials = true;
    }

    if (self.uploaded_any and scene.signature == self.uploaded_signature) return;
    self.uploaded_signature = scene.signature;
    self.uploaded_any = true;

    try self.stage(&self.buf_chunk_index, std.mem.sliceAsBytes(scene.chunk_index.items), storage);
    try self.stage(&self.buf_mips, std.mem.sliceAsBytes(scene.mips.items), storage);
    try self.stage(&self.buf_rows, std.mem.sliceAsBytes(scene.rows.items), storage);
    try self.stage(&self.buf_mats, std.mem.sliceAsBytes(scene.mats.items), storage);
}

fn flushCopies(self: *Gpu) void {
    if (self.pending.items.len == 0) return;
    for (self.pending.items) |c| {
        const region = [_]vk.BufferCopy{.{ .src_offset = c.src_offset, .dst_offset = 0, .size = c.size }};
        self.dfns.cmdCopyBuffer(self.cmd, self.staging.handle, c.dst, 1, &region);
    }
    self.pending.clearRetainingCapacity();
    self.staging_used = 0;

    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.transfer_write,
        .dst_access_mask = vk.AccessFlags.shader_read,
    }};
    self.dfns.cmdPipelineBarrier(
        self.cmd,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.compute_shader,
        0,
        1,
        &barrier,
        0,
        null,
        0,
        null,
    );
}

// -- descriptors -------------------------------------------------------------

fn writeRaymarchDescriptors(self: *Gpu) void {
    const image = [_]vk.DescriptorImageInfo{.{ .image_view = self.scene_image.view, .image_layout = .general }};
    const buffers = [_]vk.DescriptorBufferInfo{
        .{ .buffer = self.buf_bodies.handle },
        .{ .buffer = self.buf_chunk_index.handle },
        .{ .buffer = self.buf_mips.handle },
        .{ .buffer = self.buf_rows.handle },
        .{ .buffer = self.buf_mats.handle },
        .{ .buffer = self.buf_counters.handle },
        .{ .buffer = self.buf_pick.handle },
        .{ .buffer = self.buf_materials.handle },
    };
    var writes: [9]vk.WriteDescriptorSet = undefined;
    writes[0] = .{
        .dst_set = self.raymarch_set,
        .dst_binding = 0,
        .descriptor_type = .storage_image,
        .p_image_info = &image,
    };
    for (buffers[0..], 0..) |*b, i| {
        writes[i + 1] = .{
            .dst_set = self.raymarch_set,
            .dst_binding = @intCast(i + 1),
            .descriptor_type = .storage_buffer,
            .p_buffer_info = @ptrCast(b),
        };
    }
    self.dfns.updateDescriptorSets(self.device, writes.len, &writes, 0, null);
}

fn writeCompositeDescriptors(self: *Gpu) void {
    const images = [_]vk.DescriptorImageInfo{
        .{ .image_view = self.scene_image.view, .image_layout = .general },
        .{ .image_view = self.overlay_image.view, .image_layout = .general },
        .{ .image_view = self.present_image.view, .image_layout = .general },
    };
    var writes: [3]vk.WriteDescriptorSet = undefined;
    for (images[0..], 0..) |*img, i| {
        writes[i] = .{
            .dst_set = self.composite_set,
            .dst_binding = @intCast(i),
            .descriptor_type = .storage_image,
            .p_image_info = @ptrCast(img),
        };
    }
    self.dfns.updateDescriptorSets(self.device, writes.len, &writes, 0, null);
}

// -- the frame ---------------------------------------------------------------

/// Result of one `draw`.
pub const Frame = struct {
    /// False when nothing was presented, which happens while the window is
    /// minimised or the swapchain is being rebuilt. The scene was still
    /// rendered; only presentation was skipped.
    presented: bool,
};

/// Render `scene` and, when this renderer has a surface, present it.
///
///   render_w, render_h: raymarching resolution, independent of the window
///   overlay:            UI layer at client resolution, or null for none
///
/// Waits for the previous frame first, then harvests that frame's pick and
/// counter readbacks into `pick` and the profiler.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn draw(
    self: *Gpu,
    scene: *Scene,
    cam: view.Camera,
    settings: view.Settings,
    render_w: u32,
    render_h: u32,
    overlay: ?*const Layer,
) Error!Frame {
    profile.count(.pixels, @as(u64, render_w) * render_h);
    try self.awaitPreviousFrame();

    const zone = profile.begin(.render);
    defer zone.end();

    try self.uploadScene(scene);

    try self.ensureImage(
        &self.scene_image,
        render_w,
        render_h,
        vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_src,
    );

    var image_index: u32 = 0;
    var present = false;
    if (self.surface != vk.null_handle) {
        present = try self.acquire(&image_index);
        if (present) {
            try self.ensureImage(
                &self.present_image,
                self.swap_extent.width,
                self.swap_extent.height,
                vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_src,
            );
            try self.ensureImage(
                &self.overlay_image,
                self.swap_extent.width,
                self.swap_extent.height,
                vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_dst,
            );
        }
    }

    const overlay_used = present and overlay != null and
        overlay.?.width == self.overlay_image.width and
        overlay.?.height == self.overlay_image.height;
    if (overlay_used) try self.stageOverlay(overlay.?);

    self.writeRaymarchDescriptors();
    if (present) self.writeCompositeDescriptors();

    try self.record(cam, settings, render_w, render_h, present, image_index, overlay_used);
    try self.submit(present);
    if (!present) return .{ .presented = false };

    return .{ .presented = try self.presentFrame(image_index) };
}

/// Block until the submitted frame completes, then harvest its readbacks.
///
/// Charged to the `present` zone, not `render`: with vsync on this wait is the
/// display's pace rather than the renderer's.
fn awaitPreviousFrame(self: *Gpu) Error!void {
    const zone = profile.begin(.present);
    defer zone.end();
    try self.waitAndHarvest();
}

fn waitAndHarvest(self: *Gpu) Error!void {
    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkWaitForFences", self.dfns.waitForFences(self.device, 1, &fences, 1, std.math.maxInt(u64)));

    if (!self.timed_once) return;
    self.harvestReadback();
    self.harvestTimestamps();
}

/// Read the pick and counter values the previous frame wrote.
fn harvestReadback(self: *Gpu) void {
    const raw = self.readback.mapped orelse return;
    const words: [*]const u32 = @ptrCast(@alignCast(raw));

    if (self.counters_enabled) {
        profile.countFine(.rays_primary, words[@intFromEnum(Counters.rays_primary)]);
        profile.countFine(.rays_shadow, words[@intFromEnum(Counters.rays_shadow)]);
        profile.countFine(.dda_steps, words[@intFromEnum(Counters.dda_steps)]);
        profile.countFine(.chunk_lookups, words[@intFromEnum(Counters.chunk_lookups)]);
        profile.countFine(.aabb_tests, words[@intFromEnum(Counters.aabb_tests)]);
    }

    const p = words + Counters.count;
    self.pick = if (p[0] != 0) .{
        .t = @bitCast(p[1]),
        .body = p[2],
        .mat = @truncate(p[3]),
    } else null;
}

fn harvestTimestamps(self: *Gpu) void {
    if (self.queries == vk.null_handle) return;
    var stamps: [2]u64 = .{ 0, 0 };
    const r = self.dfns.getQueryPoolResults(
        self.device,
        self.queries,
        0,
        2,
        @sizeOf(@TypeOf(stamps)),
        &stamps,
        @sizeOf(u64),
        vk.QueryResultFlags.@"64",
    );
    if (r != .success) return;
    const ticks = stamps[1] -% stamps[0];
    self.gpu_ns = @intFromFloat(@as(f64, @floatFromInt(ticks)) * self.timestamp_period);
    profile.count(.gpu_render_ns, self.gpu_ns);
}

/// Acquire a swapchain image, rebuilding the swapchain when it has gone stale.
///
/// Returns false when there is nothing to present into this frame, which is the
/// case while the window is minimised.
fn acquire(self: *Gpu, index: *u32) Error!bool {
    if (self.swap_dirty or self.swapchain == vk.null_handle) {
        _ = self.dfns.deviceWaitIdle(self.device);
        try self.createSwapchain();
        if (self.swapchain == vk.null_handle or self.swap_extent.width == 0) return false;
    }

    const r = self.dfns.acquireNextImageKHR(
        self.device,
        self.swapchain,
        std.math.maxInt(u64),
        self.image_available,
        vk.null_handle,
        index,
    );
    switch (r) {
        .success, .suboptimal_khr => return true,
        .error_out_of_date_khr => {
            self.swap_dirty = true;
            return false;
        },
        else => {
            try vk.check("vkAcquireNextImageKHR", r);
            return false;
        },
    }
}

fn stageOverlay(self: *Gpu, overlay: *const Layer) Error!void {
    const bytes = @as(usize, overlay.width) * overlay.height * 4;
    try self.ensureBuffer(
        &self.overlay_staging,
        bytes,
        vk.BufferUsageFlags.transfer_src,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    overlay.writeRgba(self.overlay_staging.bytes()[0..bytes]);
}

fn record(
    self: *Gpu,
    cam: view.Camera,
    settings: view.Settings,
    render_w: u32,
    render_h: u32,
    present: bool,
    image_index: u32,
    overlay_used: bool,
) Error!void {
    const d = self.dfns;
    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(self.cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(self.cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));

    if (self.queries != vk.null_handle) {
        d.cmdResetQueryPool(self.cmd, self.queries, 0, 2);
        d.cmdWriteTimestamp(self.cmd, vk.PipelineStageFlags.top_of_pipe, self.queries, 0);
    }

    self.flushCopies();
    self.recordCounterReset();
    self.recordRaymarch(cam, settings, render_w, render_h);

    if (present) {
        try self.recordComposite(overlay_used, image_index);
    }

    self.recordReadback();

    if (self.queries != vk.null_handle) {
        d.cmdWriteTimestamp(self.cmd, vk.PipelineStageFlags.bottom_of_pipe, self.queries, 1);
    }
    try vk.check("vkEndCommandBuffer", d.endCommandBuffer(self.cmd));
}

/// Zero the counter buffer, which the shader only ever adds to.
fn recordCounterReset(self: *Gpu) void {
    if (!self.counters_enabled) return;
    const d = self.dfns;
    d.cmdFillBuffer(self.cmd, self.buf_counters.handle, 0, Counters.count * @sizeOf(u32), 0);
    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.transfer_write,
        .dst_access_mask = vk.AccessFlags.shader_read | vk.AccessFlags.shader_write,
    }};
    d.cmdPipelineBarrier(
        self.cmd,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.compute_shader,
        0,
        1,
        &barrier,
        0,
        null,
        0,
        null,
    );
}

/// Dispatch the raymarcher over the render target.
fn recordRaymarch(
    self: *Gpu,
    cam: view.Camera,
    settings: view.Settings,
    render_w: u32,
    render_h: u32,
) void {
    const d = self.dfns;
    self.transition(
        &self.scene_image,
        .general,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.compute_shader,
        0,
        vk.AccessFlags.shader_write,
    );

    const b = cam.basis();
    const aspect = @as(f32, @floatFromInt(render_w)) / @as(f32, @floatFromInt(render_h));
    const push = RaymarchPush{
        .cam_pos = .{ cam.pos.x, cam.pos.y, cam.pos.z, @tan(cam.fov * 0.5) },
        .cam_fwd = .{ b.forward.x, b.forward.y, b.forward.z, aspect },
        .cam_right = .{ b.right.x, b.right.y, b.right.z, settings.max_distance },
        .cam_up = .{ b.up.x, b.up.y, b.up.z, settings.shadow_distance },
        .dims = .{ render_w, render_h, self.body_count, settings.flags() },
        .misc = .{ config.voxel_size, 0, 0, 0 },
    };
    const sets = [_]vk.DescriptorSet{self.raymarch_set};
    d.cmdBindPipeline(self.cmd, .compute, self.raymarch_pipeline);
    d.cmdBindDescriptorSets(self.cmd, .compute, self.raymarch_pipeline_layout, 0, 1, &sets, 0, null);
    d.cmdPushConstants(
        self.cmd,
        self.raymarch_pipeline_layout,
        vk.ShaderStageFlags.compute,
        0,
        @sizeOf(RaymarchPush),
        &push,
    );
    d.cmdDispatch(self.cmd, groups(render_w), groups(render_h), 1);
}

fn recordComposite(self: *Gpu, overlay_used: bool, image_index: u32) Error!void {
    const d = self.dfns;

    self.transition(
        &self.scene_image,
        .general,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.shader_read,
    );

    self.recordOverlayLayer(overlay_used);

    self.transition(
        &self.present_image,
        .general,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.compute_shader,
        0,
        vk.AccessFlags.shader_write,
    );

    const push = CompositePush{
        .dst = .{
            self.present_image.width,
            self.present_image.height,
            self.scene_image.width,
            self.scene_image.height,
        },
        .flags = .{ if (overlay_used) 1 else 0, 0, 0, 0 },
    };
    d.cmdBindPipeline(self.cmd, .compute, self.composite_pipeline);
    const sets = [_]vk.DescriptorSet{self.composite_set};
    d.cmdBindDescriptorSets(self.cmd, .compute, self.composite_pipeline_layout, 0, 1, &sets, 0, null);
    d.cmdPushConstants(self.cmd, self.composite_pipeline_layout, vk.ShaderStageFlags.compute, 0, @sizeOf(CompositePush), &push);
    d.cmdDispatch(self.cmd, groups(self.present_image.width), groups(self.present_image.height), 1);

    self.recordBlitToSwapchain(image_index);
}

/// Upload the debug UI layer, when there is one.
///
/// Either way the image ends in a layout the compositor can read: its
/// descriptor is bound whether or not the shader is told to look at it.
fn recordOverlayLayer(self: *Gpu, overlay_used: bool) void {
    if (!overlay_used) {
        self.transition(
            &self.overlay_image,
            .general,
            vk.PipelineStageFlags.top_of_pipe,
            vk.PipelineStageFlags.compute_shader,
            0,
            vk.AccessFlags.shader_read,
        );
        return;
    }

    self.transition(
        &self.overlay_image,
        .transfer_dst_optimal,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.transfer,
        0,
        vk.AccessFlags.transfer_write,
    );
    const region = [_]vk.BufferImageCopy{.{
        .image_subresource = .{ .aspect_mask = vk.ImageAspectFlags.color },
        .image_extent = .{
            .width = self.overlay_image.width,
            .height = self.overlay_image.height,
            .depth = 1,
        },
    }};
    self.dfns.cmdCopyBufferToImage(
        self.cmd,
        self.overlay_staging.handle,
        self.overlay_image.handle,
        .transfer_dst_optimal,
        1,
        &region,
    );
    self.transition(
        &self.overlay_image,
        .general,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.transfer_write,
        vk.AccessFlags.shader_read,
    );
}

/// Blit the composited image onto the acquired swapchain image and leave it
/// ready to present.
///
/// A blit rather than a copy because the two formats differ: see the module
/// header.
fn recordBlitToSwapchain(self: *Gpu, image_index: u32) void {
    const d = self.dfns;
    self.transition(
        &self.present_image,
        .transfer_src_optimal,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.transfer,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.transfer_read,
    );
    const target = self.swap_images[image_index];
    self.transitionRaw(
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
        .x = @intCast(self.present_image.width),
        .y = @intCast(self.present_image.height),
        .z = 1,
    };
    const blit = [_]vk.ImageBlit{.{
        .src_subresource = layers,
        .src_offsets = .{ .{ .x = 0, .y = 0, .z = 0 }, corner },
        .dst_subresource = layers,
        .dst_offsets = .{ .{ .x = 0, .y = 0, .z = 0 }, .{
            .x = @intCast(self.swap_extent.width),
            .y = @intCast(self.swap_extent.height),
            .z = 1,
        } },
    }};
    d.cmdBlitImage(
        self.cmd,
        self.present_image.handle,
        .transfer_src_optimal,
        target,
        .transfer_dst_optimal,
        1,
        &blit,
        .nearest,
    );

    self.transitionRaw(
        target,
        .transfer_dst_optimal,
        .present_src_khr,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.bottom_of_pipe,
        vk.AccessFlags.transfer_write,
        0,
    );
}

/// Copy the counter and pick buffers into the host-visible readback buffer,
/// laid out as `Counters.count` counters followed by four pick words.
fn recordReadback(self: *Gpu) void {
    const d = self.dfns;
    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.shader_write,
        .dst_access_mask = vk.AccessFlags.transfer_read,
    }};
    d.cmdPipelineBarrier(
        self.cmd,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.transfer,
        0,
        1,
        &barrier,
        0,
        null,
        0,
        null,
    );

    if (self.counters_enabled) {
        const region = [_]vk.BufferCopy{.{
            .src_offset = 0,
            .dst_offset = 0,
            .size = Counters.count * @sizeOf(u32),
        }};
        d.cmdCopyBuffer(self.cmd, self.buf_counters.handle, self.readback.handle, 1, &region);
    }
    const pick_region = [_]vk.BufferCopy{.{
        .src_offset = 0,
        .dst_offset = Counters.count * @sizeOf(u32),
        .size = pick_words * @sizeOf(u32),
    }};
    d.cmdCopyBuffer(self.cmd, self.buf_pick.handle, self.readback.handle, 1, &pick_region);
}

fn submit(self: *Gpu, present: bool) Error!void {
    const d = self.dfns;
    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkResetFences", d.resetFences(self.device, 1, &fences));

    const wait = [_]vk.Semaphore{self.image_available};
    const wait_stage = [_]vk.Flags{vk.PipelineStageFlags.transfer};
    const signal = [_]vk.Semaphore{self.render_finished};
    const cmds = [_]*vk.CommandBuffer{self.cmd};

    const info = [_]vk.SubmitInfo{.{
        .wait_semaphore_count = if (present) 1 else 0,
        .p_wait_semaphores = if (present) &wait else null,
        .p_wait_dst_stage_mask = if (present) &wait_stage else null,
        .command_buffer_count = 1,
        .p_command_buffers = &cmds,
        .signal_semaphore_count = if (present) 1 else 0,
        .p_signal_semaphores = if (present) &signal else null,
    }};
    try vk.check("vkQueueSubmit", d.queueSubmit(self.queue, 1, &info, self.fence));
    self.timed_once = true;
}

fn presentFrame(self: *Gpu, image_index: u32) Error!bool {
    const zone = profile.begin(.present);
    defer zone.end();

    const wait = [_]vk.Semaphore{self.render_finished};
    const chains = [_]vk.SwapchainKHR{self.swapchain};
    const indices = [_]u32{image_index};
    const info = vk.PresentInfoKHR{
        .wait_semaphore_count = 1,
        .p_wait_semaphores = &wait,
        .swapchain_count = 1,
        .p_swapchains = &chains,
        .p_image_indices = &indices,
    };
    const r = self.dfns.queuePresentKHR(self.queue, &info);
    switch (r) {
        .success => return true,
        .suboptimal_khr, .error_out_of_date_khr => {
            self.swap_dirty = true;
            return r == .suboptimal_khr;
        },
        else => {
            try vk.check("vkQueuePresentKHR", r);
            return false;
        },
    }
}

/// Wait for the last submitted frame and harvest its readbacks.
///
/// `draw` normally does this at the start of the *next* frame, which leaves the
/// final frame of a run unaccounted for. A measurement that ends with the last
/// frame still in flight loses that frame's counters and its GPU time, so the
/// benchmark harness calls this before closing its measurement window.
///
/// Clears the pending-frame flag, so a later `draw` cannot harvest the same
/// frame a second time.
pub fn finish(self: *Gpu) void {
    const fences = [_]vk.Fence{self.fence};
    _ = self.dfns.waitForFences(self.device, 1, &fences, 1, std.math.maxInt(u64));
    if (!self.timed_once) return;
    self.harvestReadback();
    self.harvestTimestamps();
    self.timed_once = false;
}

/// Number of workgroups needed to cover `extent` pixels.
fn groups(extent: u32) u32 {
    return (extent + group - 1) / group;
}

// -- readback ----------------------------------------------------------------

/// Copy the rendered scene image back to CPU memory as `0x00RRGGBB` pixels.
///
/// `dst` must hold `width * height` pixels of the last rendered size. Blocks
/// until the GPU is idle, so this is for tests and offline capture, not the
/// frame loop.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn readScene(self: *Gpu, dst: []u32) Error!void {
    const w = self.scene_image.width;
    const h = self.scene_image.height;
    std.debug.assert(dst.len >= @as(usize, w) * h);

    const bytes = @as(usize, w) * h * 4;
    var host: Buffer = .{};
    try self.ensureBuffer(
        &host,
        bytes,
        vk.BufferUsageFlags.transfer_dst,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    defer self.destroyBuffer(&host);

    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkWaitForFences", self.dfns.waitForFences(self.device, 1, &fences, 1, std.math.maxInt(u64)));
    try vk.check("vkResetFences", self.dfns.resetFences(self.device, 1, &fences));

    const d = self.dfns;
    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(self.cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(self.cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));
    self.transition(
        &self.scene_image,
        .transfer_src_optimal,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.transfer,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.transfer_read,
    );
    const region = [_]vk.BufferImageCopy{.{
        .image_subresource = .{ .aspect_mask = vk.ImageAspectFlags.color },
        .image_extent = .{ .width = w, .height = h, .depth = 1 },
    }};
    d.cmdCopyImageToBuffer(self.cmd, self.scene_image.handle, .transfer_src_optimal, host.handle, 1, &region);
    try vk.check("vkEndCommandBuffer", d.endCommandBuffer(self.cmd));

    const cmds = [_]*vk.CommandBuffer{self.cmd};
    const info = [_]vk.SubmitInfo{.{ .command_buffer_count = 1, .p_command_buffers = &cmds }};
    try vk.check("vkQueueSubmit", d.queueSubmit(self.queue, 1, &info, self.fence));
    try vk.check("vkWaitForFences", d.waitForFences(self.device, 1, &fences, 1, std.math.maxInt(u64)));

    const src = host.bytes();
    for (0..@as(usize, w) * h) |i| {
        dst[i] = (@as(u32, src[i * 4 + 0]) << 16) |
            (@as(u32, src[i * 4 + 1]) << 8) |
            @as(u32, src[i * 4 + 2]);
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "workgroup counts cover every pixel" {
    try testing.expectEqual(@as(u32, 1), groups(1));
    try testing.expectEqual(@as(u32, 1), groups(8));
    try testing.expectEqual(@as(u32, 2), groups(9));
    try testing.expectEqual(@as(u32, 60), groups(480));
    try testing.expectEqual(@as(u32, 34), groups(270));
}

test "push constants stay within the range every implementation guarantees" {
    const guaranteed_push_constants_size = 128;
    try testing.expect(@sizeOf(RaymarchPush) <= guaranteed_push_constants_size);
    try testing.expect(@sizeOf(CompositePush) <= guaranteed_push_constants_size);
}

test "counter slots match the C_ constants hardcoded in raymarch.comp" {
    try testing.expectEqual(@as(u32, 0), @intFromEnum(Counters.rays_primary));
    try testing.expectEqual(@as(u32, 1), @intFromEnum(Counters.rays_shadow));
    try testing.expectEqual(@as(u32, 2), @intFromEnum(Counters.dda_steps));
    try testing.expectEqual(@as(u32, 3), @intFromEnum(Counters.chunk_lookups));
    try testing.expectEqual(@as(u32, 4), @intFromEnum(Counters.aabb_tests));
    try testing.expectEqual(@as(usize, 5), Counters.count);
}

test "an error with no Vulkan context still describes itself" {
    var buf: [128]u8 = undefined;
    try testing.expectEqualStrings("OutOfMemory", describeError(error.OutOfMemory, &buf));
}
