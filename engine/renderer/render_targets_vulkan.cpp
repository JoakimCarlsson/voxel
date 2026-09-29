#include "renderer/render_targets_vulkan.hpp"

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

#include <stdexcept>
#include <string>

namespace voxel {

namespace {

constexpr vk::ImageUsageFlags attachment_usage =
    vk::ImageUsageFlagBits::eColorAttachment | vk::ImageUsageFlagBits::eStorage;
constexpr vk::ImageUsageFlags storage_usage = vk::ImageUsageFlagBits::eStorage;
constexpr vk::ImageUsageFlags meta_usage =
    vk::ImageUsageFlagBits::eStorage | vk::ImageUsageFlagBits::eTransferDst;

} // namespace

RenderTargetsVulkan::RenderTargetsVulkan(vk::PhysicalDevice physical_device,
                                         vk::Device device,
                                         VmaAllocator_T* allocator)
    : physical_device_{physical_device}, device_{device},
      allocator_{allocator} {
    require_format(position_format,
                   vk::FormatFeatureFlagBits::eColorAttachment |
                       vk::FormatFeatureFlagBits::eStorageImage);
    require_format(albedo_format, vk::FormatFeatureFlagBits::eColorAttachment |
                                      vk::FormatFeatureFlagBits::eStorageImage);
    require_format(surface_format,
                   vk::FormatFeatureFlagBits::eColorAttachment |
                       vk::FormatFeatureFlagBits::eStorageImage);
    require_format(material_format,
                   vk::FormatFeatureFlagBits::eColorAttachment |
                       vk::FormatFeatureFlagBits::eStorageImage);
    require_format(irradiance_format, vk::FormatFeatureFlagBits::eStorageImage);
    require_format(meta_format, vk::FormatFeatureFlagBits::eStorageImage |
                                    vk::FormatFeatureFlagBits::eTransferDst);
    require_format(color_meta_format,
                   vk::FormatFeatureFlagBits::eStorageImage |
                       vk::FormatFeatureFlagBits::eTransferDst);
    require_format(particle_format,
                   vk::FormatFeatureFlagBits::eColorAttachment |
                       vk::FormatFeatureFlagBits::eColorAttachmentBlend |
                       vk::FormatFeatureFlagBits::eStorageImage);
}

RenderTargetsVulkan::~RenderTargetsVulkan() {
    destroy();
}

void RenderTargetsVulkan::require_format(
    vk::Format format, vk::FormatFeatureFlags features) const {
    const vk::FormatProperties properties =
        physical_device_.getFormatProperties(format);
    if ((properties.optimalTilingFeatures & features) != features) {
        throw std::runtime_error{"Render target format is not supported: " +
                                 vk::to_string(format)};
    }
}

bool RenderTargetsVulkan::ensure(vk::Extent2D extent) {
    if (position_.image != nullptr && extent == extent_) {
        return false;
    }
    if (device_) {
        device_.waitIdle();
    }
    destroy();
    create(extent);
    ++generation_;
    return true;
}

TargetImage RenderTargetsVulkan::create_image(vk::Format format,
                                              vk::ImageUsageFlags usage,
                                              vk::Extent2D extent) const {
    const VkImageCreateInfo image_info =
        vk::ImageCreateInfo{{},
                            vk::ImageType::e2D,
                            format,
                            vk::Extent3D{extent.width, extent.height, 1},
                            1,
                            1,
                            vk::SampleCountFlagBits::e1,
                            vk::ImageTiling::eOptimal,
                            usage,
                            vk::SharingMode::eExclusive,
                            0,
                            nullptr,
                            vk::ImageLayout::eUndefined};
    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;

    TargetImage image{};
    image.format = format;
    require_vk(vmaCreateImage(allocator_, &image_info, &allocation_info,
                              &image.image, &image.allocation, nullptr),
               "Could not create a render target image");
    image.view = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{image.image},
        vk::ImageViewType::e2D,
        format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                  1}});
    return image;
}

void RenderTargetsVulkan::destroy_image(TargetImage& image) noexcept {
    if (device_ && image.view) {
        device_.destroyImageView(image.view);
    }
    if (allocator_ != nullptr && image.image != nullptr) {
        vmaDestroyImage(allocator_, image.image, image.allocation);
    }
    image = TargetImage{};
}

void RenderTargetsVulkan::create(vk::Extent2D extent) {
    extent_ = extent;
    position_ = create_image(position_format, attachment_usage, extent);
    albedo_ = create_image(albedo_format, attachment_usage, extent);
    surface_ = create_image(surface_format, attachment_usage, extent);
    material_ = create_image(material_format, attachment_usage, extent);
    irradiance_ = create_image(irradiance_format, storage_usage, extent);
    specular_ = create_image(irradiance_format, storage_usage, extent);
    const vk::Extent2D visibility = visibility_extent_of(extent);
    visibility_noisy_ =
        create_image(irradiance_format, storage_usage, visibility);
    for (TargetImage& image : history_visibility_) {
        image = create_image(irradiance_format, storage_usage, visibility);
    }
    for (TargetImage& image : history_meta_) {
        image = create_image(meta_format, meta_usage, visibility);
    }
    filter_a_ = create_image(irradiance_format, storage_usage, visibility);
    filter_b_ = create_image(irradiance_format, storage_usage, visibility);
    particles_ = create_image(particle_format, attachment_usage, extent);
    weather_layer_ = create_image(particle_format, attachment_usage, extent);
    reflection_ = create_image(irradiance_format, storage_usage, visibility);
    const vk::Extent2D fog = fog_extent_of(extent);
    fog_noisy_ = create_image(irradiance_format, storage_usage, fog);
    for (TargetImage& image : fog_history_) {
        image = create_image(irradiance_format, storage_usage, fog);
    }
    fog_resolved_ = create_image(irradiance_format, storage_usage, fog);
    const vk::Extent2D clouds = cloud_extent_of(extent);
    for (TargetImage* image :
         {&cloud_light_, &cloud_sky_visibility_, &cloud_history_light_[0],
          &cloud_history_light_[1], &cloud_history_visibility_[0],
          &cloud_history_visibility_[1], &cloud_resolved_light_,
          &cloud_resolved_visibility_}) {
        *image = create_image(irradiance_format, storage_usage, clouds);
    }
    color_current_ = create_image(irradiance_format, storage_usage, extent);
    for (std::uint32_t level = 0; level < bloom_levels; ++level) {
        bloom_down_[level] =
            create_image(irradiance_format, storage_usage, bloom_extent(level));
        if (level + 1 < bloom_levels) {
            bloom_up_[level] = create_image(irradiance_format, storage_usage,
                                            bloom_extent(level));
        }
    }
    for (TargetImage& image : color_history_) {
        image = create_image(irradiance_format, storage_usage, extent);
    }
    for (TargetImage& image : color_meta_) {
        image = create_image(color_meta_format, meta_usage, extent);
    }
    clear_history_ = true;
}

void RenderTargetsVulkan::destroy() noexcept {
    for (TargetImage& image : bloom_up_) {
        destroy_image(image);
    }
    for (TargetImage& image : bloom_down_) {
        destroy_image(image);
    }
    for (TargetImage& image : color_meta_) {
        destroy_image(image);
    }
    for (TargetImage& image : color_history_) {
        destroy_image(image);
    }
    destroy_image(color_current_);
    for (TargetImage* image :
         {&cloud_light_, &cloud_sky_visibility_, &cloud_history_light_[0],
          &cloud_history_light_[1], &cloud_history_visibility_[0],
          &cloud_history_visibility_[1], &cloud_resolved_light_,
          &cloud_resolved_visibility_}) {
        destroy_image(*image);
    }
    destroy_image(fog_resolved_);
    for (TargetImage& image : fog_history_) {
        destroy_image(image);
    }
    destroy_image(fog_noisy_);
    destroy_image(reflection_);
    destroy_image(weather_layer_);
    destroy_image(particles_);
    destroy_image(filter_b_);
    destroy_image(filter_a_);
    for (TargetImage& image : history_meta_) {
        destroy_image(image);
    }
    for (TargetImage& image : history_visibility_) {
        destroy_image(image);
    }
    destroy_image(visibility_noisy_);
    destroy_image(specular_);
    destroy_image(irradiance_);
    destroy_image(material_);
    destroy_image(surface_);
    destroy_image(albedo_);
    destroy_image(position_);
    extent_ = vk::Extent2D{};
}

void RenderTargetsVulkan::prepare_frame(vk::CommandBuffer command_buffer) {
    const vk::PipelineStageFlags all_shaders =
        vk::PipelineStageFlagBits::eComputeShader |
        vk::PipelineStageFlagBits::eFragmentShader |
        vk::PipelineStageFlagBits::eColorAttachmentOutput;
    const vk::AccessFlags all_access =
        vk::AccessFlagBits::eShaderRead | vk::AccessFlagBits::eShaderWrite |
        vk::AccessFlagBits::eColorAttachmentWrite;
    const auto prepare_image = [&](TargetImage& image) {
        if (image.initialized) {
            return;
        }
        image_barrier(command_buffer,
                      ImageBarrier{vk::Image{image.image},
                                   vk::ImageLayout::eUndefined,
                                   vk::ImageLayout::eGeneral,
                                   vk::PipelineStageFlagBits::eTopOfPipe,
                                   {},
                                   all_shaders,
                                   all_access});
        image.initialized = true;
    };

    for (TargetImage* image : {&position_,
                               &albedo_,
                               &surface_,
                               &material_,
                               &irradiance_,
                               &specular_,
                               &visibility_noisy_,
                               &history_visibility_[0],
                               &history_visibility_[1],
                               &filter_a_,
                               &filter_b_,
                               &particles_,
                               &weather_layer_,
                               &reflection_,
                               &fog_noisy_,
                               &fog_history_[0],
                               &fog_history_[1],
                               &fog_resolved_,
                               &color_current_,
                               &color_history_[0],
                               &color_history_[1],
                               &cloud_light_,
                               &cloud_sky_visibility_,
                               &cloud_history_light_[0],
                               &cloud_history_light_[1],
                               &cloud_history_visibility_[0],
                               &cloud_history_visibility_[1],
                               &cloud_resolved_light_,
                               &cloud_resolved_visibility_}) {
        prepare_image(*image);
    }

    for (TargetImage& image : bloom_down_) {
        prepare_image(image);
    }
    for (TargetImage& image : bloom_up_) {
        prepare_image(image);
    }

    if (clear_history_) {
        for (TargetImage* image : {&history_meta_[0], &history_meta_[1],
                                   &color_meta_[0], &color_meta_[1]}) {
            image_barrier(command_buffer,
                          ImageBarrier{vk::Image{image->image},
                                       vk::ImageLayout::eUndefined,
                                       vk::ImageLayout::eTransferDstOptimal,
                                       vk::PipelineStageFlagBits::eTopOfPipe,
                                       {},
                                       vk::PipelineStageFlagBits::eTransfer,
                                       vk::AccessFlagBits::eTransferWrite});
            const vk::ClearColorValue zero{std::array<std::uint32_t, 4>{}};
            const vk::ImageSubresourceRange range{
                vk::ImageAspectFlagBits::eColor, 0, 1, 0, 1};
            command_buffer.clearColorImage(vk::Image{image->image},
                                           vk::ImageLayout::eTransferDstOptimal,
                                           zero, range);
            image_barrier(
                command_buffer,
                ImageBarrier{vk::Image{image->image},
                             vk::ImageLayout::eTransferDstOptimal,
                             vk::ImageLayout::eGeneral,
                             vk::PipelineStageFlagBits::eTransfer,
                             vk::AccessFlagBits::eTransferWrite,
                             vk::PipelineStageFlagBits::eComputeShader,
                             vk::AccessFlagBits::eShaderRead |
                                 vk::AccessFlagBits::eShaderWrite});
            image->initialized = true;
        }
        clear_history_ = false;
    }
}

} // namespace voxel
