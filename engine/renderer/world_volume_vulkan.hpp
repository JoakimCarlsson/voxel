#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

struct VolumeImage {
    VkImage image{};
    VmaAllocation_T* allocation{};
    vk::ImageView view{};
    vk::Extent3D extent{};
    bool initialized{};
};

class WorldVolumeVulkan final {
  public:
    static constexpr vk::Format format = vk::Format::eR32Uint;
    static constexpr std::uint32_t level_count = 3;

    WorldVolumeVulkan(vk::Device device, VmaAllocator_T* allocator);
    ~WorldVolumeVulkan();

    void create_pipelines(vk::DescriptorSetLayout frame_layout);

    WorldVolumeVulkan(const WorldVolumeVulkan&) = delete;
    WorldVolumeVulkan& operator=(const WorldVolumeVulkan&) = delete;

    bool ensure(WorldVolumeDims dims);
    void record(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set,
                std::uint32_t grid_count);

    [[nodiscard]] vk::ImageView view(std::uint32_t level) const noexcept {
        return levels_[level].view;
    }
    [[nodiscard]] bool ready() const noexcept {
        return levels_[0].image != nullptr;
    }

  private:
    void destroy() noexcept;
    [[nodiscard]] VolumeImage create_level(vk::Extent3D extent) const;
    void barrier(vk::CommandBuffer command_buffer, const VolumeImage& level,
                 vk::ImageLayout from, vk::ImageLayout to,
                 vk::PipelineStageFlags source_stage,
                 vk::AccessFlags source_access,
                 vk::PipelineStageFlags target_stage,
                 vk::AccessFlags target_access) const;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline build_pipeline_{};
    vk::Pipeline downsample_pipeline_{};
    std::array<VolumeImage, level_count> levels_{};
};

} // namespace voxel
