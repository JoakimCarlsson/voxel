#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vulkan/vulkan.hpp>

namespace voxel {

/** Inputs for a fullscreen triangle pipeline: layout, fragment shader,
 * attachment formats and whether depth is tested and written. */
struct FullscreenPipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> fragment_spirv;
    std::span<const vk::Format> color_formats;
    vk::Format depth_format{vk::Format::eUndefined};
    bool depth_test{};
};

/** @brief Creates a dynamic-rendering pipeline that draws a fullscreen triangle
 * with no culling and no blending; throws on failure. */
[[nodiscard]] vk::Pipeline
create_fullscreen_pipeline(vk::Device device,
                           const FullscreenPipelineDesc& desc);
/** Inputs for a voxel grid pipeline: layout, vertex and fragment shaders,
 * attachment formats and cull mode. */
struct GridPipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> vertex_spirv;
    std::span<const std::uint32_t> fragment_spirv;
    std::span<const vk::Format> color_formats;
    vk::Format depth_format{vk::Format::eUndefined};
    vk::CullModeFlags cull_mode{vk::CullModeFlagBits::eFront};
};

/** @brief Creates a dynamic-rendering triangle pipeline with depth test and
 * write using reverse-Z greater comparison; throws on failure. */
[[nodiscard]] vk::Pipeline create_grid_pipeline(vk::Device device,
                                                const GridPipelineDesc& desc);

/** Inputs for a particle pipeline: layout, vertex and fragment shaders and the
 * colour and depth formats. */
struct ParticlePipelineDesc {
    vk::PipelineLayout layout;
    std::span<const std::uint32_t> vertex_spirv;
    std::span<const std::uint32_t> fragment_spirv;
    vk::Format color_format{vk::Format::eUndefined};
    vk::Format depth_format{vk::Format::eUndefined};
};

/** @brief Creates a dynamic-rendering pipeline with premultiplied alpha
 * blending and depth test without depth write; throws on failure. */
[[nodiscard]] vk::Pipeline
create_particle_pipeline(vk::Device device, const ParticlePipelineDesc& desc);

/** @brief Creates a compute pipeline from SPIR-V with the entry point main;
 * throws on failure. */
[[nodiscard]] vk::Pipeline
create_compute_pipeline(vk::Device device, vk::PipelineLayout layout,
                        std::span<const std::uint32_t> spirv);

/** @brief Creates a descriptor set layout of consecutive single storage image
 * bindings visible to the given stages. */
[[nodiscard]] vk::DescriptorSetLayout
create_storage_image_layout(vk::Device device, std::uint32_t binding_count,
                            vk::ShaderStageFlags stages);
/** @brief Creates a descriptor pool sized for the given number of sets of
 * storage images. */
[[nodiscard]] vk::DescriptorPool
create_storage_image_pool(vk::Device device, std::uint32_t set_count,
                          std::uint32_t images_per_set);
/** @brief Writes the views, in general layout, to consecutive storage image
 * bindings of the set starting at binding 0. */
void write_storage_images(vk::Device device, vk::DescriptorSet set,
                          std::span<const vk::ImageView> views);

/** Parameters of a single-mip, single-layer image layout transition and its
 * synchronisation scopes. */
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

/** @brief Records a pipeline barrier with one image memory barrier built from
 * the description. */
void image_barrier(vk::CommandBuffer command_buffer,
                   const ImageBarrier& barrier);

/** @brief Number of compute workgroups of local_size needed to cover size,
 * rounded up. */
[[nodiscard]] std::uint32_t group_count(std::uint32_t size,
                                        std::uint32_t local_size) noexcept;

} // namespace voxel
