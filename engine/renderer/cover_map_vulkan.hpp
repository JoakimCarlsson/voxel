#pragma once

#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class CoverMapVulkan final {
  public:
    CoverMapVulkan(vk::Device device, VmaAllocator_T* allocator,
                   vk::DescriptorSetLayout frame_layout);
    ~CoverMapVulkan();
    CoverMapVulkan(const CoverMapVulkan&) = delete;
    CoverMapVulkan& operator=(const CoverMapVulkan&) = delete;

    void prepare(vk::CommandBuffer command_buffer);
    void record_cover(vk::CommandBuffer command_buffer,
                      vk::DescriptorSet frame_set);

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
    vk::Pipeline cover_pipeline_{};
    bool prepared_{};
};

} // namespace voxel
