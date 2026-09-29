#include "renderer/weather_vulkan.hpp"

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

WeatherVulkan::WeatherVulkan(vk::Device device, VmaAllocator_T* allocator,
                             vk::DescriptorSetLayout frame_layout,
                             vk::Format depth_format)
    : device_{device}, allocator_{allocator} {
    try {
        const VkImageCreateInfo image_info = vk::ImageCreateInfo{
            {},
            vk::ImageType::e2D,
            cover_format,
            vk::Extent3D{weather_cover_size, weather_cover_size, 1},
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
                   "Could not create the weather cover map");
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
        draw_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout});
        cover_pipeline_ = create_compute_pipeline(device_, cover_layout_,
                                                  shaders::weather_cover_comp);
        draw_pipeline_ = create_particle_pipeline(
            device_, ParticlePipelineDesc{
                         draw_layout_, shaders::precipitation_vert,
                         shaders::precipitation_frag,
                         RenderTargetsVulkan::particle_format, depth_format});
    } catch (...) {
        cleanup();
        throw;
    }
}

WeatherVulkan::~WeatherVulkan() {
    cleanup();
}

void WeatherVulkan::cleanup() noexcept {
    for (vk::Pipeline* pipeline : {&draw_pipeline_, &cover_pipeline_}) {
        if (device_ && *pipeline) {
            device_.destroyPipeline(*pipeline);
        }
        *pipeline = nullptr;
    }
    for (vk::PipelineLayout* layout : {&draw_layout_, &cover_layout_}) {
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

void WeatherVulkan::prepare(vk::CommandBuffer command_buffer) {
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

void WeatherVulkan::record_cover(vk::CommandBuffer command_buffer,
                                 vk::DescriptorSet frame_set) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                cover_pipeline_);
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                      cover_layout_, 0, frame_set, {});
    command_buffer.dispatch(group_count(weather_cover_size, local_size),
                            group_count(weather_cover_size, local_size), 1);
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

void WeatherVulkan::record_precipitation(const OffscreenContext& context,
                                         const RenderTargetsVulkan& targets,
                                         vk::DescriptorSet frame_set,
                                         std::uint32_t drops) {
    const vk::CommandBuffer command_buffer = context.command_buffer;
    const TargetImage& target = targets.weather_layer();
    command_buffer.pipelineBarrier(
        vk::PipelineStageFlagBits::eComputeShader |
            vk::PipelineStageFlagBits::eLateFragmentTests,
        vk::PipelineStageFlagBits::eVertexShader |
            vk::PipelineStageFlagBits::eFragmentShader |
            vk::PipelineStageFlagBits::eEarlyFragmentTests,
        {},
        vk::MemoryBarrier{vk::AccessFlagBits::eShaderWrite |
                              vk::AccessFlagBits::eDepthStencilAttachmentWrite,
                          vk::AccessFlagBits::eShaderRead |
                              vk::AccessFlagBits::eDepthStencilAttachmentRead},
        {}, {});
    image_barrier(
        command_buffer,
        ImageBarrier{vk::Image{target.image}, vk::ImageLayout::eGeneral,
                     vk::ImageLayout::eColorAttachmentOptimal,
                     vk::PipelineStageFlagBits::eFragmentShader,
                     vk::AccessFlagBits::eShaderRead,
                     vk::PipelineStageFlagBits::eColorAttachmentOutput,
                     vk::AccessFlagBits::eColorAttachmentWrite |
                         vk::AccessFlagBits::eColorAttachmentRead});
    const vk::ClearValue clear{
        vk::ClearColorValue{std::array{0.0F, 0.0F, 0.0F, 1.0F}}};
    const vk::RenderingAttachmentInfo color{
        target.view,
        vk::ImageLayout::eColorAttachmentOptimal,
        vk::ResolveModeFlagBits::eNone,
        {},
        vk::ImageLayout::eUndefined,
        vk::AttachmentLoadOp::eClear,
        vk::AttachmentStoreOp::eStore,
        clear};
    const vk::RenderingAttachmentInfo depth{
        context.depth_view,
        vk::ImageLayout::eDepthAttachmentOptimal,
        vk::ResolveModeFlagBits::eNone,
        {},
        vk::ImageLayout::eUndefined,
        vk::AttachmentLoadOp::eLoad,
        vk::AttachmentStoreOp::eStore,
        {}};
    command_buffer.beginRendering(vk::RenderingInfo{
        {}, vk::Rect2D{{0, 0}, context.extent}, 1, 0, 1, &color, &depth});
    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics,
                                draw_pipeline_);
    command_buffer.setViewport(
        0, vk::Viewport{0.0F, 0.0F, static_cast<float>(context.extent.width),
                        static_cast<float>(context.extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, vk::Rect2D{{0, 0}, context.extent});
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics,
                                      draw_layout_, 0, frame_set, {});
    if (drops > 0) {
        command_buffer.draw(drops * precipitation_drop_vertices, 1, 0, 0);
    }
    command_buffer.endRendering();
    image_barrier(
        command_buffer,
        ImageBarrier{vk::Image{target.image},
                     vk::ImageLayout::eColorAttachmentOptimal,
                     vk::ImageLayout::eGeneral,
                     vk::PipelineStageFlagBits::eColorAttachmentOutput,
                     vk::AccessFlagBits::eColorAttachmentWrite,
                     vk::PipelineStageFlagBits::eFragmentShader,
                     vk::AccessFlagBits::eShaderRead});
}

} // namespace voxel
