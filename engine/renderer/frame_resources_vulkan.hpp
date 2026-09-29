#pragma once

#include "renderer/particle_batch.hpp"
#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "renderer/world_volume_regions.hpp"
#include "renderer/world_volume_vulkan.hpp"

#include <cstdint>
#include <optional>
#include <span>
#include <unordered_map>
#include <vector>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;

namespace voxel {

struct VisibleGrids {
    std::uint32_t front_faced{};
    std::uint32_t back_faced{};
};

struct RayStats {
    std::uint64_t shadow_rays{};
    std::uint64_t shadow_steps{};
    std::uint64_t ao_rays{};
    std::uint64_t ao_steps{};
};

class FrameResourcesVulkan final {
  public:
    FrameResourcesVulkan(vk::Device device, VmaAllocator_T* allocator);
    ~FrameResourcesVulkan();

    FrameResourcesVulkan(const FrameResourcesVulkan&) = delete;
    FrameResourcesVulkan& operator=(const FrameResourcesVulkan&) = delete;

    [[nodiscard]] vk::DescriptorSetLayout layout() const noexcept {
        return layout_;
    }
    [[nodiscard]] vk::DescriptorSet set() const noexcept {
        return set_;
    }

    VisibleGrids upload(const RenderFrame& frame, const FrameHistory& history,
                        const ParticleVolume& volume);

    void upload_world(vk::CommandBuffer command_buffer,
                      const RenderFrame& frame);

    void set_profile_rays(bool enabled) noexcept {
        profile_rays_ = enabled;
    }
    [[nodiscard]] RayStats take_ray_stats();
    [[nodiscard]] std::optional<float> take_exposure_meter();
    void set_cloud_shadow(vk::ImageView view);
    void set_cover_map(vk::ImageView view);

  private:
    struct GridSignature {
        VoxelGridHandle handle{};
        std::uint64_t version{};
        std::uint64_t transform_version{};
    };

    struct OccupancyEntry {
        std::uint64_t version{};
        std::vector<std::uint32_t> words;
    };

    [[nodiscard]] std::span<const std::uint32_t>
    grid_occupancy(VoxelGridHandle handle, const VoxelGrid& grid);
    void prune_occupancy_cache(const RenderFrame& frame);
    void initialize();
    void cleanup() noexcept;
    void ensure_capacity(std::uint32_t voxel_words,
                         std::uint32_t palette_entries,
                         std::uint32_t grid_count, std::uint32_t light_count);
    void ensure_cluster_capacity(Extent extent, std::uint32_t light_count);
    void write_world_candidates(std::span<const std::uint32_t> candidates);
    void write_descriptor_set();
    [[nodiscard]] bool
    grid_index_stale(const RenderWorldVolume& volume) const noexcept;
    void rebuild_grid_indexes(const RenderWorldVolume& volume);
    VisibleGrids write_visible_grids(const RenderFrame& frame);
    void repack_grids(const RenderFrame& frame);
    void update_grid_table(const RenderFrame& frame);
    void record_signature(const RenderFrame& frame);
    void
    write_previous_grid_table(std::span<const GridSignature> previous_signature,
                              std::span<const GridRecord> previous_records);

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::DescriptorSetLayout layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet set_{};
    HostBuffer frame_buffer_{};
    HostBuffer lights_buffer_{};
    HostBuffer table_buffer_{};
    HostBuffer previous_table_buffer_{};
    HostBuffer voxels_buffer_{};
    HostBuffer palettes_buffer_{};
    HostBuffer clusters_buffer_{};
    HostBuffer ray_stats_buffer_{};
    HostBuffer exposure_meter_buffer_{};
    HostBuffer world_candidates_buffer_{};
    HostBuffer density_buffer_{};
    HostBuffer transmissive_grids_buffer_{};
    HostBuffer fallback_grids_buffer_{};
    HostBuffer visible_grids_buffer_{};
    std::vector<std::uint32_t> transmissive_grids_;
    WorldVolumeVulkan world_volume_;
    WorldVolumeTracker world_tracker_;
    std::unordered_map<std::uint64_t, OccupancyEntry> occupancy_cache_;
    std::vector<GridSignature> signature_;
    RenderWorldVolume indexed_volume_{};
    std::uint64_t grid_generation_{1};
    std::uint64_t indexed_generation_{};
    std::uint32_t fallback_count_{};
    std::vector<GridRecord> records_;
    bool profile_rays_{};
};

} // namespace voxel
