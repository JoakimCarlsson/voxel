#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/world_volume_regions.hpp"

#include <array>
#include <cstdint>
#include <span>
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
    static constexpr std::uint32_t occupancy_levels = 4;

    WorldVolumeVulkan(vk::Device device, VmaAllocator_T* allocator);
    ~WorldVolumeVulkan();

    void create_pipelines(vk::DescriptorSetLayout frame_layout);

    WorldVolumeVulkan(const WorldVolumeVulkan&) = delete;
    WorldVolumeVulkan& operator=(const WorldVolumeVulkan&) = delete;

    bool ensure(WorldVolumeDims dims);
    void record(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set,
                std::uint32_t grid_count, const WorldVolumeUpdate& update);

    [[nodiscard]] vk::ImageView ids_view() const noexcept {
        return ids_.view;
    }
    [[nodiscard]] vk::ImageView
    occupancy_view(std::uint32_t level) const noexcept {
        return occupancy_[level].view;
    }
    [[nodiscard]] bool ready() const noexcept {
        return ids_.image != nullptr;
    }

  private:
    struct PassConstants {
        std::array<std::int32_t, 3> min{};
        std::uint32_t value{};
        std::array<std::uint32_t, 3> size{};
        std::uint32_t count{};
    };

    void rebuild(vk::CommandBuffer command_buffer, std::uint32_t grid_count);
    void update_regions(vk::CommandBuffer command_buffer,
                        std::span<const WorldVolumeRegion> regions);
    void downsample(vk::CommandBuffer command_buffer,
                    std::span<const CellBox> boxes);
    void push(vk::CommandBuffer command_buffer,
              const PassConstants& constants) const;
    void destroy() noexcept;
    void destroy_level(VolumeImage& level) noexcept;
    [[nodiscard]] VolumeImage create_level(vk::Extent3D extent) const;
    void clear(vk::CommandBuffer command_buffer, VolumeImage& level) const;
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
    vk::Pipeline gather_pipeline_{};
    VolumeImage ids_{};
    std::array<VolumeImage, occupancy_levels> occupancy_{};
};

} // namespace voxel
