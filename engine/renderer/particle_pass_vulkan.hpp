#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/particle_batch.hpp"
#include "renderer/render_frame.hpp"
#include "renderer/render_targets_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"

#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;

namespace voxel {

/** Owns the particle buffers, pipelines and descriptors, and records the
 * particle lighting, field, impact and draw work. */
class ParticlePassVulkan final {
  public:
    /** @brief Creates the pipelines, descriptors and buffers; cleans up and
     * rethrows on failure. */
    ParticlePassVulkan(vk::Device device, VmaAllocator_T* allocator,
                       vk::DescriptorSetLayout frame_layout,
                       vk::Format depth_format);
    /** @brief Releases every owned Vulkan object and buffer. */
    ~ParticlePassVulkan();
    /** Not copyable: owns Vulkan handles. */
    ParticlePassVulkan(const ParticlePassVulkan&) = delete;
    /** Not copy-assignable: owns Vulkan handles. */
    ParticlePassVulkan& operator=(const ParticlePassVulkan&) = delete;

    /** @brief Builds the particle batch for the frame on the host. */
    void prepare(const RenderFrame& frame);
    /** @brief Writes the prepared batch to the GPU buffers and updates the
     * descriptors. */
    void upload();
    /** @brief Volume bounds of the prepared batch. */
    [[nodiscard]] const ParticleVolume& volume() const noexcept {
        return batch_.volume;
    }
    /** @brief Rebinds the descriptors that read the render targets. */
    void bind_targets(const RenderTargetsVulkan& targets);
    /** @brief Records the particle lighting, field and impact passes and draws
     * the soft layer. */
    void record(const OffscreenContext& context,
                const RenderTargetsVulkan& targets,
                vk::DescriptorSet frame_set);
    /** @brief Records the draw of the sharp particle layer. */
    void record_sharp(const OffscreenContext& context,
                      const RenderTargetsVulkan& targets,
                      vk::DescriptorSet frame_set);
    /** @brief Number of particles in the prepared batch. */
    [[nodiscard]] std::uint32_t count() const noexcept {
        return count_;
    }

  private:
    /** @brief Destroys every owned Vulkan object and buffer. */
    void cleanup() noexcept;
    /** @brief Uploads the batch's particles, styles, fields and lighting to
     * their buffers. */
    void write_buffers();
    /** @brief Fills the shared quad index buffer. */
    void write_quad_indices();
    /** @brief Reallocates the buffer when it is smaller than required; returns
     * whether it was replaced. */
    [[nodiscard]] bool grow(HostBuffer& buffer, VkDeviceSize required);
    /** @brief Draws one particle layer into the context's colour target. */
    void draw_layer(const OffscreenContext& context,
                    vk::DescriptorSet frame_set, ParticleLayer layer);
    /** @brief Begins rendering into the target, draws one particle layer and
     * ends rendering. */
    void render_layer(const OffscreenContext& context,
                      const TargetImage& target, vk::DescriptorSet frame_set,
                      ParticleLayer layer);

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::DescriptorSetLayout set_layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet set_{};
    vk::PipelineLayout compute_layout_{};
    vk::PipelineLayout draw_layout_{};
    vk::Pipeline light_pipeline_{};
    vk::Pipeline draw_pipeline_{};
    vk::Pipeline field_pipeline_{};
    vk::Pipeline impact_pipeline_{};
    HostBuffer fields_buffer_{};
    HostBuffer quad_indices_{};
    HostBuffer particles_buffer_{};
    HostBuffer styles_buffer_{};
    HostBuffer lighting_buffer_{};
    ParticleBatch batch_;
    ParticlePush push_{};
    std::uint32_t count_{};
};

} // namespace voxel
