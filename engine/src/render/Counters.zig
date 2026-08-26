//! The device-side counters and the timestamps around the passes.
//!
//! Single responsibility: the only thing that travels back from the GPU each
//! frame. It owns the counter buffer the shader adds to, the host-visible
//! buffer it is copied into, and the timestamp query pool, and it is the only
//! place that feeds `profile` from device memory.
//!
//! Depends downwards only, on `Device`, `profile` and `vk`.
//!
//! # One frame behind
//!
//! The values harvested describe the frame *before* the one being recorded.
//! Code that needs them to line up with the current world -- a measurement
//! window closing, a test -- must wait for the submitted frame first; see
//! `Gpu.finish`.
//!
//! # Compiled out
//!
//! Without the per-ray counters, `recordReset` and `recordCopy` are no-ops
//! costing neither a barrier nor a copy, and `harvest` feeds nothing. The
//! timestamps are independent of that switch and are recorded whenever the
//! queue can time anything.
//!
//! Allocation: two Vulkan buffers and one query pool, fixed size, created once.
//! Thread safety: none.
const std = @import("std");
const profile = @import("../core/profile.zig");
const vk = @import("vk.zig");
const Device = @import("Device.zig");

const Counters = @This();

/// Counter slots in the shader's `counters` buffer. Order is part of the
/// contract with `raymarch.comp`.
pub const Slot = enum(u32) {
    rays_primary,
    rays_shadow,
    dda_steps,
    chunk_lookups,
    aabb_tests,

    pub const count = @typeInfo(Slot).@"enum".fields.len;
};

pub const Error = vk.Error;

/// Whether the shader was built with the counters in it.
enabled: bool,
/// Device-local buffer the shader adds into.
buffer: Device.Buffer = .{},
/// Host-visible copy of `buffer`, written by `recordCopy`.
readback: Device.Buffer = .{},
/// Timestamp pool, `null_handle` when the queue cannot time anything.
queries: vk.QueryPool = vk.null_handle,
/// GPU nanoseconds spent in the passes of the most recently harvested frame.
gpu_ns: u64 = 0,

/// Create the counter buffers and, where the device supports it, the timestamp
/// pool.
///
/// Sizes are fixed by the shader's interface rather than by the scene, so
/// unlike every other buffer in the renderer these are created once and never
/// grow.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn init(dev: *Device, enabled: bool) Error!Counters {
    var self: Counters = .{ .enabled = enabled };
    errdefer self.deinit(dev);

    const device_storage = vk.BufferUsageFlags.storage_buffer |
        vk.BufferUsageFlags.transfer_src | vk.BufferUsageFlags.transfer_dst;
    const host_visible = vk.MemoryPropertyFlags.host_visible |
        vk.MemoryPropertyFlags.host_coherent;

    try dev.ensureBuffer(
        &self.buffer,
        Slot.count * @sizeOf(u32),
        device_storage,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    try dev.ensureBuffer(
        &self.readback,
        Slot.count * @sizeOf(u32),
        vk.BufferUsageFlags.transfer_dst,
        host_visible,
        true,
    );

    if (dev.timestamp_period > 0) {
        const info = vk.QueryPoolCreateInfo{ .query_type = .timestamp, .query_count = 2 };
        try vk.check("vkCreateQueryPool", dev.dfns.createQueryPool(dev.device, &info, null, &self.queries));
    }
    return self;
}

pub fn deinit(self: *Counters, dev: *Device) void {
    dev.destroyBuffer(&self.buffer);
    dev.destroyBuffer(&self.readback);
    if (self.queries != vk.null_handle) dev.dfns.destroyQueryPool(dev.device, self.queries, null);
    self.queries = vk.null_handle;
}

/// Zero the counter buffer, which the shader only ever adds to.
///
/// Records nothing when the counters are compiled out.
pub fn recordReset(self: *const Counters, dev: *Device, cmd: *vk.CommandBuffer) void {
    if (!self.enabled) return;
    const d = dev.dfns;
    d.cmdFillBuffer(cmd, self.buffer.handle, 0, Slot.count * @sizeOf(u32), 0);
    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.transfer_write,
        .dst_access_mask = vk.AccessFlags.shader_read | vk.AccessFlags.shader_write,
    }};
    d.cmdPipelineBarrier(
        cmd,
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

/// Copy the counter buffer into the host-visible readback buffer.
///
/// Records nothing when the counters are compiled out.
pub fn recordCopy(self: *const Counters, dev: *Device, cmd: *vk.CommandBuffer) void {
    if (!self.enabled) return;
    const d = dev.dfns;
    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.shader_write,
        .dst_access_mask = vk.AccessFlags.transfer_read,
    }};
    d.cmdPipelineBarrier(
        cmd,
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

    const region = [_]vk.BufferCopy{.{
        .src_offset = 0,
        .dst_offset = 0,
        .size = Slot.count * @sizeOf(u32),
    }};
    d.cmdCopyBuffer(cmd, self.buffer.handle, self.readback.handle, 1, &region);
}

/// Reset the query pool and stamp the top of the frame.
pub fn recordFrameStart(self: *const Counters, dev: *Device, cmd: *vk.CommandBuffer) void {
    if (self.queries == vk.null_handle) return;
    dev.dfns.cmdResetQueryPool(cmd, self.queries, 0, 2);
    dev.dfns.cmdWriteTimestamp(cmd, vk.PipelineStageFlags.top_of_pipe, self.queries, 0);
}

/// Stamp the bottom of the frame.
pub fn recordFrameEnd(self: *const Counters, dev: *Device, cmd: *vk.CommandBuffer) void {
    if (self.queries == vk.null_handle) return;
    dev.dfns.cmdWriteTimestamp(cmd, vk.PipelineStageFlags.bottom_of_pipe, self.queries, 1);
}

/// Feed the completed frame's counters and GPU time into the profiler.
///
/// The caller must have waited for that frame; nothing here blocks.
pub fn harvest(self: *Counters, dev: *Device) void {
    self.harvestCounters();
    self.harvestTimestamps(dev);
}

fn harvestCounters(self: *Counters) void {
    if (!self.enabled) return;
    const raw = self.readback.mapped orelse return;
    const words: [*]const u32 = @ptrCast(@alignCast(raw));
    profile.countFine(.rays_primary, words[@intFromEnum(Slot.rays_primary)]);
    profile.countFine(.rays_shadow, words[@intFromEnum(Slot.rays_shadow)]);
    profile.countFine(.dda_steps, words[@intFromEnum(Slot.dda_steps)]);
    profile.countFine(.chunk_lookups, words[@intFromEnum(Slot.chunk_lookups)]);
    profile.countFine(.aabb_tests, words[@intFromEnum(Slot.aabb_tests)]);
}

fn harvestTimestamps(self: *Counters, dev: *Device) void {
    if (self.queries == vk.null_handle) return;
    var stamps: [2]u64 = .{ 0, 0 };
    const r = dev.dfns.getQueryPoolResults(
        dev.device,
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
    self.gpu_ns = @intFromFloat(@as(f64, @floatFromInt(ticks)) * dev.timestamp_period);
    profile.count(.gpu_render_ns, self.gpu_ns);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "counter slots match the C_ constants hardcoded in raymarch.comp" {
    try testing.expectEqual(@as(u32, 0), @intFromEnum(Slot.rays_primary));
    try testing.expectEqual(@as(u32, 1), @intFromEnum(Slot.rays_shadow));
    try testing.expectEqual(@as(u32, 2), @intFromEnum(Slot.dda_steps));
    try testing.expectEqual(@as(u32, 3), @intFromEnum(Slot.chunk_lookups));
    try testing.expectEqual(@as(u32, 4), @intFromEnum(Slot.aabb_tests));
    try testing.expectEqual(@as(usize, 5), Slot.count);
}

test "every counter path compiles without a driver to call it" {
    _ = &init;
    _ = &deinit;
    _ = &recordReset;
    _ = &recordCopy;
    _ = &recordFrameStart;
    _ = &recordFrameEnd;
    _ = &harvest;
    _ = &harvestCounters;
    _ = &harvestTimestamps;
}
