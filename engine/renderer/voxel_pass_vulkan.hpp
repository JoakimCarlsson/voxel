#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/render_frame.hpp"

#include <cstdint>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/voxel_grid.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class VoxelPassVulkan final {
  public:
    explicit VoxelPassVulkan(const RendererVulkanInterop& renderer);
    ~VoxelPassVulkan();

    VoxelPassVulkan(const VoxelPassVulkan&) = delete;
    VoxelPassVulkan& operator=(const VoxelPassVulkan&) = delete;

    void record(const RecordContext& context, const RenderFrame& frame);

  private:
    struct GridResources {
        VoxelGridHandle handle{};
        VkBuffer voxel_buffer{};
        VmaAllocation_T* voxel_allocation{};
        VkBuffer palette_buffer{};
        VmaAllocation_T* palette_allocation{};
        vk::DescriptorSet descriptor_set{};
        std::uint64_t uploaded_version{};
        bool used_this_frame{};
    };

    void initialize();
    void cleanup() noexcept;
    void create_pipeline(vk::Format color_format, vk::Format depth_format);
    void destroy_pipeline() noexcept;
    [[nodiscard]] GridResources& acquire(VoxelGridHandle handle,
                                         const VoxelGrid& grid);
    void upload(GridResources& resources, const VoxelGrid& grid);
    void release(GridResources& resources) noexcept;
    void release_unused() noexcept;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::DescriptorSetLayout set_layout_{};
    vk::PipelineLayout pipeline_layout_{};
    vk::Pipeline pipeline_{};
    vk::Format pipeline_color_format_{vk::Format::eUndefined};
    vk::Format pipeline_depth_format_{vk::Format::eUndefined};
    vk::DescriptorPool descriptor_pool_{};
    VkBuffer frame_buffer_{};
    VmaAllocation_T* frame_allocation_{};
    std::vector<GridResources> grids_;
};

} // namespace voxel
