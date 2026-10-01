#include "renderer/clouds_vulkan.hpp"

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
#include <vector>

namespace voxel {
namespace {

constexpr std::uint32_t local_size = 8;
constexpr std::uint32_t noise_local_size = 4;
constexpr vk::Format noise_format = vk::Format::eR8G8B8A8Unorm;
constexpr vk::Format shadow_format = vk::Format::eR16Sfloat;
constexpr std::uint32_t sampled_bindings = 3;
constexpr std::uint32_t target_bindings = 2;

/** Which noise texture the noise shader generates. */
enum class NoiseMode : std::uint8_t { Shape, Detail, Weather };

/** Push constants for the noise shader: mode and texture size. */
struct NoiseConstants {
    std::uint32_t mode{};
    std::uint32_t size{};
    std::array<std::uint32_t, 2> padding{};
};

/** @brief Records a compute-to-compute and fragment barrier for an image that
 * stays in the general layout. */
void barrier_general(vk::CommandBuffer command_buffer, VkImage image,
                     vk::AccessFlags src_access, vk::AccessFlags dst_access) {
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{image}, vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eComputeShader,
                               src_access,
                               vk::PipelineStageFlagBits::eComputeShader |
                                   vk::PipelineStageFlagBits::eFragmentShader,
                               dst_access});
}

} // namespace

CloudsVulkan::CloudsVulkan(vk::Device device, VmaAllocator_T* allocator,
                           vk::DescriptorSetLayout frame_layout)
    : device_{device}, allocator_{allocator} {
    try {
        const vk::ImageUsageFlags noise_usage =
            vk::ImageUsageFlagBits::eStorage | vk::ImageUsageFlagBits::eSampled;
        shape_ = create_image(vk::ImageType::e3D, noise_format,
                              vk::Extent3D{shape_size, shape_size, shape_size},
                              noise_usage);
        detail_ = create_image(
            vk::ImageType::e3D, noise_format,
            vk::Extent3D{detail_size, detail_size, detail_size}, noise_usage);
        weather_ =
            create_image(vk::ImageType::e2D, noise_format,
                         vk::Extent3D{weather_size, weather_size, 1},
                         noise_usage | vk::ImageUsageFlagBits::eTransferDst);
        weather_extent_ = vk::Extent2D{weather_size, weather_size};
        shadow_ =
            create_image(vk::ImageType::e2D, shadow_format,
                         vk::Extent3D{cloud_shadow_size, cloud_shadow_size, 1},
                         vk::ImageUsageFlagBits::eStorage);

        vk::SamplerCreateInfo sampler_info{};
        sampler_info.magFilter = vk::Filter::eLinear;
        sampler_info.minFilter = vk::Filter::eLinear;
        sampler_info.addressModeU = vk::SamplerAddressMode::eRepeat;
        sampler_info.addressModeV = vk::SamplerAddressMode::eRepeat;
        sampler_info.addressModeW = vk::SamplerAddressMode::eRepeat;
        sampler_ = device_.createSampler(sampler_info);

        noise_layout_ = create_storage_image_layout(
            device_, sampled_bindings, vk::ShaderStageFlagBits::eCompute);
        std::array<vk::DescriptorSetLayoutBinding,
                   sampled_bindings + target_bindings>
            sample_bindings{};
        for (std::uint32_t binding = 0; binding < sample_bindings.size();
             ++binding) {
            sample_bindings[binding] = vk::DescriptorSetLayoutBinding{
                binding,
                binding < sampled_bindings
                    ? vk::DescriptorType::eCombinedImageSampler
                    : vk::DescriptorType::eStorageImage,
                1, vk::ShaderStageFlagBits::eCompute};
        }
        sample_layout_ = device_.createDescriptorSetLayout(
            vk::DescriptorSetLayoutCreateInfo{{}, sample_bindings});
        const std::array pool_sizes{
            vk::DescriptorPoolSize{vk::DescriptorType::eStorageImage,
                                   sampled_bindings + target_bindings},
            vk::DescriptorPoolSize{vk::DescriptorType::eCombinedImageSampler,
                                   sampled_bindings}};
        pool_ = device_.createDescriptorPool(
            vk::DescriptorPoolCreateInfo{{}, 2, pool_sizes});
        const std::array set_layouts{noise_layout_, sample_layout_};
        const std::vector<vk::DescriptorSet> sets =
            device_.allocateDescriptorSets(
                vk::DescriptorSetAllocateInfo{pool_, set_layouts});
        noise_set_ = sets[0];
        sample_set_ = sets[1];

        const vk::PushConstantRange push{vk::ShaderStageFlagBits::eCompute, 0,
                                         sizeof(NoiseConstants)};
        const std::array noise_layouts{frame_layout, noise_layout_};
        noise_pipeline_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, noise_layouts, push});
        const std::array sample_layouts{frame_layout, sample_layout_};
        sample_pipeline_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, sample_layouts});
        noise_pipeline_ = create_compute_pipeline(
            device_, noise_pipeline_layout_, shaders::cloud_noise_comp);
        shadow_pipeline_ = create_compute_pipeline(
            device_, sample_pipeline_layout_, shaders::cloud_shadow_comp);
        march_pipeline_ = create_compute_pipeline(
            device_, sample_pipeline_layout_, shaders::cloud_march_comp);
        write_sets();
    } catch (...) {
        cleanup();
        throw;
    }
}

CloudsVulkan::~CloudsVulkan() {
    cleanup();
}

void CloudsVulkan::cleanup() noexcept {
    for (vk::Pipeline* pipeline :
         {&march_pipeline_, &shadow_pipeline_, &noise_pipeline_}) {
        if (device_ && *pipeline) {
            device_.destroyPipeline(*pipeline);
        }
        *pipeline = nullptr;
    }
    for (vk::PipelineLayout* layout :
         {&sample_pipeline_layout_, &noise_pipeline_layout_}) {
        if (device_ && *layout) {
            device_.destroyPipelineLayout(*layout);
        }
        *layout = nullptr;
    }
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    noise_set_ = nullptr;
    sample_set_ = nullptr;
    for (vk::DescriptorSetLayout* layout : {&sample_layout_, &noise_layout_}) {
        if (device_ && *layout) {
            device_.destroyDescriptorSetLayout(*layout);
        }
        *layout = nullptr;
    }
    if (device_ && sampler_) {
        device_.destroySampler(sampler_);
    }
    sampler_ = nullptr;
    for (GpuImage* image : {&shadow_, &weather_, &detail_, &shape_}) {
        destroy_image(*image);
    }
    destroy_host_buffer(allocator_, weather_staging_);
}

CloudsVulkan::GpuImage
CloudsVulkan::create_image(vk::ImageType type, vk::Format format,
                           vk::Extent3D extent,
                           vk::ImageUsageFlags usage) const {
    const VkImageCreateInfo image_info =
        vk::ImageCreateInfo{{},
                            type,
                            format,
                            extent,
                            1,
                            1,
                            vk::SampleCountFlagBits::e1,
                            vk::ImageTiling::eOptimal,
                            usage,
                            vk::SharingMode::eExclusive};
    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    GpuImage result{};
    require_vk(vmaCreateImage(allocator_, &image_info, &allocation_info,
                              &result.image, &result.allocation, nullptr),
               "Could not create a cloud image");
    result.view = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{result.image},
        type == vk::ImageType::e3D ? vk::ImageViewType::e3D
                                   : vk::ImageViewType::e2D,
        format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                  1}});
    return result;
}

void CloudsVulkan::destroy_image(GpuImage& image) noexcept {
    if (device_ && image.view) {
        device_.destroyImageView(image.view);
    }
    image.view = nullptr;
    if (allocator_ != nullptr && image.image != nullptr) {
        vmaDestroyImage(allocator_, image.image, image.allocation);
    }
    image.image = nullptr;
    image.allocation = nullptr;
}

void CloudsVulkan::write_sets() {
    write_storage_images(device_, noise_set_,
                         std::array{shape_.view, detail_.view, weather_.view});
    const std::array infos{vk::DescriptorImageInfo{sampler_, shape_.view,
                                                   vk::ImageLayout::eGeneral},
                           vk::DescriptorImageInfo{sampler_, detail_.view,
                                                   vk::ImageLayout::eGeneral},
                           vk::DescriptorImageInfo{sampler_, weather_.view,
                                                   vk::ImageLayout::eGeneral}};
    std::array<vk::WriteDescriptorSet, sampled_bindings> writes{};
    for (std::uint32_t binding = 0; binding < sampled_bindings; ++binding) {
        writes[binding] =
            vk::WriteDescriptorSet{sample_set_,
                                   binding,
                                   0,
                                   1,
                                   vk::DescriptorType::eCombinedImageSampler,
                                   &infos[binding]};
    }
    device_.updateDescriptorSets(writes, {});
    bind_targets(target_light_ ? target_light_ : shadow_.view,
                 target_sky_visibility_ ? target_sky_visibility_
                                        : shadow_.view);
}

void CloudsVulkan::bind_targets(vk::ImageView light,
                                vk::ImageView sky_visibility) {
    if (light != shadow_.view) {
        target_light_ = light;
        target_sky_visibility_ = sky_visibility;
    }
    const std::array infos{
        vk::DescriptorImageInfo{nullptr, light, vk::ImageLayout::eGeneral},
        vk::DescriptorImageInfo{nullptr, sky_visibility,
                                vk::ImageLayout::eGeneral}};
    const std::array writes{
        vk::WriteDescriptorSet{sample_set_, sampled_bindings, 0, 1,
                               vk::DescriptorType::eStorageImage, &infos[0]},
        vk::WriteDescriptorSet{sample_set_, sampled_bindings + 1, 0, 1,
                               vk::DescriptorType::eStorageImage, &infos[1]}};
    device_.updateDescriptorSets(writes, {});
}

void CloudsVulkan::prepare(vk::CommandBuffer command_buffer,
                           vk::DescriptorSet frame_set) {
    if (prepared_) {
        return;
    }
    for (const GpuImage* image : {&shape_, &detail_, &weather_, &shadow_}) {
        image_barrier(command_buffer,
                      ImageBarrier{vk::Image{image->image},
                                   vk::ImageLayout::eUndefined,
                                   vk::ImageLayout::eGeneral,
                                   vk::PipelineStageFlagBits::eTopOfPipe,
                                   {},
                                   vk::PipelineStageFlagBits::eComputeShader,
                                   vk::AccessFlagBits::eShaderWrite});
    }
    generate_noise(command_buffer, frame_set);
    prepared_ = true;
}

void CloudsVulkan::dispatch_noise(vk::CommandBuffer command_buffer,
                                  vk::DescriptorSet frame_set,
                                  std::uint32_t mode, vk::Extent3D extent) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                noise_pipeline_);
    const std::array sets{frame_set, noise_set_};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                      noise_pipeline_layout_, 0, sets, {});
    const NoiseConstants constants{mode, extent.width, {}};
    command_buffer.pushConstants(noise_pipeline_layout_,
                                 vk::ShaderStageFlagBits::eCompute, 0,
                                 sizeof(constants), &constants);
    command_buffer.dispatch(group_count(extent.width, noise_local_size),
                            group_count(extent.height, noise_local_size),
                            group_count(extent.depth, noise_local_size));
}

void CloudsVulkan::generate_noise(vk::CommandBuffer command_buffer,
                                  vk::DescriptorSet frame_set) {
    dispatch_noise(command_buffer, frame_set,
                   static_cast<std::uint32_t>(NoiseMode::Shape),
                   vk::Extent3D{shape_size, shape_size, shape_size});
    dispatch_noise(command_buffer, frame_set,
                   static_cast<std::uint32_t>(NoiseMode::Detail),
                   vk::Extent3D{detail_size, detail_size, detail_size});
    dispatch_noise(command_buffer, frame_set,
                   static_cast<std::uint32_t>(NoiseMode::Weather),
                   vk::Extent3D{weather_size, weather_size, 1});
    for (const GpuImage* image : {&shape_, &detail_, &weather_}) {
        barrier_general(command_buffer, image->image,
                        vk::AccessFlagBits::eShaderWrite,
                        vk::AccessFlagBits::eShaderRead);
    }
    barrier_general(
        command_buffer, shadow_.image, vk::AccessFlagBits::eShaderWrite,
        vk::AccessFlagBits::eShaderRead | vk::AccessFlagBits::eShaderWrite);
}

void CloudsVulkan::recreate_weather(vk::CommandBuffer command_buffer,
                                    vk::Extent2D extent) {
    if (weather_extent_ == extent) {
        return;
    }
    destroy_image(weather_);
    weather_ = create_image(vk::ImageType::e2D, noise_format,
                            vk::Extent3D{extent.width, extent.height, 1},
                            vk::ImageUsageFlagBits::eStorage |
                                vk::ImageUsageFlagBits::eSampled |
                                vk::ImageUsageFlagBits::eTransferDst);
    weather_extent_ = extent;
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{weather_.image},
                               vk::ImageLayout::eUndefined,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eTopOfPipe,
                               {},
                               vk::PipelineStageFlagBits::eComputeShader |
                                   vk::PipelineStageFlagBits::eTransfer,
                               vk::AccessFlagBits::eShaderWrite |
                                   vk::AccessFlagBits::eTransferWrite});
    write_sets();
}

void CloudsVulkan::upload_weather(vk::CommandBuffer command_buffer,
                                  const Image& map) {
    const VkDeviceSize bytes = map.expected_bytes();
    weather_staging_ = create_host_buffer(
        allocator_, bytes, vk::BufferUsageFlagBits::eTransferSrc);
    write_host_buffer(allocator_, weather_staging_, map.pixels.data(), bytes);
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{weather_.image},
                               vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderRead,
                               vk::PipelineStageFlagBits::eTransfer,
                               vk::AccessFlagBits::eTransferWrite});
    const vk::BufferImageCopy region{
        0,
        0,
        0,
        vk::ImageSubresourceLayers{vk::ImageAspectFlagBits::eColor, 0, 0, 1},
        vk::Offset3D{0, 0, 0},
        vk::Extent3D{map.width, map.height, 1}};
    command_buffer.copyBufferToImage(vk::Buffer{weather_staging_.buffer},
                                     vk::Image{weather_.image},
                                     vk::ImageLayout::eGeneral, region);
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{weather_.image},
                               vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eTransfer,
                               vk::AccessFlagBits::eTransferWrite,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderRead});
}

void CloudsVulkan::set_weather_map(vk::CommandBuffer command_buffer,
                                   vk::DescriptorSet frame_set,
                                   const std::shared_ptr<const Image>& map) {
    if (map == weather_source_) {
        return;
    }
    device_.waitIdle();
    destroy_host_buffer(allocator_, weather_staging_);
    const bool authored = map != nullptr && !map->empty() &&
                          map->pixels.size() >= map->expected_bytes();
    if (authored) {
        recreate_weather(command_buffer, vk::Extent2D{map->width, map->height});
        upload_weather(command_buffer, *map);
    } else {
        recreate_weather(command_buffer,
                         vk::Extent2D{weather_size, weather_size});
        barrier_general(command_buffer, weather_.image,
                        vk::AccessFlagBits::eShaderRead,
                        vk::AccessFlagBits::eShaderWrite);
        dispatch_noise(command_buffer, frame_set,
                       static_cast<std::uint32_t>(NoiseMode::Weather),
                       vk::Extent3D{weather_size, weather_size, 1});
        barrier_general(command_buffer, weather_.image,
                        vk::AccessFlagBits::eShaderWrite,
                        vk::AccessFlagBits::eShaderRead);
    }
    weather_source_ = map;
}

void CloudsVulkan::record_shadow(vk::CommandBuffer command_buffer,
                                 vk::DescriptorSet frame_set) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                shadow_pipeline_);
    const std::array sets{frame_set, sample_set_};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                      sample_pipeline_layout_, 0, sets, {});
    command_buffer.dispatch(group_count(cloud_shadow_size, local_size),
                            group_count(cloud_shadow_size, local_size), 1);
    barrier_general(command_buffer, shadow_.image,
                    vk::AccessFlagBits::eShaderWrite,
                    vk::AccessFlagBits::eShaderRead);
}

void CloudsVulkan::record_march(vk::CommandBuffer command_buffer,
                                vk::DescriptorSet frame_set,
                                vk::Extent2D extent) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                march_pipeline_);
    const std::array sets{frame_set, sample_set_};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                      sample_pipeline_layout_, 0, sets, {});
    command_buffer.dispatch(group_count(extent.width, local_size),
                            group_count(extent.height, local_size), 1);
}

} // namespace voxel
