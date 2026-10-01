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

/** A 3D storage image with its allocation, view, extent and first-use flag. */
struct VolumeImage {
    VkImage image{};
    VmaAllocation_T* allocation{};
    vk::ImageView view{};
    vk::Extent3D extent{};
    bool initialized{};
};

/** GPU-resident world cell id volume with a mip-like occupancy pyramid, built
 * and patched by compute passes. */
class WorldVolumeVulkan final {
  public:
    static constexpr vk::Format format = vk::Format::eR32Uint;
    static constexpr std::uint32_t occupancy_levels = 4;

    /** @brief Creates an empty volume that allocates through the given device
     * and allocator. */
    WorldVolumeVulkan(vk::Device device, VmaAllocator_T* allocator);
    /** @brief Destroys all images, pipelines and the pipeline layout. */
    ~WorldVolumeVulkan();

    /**
     * @brief Creates the build, downsample and gather compute pipelines.
     * @param frame_layout Descriptor set layout bound at set 0.
     */
    void create_pipelines(vk::DescriptorSetLayout frame_layout);

    /** @brief Copying is disabled; the volume owns GPU resources. */
    WorldVolumeVulkan(const WorldVolumeVulkan&) = delete;
    /** @brief Copy assignment is disabled; the volume owns GPU resources. */
    WorldVolumeVulkan& operator=(const WorldVolumeVulkan&) = delete;

    /**
     * @brief Reallocates the id image and occupancy levels when their extents
     * differ from the requested dimensions.
     * @return True when any image was recreated, so contents must be rebuilt.
     */
    bool ensure(WorldVolumeDims dims);
    /**
     * @brief Records the rebuild or region update commands for the frame; does
     * nothing when there is no work.
     * @param grid_count Number of grids dispatched by a full rebuild.
     */
    void record(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set,
                std::uint32_t grid_count, const WorldVolumeUpdate& update);

    /** @brief Returns the view of the cell id image. */
    [[nodiscard]] vk::ImageView ids_view() const noexcept {
        return ids_.view;
    }
    /** @brief Returns the view of the occupancy level at the given index. */
    [[nodiscard]] vk::ImageView
    occupancy_view(std::uint32_t level) const noexcept {
        return occupancy_[level].view;
    }
    /** @brief Returns true once the id image has been allocated. */
    [[nodiscard]] bool ready() const noexcept {
        return ids_.image != nullptr;
    }

  private:
    /** Push constants shared by the build, gather and downsample passes. */
    struct PassConstants {
        std::array<std::int32_t, 3> min{};
        std::uint32_t value{};
        std::array<std::uint32_t, 3> size{};
        std::uint32_t count{};
    };

    /** @brief Clears every image, rebuilds the id volume from all grids and
     * downsamples the whole volume. */
    void rebuild(vk::CommandBuffer command_buffer, std::uint32_t grid_count);
    /** @brief Re-gathers the given regions into the id image and downsamples
     * the affected boxes. */
    void update_regions(vk::CommandBuffer command_buffer,
                        std::span<const WorldVolumeRegion> regions);
    /** @brief Propagates the changed boxes through every occupancy level,
     * coarsening the boxes at each level. */
    void downsample(vk::CommandBuffer command_buffer,
                    std::span<const CellBox> boxes);
    /** @brief Pushes the pass constants to the compute stage. */
    void push(vk::CommandBuffer command_buffer,
              const PassConstants& constants) const;
    /** @brief Destroys all images, pipelines and the layout; safe to call
     * repeatedly. */
    void destroy() noexcept;
    /** @brief Destroys the level's view and image and resets it to empty. */
    void destroy_level(VolumeImage& level) noexcept;
    /** @brief Allocates a 3D storage image of the given extent with its view.
     */
    [[nodiscard]] VolumeImage create_level(vk::Extent3D extent) const;
    /** @brief Zero-fills the level and leaves it in the general layout for
     * compute access. */
    void clear(vk::CommandBuffer command_buffer, VolumeImage& level) const;
    /** @brief Records an image memory barrier on the level between the given
     * layouts, stages and accesses. */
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
