//! Recording the two compute passes, and the push constants they read.
//!
//! Single responsibility: turning a view and a set of resources into commands
//! in a command buffer. Nothing here creates or destroys anything, owns any
//! state, or decides when a pass should run -- `Gpu` does that.
//!
//! Depends downwards only, on `Device`, `Pipelines`, `Staging`, `Swapchain`,
//! `view` and `vk`.
//!
//! # The two passes
//!
//! `raymarch.comp` marches one ray per pixel of the render target and writes
//! the scene image. `composite.comp` upscales that to client resolution, blends
//! the debug UI layer over it and writes the present image, which `Swapchain`
//! blits to the acquired image. Nothing is rasterised: there is no render pass,
//! no framebuffer and no vertex data anywhere in this file.
//!
//! Allocation: none. Thread safety: none.
const std = @import("std");
const config = @import("../core/config.zig");
const vk = @import("vk.zig");
const view = @import("view.zig");
const Device = @import("Device.zig");
const Pipelines = @import("Pipelines.zig");
const Staging = @import("Staging.zig");
const Swapchain = @import("Swapchain.zig");

/// Workgroup edge, matching `local_size_x`/`local_size_y` in both shaders.
pub const group = 8;

/// Push constants `raymarch.comp` reads. Layout is a contract with the shader.
pub const RaymarchPush = extern struct {
    cam_pos: [4]f32,
    cam_fwd: [4]f32,
    cam_right: [4]f32,
    cam_up: [4]f32,
    dims: [4]u32,
    misc: [4]f32,
    bvh: [4]u32,
};

/// Push constants `composite.comp` reads. Layout is a contract with the shader.
pub const CompositePush = extern struct {
    dst: [4]u32,
    flags: [4]u32,
};

/// What the raymarching pass needs beyond the view it renders.
pub const SceneCounts = struct {
    /// Bodies in the last uploaded scene, which the shader loops over when it
    /// has no tree to walk.
    bodies: u32,
    /// Nodes in the last uploaded body BVH. Zero puts the shader on that loop.
    bvh_nodes: u32,
};

/// Dispatch the raymarcher over `target`, which must already be sized for `v`.
///
/// Transitions `target` to `general` and leaves it there holding the rendered
/// scene.
pub fn raymarch(
    dev: *Device,
    cmd: *vk.CommandBuffer,
    pipelines: *const Pipelines,
    target: *Device.Img,
    v: view.View,
    counts: SceneCounts,
) void {
    const d = dev.dfns;
    dev.transition(
        cmd,
        target,
        .general,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.compute_shader,
        0,
        vk.AccessFlags.shader_write,
    );

    const cam = v.camera;
    const b = cam.basis();
    const push = RaymarchPush{
        .cam_pos = .{ cam.pos.x, cam.pos.y, cam.pos.z, @tan(cam.fov * 0.5) },
        .cam_fwd = .{ b.forward.x, b.forward.y, b.forward.z, v.aspect() },
        .cam_right = .{ b.right.x, b.right.y, b.right.z, v.settings.max_distance },
        .cam_up = .{ b.up.x, b.up.y, b.up.z, v.settings.shadow_distance },
        .dims = .{ v.width, v.height, counts.bodies, v.settings.flags() },
        .misc = .{ config.voxel_size, 0, 0, 0 },
        .bvh = .{ counts.bvh_nodes, 0, 0, 0 },
    };
    const sets = [_]vk.DescriptorSet{pipelines.raymarch_set};
    d.cmdBindPipeline(cmd, .compute, pipelines.raymarch_pipeline);
    d.cmdBindDescriptorSets(cmd, .compute, pipelines.raymarch_pipeline_layout, 0, 1, &sets, 0, null);
    d.cmdPushConstants(
        cmd,
        pipelines.raymarch_pipeline_layout,
        vk.ShaderStageFlags.compute,
        0,
        @sizeOf(RaymarchPush),
        &push,
    );
    d.cmdDispatch(cmd, groups(v.width), groups(v.height), 1);
}

/// Upscale `scene` into `present`, blend `overlay` over it, and blit the result
/// onto the acquired swapchain image.
///
/// `overlay_used` false still binds the overlay image and leaves it in a layout
/// the compositor can read; the shader is simply told not to look at it.
pub fn composite(
    dev: *Device,
    cmd: *vk.CommandBuffer,
    pipelines: *const Pipelines,
    swap: *Swapchain,
    up: *const Staging,
    images: struct {
        scene: *Device.Img,
        overlay: *Device.Img,
        present: *Device.Img,
    },
    overlay_used: bool,
    image_index: u32,
) void {
    const d = dev.dfns;

    dev.transition(
        cmd,
        images.scene,
        .general,
        vk.PipelineStageFlags.compute_shader,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.shader_write,
        vk.AccessFlags.shader_read,
    );

    uploadOverlay(dev, cmd, up, images.overlay, overlay_used);

    dev.transition(
        cmd,
        images.present,
        .general,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.compute_shader,
        0,
        vk.AccessFlags.shader_write,
    );

    const push = CompositePush{
        .dst = .{
            images.present.width,
            images.present.height,
            images.scene.width,
            images.scene.height,
        },
        .flags = .{ if (overlay_used) 1 else 0, 0, 0, 0 },
    };
    const sets = [_]vk.DescriptorSet{pipelines.composite_set};
    d.cmdBindPipeline(cmd, .compute, pipelines.composite_pipeline);
    d.cmdBindDescriptorSets(cmd, .compute, pipelines.composite_pipeline_layout, 0, 1, &sets, 0, null);
    d.cmdPushConstants(
        cmd,
        pipelines.composite_pipeline_layout,
        vk.ShaderStageFlags.compute,
        0,
        @sizeOf(CompositePush),
        &push,
    );
    d.cmdDispatch(cmd, groups(images.present.width), groups(images.present.height), 1);

    swap.recordBlit(dev, cmd, images.present, image_index);
}

/// Number of workgroups needed to cover `extent` pixels.
pub fn groups(extent: u32) u32 {
    return (extent + group - 1) / group;
}

/// Copy the staged debug UI bytes into `overlay`, or just make it readable.
fn uploadOverlay(
    dev: *Device,
    cmd: *vk.CommandBuffer,
    up: *const Staging,
    overlay: *Device.Img,
    overlay_used: bool,
) void {
    if (!overlay_used) {
        dev.transition(
            cmd,
            overlay,
            .general,
            vk.PipelineStageFlags.top_of_pipe,
            vk.PipelineStageFlags.compute_shader,
            0,
            vk.AccessFlags.shader_read,
        );
        return;
    }

    dev.transition(
        cmd,
        overlay,
        .transfer_dst_optimal,
        vk.PipelineStageFlags.top_of_pipe,
        vk.PipelineStageFlags.transfer,
        0,
        vk.AccessFlags.transfer_write,
    );
    const region = [_]vk.BufferImageCopy{.{
        .image_subresource = .{ .aspect_mask = vk.ImageAspectFlags.color },
        .image_extent = .{ .width = overlay.width, .height = overlay.height, .depth = 1 },
    }};
    dev.dfns.cmdCopyBufferToImage(
        cmd,
        up.overlay.handle,
        overlay.handle,
        .transfer_dst_optimal,
        1,
        &region,
    );
    dev.transition(
        cmd,
        overlay,
        .general,
        vk.PipelineStageFlags.transfer,
        vk.PipelineStageFlags.compute_shader,
        vk.AccessFlags.transfer_write,
        vk.AccessFlags.shader_read,
    );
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

test "every recording path compiles without a driver to call it" {
    _ = &raymarch;
    _ = &composite;
    _ = &uploadOverlay;
}
