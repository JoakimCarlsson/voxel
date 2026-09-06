#include "renderer/debug_renderer_vulkan.hpp"

#include "core/profiling.hpp"
#include "drivers/vulkan/profiling_vulkan.hpp"
#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <algorithm>
#include <array>

namespace voxel {

DebugPassVulkan::DebugPassVulkan(const RendererVulkanInterop& renderer,
                                 vk::DescriptorSetLayout frame_layout)
    : device_{renderer.device}, allocator_{renderer.allocator} {
    try {
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, frame_layout});
        vertices_ = create_host_buffer(allocator_,
                                       max_debug_vertices * sizeof(DebugVertex),
                                       vk::BufferUsageFlagBits::eVertexBuffer);
    } catch (...) {
        cleanup();
        throw;
    }
}

DebugPassVulkan::~DebugPassVulkan() {
    cleanup();
}

void DebugPassVulkan::cleanup() noexcept {
    destroy_host_buffer(allocator_, vertices_);
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
}

void DebugPassVulkan::upload(std::span<const DebugVertex> vertices) {
    const auto count = static_cast<std::uint32_t>(
        std::min<std::size_t>(vertices.size(), max_debug_vertices));
    vertex_count_ = count - (count % 2);
    if (vertex_count_ == 0) {
        return;
    }
    write_host_buffer(allocator_, vertices_, vertices.data(),
                      static_cast<VkDeviceSize>(vertex_count_) *
                          sizeof(DebugVertex));
}

void DebugPassVulkan::record(const RecordContext& context,
                             vk::DescriptorSet frame_set) {
    if (vertex_count_ == 0) {
        return;
    }
    VOXEL_PROFILE_FUNCTION;
    VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler,
                           static_cast<VkCommandBuffer>(context.command_buffer),
                           "debug lines");
    if (!pipeline_ || color_format_ != context.color_format ||
        depth_format_ != context.depth_format) {
        if (pipeline_) {
            device_.destroyPipeline(pipeline_);
            pipeline_ = nullptr;
        }
        const std::array color_formats{context.color_format};
        pipeline_ = create_line_pipeline(
            device_,
            LinePipelineDesc{layout_, shaders::debug_vert, shaders::debug_frag,
                             color_formats, context.depth_format});
        color_format_ = context.color_format;
        depth_format_ = context.depth_format;
    }

    const vk::CommandBuffer command_buffer = context.command_buffer;
    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline_);
    command_buffer.setViewport(
        0, vk::Viewport{0.0F, 0.0F, static_cast<float>(context.extent.width),
                        static_cast<float>(context.extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, vk::Rect2D{{0, 0}, context.extent});
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics, layout_,
                                      0, frame_set, {});
    command_buffer.bindVertexBuffers(0, vk::Buffer{vertices_.buffer},
                                     vk::DeviceSize{0});
    command_buffer.draw(vertex_count_, 1, 0, 0);
}

} // namespace voxel
