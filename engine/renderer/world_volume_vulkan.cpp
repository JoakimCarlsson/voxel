#include "renderer/world_volume_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <algorithm>
#include <vector>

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

/** Compute workgroup edge length, in cells, used by the volume passes. */
constexpr std::uint32_t volume_group_size = 4;

/** @brief Returns the number of workgroups of the given size needed to cover
 * total cells. */
[[nodiscard]] std::uint32_t groups(std::uint32_t total,
                                   std::uint32_t size) noexcept {
    return (total + size - 1) / size;
}

/** @brief Returns the box in the next coarser level, rounding the minimum down
 * and the maximum up. */
[[nodiscard]] CellBox coarser(const CellBox& box) noexcept {
    CellBox result{};
    for (std::size_t axis = 0; axis < 3; ++axis) {
        result.min[axis] = box.min[axis] / 2;
        result.max[axis] = (box.max[axis] + 1) / 2;
    }
    return result;
}

/** @brief Returns the box covering the entire extent. */
[[nodiscard]] CellBox whole(vk::Extent3D extent) noexcept {
    return CellBox{{0, 0, 0},
                   {static_cast<std::int32_t>(extent.width),
                    static_cast<std::int32_t>(extent.height),
                    static_cast<std::int32_t>(extent.depth)}};
}

/** @brief Returns the per-axis size of the box. */
[[nodiscard]] std::array<std::uint32_t, 3>
box_size(const CellBox& box) noexcept {
    return {static_cast<std::uint32_t>(box.max[0] - box.min[0]),
            static_cast<std::uint32_t>(box.max[1] - box.min[1]),
            static_cast<std::uint32_t>(box.max[2] - box.min[2])};
}

/** @brief Returns the extent halved per axis, never below one. */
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
                                           sizeof(PassConstants)};
    layout_ = device_.createPipelineLayout(
        vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout, 1, &push_range});
    build_pipeline_ =
        create_compute_pipeline(device_, layout_, shaders::world_build_comp);
    downsample_pipeline_ = create_compute_pipeline(
        device_, layout_, shaders::world_downsample_comp);
    gather_pipeline_ =
        create_compute_pipeline(device_, layout_, shaders::world_gather_comp);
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
            vk::AccessFlagBits::eShaderRead | vk::AccessFlagBits::eShaderWrite);
    level.initialized = true;
}

void WorldVolumeVulkan::push(vk::CommandBuffer command_buffer,
                             const PassConstants& constants) const {
    command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eCompute, 0,
                                 sizeof(constants), &constants);
}

void WorldVolumeVulkan::record(vk::CommandBuffer command_buffer,
                               vk::DescriptorSet frame_set,
                               std::uint32_t grid_count,
                               const WorldVolumeUpdate& update) {
    if (!update.rebuild && update.regions.empty()) {
        return;
    }
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute, layout_,
                                      0, frame_set, {});
    if (update.rebuild) {
        rebuild(command_buffer, grid_count);
    } else {
        update_regions(command_buffer, update.regions);
    }
    barrier(command_buffer, occupancy_[occupancy_levels - 1],
            vk::ImageLayout::eGeneral, vk::ImageLayout::eGeneral,
            vk::PipelineStageFlagBits::eComputeShader,
            vk::AccessFlagBits::eShaderWrite,
            vk::PipelineStageFlagBits::eComputeShader |
                vk::PipelineStageFlagBits::eFragmentShader,
            vk::AccessFlagBits::eShaderRead);
}

void WorldVolumeVulkan::rebuild(vk::CommandBuffer command_buffer,
                                std::uint32_t grid_count) {
    clear(command_buffer, ids_);
    for (VolumeImage& level : occupancy_) {
        clear(command_buffer, level);
    }
    if (grid_count > 0) {
        command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                    build_pipeline_);
        command_buffer.dispatch(grid_count, 1, 1);
    }
    const std::array boxes{whole(ids_.extent)};
    downsample(command_buffer, boxes);
}

void WorldVolumeVulkan::update_regions(
    vk::CommandBuffer command_buffer,
    std::span<const WorldVolumeRegion> regions) {
    for (const VolumeImage* level : {&ids_, &occupancy_[0], &occupancy_[1],
                                     &occupancy_[2], &occupancy_[3]}) {
        barrier(command_buffer, *level, vk::ImageLayout::eGeneral,
                vk::ImageLayout::eGeneral,
                vk::PipelineStageFlagBits::eComputeShader |
                    vk::PipelineStageFlagBits::eFragmentShader,
                vk::AccessFlagBits::eShaderRead,
                vk::PipelineStageFlagBits::eComputeShader,
                vk::AccessFlagBits::eShaderWrite);
    }
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                gather_pipeline_);
    std::vector<CellBox> boxes;
    boxes.reserve(regions.size());
    for (const WorldVolumeRegion& region : regions) {
        const std::array<std::uint32_t, 3> size = box_size(region.box);
        push(command_buffer,
             PassConstants{region.box.min, region.candidate_offset, size,
                           region.candidate_count});
        command_buffer.dispatch(groups(size[0], volume_group_size),
                                groups(size[1], volume_group_size),
                                groups(size[2], volume_group_size));
        boxes.push_back(region.box);
    }
    downsample(command_buffer, boxes);
}

void WorldVolumeVulkan::downsample(vk::CommandBuffer command_buffer,
                                   std::span<const CellBox> boxes) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                downsample_pipeline_);
    std::vector<CellBox> sources(boxes.begin(), boxes.end());
    for (std::uint32_t level = 0; level < occupancy_levels; ++level) {
        const VolumeImage& source = level == 0 ? ids_ : occupancy_[level - 1];
        barrier(command_buffer, source, vk::ImageLayout::eGeneral,
                vk::ImageLayout::eGeneral,
                vk::PipelineStageFlagBits::eComputeShader,
                vk::AccessFlagBits::eShaderWrite,
                vk::PipelineStageFlagBits::eComputeShader,
                vk::AccessFlagBits::eShaderRead);
        for (CellBox& box : sources) {
            box = coarser(box);
            const std::array<std::uint32_t, 3> size = box_size(box);
            push(command_buffer, PassConstants{box.min, level, size, 0});
            command_buffer.dispatch(groups(size[0], volume_group_size),
                                    groups(size[1], volume_group_size),
                                    groups(size[2], volume_group_size));
        }
    }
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
    if (device_ && gather_pipeline_) {
        device_.destroyPipeline(gather_pipeline_);
    }
    gather_pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
}

} // namespace voxel
