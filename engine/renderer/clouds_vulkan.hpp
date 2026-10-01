#pragma once

#include "renderer/vulkan_buffers.hpp"

#include <cstdint>
#include <memory>
#include <voxel/image.hpp>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

/** Owns the cloud noise, weather and shadow images and the compute pipelines
 * that generate noise, the cloud shadow map and the cloud march. */
class CloudsVulkan final {
  public:
    static constexpr std::uint32_t shape_size = 128;
    static constexpr std::uint32_t detail_size = 32;
    static constexpr std::uint32_t weather_size = 512;

    /** @brief Creates the images, sampler, descriptors and pipelines; cleans up
     * and rethrows on failure. */
    CloudsVulkan(vk::Device device, VmaAllocator_T* allocator,
                 vk::DescriptorSetLayout frame_layout);
    /** @brief Releases every owned Vulkan object and the weather staging
     * buffer. */
    ~CloudsVulkan();
    /** Not copyable: owns Vulkan handles. */
    CloudsVulkan(const CloudsVulkan&) = delete;
    /** Not copy-assignable: owns Vulkan handles. */
    CloudsVulkan& operator=(const CloudsVulkan&) = delete;

    /** @brief Binds the storage images the cloud march writes its light and sky
     * visibility to; remembered across descriptor rewrites. */
    void bind_targets(vk::ImageView light, vk::ImageView sky_visibility);
    /** @brief On the first call, transitions the images to the general layout
     * and generates the noise textures; later calls do nothing. */
    void prepare(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set);
    /**
     * @brief Switches the weather image to the authored map, or to generated
     * noise when the map is null or invalid. Does nothing when the map is the
     * one already in use; otherwise idles the device and records the upload or
     * generation.
     */
    void set_weather_map(vk::CommandBuffer command_buffer,
                         vk::DescriptorSet frame_set,
                         const std::shared_ptr<const Image>& map);
    /** @brief Records the cloud shadow map dispatch and a barrier for later
     * reads. */
    void record_shadow(vk::CommandBuffer command_buffer,
                       vk::DescriptorSet frame_set);
    /** @brief Records the cloud march dispatch over the extent. */
    void record_march(vk::CommandBuffer command_buffer,
                      vk::DescriptorSet frame_set, vk::Extent2D extent);

    /** @brief View of the cloud shadow image. */
    [[nodiscard]] vk::ImageView shadow_view() const noexcept {
        return shadow_.view;
    }

  private:
    /** An image with its allocation and view. */
    struct GpuImage {
        VkImage image{};
        VmaAllocation_T* allocation{};
        vk::ImageView view{};
    };

    /** @brief Creates an optimal-tiling image and a colour view of the matching
     * 2D or 3D type; throws on failure. */
    [[nodiscard]] GpuImage create_image(vk::ImageType type, vk::Format format,
                                        vk::Extent3D extent,
                                        vk::ImageUsageFlags usage) const;
    /** @brief Destroys the image's view and allocation and nulls them. */
    void destroy_image(GpuImage& image) noexcept;
    /** @brief Writes the noise and sample descriptor sets for the current
     * images and rebinds the march targets. */
    void write_sets();
    /** @brief Generates the shape, detail and weather noise and records the
     * barriers that publish them. */
    void generate_noise(vk::CommandBuffer command_buffer,
                        vk::DescriptorSet frame_set);
    /** @brief Dispatches the noise shader in the given mode over the extent. */
    void dispatch_noise(vk::CommandBuffer command_buffer,
                        vk::DescriptorSet frame_set, std::uint32_t mode,
                        vk::Extent3D extent);
    /** @brief Replaces the weather image when its extent differs, transitions
     * it and rewrites the descriptors. */
    void recreate_weather(vk::CommandBuffer command_buffer,
                          vk::Extent2D extent);
    /** @brief Copies the authored weather map into the weather image through a
     * staging buffer kept until the next change. */
    void upload_weather(vk::CommandBuffer command_buffer, const Image& map);
    /** @brief Destroys every owned Vulkan object and buffer. */
    void cleanup() noexcept;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    GpuImage shape_{};
    GpuImage detail_{};
    GpuImage weather_{};
    vk::Extent2D weather_extent_{};
    std::shared_ptr<const Image> weather_source_;
    HostBuffer weather_staging_{};
    vk::ImageView target_light_{};
    vk::ImageView target_sky_visibility_{};
    GpuImage shadow_{};
    vk::Sampler sampler_{};
    vk::DescriptorSetLayout noise_layout_{};
    vk::DescriptorSetLayout sample_layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet noise_set_{};
    vk::DescriptorSet sample_set_{};
    vk::PipelineLayout noise_pipeline_layout_{};
    vk::PipelineLayout sample_pipeline_layout_{};
    vk::Pipeline noise_pipeline_{};
    vk::Pipeline shadow_pipeline_{};
    vk::Pipeline march_pipeline_{};
    bool prepared_{};
};

} // namespace voxel
