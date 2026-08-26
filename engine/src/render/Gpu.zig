//! The Vulkan renderer: the two compute passes that turn a `Scene` into pixels,
//! and the frame that drives them.
//!
//! # The two passes
//!
//! `raymarch.comp` marches one ray per pixel of the render target and writes
//! `scene_image`. `composite.comp` upscales that to client resolution, blends
//! the debug UI layer over it and writes `present_image`, which `Swapchain`
//! blits to the acquired image. Nothing is rasterised: there is no render pass,
//! no framebuffer and no vertex data anywhere in this file.
//!
//! # What lives where
//!
//!   Device     loader, instance, surface, device, buffers, images, barriers
//!   Swapchain  presentation and the blit onto the acquired image
//!   Staging    the upload arena every device-local buffer is copied from
//!   Gpu        pipelines, descriptors, the frame, the readbacks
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
//! a per-frame ring.
//!
//! # Readbacks
//!
//! Two things travel back from the GPU each frame, both one frame late:
//!
//!   pick      what the centre-of-frame ray hit, which is what shooting reads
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
const config = @import("../core/config.zig");
const profile = @import("../core/profile.zig");
const vk = @import("vk.zig");
const view = @import("view.zig");
const Layer = @import("Layer.zig");
const Scene = @import("Scene.zig");
const Device = @import("Device.zig");
const Swapchain = @import("Swapchain.zig");
const Staging = @import("Staging.zig");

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

pub const Surface = Device.Surface;
pub const Error = vk.Error;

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
dev: Device,
swap: Swapchain,
up: Staging,
counters_enabled: bool,

cmd_pool: vk.CommandPool = vk.null_handle,
cmd: *vk.CommandBuffer = undefined,
/// Signalled when the submitted frame completes.
///
/// Created already signalled, so the first frame's wait needs no special case.
fence: vk.Fence = vk.null_handle,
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

scene_image: Device.Img = .{},
present_image: Device.Img = .{},
overlay_image: Device.Img = .{},

// Device-local scene data, all copied from `up`.
buf_bodies: Device.Buffer = .{},
buf_chunk_index: Device.Buffer = .{},
buf_mips: Device.Buffer = .{},
buf_rows: Device.Buffer = .{},
buf_mats: Device.Buffer = .{},
buf_materials: Device.Buffer = .{},
buf_counters: Device.Buffer = .{},
buf_pick: Device.Buffer = .{},
readback: Device.Buffer = .{},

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

// -- lifecycle ---------------------------------------------------------------

/// Bring up Vulkan and everything that does not depend on a resolution.
///
/// Errors: `error.VulkanLoaderMissing` when the machine has no Vulkan at all,
/// `error.NoSuitableDevice` when no device exposes a compute queue that can also
/// present to the surface, `error.VulkanCall` for a failing driver call, and
/// `error.OutOfMemory`.
pub fn open(gpa: std.mem.Allocator, opts: Options) Error!Gpu {
    var dev = try Device.open(gpa, opts.surface);
    errdefer dev.close();

    var self: Gpu = .{
        .gpa = gpa,
        .dev = dev,
        .swap = undefined,
        .up = .{},
        .counters_enabled = opts.counters,
    };

    try self.createCommandResources();
    try self.createPipelines();
    try self.createReadbackBuffers();

    self.swap = try Swapchain.init(&self.dev, opts.vsync);
    return self;
}

fn createCommandResources(self: *Gpu) Error!void {
    const d = self.dev.dfns;
    const pool_info = vk.CommandPoolCreateInfo{
        .flags = vk.CommandPoolCreateFlags.reset_command_buffer,
        .queue_family_index = self.dev.queue_family,
    };
    try vk.check("vkCreateCommandPool", d.createCommandPool(self.dev.device, &pool_info, null, &self.cmd_pool));

    const alloc_info = vk.CommandBufferAllocateInfo{
        .command_pool = self.cmd_pool,
        .command_buffer_count = 1,
    };
    var cmds: [1]*vk.CommandBuffer = undefined;
    try vk.check("vkAllocateCommandBuffers", d.allocateCommandBuffers(self.dev.device, &alloc_info, &cmds));
    self.cmd = cmds[0];

    const fence_info = vk.FenceCreateInfo{ .flags = vk.FenceCreateFlags.signaled };
    try vk.check("vkCreateFence", d.createFence(self.dev.device, &fence_info, null, &self.fence));

    if (self.dev.timestamp_period > 0) {
        const q_info = vk.QueryPoolCreateInfo{ .query_type = .timestamp, .query_count = 2 };
        try vk.check("vkCreateQueryPool", d.createQueryPool(self.dev.device, &q_info, null, &self.queries));
    }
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

    try self.dev.ensureBuffer(
        &self.buf_counters,
        Counters.count * @sizeOf(u32),
        device_storage,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    try self.dev.ensureBuffer(
        &self.buf_pick,
        pick_words * @sizeOf(u32),
        device_storage,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    try self.dev.ensureBuffer(
        &self.readback,
        (Counters.count + pick_words) * @sizeOf(u32),
        vk.BufferUsageFlags.transfer_dst,
        host_visible,
        true,
    );
}

pub fn close(self: *Gpu) void {
    self.dev.waitIdle();

    self.up.deinit(&self.dev);
    for ([_]*Device.Buffer{
        &self.buf_bodies,   &self.buf_chunk_index, &self.buf_mips,
        &self.buf_rows,     &self.buf_mats,        &self.buf_materials,
        &self.buf_counters, &self.buf_pick,        &self.readback,
    }) |b| self.dev.destroyBuffer(b);
    for ([_]*Device.Img{ &self.scene_image, &self.present_image, &self.overlay_image }) |i| {
        self.dev.destroyImage(i);
    }

    const d = self.dev.dfns;
    const device = self.dev.device;
    if (self.raymarch_pipeline != vk.null_handle) d.destroyPipeline(device, self.raymarch_pipeline, null);
    if (self.composite_pipeline != vk.null_handle) d.destroyPipeline(device, self.composite_pipeline, null);
    if (self.raymarch_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(device, self.raymarch_pipeline_layout, null);
    if (self.composite_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(device, self.composite_pipeline_layout, null);
    if (self.raymarch_layout != vk.null_handle) d.destroyDescriptorSetLayout(device, self.raymarch_layout, null);
    if (self.composite_layout != vk.null_handle) d.destroyDescriptorSetLayout(device, self.composite_layout, null);
    if (self.desc_pool != vk.null_handle) d.destroyDescriptorPool(device, self.desc_pool, null);
    if (self.queries != vk.null_handle) d.destroyQueryPool(device, self.queries, null);
    if (self.fence != vk.null_handle) d.destroyFence(device, self.fence, null);
    if (self.cmd_pool != vk.null_handle) d.destroyCommandPool(device, self.cmd_pool, null);
    self.swap.deinit(&self.dev);

    self.dev.close();
    self.* = undefined;
}

/// Name of the physical device in use, for a startup log line.
pub fn deviceName(self: *const Gpu) []const u8 {
    return self.dev.name();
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

// -- pipelines ---------------------------------------------------------------

fn createPipelines(self: *Gpu) Error!void {
    const d = self.dev.dfns;
    const device = self.dev.device;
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

    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(device, &.{
        .binding_count = raymarch_bindings.len,
        .p_bindings = &raymarch_bindings,
    }, null, &self.raymarch_layout));
    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(device, &.{
        .binding_count = composite_bindings.len,
        .p_bindings = &composite_bindings,
    }, null, &self.composite_layout));

    const sizes = [_]vk.DescriptorPoolSize{
        .{ .type = .storage_image, .descriptor_count = 4 },
        .{ .type = .storage_buffer, .descriptor_count = 8 },
    };
    try vk.check("vkCreateDescriptorPool", d.createDescriptorPool(device, &.{
        .max_sets = 2,
        .pool_size_count = sizes.len,
        .p_pool_sizes = &sizes,
    }, null, &self.desc_pool));

    const layouts = [_]vk.DescriptorSetLayout{ self.raymarch_layout, self.composite_layout };
    var sets: [2]vk.DescriptorSet = undefined;
    try vk.check("vkAllocateDescriptorSets", d.allocateDescriptorSets(device, &.{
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
    try vk.check("vkCreatePipelineLayout", self.dev.dfns.createPipelineLayout(self.dev.device, &.{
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
    const d = self.dev.dfns;
    const device = self.dev.device;
    var module: vk.ShaderModule = vk.null_handle;
    try vk.check("vkCreateShaderModule", d.createShaderModule(device, &.{
        .code_size = spv.len,
        .p_code = @ptrCast(spv.ptr),
    }, null, &module));
    defer d.destroyShaderModule(device, module, null);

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
        device,
        vk.null_handle,
        info.len,
        &info,
        null,
        &pipeline,
    ));
    return pipeline[0];
}

// -- uploads -----------------------------------------------------------------

/// Copy the scene into device memory.
///
/// Transforms move every frame and voxels rarely do, and `Scene.signature`
/// covers exactly the second, so comparing it here is what keeps a still scene
/// from re-sending its whole voxel set sixty times a second. The material
/// appearance table goes once and never again.
fn uploadScene(self: *Gpu, scene: *Scene) Error!void {
    const storage = vk.BufferUsageFlags.storage_buffer;
    self.body_count = @intCast(scene.bodies.items.len);
    try self.up.stage(&self.dev, &self.buf_bodies, std.mem.sliceAsBytes(scene.bodies.items), storage);

    if (!self.uploaded_materials) {
        try self.up.stage(&self.dev, &self.buf_materials, std.mem.sliceAsBytes(&Scene.materials), storage);
        self.uploaded_materials = true;
    }

    if (self.uploaded_any and scene.signature == self.uploaded_signature) return;
    self.uploaded_signature = scene.signature;
    self.uploaded_any = true;

    try self.up.stage(&self.dev, &self.buf_chunk_index, std.mem.sliceAsBytes(scene.chunk_index.items), storage);
    try self.up.stage(&self.dev, &self.buf_mips, std.mem.sliceAsBytes(scene.mips.items), storage);
    try self.up.stage(&self.dev, &self.buf_rows, std.mem.sliceAsBytes(scene.rows.items), storage);
    try self.up.stage(&self.dev, &self.buf_mats, std.mem.sliceAsBytes(scene.mats.items), storage);
}

fn stageOverlay(self: *Gpu, overlay: *const Layer) Error!void {
    const bytes = @as(usize, overlay.width) * overlay.height * 4;
    overlay.writeRgba(try self.up.overlayBytes(&self.dev, bytes));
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
    self.dev.dfns.updateDescriptorSets(self.dev.device, writes.len, &writes, 0, null);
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
    self.dev.dfns.updateDescriptorSets(self.dev.device, writes.len, &writes, 0, null);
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

    try self.dev.ensureImage(
        &self.scene_image,
        render_w,
        render_h,
        vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_src,
    );

    var image_index: u32 = 0;
    var present = false;
    if (self.dev.presents()) {
        present = try self.swap.acquire(&self.dev, &image_index);
        if (present) {
            try self.dev.ensureImage(
                &self.present_image,
                self.swap.extent.width,
                self.swap.extent.height,
                vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_src,
            );
            try self.dev.ensureImage(
                &self.overlay_image,
                self.swap.extent.width,
                self.swap.extent.height,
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

    return .{ .presented = try self.swap.present(&self.dev, image_index) };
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
    try vk.check("vkWaitForFences", self.dev.dfns.waitForFences(self.dev.device, 1, &fences, 1, std.math.maxInt(u64)));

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
    const r = self.dev.dfns.getQueryPoolResults(
        self.dev.device,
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
    self.gpu_ns = @intFromFloat(@as(f64, @floatFromInt(ticks)) * self.dev.timestamp_period);
    profile.count(.gpu_render_ns, self.gpu_ns);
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
    const d = self.dev.dfns;
    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(self.cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(self.cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));

    if (self.queries != vk.null_handle) {
        d.cmdResetQueryPool(self.cmd, self.queries, 0, 2);
        d.cmdWriteTimestamp(self.cmd, vk.PipelineStageFlags.top_of_pipe, self.queries, 0);
    }

    self.up.flushCopies(&self.dev, self.cmd);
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
    const d = self.dev.dfns;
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
    const d = self.dev.dfns;
    self.dev.transition(
        self.cmd,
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
    const d = self.dev.dfns;

    self.dev.transition(
        self.cmd,
        &self.scene_image,
        .general,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.shader_read,
    );

    self.recordOverlayLayer(overlay_used);

    self.dev.transition(
        self.cmd,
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

    self.swap.recordBlit(&self.dev, self.cmd, &self.present_image, image_index);
}

/// Upload the debug UI layer, when there is one.
///
/// Either way the image ends in a layout the compositor can read: its
/// descriptor is bound whether or not the shader is told to look at it.
fn recordOverlayLayer(self: *Gpu, overlay_used: bool) void {
    if (!overlay_used) {
        self.dev.transition(
            self.cmd,
            &self.overlay_image,
            .general,
            vk.PipelineStageFlags.top_of_pipe,
            vk.PipelineStageFlags.compute_shader,
            0,
            vk.AccessFlags.shader_read,
        );
        return;
    }

    self.dev.transition(
        self.cmd,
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
    self.dev.dfns.cmdCopyBufferToImage(
        self.cmd,
        self.up.overlay.handle,
        self.overlay_image.handle,
        .transfer_dst_optimal,
        1,
        &region,
    );
    self.dev.transition(
        self.cmd,
        &self.overlay_image,
        .general,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.transfer_write,
        vk.AccessFlags.shader_read,
    );
}

/// Copy the counter and pick buffers into the host-visible readback buffer,
/// laid out as `Counters.count` counters followed by four pick words.
fn recordReadback(self: *Gpu) void {
    const d = self.dev.dfns;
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
    const d = self.dev.dfns;
    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkResetFences", d.resetFences(self.dev.device, 1, &fences));

    const wait = [_]vk.Semaphore{self.swap.image_available};
    const wait_stage = [_]vk.Flags{vk.PipelineStageFlags.transfer};
    const signal = [_]vk.Semaphore{self.swap.render_finished};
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
    try vk.check("vkQueueSubmit", d.queueSubmit(self.dev.queue, 1, &info, self.fence));
    self.timed_once = true;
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
    _ = self.dev.dfns.waitForFences(self.dev.device, 1, &fences, 1, std.math.maxInt(u64));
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
    var host: Device.Buffer = .{};
    try self.dev.ensureBuffer(
        &host,
        bytes,
        vk.BufferUsageFlags.transfer_dst,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    defer self.dev.destroyBuffer(&host);

    const d = self.dev.dfns;
    const device = self.dev.device;
    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkWaitForFences", d.waitForFences(device, 1, &fences, 1, std.math.maxInt(u64)));
    try vk.check("vkResetFences", d.resetFences(device, 1, &fences));

    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(self.cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(self.cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));
    self.dev.transition(
        self.cmd,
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
    try vk.check("vkQueueSubmit", d.queueSubmit(self.dev.queue, 1, &info, self.fence));
    try vk.check("vkWaitForFences", d.waitForFences(device, 1, &fences, 1, std.math.maxInt(u64)));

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
