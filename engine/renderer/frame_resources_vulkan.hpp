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

/** Counts of grids written to the visible list, front-faced first then
 * back-faced. */
struct VisibleGrids {
    std::uint32_t front_faced{};
    std::uint32_t back_faced{};
};

/** Shadow and ambient occlusion ray and step counts read back from the GPU. */
struct RayStats {
    std::uint64_t shadow_rays{};
    std::uint64_t shadow_steps{};
    std::uint64_t ao_rays{};
    std::uint64_t ao_steps{};
};

/** Owns the per-frame descriptor set and the host-visible buffers it binds:
 * frame uniforms, lights, grid tables, voxels, palettes and world volume data.
 */
class FrameResourcesVulkan final {
  public:
    /** @brief Creates the descriptor set and initial buffers; releases
     * everything and rethrows on failure. */
    FrameResourcesVulkan(vk::Device device, VmaAllocator_T* allocator);
    /** @brief Destroys the buffers, descriptor pool and layout. */
    ~FrameResourcesVulkan();

    /** @brief Copying is disabled; the object owns GPU resources. */
    FrameResourcesVulkan(const FrameResourcesVulkan&) = delete;
    /** @brief Copy assignment is disabled; the object owns GPU resources. */
    FrameResourcesVulkan& operator=(const FrameResourcesVulkan&) = delete;

    /** @brief Returns the descriptor set layout shared by all passes. */
    [[nodiscard]] vk::DescriptorSetLayout layout() const noexcept {
        return layout_;
    }
    /** @brief Returns the single frame descriptor set. */
    [[nodiscard]] vk::DescriptorSet set() const noexcept {
        return set_;
    }

    /**
     * @brief Uploads lights, grid data (repacked or retransformed only when
     * changed), particle density and frame uniforms.
     * @return Counts of the grids written to the visible list.
     */
    VisibleGrids upload(const RenderFrame& frame, const FrameHistory& history,
                        const ParticleVolume& volume);

    /** @brief Updates the world volume and records its build or region update
     * commands; resets tracking when the volume is disabled. */
    void upload_world(vk::CommandBuffer command_buffer,
                      const RenderFrame& frame);

    /** @brief Enables or disables ray statistics collection in shaders. */
    void set_profile_rays(bool enabled) noexcept {
        profile_rays_ = enabled;
    }
    /** @brief Reads the ray counters back and resets them to zero. */
    [[nodiscard]] RayStats take_ray_stats();
    /**
     * @brief Reads the exposure meter written by the GPU and resets it.
     * @return The metered value, or nullopt when no samples were written.
     */
    [[nodiscard]] std::optional<float> take_exposure_meter();
    /** @brief Binds the cloud shadow image to the frame descriptor set. */
    void set_cloud_shadow(vk::ImageView view);
    /** @brief Binds the cover map image to the frame descriptor set. */
    void set_cover_map(vk::ImageView view);

  private:
    /** Identity and versions of a grid as last uploaded. */
    struct GridSignature {
        VoxelGridHandle handle{};
        std::uint64_t version{};
        std::uint64_t transform_version{};
    };

    /** Cached occupancy bit words for one grid at a given version. */
    struct OccupancyEntry {
        std::uint64_t version{};
        std::vector<std::uint32_t> words;
    };

    /** @brief Returns the grid's occupancy words, rebuilding the cached entry
     * when its version or size changed. */
    [[nodiscard]] std::span<const std::uint32_t>
    grid_occupancy(VoxelGridHandle handle, const VoxelGrid& grid);
    /** @brief Drops cache entries for grids absent from the frame once the
     * cache grows well past the grid count. */
    void prune_occupancy_cache(const RenderFrame& frame);
    /** @brief Creates the layout, pool, set and initial buffers. */
    void initialize();
    /** @brief Destroys all owned buffers and descriptor objects; safe after
     * partial initialization. */
    void cleanup() noexcept;
    /** @brief Grows the voxel, palette, table, light and grid index buffers to
     * at least the requested sizes and rewrites the descriptor set if any was
     * recreated. */
    void ensure_capacity(std::uint32_t voxel_words,
                         std::uint32_t palette_entries,
                         std::uint32_t grid_count, std::uint32_t light_count);
    /** @brief Grows the light cluster buffer to cover the screen tiles and
     * lights, rewriting the descriptor set if recreated. */
    void ensure_cluster_capacity(Extent extent, std::uint32_t light_count);
    /** @brief Writes the world volume candidate grid indices, growing the
     * buffer as needed; does nothing for an empty span. */
    void write_world_candidates(std::span<const std::uint32_t> candidates);
    /** @brief Points every buffer and image binding of the descriptor set at
     * the current resources. */
    void write_descriptor_set();
    /** @brief Returns true when the grid generation or world volume placement
     * differs from the last indexed state. */
    [[nodiscard]] bool
    grid_index_stale(const RenderWorldVolume& volume) const noexcept;
    /** @brief Uploads the fallback index (grids that do not fit the world
     * volume) and the transmissive grid index. */
    void rebuild_grid_indexes(const RenderWorldVolume& volume);
    /** @brief Culls grids against the camera, orders front-faced ones nearest
     * first, and writes the visible list. */
    VisibleGrids write_visible_grids(const RenderFrame& frame);
    /** @brief Rebuilds and uploads the packed voxel, occupancy, palette and
     * table data for all grids. */
    void repack_grids(const RenderFrame& frame);
    /** @brief Rebuilds and uploads only the grid table after transform-only
     * changes. */
    void update_grid_table(const RenderFrame& frame);
    /** @brief Records each frame grid's handle and versions as the uploaded
     * state. */
    void record_signature(const RenderFrame& frame);
    /** @brief Uploads the previous-frame table, taking each grid's prior record
     * where it existed and the current one otherwise. */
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
