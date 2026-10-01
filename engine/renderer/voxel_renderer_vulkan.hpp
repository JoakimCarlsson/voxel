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

/** Graphics pass that rasterizes grid bounding boxes into the position, albedo,
 * surface and material targets. */
class PrimaryPassVulkan final {
  public:
    /** @brief Creates the pipeline layout and the back-face and front-face
     * pipelines; cleans up and rethrows on failure. */
    PrimaryPassVulkan(vk::Device device, vk::DescriptorSetLayout frame_layout,
                      vk::Format depth_format);
    /** @brief Destroys the pipelines and layout. */
    ~PrimaryPassVulkan();
    /** @brief Copying is disabled; the pass owns Vulkan objects. */
    PrimaryPassVulkan(const PrimaryPassVulkan&) = delete;
    /** @brief Copy assignment is disabled; the pass owns Vulkan objects. */
    PrimaryPassVulkan& operator=(const PrimaryPassVulkan&) = delete;

    /**
     * @brief Clears and draws the visible grids into the G-buffer targets, then
     * returns them to the general layout.
     * @param grids Front-faced grids are drawn first with back-face culling,
     * then the back-faced ones.
     */
    void record(const OffscreenContext& context,
                const RenderTargetsVulkan& targets, vk::DescriptorSet frame_set,
                VisibleGrids grids);

  private:
    /** @brief Destroys the pipelines and layout; safe after partial
     * construction. */
    void cleanup() noexcept;

    vk::Device device_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    vk::Pipeline front_pipeline_{};
};

/** A compute pass with its own storage image descriptor sets, dispatched over a
 * 2D extent. */
class ComputePassVulkan final {
  public:
    /**
     * @brief Creates the image layout, descriptor sets, pipeline layout and
     * compute pipeline; cleans up and rethrows on failure.
     * @param image_count Storage images per descriptor set.
     * @param set_count Number of image descriptor sets.
     * @param push_constant_bytes Size of the push constant block, or zero for
     * none.
     */
    ComputePassVulkan(vk::Device device, vk::DescriptorSetLayout frame_layout,
                      std::uint32_t image_count, std::uint32_t set_count,
                      std::span<const std::uint32_t> spirv,
                      std::uint32_t push_constant_bytes);
    /** @brief Destroys the pipeline, layout, pool and image layout. */
    ~ComputePassVulkan();
    /** @brief Copying is disabled; the pass owns Vulkan objects. */
    ComputePassVulkan(const ComputePassVulkan&) = delete;
    /** @brief Copy assignment is disabled; the pass owns Vulkan objects. */
    ComputePassVulkan& operator=(const ComputePassVulkan&) = delete;

    /** @brief Writes the image views into the descriptor set at the given
     * index. */
    void bind_images(std::uint32_t set_index,
                     std::span<const vk::ImageView> views);
    /**
     * @brief Binds the pipeline and sets, pushes constants and dispatches
     * enough groups to cover the extent.
     * @param push_constants Pushed only when the pass has a push constant block
     * and this is non-null.
     */
    void dispatch(vk::CommandBuffer command_buffer, vk::Extent2D extent,
                  vk::DescriptorSet frame_set, std::uint32_t set_index,
                  const void* push_constants);

  private:
    /** @brief Destroys all owned Vulkan objects; safe after partial
     * construction. */
    void cleanup() noexcept;

    vk::Device device_{};
    vk::DescriptorSetLayout image_layout_{};
    vk::DescriptorPool pool_{};
    std::vector<vk::DescriptorSet> sets_;
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    std::uint32_t push_constant_bytes_{};
};

/** Push constants giving the present rectangle origin and size in pixels. */
struct PresentConstants {
    float origin[2];
    float size[2];
};

/** Fullscreen graphics pass that presents the composed image into the present
 * rectangle. */
class CompositePassVulkan final {
  public:
    /** @brief Creates the descriptor set and pipeline layout; the pipeline is
     * created on first record. Cleans up and rethrows on failure. */
    CompositePassVulkan(vk::Device device,
                        vk::DescriptorSetLayout frame_layout);
    /** @brief Destroys the pipeline, layout, pool and image layout. */
    ~CompositePassVulkan();
    /** @brief Copying is disabled; the pass owns Vulkan objects. */
    CompositePassVulkan(const CompositePassVulkan&) = delete;
    /** @brief Copy assignment is disabled; the pass owns Vulkan objects. */
    CompositePassVulkan& operator=(const CompositePassVulkan&) = delete;

    /** @brief Writes the image views into the pass's descriptor set. */
    void bind_images(std::span<const vk::ImageView> views);
    /** @brief Draws the fullscreen triangle into the present rectangle,
     * recreating the pipeline when the target formats changed. */
    void record(const RecordContext& context, vk::DescriptorSet frame_set);

  private:
    /** @brief Destroys all owned Vulkan objects; safe after partial
     * construction. */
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

/** The Vulkan voxel renderer: owns every pass and records the offscreen frame
 * and the final composite. */
class VoxelRendererVulkan final {
  public:
    /** @brief Creates frame resources, render targets and all passes from the
     * renderer's device objects. */
    explicit VoxelRendererVulkan(const RendererVulkanInterop& renderer);
    /** @brief Waits for the device to go idle before releasing resources. */
    ~VoxelRendererVulkan();

    /** @brief Copying is disabled; the renderer owns GPU resources. */
    VoxelRendererVulkan(const VoxelRendererVulkan&) = delete;
    /** @brief Copy assignment is disabled; the renderer owns GPU resources. */
    VoxelRendererVulkan& operator=(const VoxelRendererVulkan&) = delete;

    /** @brief Uploads the frame and records every offscreen pass from the
     * G-buffer to the post-processed color history, then advances the temporal
     * history. */
    void record_offscreen(const OffscreenContext& context,
                          const RenderFrame& frame);
    /** @brief Records the final fullscreen composite into the present
     * rectangle. */
    void record_composite(const RecordContext& context);

  private:
    /** @brief Rewrites every pass's image descriptors for the current render
     * targets and fog volume, and records their generations. */
    void bind_targets();
    /** @brief Applies the GPU exposure meter reading to the auto exposure
     * history, or clears it when exposure is not automatic. */
    void adapt_exposure_to(const RenderFrame& frame);
    /** @brief Makes compute writes to the image visible to later compute and
     * fragment reads. */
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
    /** Push constants for the bloom downsample pass. */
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
