#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/render_targets_vulkan.hpp"
#include "renderer/voxel_constants.hpp"

#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class WeatherVulkan final {
  public:
    WeatherVulkan(vk::Device device, VmaAllocator_T* allocator,
                  vk::DescriptorSetLayout frame_layout,
                  vk::Format depth_format);
    ~WeatherVulkan();
    WeatherVulkan(const WeatherVulkan&) = delete;
    WeatherVulkan& operator=(const WeatherVulkan&) = delete;

    void prepare(vk::CommandBuffer command_buffer);
    void record_cover(vk::CommandBuffer command_buffer,
                      vk::DescriptorSet frame_set);
    void record_precipitation(const OffscreenContext& context,
                              const RenderTargetsVulkan& targets,
                              vk::DescriptorSet frame_set, std::uint32_t drops);

    [[nodiscard]] vk::ImageView cover_view() const noexcept {
        return cover_view_;
    }

  private:
    void cleanup() noexcept;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    VkImage cover_image_{};
    VmaAllocation_T* cover_allocation_{};
    vk::ImageView cover_view_{};
    vk::PipelineLayout cover_layout_{};
    vk::PipelineLayout draw_layout_{};
    vk::Pipeline cover_pipeline_{};
    vk::Pipeline draw_pipeline_{};
    bool prepared_{};
};

} // namespace voxel
