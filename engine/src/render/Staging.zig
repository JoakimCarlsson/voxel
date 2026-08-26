//! The upload arena: one host-visible buffer everything device-local is copied
//! from, plus the queue of copies waiting to be recorded.
//!
//! # How a frame uploads
//!
//! `stage` writes the bytes into the arena and remembers where they went;
//! `flushCopies` records every remembered copy into the command buffer and
//! returns `used` to zero. The arena may only be rewritten once the frame that
//! read it has had its fence waited on.
//!
//! The arena grows by half again and never shrinks, so a scene that settles at a
//! size stops reallocating.
//!
//! `overlay` is not part of the queue: it is copied to an image, not a buffer.
//!
//! Allocation: `stage` may allocate, both on the device and for the queue.
//!
//! Thread safety: none.
const std = @import("std");
const vk = @import("vk.zig");
const Device = @import("Device.zig");

const Staging = @This();

pub const Error = vk.Error;

/// One queued buffer-to-buffer copy out of the arena.
const Copy = struct {
    dst: vk.Buffer,
    src_offset: vk.DeviceSize,
    size: vk.DeviceSize,
};

buffer: Device.Buffer = .{},
/// Bytes of `buffer` written since the last flush.
used: vk.DeviceSize = 0,
pending: std.ArrayList(Copy) = .empty,

/// Host-visible source for the debug UI layer, copied to an image not a buffer.
overlay: Device.Buffer = .{},

pub fn deinit(self: *Staging, dev: *Device) void {
    self.pending.deinit(dev.gpa);
    dev.destroyBuffer(&self.buffer);
    dev.destroyBuffer(&self.overlay);
    self.* = .{};
}

/// Queue `data` for copying into `dst`, growing both `dst` and the arena as
/// needed.
///
///   usage: what `dst` is used for, beyond being a transfer destination
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn stage(
    self: *Staging,
    dev: *Device,
    dst: *Device.Buffer,
    data: []const u8,
    usage: vk.Flags,
) Error!void {
    try dev.ensureBuffer(
        dst,
        @max(data.len, 4),
        usage | vk.BufferUsageFlags.transfer_dst,
        vk.MemoryPropertyFlags.device_local,
        false,
    );
    if (data.len == 0) return;

    const offset = std.mem.alignForward(vk.DeviceSize, self.used, 16);
    try self.grow(dev, offset + data.len);
    @memcpy(self.buffer.bytes()[@intCast(offset)..][0..data.len], data);
    self.used = offset + data.len;
    try self.pending.append(dev.gpa, .{
        .dst = dst.handle,
        .src_offset = offset,
        .size = data.len,
    });
}

/// Host-visible bytes to write the debug UI layer into, sized to `len`.
///
/// Valid until the next call. Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn overlayBytes(self: *Staging, dev: *Device, len: usize) Error![]u8 {
    try dev.ensureBuffer(
        &self.overlay,
        len,
        vk.BufferUsageFlags.transfer_src,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    return self.overlay.bytes()[0..len];
}

/// Record every queued copy into `cmd`, then empty the queue and the arena.
///
/// Ends with a barrier making the writes visible to the compute shaders that
/// read them.
pub fn flushCopies(self: *Staging, dev: *Device, cmd: *vk.CommandBuffer) void {
    if (self.pending.items.len == 0) return;
    for (self.pending.items) |c| {
        const region = [_]vk.BufferCopy{.{ .src_offset = c.src_offset, .dst_offset = 0, .size = c.size }};
        dev.dfns.cmdCopyBuffer(cmd, self.buffer.handle, c.dst, 1, &region);
    }
    self.pending.clearRetainingCapacity();
    self.used = 0;

    const barrier = [_]vk.MemoryBarrier{.{
        .src_access_mask = vk.AccessFlags.transfer_write,
        .dst_access_mask = vk.AccessFlags.shader_read,
    }};
    dev.dfns.cmdPipelineBarrier(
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

/// Grow the arena to `need` bytes, preserving what has already been written.
fn grow(self: *Staging, dev: *Device, need: vk.DeviceSize) Error!void {
    if (self.buffer.size >= need and self.buffer.handle != vk.null_handle) return;

    const old = self.buffer;
    var fresh: Device.Buffer = .{};
    self.buffer = .{};
    try dev.ensureBuffer(
        &fresh,
        need,
        vk.BufferUsageFlags.transfer_src,
        vk.MemoryPropertyFlags.host_visible | vk.MemoryPropertyFlags.host_coherent,
        true,
    );
    if (old.mapped != null and self.used > 0) {
        @memcpy(fresh.bytes()[0..@intCast(self.used)], old.bytes()[0..@intCast(self.used)]);
    }
    var stale = old;
    dev.destroyBuffer(&stale);
    self.buffer = fresh;
}

// -- tests -------------------------------------------------------------------

test "every device-only path compiles without a driver to call it" {
    _ = &deinit;
    _ = &stage;
    _ = &overlayBytes;
    _ = &flushCopies;
    _ = &grow;
}
