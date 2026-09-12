#include "renderer/world_volume_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <algorithm>

#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#pragma clang diagnostic ignored "-Wnullability-extension"
#pragma clang diagnostic ignored "-Wmissing-field-initializers"
#pragma clang diagnostic ignored "-Wunused-parameter"
#endif
#include <vk_mem_alloc.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

namespace voxel {

namespace {

constexpr std::uint32_t downsample_group_size = 4;

[[nodiscard]] std::uint32_t groups(std::uint32_t total,
                                   std::uint32_t size) noexcept {
    return (total + size - 1) / size;
}

[[nodiscard]] vk::Extent3D half(vk::Extent3D extent) noexcept {
    return vk::Extent3D{std::max(extent.width / 2, 1U),
                        std::max(extent.height / 2, 1U),
                        std::max(extent.depth / 2, 1U)};
}

} // namespace

WorldVolumeVulkan::WorldVolumeVulkan(vk::Device device,
                                     VmaAllocator_T* allocator)
    : device_{device}, allocator_{allocator} {}

WorldVolumeVulkan::~WorldVolumeVulkan() {
    destroy();
}

void WorldVolumeVulkan::create_pipelines(vk::DescriptorSetLayout frame_layout) {
    const vk::PushConstantRange push_range{vk::ShaderStageFlagBits::eCompute, 0,
                                           sizeof(std::uint32_t)};
    layout_ = device_.createPipelineLayout(
        vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout, 1, &push_range});
    build_pipeline_ =
        create_compute_pipeline(device_, layout_, shaders::world_build_comp);
    downsample_pipeline_ = create_compute_pipeline(
        device_, layout_, shaders::world_downsample_comp);
}

VolumeImage WorldVolumeVulkan::create_level(vk::Extent3D extent) const {
    VolumeImage level{};
    level.extent = extent;

    const VkImageCreateInfo image_info = vk::ImageCreateInfo{
        {},
        vk::ImageType::e3D,
        format,
        extent,
        1,
        1,
        vk::SampleCountFlagBits::e1,
        vk::ImageTiling::eOptimal,
        vk::ImageUsageFlagBits::eStorage | vk::ImageUsageFlagBits::eTransferDst,
        vk::SharingMode::eExclusive};

    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    require_vk(vmaCreateImage(allocator_, &image_info, &allocation_info,
                              &level.image, &level.allocation, nullptr),
               "Could not create the world volume image");

    level.view = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{level.image},
        vk::ImageViewType::e3D,
        format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                  1}});
    return level;
}

void WorldVolumeVulkan::destroy_level(VolumeImage& level) noexcept {
    if (device_ && level.view) {
        device_.destroyImageView(level.view);
    }
    if (allocator_ != nullptr && level.image != nullptr) {
        vmaDestroyImage(allocator_, level.image, level.allocation);
    }
    level = VolumeImage{};
}

bool WorldVolumeVulkan::ensure(WorldVolumeDims dims) {
    bool changed = false;
    vk::Extent3D extent{dims.x, dims.y, dims.z};
    if (ids_.image == nullptr || ids_.extent != extent) {
        destroy_level(ids_);
        ids_ = create_level(extent);
        changed = true;
    }
    for (VolumeImage& level : occupancy_) {
        extent = half(extent);
        if (level.image == nullptr || level.extent != extent) {
            destroy_level(level);
            level = create_level(extent);
            changed = true;
        }
    }
    return changed;
}

void WorldVolumeVulkan::barrier(vk::CommandBuffer command_buffer,
                                const VolumeImage& level, vk::ImageLayout from,
                                vk::ImageLayout to,
                                vk::PipelineStageFlags source_stage,
                                vk::AccessFlags source_access,
                                vk::PipelineStageFlags target_stage,
                                vk::AccessFlags target_access) const {
    const vk::ImageSubresourceRange range{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1};
    command_buffer.pipelineBarrier(
        source_stage, target_stage, {}, {}, {},
        vk::ImageMemoryBarrier{source_access, target_access, from, to,
                               VK_QUEUE_FAMILY_IGNORED, VK_QUEUE_FAMILY_IGNORED,
                               vk::Image{level.image}, range});
}

void WorldVolumeVulkan::clear(vk::CommandBuffer command_buffer,
                              VolumeImage& level) const {
    const vk::ImageSubresourceRange range{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1};
    const vk::ClearColorValue zero{std::array<std::uint32_t, 4>{}};
    barrier(command_buffer, level,
            level.initialized ? vk::ImageLayout::eGeneral
                              : vk::ImageLayout::eUndefined,
            vk::ImageLayout::eTransferDstOptimal,
            vk::PipelineStageFlagBits::eComputeShader |
                vk::PipelineStageFlagBits::eFragmentShader,
            vk::AccessFlagBits::eShaderRead,
            vk::PipelineStageFlagBits::eTransfer,
            vk::AccessFlagBits::eTransferWrite);
    command_buffer.clearColorImage(vk::Image{level.image},
                                   vk::ImageLayout::eTransferDstOptimal, zero,
                                   range);
    barrier(command_buffer, level, vk::ImageLayout::eTransferDstOptimal,
            vk::ImageLayout::eGeneral, vk::PipelineStageFlagBits::eTransfer,
            vk::AccessFlagBits::eTransferWrite,
            vk::PipelineStageFlagBits::eComputeShader,
            vk::AccessFlagBits::eShaderRead |
                vk::AccessFlagBits::eShaderWrite);
    level.initialized = true;
}

void WorldVolumeVulkan::record(vk::CommandBuffer command_buffer,
                               vk::DescriptorSet frame_set,
                               std::uint32_t grid_count) {
    clear(command_buffer, ids_);
    for (VolumeImage& level : occupancy_) {
        clear(command_buffer, level);
    }

    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute, layout_,
                                      0, frame_set, {});

    if (grid_count > 0) {
        command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                    build_pipeline_);
        command_buffer.dispatch(grid_count, 1, 1);
    }

    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                downsample_pipeline_);
    for (std::uint32_t level = 0; level < occupancy_levels; ++level) {
        const VolumeImage& source = level == 0 ? ids_ : occupancy_[level - 1];
        barrier(command_buffer, source, vk::ImageLayout::eGeneral,
                vk::ImageLayout::eGeneral,
                vk::PipelineStageFlagBits::eComputeShader,
                vk::AccessFlagBits::eShaderWrite,
                vk::PipelineStageFlagBits::eComputeShader,
                vk::AccessFlagBits::eShaderRead);
        command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eCompute,
                                     0, sizeof(level), &level);
        const vk::Extent3D target = occupancy_[level].extent;
        command_buffer.dispatch(groups(target.width, downsample_group_size),
                                groups(target.height, downsample_group_size),
                                groups(target.depth, downsample_group_size));
    }

    barrier(command_buffer, occupancy_[occupancy_levels - 1],
            vk::ImageLayout::eGeneral, vk::ImageLayout::eGeneral,
            vk::PipelineStageFlagBits::eComputeShader,
            vk::AccessFlagBits::eShaderWrite,
            vk::PipelineStageFlagBits::eComputeShader |
                vk::PipelineStageFlagBits::eFragmentShader,
            vk::AccessFlagBits::eShaderRead);
}

void WorldVolumeVulkan::destroy() noexcept {
    destroy_level(ids_);
    for (VolumeImage& level : occupancy_) {
        destroy_level(level);
    }
    if (device_ && build_pipeline_) {
        device_.destroyPipeline(build_pipeline_);
    }
    build_pipeline_ = nullptr;
    if (device_ && downsample_pipeline_) {
        device_.destroyPipeline(downsample_pipeline_);
    }
    downsample_pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
}

} // namespace voxel
