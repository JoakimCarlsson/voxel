#pragma once

#include "renderer/vulkan_buffers.hpp"

#include <cstdint>
#include <memory>
#include <voxel/image.hpp>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class CloudsVulkan final {
  public:
    static constexpr std::uint32_t shape_size = 128;
    static constexpr std::uint32_t detail_size = 32;
    static constexpr std::uint32_t weather_size = 512;

    CloudsVulkan(vk::Device device, VmaAllocator_T* allocator,
                 vk::DescriptorSetLayout frame_layout);
    ~CloudsVulkan();
    CloudsVulkan(const CloudsVulkan&) = delete;
    CloudsVulkan& operator=(const CloudsVulkan&) = delete;

    void bind_targets(vk::ImageView light, vk::ImageView sky_visibility);
    void prepare(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set);
    void set_weather_map(vk::CommandBuffer command_buffer,
                         vk::DescriptorSet frame_set,
                         const std::shared_ptr<const Image>& map);
    void record_shadow(vk::CommandBuffer command_buffer,
                       vk::DescriptorSet frame_set);
    void record_march(vk::CommandBuffer command_buffer,
                      vk::DescriptorSet frame_set, vk::Extent2D extent);

    [[nodiscard]] vk::ImageView shadow_view() const noexcept {
        return shadow_.view;
    }

  private:
    struct GpuImage {
        VkImage image{};
        VmaAllocation_T* allocation{};
        vk::ImageView view{};
    };

    [[nodiscard]] GpuImage create_image(vk::ImageType type, vk::Format format,
                                        vk::Extent3D extent,
                                        vk::ImageUsageFlags usage) const;
    void destroy_image(GpuImage& image) noexcept;
    void write_sets();
    void generate_noise(vk::CommandBuffer command_buffer,
                        vk::DescriptorSet frame_set);
    void dispatch_noise(vk::CommandBuffer command_buffer,
                        vk::DescriptorSet frame_set, std::uint32_t mode,
                        vk::Extent3D extent);
    void recreate_weather(vk::CommandBuffer command_buffer,
                          vk::Extent2D extent);
    void upload_weather(vk::CommandBuffer command_buffer, const Image& map);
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
