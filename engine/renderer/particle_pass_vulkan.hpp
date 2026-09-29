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

class ParticlePassVulkan final {
  public:
    ParticlePassVulkan(vk::Device device, VmaAllocator_T* allocator,
                       vk::DescriptorSetLayout frame_layout,
                       vk::Format depth_format);
    ~ParticlePassVulkan();
    ParticlePassVulkan(const ParticlePassVulkan&) = delete;
    ParticlePassVulkan& operator=(const ParticlePassVulkan&) = delete;

    void prepare(const RenderFrame& frame);
    void upload();
    [[nodiscard]] const ParticleVolume& volume() const noexcept {
        return batch_.volume;
    }
    void bind_targets(const RenderTargetsVulkan& targets);
    void record(const OffscreenContext& context,
                const RenderTargetsVulkan& targets,
                vk::DescriptorSet frame_set);
    void record_sharp(const OffscreenContext& context,
                      const RenderTargetsVulkan& targets,
                      vk::DescriptorSet frame_set);
    [[nodiscard]] std::uint32_t count() const noexcept {
        return count_;
    }

  private:
    void cleanup() noexcept;
    void write_buffers();
    void write_quad_indices();
    [[nodiscard]] bool grow(HostBuffer& buffer, VkDeviceSize required);
    void draw_layer(const OffscreenContext& context,
                    vk::DescriptorSet frame_set, ParticleLayer layer);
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
