#include "renderer/fog_volume_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "renderer/vulkan_pipelines.hpp"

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

#include <algorithm>
#include <cmath>

namespace voxel {
namespace {

constexpr std::uint32_t group_size = 4;
constexpr std::uint32_t max_cells_per_axis = 256;

/** @brief Number of frames a full refresh is spread over, from the cell count
 * and per-frame budget, clamped to the allowed phases. */
std::uint32_t
refresh_phases(const std::array<std::uint32_t, 3>& dims) noexcept {
    const std::uint64_t cells =
        static_cast<std::uint64_t>(dims[0]) * dims[1] * dims[2];
    const auto phases = static_cast<std::uint32_t>(
        (cells + fog_shadow_cells_per_frame - 1) / fog_shadow_cells_per_frame);
    return std::clamp(phases, 1U, fog_shadow_max_phases);
}

} // namespace

FogShadowConstants
make_fog_shadow_constants(const RenderFrame& frame) noexcept {
    FogShadowConstants constants{};
    const RenderWorldVolume& world = frame.world_volume;
    const Fog& fog = frame.environment.fog;
    if (!fog.enabled || fog.density <= 0.0F || !world.enabled ||
        world.dims.x == 0 || world.dims.y == 0 || world.dims.z == 0) {
        return constants;
    }
    const float voxel = VoxelGrid::voxel_size_meters;
    const auto cells = [voxel](std::uint32_t voxels) {
        return std::clamp(
            static_cast<std::uint32_t>(std::ceil(
                static_cast<float>(voxels) * voxel / fog_shadow_cell_meters)),
            1U, max_cells_per_axis);
    };
    constants.origin = world.origin;
    constants.cell = fog_shadow_cell_meters;
    constants.dims = {cells(world.dims.x), cells(world.dims.y),
                      cells(world.dims.z)};
    constants.enabled = 1U;
    return constants;
}

FogVolumeVulkan::FogVolumeVulkan(vk::Device device, VmaAllocator_T* allocator,
                                 vk::DescriptorSetLayout frame_layout)
    : device_{device}, allocator_{allocator} {
    try {
        image_layout_ = create_storage_image_layout(
            device_, 1, vk::ShaderStageFlagBits::eCompute);
        pool_ = create_storage_image_pool(device_, 1, 1);
        set_ = device_
                   .allocateDescriptorSets(
                       vk::DescriptorSetAllocateInfo{pool_, 1, &image_layout_})
                   .front();
        const std::array set_layouts{frame_layout, image_layout_};
        const vk::PushConstantRange push{vk::ShaderStageFlagBits::eCompute, 0,
                                         sizeof(FogShadowConstants)};
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts, push});
        pipeline_ =
            create_compute_pipeline(device_, layout_, shaders::fog_shadow_comp);
        create({1, 1, 1});
    } catch (...) {
        cleanup();
        throw;
    }
}

FogVolumeVulkan::~FogVolumeVulkan() {
    cleanup();
}

void FogVolumeVulkan::cleanup() noexcept {
    destroy();
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    set_ = nullptr;
    if (device_ && image_layout_) {
        device_.destroyDescriptorSetLayout(image_layout_);
    }
    image_layout_ = nullptr;
}

void FogVolumeVulkan::destroy() noexcept {
    if (device_ && view_) {
        device_.destroyImageView(view_);
    }
    view_ = nullptr;
    if (allocator_ != nullptr && image_ != nullptr) {
        vmaDestroyImage(allocator_, image_, allocation_);
    }
    image_ = nullptr;
    allocation_ = nullptr;
    initialized_ = false;
}

void FogVolumeVulkan::create(std::array<std::uint32_t, 3> dims) {
    const VkImageCreateInfo image_info =
        vk::ImageCreateInfo{{},
                            vk::ImageType::e3D,
                            format,
                            vk::Extent3D{dims[0], dims[1], dims[2]},
                            1,
                            1,
                            vk::SampleCountFlagBits::e1,
                            vk::ImageTiling::eOptimal,
                            vk::ImageUsageFlagBits::eStorage,
                            vk::SharingMode::eExclusive};
    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    require_vk(vmaCreateImage(allocator_, &image_info, &allocation_info,
                              &image_, &allocation_, nullptr),
               "Could not create the fog shadow volume");
    view_ = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{image_},
        vk::ImageViewType::e3D,
        format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                  1}});
    dims_ = dims;
    write_storage_images(device_, set_, std::array{view_});
    ++generation_;
}

bool FogVolumeVulkan::ensure(const FogShadowConstants& constants) {
    if (constants.enabled == 0U || constants.dims == dims_) {
        return false;
    }
    device_.waitIdle();
    destroy();
    create(constants.dims);
    next_slice_ = 0;
    return true;
}

void FogVolumeVulkan::record(vk::CommandBuffer command_buffer,
                             vk::DescriptorSet frame_set,
                             const FogShadowConstants& constants) {
    FogShadowConstants slab = constants;
    const bool fresh = !initialized_;
    if (!initialized_) {
        image_barrier(command_buffer,
                      ImageBarrier{vk::Image{image_},
                                   vk::ImageLayout::eUndefined,
                                   vk::ImageLayout::eGeneral,
                                   vk::PipelineStageFlagBits::eTopOfPipe,
                                   {},
                                   vk::PipelineStageFlagBits::eComputeShader,
                                   vk::AccessFlagBits::eShaderWrite});
        initialized_ = true;
    }
    if (constants.enabled == 0U) {
        return;
    }
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute, pipeline_);
    const std::array sets{frame_set, set_};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute, layout_,
                                      0, sets, {});
    const std::uint32_t total_groups =
        group_count(constants.dims[2], group_size);
    const std::uint32_t phases =
        fresh ? 1U : std::min(refresh_phases(constants.dims), total_groups);
    const std::uint32_t groups_per_phase = (total_groups + phases - 1) / phases;
    if (next_slice_ >= total_groups) {
        next_slice_ = 0;
    }
    const std::uint32_t first_group = next_slice_;
    const std::uint32_t groups =
        std::min(groups_per_phase, total_groups - first_group);
    next_slice_ = first_group + groups;
    slab.slice_begin = first_group * group_size;
    command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eCompute, 0,
                                 sizeof(FogShadowConstants), &slab);
    command_buffer.dispatch(group_count(constants.dims[0], group_size),
                            group_count(constants.dims[1], group_size), groups);
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{image_}, vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderWrite,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderRead});
}

} // namespace voxel
