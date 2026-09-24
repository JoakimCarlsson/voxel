#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "renderer/world_volume_vulkan.hpp"

#include <cstdint>
#include <utility>
#include <vector>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;

namespace voxel {

struct RayStats {
    std::uint64_t shadow_rays{};
    std::uint64_t shadow_steps{};
    std::uint64_t ao_rays{};
    std::uint64_t ao_steps{};
};

struct FrameUploadResult {
    std::uint32_t grid_count{};
    bool lighting_changed{};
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

    FrameUploadResult upload(const RenderFrame& frame,
                             const FrameHistory& history);

    void upload_world(vk::CommandBuffer command_buffer,
                      const RenderFrame& frame);

    void set_profile_rays(bool enabled) noexcept {
        profile_rays_ = enabled;
    }
    [[nodiscard]] RayStats take_ray_stats();

  private:
    struct GridSignature {
        VoxelGridHandle handle{};
        std::uint64_t version{};
        std::uint64_t transform_version{};
    };

    void initialize();
    void cleanup() noexcept;
    void ensure_capacity(std::uint32_t voxel_words,
                         std::uint32_t palette_entries,
                         std::uint32_t grid_count, std::uint32_t light_count);
    void ensure_cluster_capacity(Extent extent, std::uint32_t light_count);
    void write_descriptor_set();
    void repack_grids(const RenderFrame& frame);
    void update_grid_table(const RenderFrame& frame);
    void record_signature(const RenderFrame& frame);

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::DescriptorSetLayout layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet set_{};
    HostBuffer frame_buffer_{};
    HostBuffer lights_buffer_{};
    HostBuffer table_buffer_{};
    HostBuffer voxels_buffer_{};
    HostBuffer palettes_buffer_{};
    HostBuffer clusters_buffer_{};
    HostBuffer ray_stats_buffer_{};
    WorldVolumeVulkan world_volume_;
    std::vector<GridSignature> signature_;
    std::vector<GpuLight> previous_lights_;
    FrameUniforms previous_uniforms_{};
    bool has_previous_{};
    bool profile_rays_{};
};

} // namespace voxel
