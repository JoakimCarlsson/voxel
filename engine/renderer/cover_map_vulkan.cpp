#include "renderer/cover_map_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/voxel_constants.hpp"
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

#include <array>

namespace voxel {
namespace {

constexpr std::uint32_t local_size = 8;
constexpr vk::Format cover_format = vk::Format::eR32Sfloat;

} // namespace

CoverMapVulkan::CoverMapVulkan(vk::Device device, VmaAllocator_T* allocator,
                               vk::DescriptorSetLayout frame_layout)
    : device_{device}, allocator_{allocator} {
    try {
        const VkImageCreateInfo image_info =
            vk::ImageCreateInfo{{},
                                vk::ImageType::e2D,
                                cover_format,
                                vk::Extent3D{cover_map_size, cover_map_size, 1},
                                1,
                                1,
                                vk::SampleCountFlagBits::e1,
                                vk::ImageTiling::eOptimal,
                                vk::ImageUsageFlagBits::eStorage,
                                vk::SharingMode::eExclusive};
        VmaAllocationCreateInfo allocation_info{};
        allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
        require_vk(vmaCreateImage(allocator_, &image_info, &allocation_info,
                                  &cover_image_, &cover_allocation_, nullptr),
                   "Could not create the cover map");
        cover_view_ = device_.createImageView(vk::ImageViewCreateInfo{
            {},
            vk::Image{cover_image_},
            vk::ImageViewType::e2D,
            cover_format,
            {},
            vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                      1}});

        cover_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout});
        cover_pipeline_ = create_compute_pipeline(device_, cover_layout_,
                                                  shaders::cover_map_comp);
    } catch (...) {
        cleanup();
        throw;
    }
}

CoverMapVulkan::~CoverMapVulkan() {
    cleanup();
}

void CoverMapVulkan::cleanup() noexcept {
    for (vk::Pipeline* pipeline : {&cover_pipeline_}) {
        if (device_ && *pipeline) {
            device_.destroyPipeline(*pipeline);
        }
        *pipeline = nullptr;
    }
    for (vk::PipelineLayout* layout : {&cover_layout_}) {
        if (device_ && *layout) {
            device_.destroyPipelineLayout(*layout);
        }
        *layout = nullptr;
    }
    if (device_ && cover_view_) {
        device_.destroyImageView(cover_view_);
    }
    cover_view_ = nullptr;
    if (allocator_ != nullptr && cover_image_ != nullptr) {
        vmaDestroyImage(allocator_, cover_image_, cover_allocation_);
    }
    cover_image_ = nullptr;
    cover_allocation_ = nullptr;
}

void CoverMapVulkan::prepare(vk::CommandBuffer command_buffer) {
    if (prepared_) {
        return;
    }
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{cover_image_},
                               vk::ImageLayout::eUndefined,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eTopOfPipe,
                               {},
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderWrite});
    prepared_ = true;
}

void CoverMapVulkan::record_cover(vk::CommandBuffer command_buffer,
                                  vk::DescriptorSet frame_set) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                cover_pipeline_);
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                      cover_layout_, 0, frame_set, {});
    command_buffer.dispatch(group_count(cover_map_size, local_size),
                            group_count(cover_map_size, local_size), 1);
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{cover_image_},
                               vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderWrite,
                               vk::PipelineStageFlagBits::eComputeShader |
                                   vk::PipelineStageFlagBits::eVertexShader |
                                   vk::PipelineStageFlagBits::eFragmentShader,
                               vk::AccessFlagBits::eShaderRead |
                                   vk::AccessFlagBits::eShaderWrite});
}

} // namespace voxel
