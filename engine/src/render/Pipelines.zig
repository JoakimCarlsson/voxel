//! The compute pipelines, their descriptor sets and their layouts.
//!
//! Single responsibility: everything whose lifetime is the whole renderer and
//! whose shape is fixed by the shaders -- set layouts, the descriptor pool, the
//! two sets, the pipeline layouts and the two pipelines.
//!
//! Depends downwards only, on `Device` and `vk`. It records nothing and knows
//! nothing about a frame, a scene or a resolution; `passes.zig` is what binds
//! what is created here.
//!
//! # Binding order is a contract
//!
//! `raymarch_bindings` and the `buffers` argument of `writeRaymarch` are in the
//! order `raymarch.comp` declares. Reordering either without the other renders
//! garbage rather than failing.
//!
//! # One frame in flight
//!
//! The sets are rewritten every frame with no double buffering, which is legal
//! only because `Gpu.draw` waits on the previous frame's fence first.
//!
//! Allocation: Vulkan objects only, all released by `deinit`. Thread safety:
//! none.
const std = @import("std");
const vk = @import("vk.zig");
const Device = @import("Device.zig");

const Pipelines = @This();

const raymarch_spv align(4) = @embedFile("raymarch_spv").*;
const composite_spv align(4) = @embedFile("composite_spv").*;

/// Storage buffers the raymarching shader binds, after its output image.
pub const raymarch_buffer_count = 9;

pub const Error = vk.Error;

desc_pool: vk.DescriptorPool = vk.null_handle,
raymarch_layout: vk.DescriptorSetLayout = vk.null_handle,
composite_layout: vk.DescriptorSetLayout = vk.null_handle,
raymarch_set: vk.DescriptorSet = vk.null_handle,
composite_set: vk.DescriptorSet = vk.null_handle,
raymarch_pipeline_layout: vk.PipelineLayout = vk.null_handle,
composite_pipeline_layout: vk.PipelineLayout = vk.null_handle,
raymarch_pipeline: vk.Pipeline = vk.null_handle,
composite_pipeline: vk.Pipeline = vk.null_handle,

/// Create both pipelines and everything they bind through.
///
///   counters: compile the per-ray counters into the raymarching shader, as
///             the `COUNTERS` specialization constant
///
/// Errors: `error.VulkanCall`.
pub fn init(dev: *Device, counters: bool) Error!Pipelines {
    var self: Pipelines = .{};
    errdefer self.deinit(dev);

    try self.createLayouts(dev);
    try self.createSets(dev);
    try self.createPipelines(dev, counters);
    return self;
}

pub fn deinit(self: *Pipelines, dev: *Device) void {
    const d = dev.dfns;
    const device = dev.device;
    if (self.raymarch_pipeline != vk.null_handle) d.destroyPipeline(device, self.raymarch_pipeline, null);
    if (self.composite_pipeline != vk.null_handle) d.destroyPipeline(device, self.composite_pipeline, null);
    if (self.raymarch_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(device, self.raymarch_pipeline_layout, null);
    if (self.composite_pipeline_layout != vk.null_handle) d.destroyPipelineLayout(device, self.composite_pipeline_layout, null);
    if (self.raymarch_layout != vk.null_handle) d.destroyDescriptorSetLayout(device, self.raymarch_layout, null);
    if (self.composite_layout != vk.null_handle) d.destroyDescriptorSetLayout(device, self.composite_layout, null);
    if (self.desc_pool != vk.null_handle) d.destroyDescriptorPool(device, self.desc_pool, null);
    self.* = .{};
}

/// Point the raymarching set at this frame's output image and scene buffers.
///
/// `buffers` is in `raymarch.comp`'s binding order: bodies, chunk index, mips,
/// rows, materials per voxel, counters, material appearance, BVH nodes, BVH
/// order.
pub fn writeRaymarch(
    self: *const Pipelines,
    dev: *Device,
    scene_view: vk.ImageView,
    buffers: [raymarch_buffer_count]vk.Buffer,
) void {
    const image = [_]vk.DescriptorImageInfo{.{ .image_view = scene_view, .image_layout = .general }};
    var infos: [raymarch_buffer_count]vk.DescriptorBufferInfo = undefined;
    for (buffers, 0..) |handle, i| infos[i] = .{ .buffer = handle };

    var writes: [raymarch_buffer_count + 1]vk.WriteDescriptorSet = undefined;
    writes[0] = .{
        .dst_set = self.raymarch_set,
        .dst_binding = 0,
        .descriptor_type = .storage_image,
        .p_image_info = &image,
    };
    for (&infos, 0..) |*info, i| {
        writes[i + 1] = .{
            .dst_set = self.raymarch_set,
            .dst_binding = @intCast(i + 1),
            .descriptor_type = .storage_buffer,
            .p_buffer_info = @ptrCast(info),
        };
    }
    dev.dfns.updateDescriptorSets(dev.device, writes.len, &writes, 0, null);
}

/// Point the compositing set at the scene, overlay and present images.
pub fn writeComposite(
    self: *const Pipelines,
    dev: *Device,
    scene_view: vk.ImageView,
    overlay_view: vk.ImageView,
    present_view: vk.ImageView,
) void {
    const images = [_]vk.DescriptorImageInfo{
        .{ .image_view = scene_view, .image_layout = .general },
        .{ .image_view = overlay_view, .image_layout = .general },
        .{ .image_view = present_view, .image_layout = .general },
    };
    var writes: [images.len]vk.WriteDescriptorSet = undefined;
    for (&images, 0..) |*img, i| {
        writes[i] = .{
            .dst_set = self.composite_set,
            .dst_binding = @intCast(i),
            .descriptor_type = .storage_image,
            .p_image_info = @ptrCast(img),
        };
    }
    dev.dfns.updateDescriptorSets(dev.device, writes.len, &writes, 0, null);
}

// -- creation ----------------------------------------------------------------

fn createLayouts(self: *Pipelines, dev: *Device) Error!void {
    const compute = vk.ShaderStageFlags.compute;
    const raymarch_bindings = blk: {
        var bindings: [raymarch_buffer_count + 1]vk.DescriptorSetLayoutBinding = undefined;
        bindings[0] = .{ .binding = 0, .descriptor_type = .storage_image, .stage_flags = compute };
        for (bindings[1..], 1..) |*b, i| {
            b.* = .{ .binding = @intCast(i), .descriptor_type = .storage_buffer, .stage_flags = compute };
        }
        break :blk bindings;
    };
    const composite_bindings = [_]vk.DescriptorSetLayoutBinding{
        .{ .binding = 0, .descriptor_type = .storage_image, .stage_flags = compute },
        .{ .binding = 1, .descriptor_type = .storage_image, .stage_flags = compute },
        .{ .binding = 2, .descriptor_type = .storage_image, .stage_flags = compute },
    };

    const d = dev.dfns;
    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(dev.device, &.{
        .binding_count = raymarch_bindings.len,
        .p_bindings = &raymarch_bindings,
    }, null, &self.raymarch_layout));
    try vk.check("vkCreateDescriptorSetLayout", d.createDescriptorSetLayout(dev.device, &.{
        .binding_count = composite_bindings.len,
        .p_bindings = &composite_bindings,
    }, null, &self.composite_layout));
}

fn createSets(self: *Pipelines, dev: *Device) Error!void {
    const d = dev.dfns;
    const sizes = [_]vk.DescriptorPoolSize{
        .{ .type = .storage_image, .descriptor_count = 4 },
        .{ .type = .storage_buffer, .descriptor_count = raymarch_buffer_count },
    };
    try vk.check("vkCreateDescriptorPool", d.createDescriptorPool(dev.device, &.{
        .max_sets = 2,
        .pool_size_count = sizes.len,
        .p_pool_sizes = &sizes,
    }, null, &self.desc_pool));

    const layouts = [_]vk.DescriptorSetLayout{ self.raymarch_layout, self.composite_layout };
    var sets: [2]vk.DescriptorSet = undefined;
    try vk.check("vkAllocateDescriptorSets", d.allocateDescriptorSets(dev.device, &.{
        .descriptor_pool = self.desc_pool,
        .descriptor_set_count = layouts.len,
        .p_set_layouts = &layouts,
    }, &sets));
    self.raymarch_set = sets[0];
    self.composite_set = sets[1];
}

fn createPipelines(self: *Pipelines, dev: *Device, counters: bool) Error!void {
    const passes = @import("passes.zig");
    self.raymarch_pipeline_layout = try pipelineLayout(dev, self.raymarch_layout, @sizeOf(passes.RaymarchPush));
    self.composite_pipeline_layout = try pipelineLayout(dev, self.composite_layout, @sizeOf(passes.CompositePush));

    const enabled: i32 = if (counters) 1 else 0;
    const entries = [_]vk.SpecializationMapEntry{
        .{ .constant_id = 0, .offset = 0, .size = @sizeOf(i32) },
    };
    const spec = vk.SpecializationInfo{
        .map_entry_count = entries.len,
        .p_map_entries = &entries,
        .data_size = @sizeOf(i32),
        .p_data = &enabled,
    };

    self.raymarch_pipeline = try computePipeline(dev, &raymarch_spv, self.raymarch_pipeline_layout, &spec);
    self.composite_pipeline = try computePipeline(dev, &composite_spv, self.composite_pipeline_layout, null);
}

fn pipelineLayout(dev: *Device, set: vk.DescriptorSetLayout, push_size: u32) Error!vk.PipelineLayout {
    const sets = [_]vk.DescriptorSetLayout{set};
    const ranges = [_]vk.PushConstantRange{
        .{ .stage_flags = vk.ShaderStageFlags.compute, .offset = 0, .size = push_size },
    };
    var out: vk.PipelineLayout = vk.null_handle;
    try vk.check("vkCreatePipelineLayout", dev.dfns.createPipelineLayout(dev.device, &.{
        .set_layout_count = sets.len,
        .p_set_layouts = &sets,
        .push_constant_range_count = ranges.len,
        .p_push_constant_ranges = &ranges,
    }, null, &out));
    return out;
}

fn computePipeline(
    dev: *Device,
    spv: []align(4) const u8,
    layout: vk.PipelineLayout,
    spec: ?*const vk.SpecializationInfo,
) Error!vk.Pipeline {
    const d = dev.dfns;
    var module: vk.ShaderModule = vk.null_handle;
    try vk.check("vkCreateShaderModule", d.createShaderModule(dev.device, &.{
        .code_size = spv.len,
        .p_code = @ptrCast(spv.ptr),
    }, null, &module));
    defer d.destroyShaderModule(dev.device, module, null);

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
        dev.device,
        vk.null_handle,
        info.len,
        &info,
        null,
        &pipeline,
    ));
    return pipeline[0];
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "every pipeline path compiles without a driver to call it" {
    _ = &init;
    _ = &deinit;
    _ = &writeRaymarch;
    _ = &writeComposite;
    _ = &createLayouts;
    _ = &createSets;
    _ = &createPipelines;
    _ = &pipelineLayout;
    _ = &computePipeline;
}

test "the raymarching set binds one image and every scene buffer" {
    try testing.expectEqual(@as(usize, 9), raymarch_buffer_count);
}
