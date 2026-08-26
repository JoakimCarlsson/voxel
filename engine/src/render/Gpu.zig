//! The Vulkan renderer: one frame, from a packed `Scene` to a presented image.
//!
//! Single responsibility: driving a frame. Uploading the scene, sizing the
//! images, ordering the passes, submitting once and presenting. Everything it
//! drives lives in its own module; see `renderer.zig` for the seam this sits
//! under and what is above and below it.
//!
//! # What lives where
//!
//!   Device     loader, instance, surface, device, buffers, images, barriers
//!   Swapchain  presentation and the blit onto the acquired image
//!   Staging    the upload arena every device-local buffer is copied from
//!   Pipelines  descriptor layouts, sets and the two compute pipelines
//!   passes     recording the raymarch and composite dispatches
//!   Counters   the device counters and the timestamps around the passes
//!   offscreen  reading a rendered image back as CPU pixels
//!   Gpu        this file: uploads, images, the frame, presentation
//!
//! # Windowed and headless
//!
//! `open` with no surface builds a device with no swapchain and no present
//! queue requirement. `draw` then renders offscreen only, and `readScene`
//! copies the result back. This is the path `make bench` takes, and the only
//! one that works without a display.
//!
//! # Several views
//!
//! `draw` renders every submitted view in order into one scene image and
//! presents the last. A second view therefore costs a full raymarching pass and
//! resizes the shared image if its resolution differs; see `renderer.zig`.
//!
//! # One frame in flight
//!
//! `draw` waits on the previous frame's fence before recording the next, so
//! code here may assume no frame is in flight: descriptor sets are rewritten
//! every frame without double buffering, a buffer may be reallocated the moment
//! the scene outgrows it, and the counter readback is valid without a per-frame
//! ring.
//!
//! # Readbacks
//!
//! One thing travels back from the GPU each frame, one frame late: the ray,
//! DDA-step and chunk-lookup counters, present only in a build with
//! `-Dprofile=true`. See `Counters.zig`.
//!
//! Nothing else is read back during a frame; what a ray hits is answered on the
//! CPU by `physics/query.zig`. `readScene` is an offline capture, not part of
//! the loop.
//!
//! # Errors
//!
//! `error.VulkanCall` carries no detail by itself. `vk.lastFailure` names the
//! call and result behind the most recent one, and `describeError` formats
//! that for a user.
//!
//! # Over 400 lines
//!
//! It is one responsibility spread over a long sequence: bring-up, teardown,
//! the upload, the record and the submit are the steps of a single frame, and
//! each reads the field the previous one wrote. The three parts that are not
//! that sequence -- the passes, the counters and the readback -- are their own
//! modules. Splitting the rest further would move fields away from the only
//! code that touches them.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const profile = @import("../core/profile.zig");
const vk = @import("vk.zig");
const view = @import("view.zig");
const offscreen = @import("offscreen.zig");
const passes = @import("passes.zig");
const Counters = @import("Counters.zig");
const Device = @import("Device.zig");
const Layer = @import("Layer.zig");
const Pipelines = @import("Pipelines.zig");
const Scene = @import("Scene.zig");
const Staging = @import("Staging.zig");
const Swapchain = @import("Swapchain.zig");

const Gpu = @This();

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

/// Result of one `draw`.
pub const Frame = struct {
    /// False when nothing was presented, which happens while the window is
    /// minimised, on a headless device, or while the swapchain is being
    /// rebuilt. The scene was still rendered; only presentation was skipped.
    presented: bool,
};

gpa: std.mem.Allocator,
dev: Device,
swap: Swapchain,
up: Staging,
pipelines: Pipelines,
counters: Counters,

cmd_pool: vk.CommandPool = vk.null_handle,
cmd: *vk.CommandBuffer = undefined,
/// Signalled when the submitted frame completes.
///
/// Created already signalled, so the first frame's wait needs no special case.
fence: vk.Fence = vk.null_handle,
/// False until a frame has been submitted, so the first frame does not harvest
/// readbacks that were never written.
submitted_once: bool = false,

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
buf_bvh_nodes: Device.Buffer = .{},
buf_bvh_order: Device.Buffer = .{},

/// Bodies and BVH nodes in the last uploaded scene, as `passes` needs them.
counts: passes.SceneCounts = .{ .bodies = 0, .bvh_nodes = 0 },
/// Topology signature of the last uploaded voxel arrays, so the megabytes are
/// re-sent only when a carve or a collapse actually changed them.
uploaded_signature: u64 = 0,
/// False until the voxel buffers hold anything at all.
uploaded_any: bool = false,
/// False until the material appearance table has been sent. It is comptime
/// data, so once is all it ever needs.
uploaded_materials: bool = false,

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
        .pipelines = .{},
        .counters = .{ .enabled = opts.counters },
    };

    try self.createCommandResources();
    self.pipelines = try Pipelines.init(&self.dev, opts.counters);
    self.counters = try Counters.init(&self.dev, opts.counters);
    self.swap = try Swapchain.init(&self.dev, opts.vsync);
    return self;
}

pub fn close(self: *Gpu) void {
    self.dev.waitIdle();

    self.up.deinit(&self.dev);
    for ([_]*Device.Buffer{
        &self.buf_bodies,    &self.buf_chunk_index, &self.buf_mips,
        &self.buf_rows,      &self.buf_mats,        &self.buf_materials,
        &self.buf_bvh_nodes, &self.buf_bvh_order,
    }) |b| self.dev.destroyBuffer(b);
    for ([_]*Device.Img{ &self.scene_image, &self.present_image, &self.overlay_image }) |i| {
        self.dev.destroyImage(i);
    }

    self.counters.deinit(&self.dev);
    self.pipelines.deinit(&self.dev);

    const d = self.dev.dfns;
    if (self.fence != vk.null_handle) d.destroyFence(self.dev.device, self.fence, null);
    if (self.cmd_pool != vk.null_handle) d.destroyCommandPool(self.dev.device, self.cmd_pool, null);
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
}

// -- the frame ---------------------------------------------------------------

/// Render every view in `views` and, when this renderer has a surface, present
/// the last.
///
///   views:   at least one; each carries its camera, settings and resolution
///   overlay: UI layer at client resolution, or null for none
///
/// Waits for the previous frame first, then harvests that frame's readbacks.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn draw(
    self: *Gpu,
    scene: *Scene,
    views: []const view.View,
    overlay: ?*const Layer,
) Error!Frame {
    std.debug.assert(views.len > 0);
    for (views) |v| profile.count(.pixels, @as(u64, v.width) * v.height);
    try self.awaitPreviousFrame();

    const zone = profile.begin(.render);
    defer zone.end();

    try self.uploadScene(scene);

    var image_index: u32 = 0;
    var present = false;
    if (self.dev.presents()) {
        present = try self.swap.acquire(&self.dev, &image_index);
        if (present) try self.ensurePresentImages();
    }

    const overlay_used = present and overlay != null and
        overlay.?.width == self.overlay_image.width and
        overlay.?.height == self.overlay_image.height;
    if (overlay_used) try self.stageOverlay(overlay.?);

    try self.record(views, present, image_index, overlay_used);
    try self.submit(present);
    if (!present) return .{ .presented = false };

    return .{ .presented = try self.swap.present(&self.dev, image_index) };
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
    if (!self.submitted_once) return;
    self.counters.harvest(&self.dev);
    self.submitted_once = false;
}

/// Copy the rendered scene image back to CPU memory as `0x00RRGGBB` pixels.
///
/// `dst` must hold `width * height` pixels of the last rendered size. Blocks
/// until the GPU is idle, so this is for tests and offline capture, not the
/// frame loop. See `offscreen.zig`.
///
/// Errors: `error.VulkanCall`, `error.OutOfMemory`.
pub fn readScene(self: *Gpu, dst: []u32) Error!void {
    try offscreen.readImage(&self.dev, self.cmd, self.fence, &self.scene_image, dst);
}

/// Block until the submitted frame completes, then harvest its readbacks.
///
/// Charged to the `present` zone, not `render`: with vsync on this wait is the
/// display's pace rather than the renderer's.
fn awaitPreviousFrame(self: *Gpu) Error!void {
    const zone = profile.begin(.present);
    defer zone.end();

    const fences = [_]vk.Fence{self.fence};
    try vk.check("vkWaitForFences", self.dev.dfns.waitForFences(self.dev.device, 1, &fences, 1, std.math.maxInt(u64)));
    if (!self.submitted_once) return;
    self.counters.harvest(&self.dev);
}

fn ensurePresentImages(self: *Gpu) Error!void {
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

fn record(
    self: *Gpu,
    views: []const view.View,
    present: bool,
    image_index: u32,
    overlay_used: bool,
) Error!void {
    const d = self.dev.dfns;
    try vk.check("vkResetCommandBuffer", d.resetCommandBuffer(self.cmd, 0));
    try vk.check("vkBeginCommandBuffer", d.beginCommandBuffer(self.cmd, &.{
        .flags = vk.CommandBufferUsageFlags.one_time_submit,
    }));

    self.counters.recordFrameStart(&self.dev, self.cmd);
    self.up.flushCopies(&self.dev, self.cmd);
    self.counters.recordReset(&self.dev, self.cmd);

    for (views) |v| {
        try self.dev.ensureImage(
            &self.scene_image,
            v.width,
            v.height,
            vk.ImageUsageFlags.storage | vk.ImageUsageFlags.transfer_src,
        );
        self.pipelines.writeRaymarch(&self.dev, self.scene_image.view, self.sceneBuffers());
        passes.raymarch(&self.dev, self.cmd, &self.pipelines, &self.scene_image, v, self.counts);
    }

    if (present) {
        self.pipelines.writeComposite(
            &self.dev,
            self.scene_image.view,
            self.overlay_image.view,
            self.present_image.view,
        );
        passes.composite(
            &self.dev,
            self.cmd,
            &self.pipelines,
            &self.swap,
            &self.up,
            .{
                .scene = &self.scene_image,
                .overlay = &self.overlay_image,
                .present = &self.present_image,
            },
            overlay_used,
            image_index,
        );
    }

    self.counters.recordCopy(&self.dev, self.cmd);
    self.counters.recordFrameEnd(&self.dev, self.cmd);
    try vk.check("vkEndCommandBuffer", d.endCommandBuffer(self.cmd));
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
    self.submitted_once = true;
}

// -- uploads -----------------------------------------------------------------

/// Copy the scene into device memory.
///
/// Transforms move every frame and voxels rarely do, and `Scene.signature`
/// covers exactly the second, so comparing it here is what keeps a still scene
/// from re-sending its whole voxel set sixty times a second. The material
/// appearance table goes once and never again.
///
/// The body BVH goes every frame beside the transforms it is built over: 32
/// bytes per node and 4 per body, so at most 288 kB at `config.budget.bodies`
/// bodies.
fn uploadScene(self: *Gpu, scene: *Scene) Error!void {
    const storage = vk.BufferUsageFlags.storage_buffer;
    self.counts.bodies = @intCast(scene.bodies.items.len);
    try self.up.stage(&self.dev, &self.buf_bodies, std.mem.sliceAsBytes(scene.bodies.items), storage);

    self.counts.bvh_nodes = scene.tree.nodeCount();
    try self.up.stage(&self.dev, &self.buf_bvh_nodes, std.mem.sliceAsBytes(scene.tree.nodes.items), storage);
    try self.up.stage(&self.dev, &self.buf_bvh_order, std.mem.sliceAsBytes(scene.tree.order.items), storage);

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

/// The scene buffers in `raymarch.comp`'s binding order.
fn sceneBuffers(self: *const Gpu) [Pipelines.raymarch_buffer_count]vk.Buffer {
    return .{
        self.buf_bodies.handle,
        self.buf_chunk_index.handle,
        self.buf_mips.handle,
        self.buf_rows.handle,
        self.buf_mats.handle,
        self.counters.buffer.handle,
        self.buf_materials.handle,
        self.buf_bvh_nodes.handle,
        self.buf_bvh_order.handle,
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "an error with no Vulkan context still describes itself" {
    var buf: [128]u8 = undefined;
    try testing.expectEqualStrings("OutOfMemory", describeError(error.OutOfMemory, &buf));
}

test "every frame path compiles without a driver to call it" {
    _ = &open;
    _ = &close;
    _ = &draw;
    _ = &finish;
    _ = &readScene;
    _ = &record;
    _ = &submit;
    _ = &uploadScene;
    _ = &stageOverlay;
    _ = &ensurePresentImages;
    _ = &awaitPreviousFrame;
    _ = &createCommandResources;
}
