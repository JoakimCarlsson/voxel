#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/clouds_vulkan.hpp"
#include "renderer/cover_map_vulkan.hpp"
#include "renderer/fog_volume_vulkan.hpp"
#include "renderer/frame_resources_vulkan.hpp"
#include "renderer/particle_pass_vulkan.hpp"
#include "renderer/render_frame.hpp"
#include "renderer/render_targets_vulkan.hpp"
#include "renderer/voxel_constants.hpp"

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

namespace voxel {

class PrimaryPassVulkan final {
  public:
    PrimaryPassVulkan(vk::Device device, vk::DescriptorSetLayout frame_layout,
                      vk::Format depth_format);
    ~PrimaryPassVulkan();
    PrimaryPassVulkan(const PrimaryPassVulkan&) = delete;
    PrimaryPassVulkan& operator=(const PrimaryPassVulkan&) = delete;

    void record(const OffscreenContext& context,
                const RenderTargetsVulkan& targets, vk::DescriptorSet frame_set,
                VisibleGrids grids);

  private:
    void cleanup() noexcept;

    vk::Device device_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    vk::Pipeline front_pipeline_{};
};

class ComputePassVulkan final {
  public:
    ComputePassVulkan(vk::Device device, vk::DescriptorSetLayout frame_layout,
                      std::uint32_t image_count, std::uint32_t set_count,
                      std::span<const std::uint32_t> spirv,
                      std::uint32_t push_constant_bytes);
    ~ComputePassVulkan();
    ComputePassVulkan(const ComputePassVulkan&) = delete;
    ComputePassVulkan& operator=(const ComputePassVulkan&) = delete;

    void bind_images(std::uint32_t set_index,
                     std::span<const vk::ImageView> views);
    void dispatch(vk::CommandBuffer command_buffer, vk::Extent2D extent,
                  vk::DescriptorSet frame_set, std::uint32_t set_index,
                  const void* push_constants);

  private:
    void cleanup() noexcept;

    vk::Device device_{};
    vk::DescriptorSetLayout image_layout_{};
    vk::DescriptorPool pool_{};
    std::vector<vk::DescriptorSet> sets_;
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    std::uint32_t push_constant_bytes_{};
};

struct PresentConstants {
    float origin[2];
    float size[2];
};

class CompositePassVulkan final {
  public:
    CompositePassVulkan(vk::Device device,
                        vk::DescriptorSetLayout frame_layout);
    ~CompositePassVulkan();
    CompositePassVulkan(const CompositePassVulkan&) = delete;
    CompositePassVulkan& operator=(const CompositePassVulkan&) = delete;

    void bind_images(std::span<const vk::ImageView> views);
    void record(const RecordContext& context, vk::DescriptorSet frame_set);

  private:
    void cleanup() noexcept;

    vk::Device device_{};
    vk::DescriptorSetLayout image_layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet set_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    vk::Format color_format_{vk::Format::eUndefined};
    vk::Format depth_format_{vk::Format::eUndefined};
};

class VoxelRendererVulkan final {
  public:
    explicit VoxelRendererVulkan(const RendererVulkanInterop& renderer);
    ~VoxelRendererVulkan();

    VoxelRendererVulkan(const VoxelRendererVulkan&) = delete;
    VoxelRendererVulkan& operator=(const VoxelRendererVulkan&) = delete;

    void record_offscreen(const OffscreenContext& context,
                          const RenderFrame& frame);
    void record_composite(const RecordContext& context);

  private:
    void bind_targets();
    void adapt_exposure_to(const RenderFrame& frame);
    void barrier_compute_to_compute(vk::CommandBuffer command_buffer,
                                    const TargetImage& image) const;

    vk::Device device_{};
    FrameResourcesVulkan frame_resources_;
    RenderTargetsVulkan targets_;
    PrimaryPassVulkan primary_;
    ComputePassVulkan light_cluster_;
    ComputePassVulkan lighting_;
    ComputePassVulkan visibility_;
    ComputePassVulkan temporal_;
    ComputePassVulkan atrous_;
    FogVolumeVulkan fog_volume_;
    ComputePassVulkan fog_march_;
    ComputePassVulkan reflection_;
    ComputePassVulkan fog_resolve_;
    CloudsVulkan clouds_;
    CoverMapVulkan cover_map_;
    ComputePassVulkan cloud_resolve_;
    ParticlePassVulkan particles_;
    ComputePassVulkan composite_hdr_;
    ComputePassVulkan taa_;
    ComputePassVulkan exposure_meter_;
    struct BloomDownConstants {
        float threshold{};
        std::uint32_t extract_bright{};
        std::array<std::uint32_t, 2> padding{};
    };
    ComputePassVulkan bloom_down_;
    ComputePassVulkan bloom_up_;
    CompositePassVulkan composite_;
    FrameHistory history_{};
    std::uint32_t bound_generation_{};
    std::uint32_t bound_fog_volume_{};
    std::uint32_t parity_{};
    VisibleGrids grid_count_{};
    bool clouds_rendered_{};
};

} // namespace voxel
