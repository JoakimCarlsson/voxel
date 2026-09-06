#pragma once

#include "core/debug_lines.hpp"
#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"

#include <cstdint>
#include <span>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;

namespace voxel {

inline constexpr std::uint32_t max_debug_vertices = 1U << 18U;

class DebugPassVulkan final {
  public:
    DebugPassVulkan(const RendererVulkanInterop& renderer,
                    vk::DescriptorSetLayout frame_layout);
    ~DebugPassVulkan();

    DebugPassVulkan(const DebugPassVulkan&) = delete;
    DebugPassVulkan& operator=(const DebugPassVulkan&) = delete;

    void upload(std::span<const DebugVertex> vertices);
    void record(const RecordContext& context, vk::DescriptorSet frame_set);

    [[nodiscard]] std::uint32_t vertex_count() const noexcept {
        return vertex_count_;
    }

  private:
    void cleanup() noexcept;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    HostBuffer vertices_{};
    std::uint32_t vertex_count_{};
    vk::Format color_format_{vk::Format::eUndefined};
    vk::Format depth_format_{vk::Format::eUndefined};
};

} // namespace voxel
