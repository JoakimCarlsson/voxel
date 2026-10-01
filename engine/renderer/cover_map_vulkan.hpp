#pragma once

#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

/** Owns the cover map storage image and the compute pipeline that fills it each
 * frame. */
class CoverMapVulkan final {
  public:
    /** @brief Creates the cover image, its view and the compute pipeline;
     * cleans up and rethrows on failure. */
    CoverMapVulkan(vk::Device device, VmaAllocator_T* allocator,
                   vk::DescriptorSetLayout frame_layout);
    /** @brief Releases the pipeline, layout, view and image. */
    ~CoverMapVulkan();
    /** Not copyable: owns Vulkan handles. */
    CoverMapVulkan(const CoverMapVulkan&) = delete;
    /** Not copy-assignable: owns Vulkan handles. */
    CoverMapVulkan& operator=(const CoverMapVulkan&) = delete;

    /** @brief Transitions the cover image to the general layout once; later
     * calls do nothing. */
    void prepare(vk::CommandBuffer command_buffer);
    /** @brief Records the cover compute dispatch and a barrier that makes its
     * writes visible to later shader stages. */
    void record_cover(vk::CommandBuffer command_buffer,
                      vk::DescriptorSet frame_set);

    /** @brief View of the cover image. */
    [[nodiscard]] vk::ImageView cover_view() const noexcept {
        return cover_view_;
    }

  private:
    /** @brief Destroys every owned Vulkan object that exists and nulls the
     * handles. */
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
