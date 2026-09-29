#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vulkan/vulkan.hpp>

namespace voxel {

struct FullscreenPipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> fragment_spirv;
    std::span<const vk::Format> color_formats;
    vk::Format depth_format{vk::Format::eUndefined};
    bool depth_test{};
};

[[nodiscard]] vk::Pipeline
create_fullscreen_pipeline(vk::Device device,
                           const FullscreenPipelineDesc& desc);
struct GridPipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> vertex_spirv;
    std::span<const std::uint32_t> fragment_spirv;
    std::span<const vk::Format> color_formats;
    vk::Format depth_format{vk::Format::eUndefined};
    vk::CullModeFlags cull_mode{vk::CullModeFlagBits::eFront};
};

[[nodiscard]] vk::Pipeline create_grid_pipeline(vk::Device device,
                                                const GridPipelineDesc& desc);

struct ParticlePipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> vertex_spirv;
    std::span<const std::uint32_t> fragment_spirv;
    vk::Format color_format{vk::Format::eUndefined};
    vk::Format depth_format{vk::Format::eUndefined};
};

[[nodiscard]] vk::Pipeline
create_particle_pipeline(vk::Device device, const ParticlePipelineDesc& desc);

[[nodiscard]] vk::Pipeline
create_compute_pipeline(vk::Device device, vk::PipelineLayout layout,
                        std::span<const std::uint32_t> spirv);

[[nodiscard]] vk::DescriptorSetLayout
create_storage_image_layout(vk::Device device, std::uint32_t binding_count,
                            vk::ShaderStageFlags stages);
[[nodiscard]] vk::DescriptorPool
create_storage_image_pool(vk::Device device, std::uint32_t set_count,
                          std::uint32_t images_per_set);
void write_storage_images(vk::Device device, vk::DescriptorSet set,
                          std::span<const vk::ImageView> views);

struct ImageBarrier {
    vk::Image image;
    vk::ImageLayout old_layout;
    vk::ImageLayout new_layout;
    vk::PipelineStageFlags src_stage;
    vk::AccessFlags src_access;
    vk::PipelineStageFlags dst_stage;
    vk::AccessFlags dst_access;
    vk::ImageAspectFlags aspect{vk::ImageAspectFlagBits::eColor};
};

void image_barrier(vk::CommandBuffer command_buffer,
                   const ImageBarrier& barrier);

[[nodiscard]] std::uint32_t group_count(std::uint32_t size,
                                        std::uint32_t local_size) noexcept;

} // namespace voxel
