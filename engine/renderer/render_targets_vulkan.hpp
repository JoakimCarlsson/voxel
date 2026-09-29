#pragma once

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

struct TargetImage {
    VkImage image{};
    VmaAllocation_T* allocation{};
    vk::ImageView view{};
    vk::Format format{};
    bool initialized{};
};

class RenderTargetsVulkan final {
  public:
    static constexpr std::uint32_t bloom_levels = 5;
    static constexpr std::uint32_t cloud_scale = 2;
    static constexpr std::uint32_t fog_scale = 4;
    static constexpr vk::Format position_format =
        vk::Format::eR32G32B32A32Sfloat;
    static constexpr vk::Format albedo_format = vk::Format::eR16G16B16A16Sfloat;
    static constexpr vk::Format irradiance_format =
        vk::Format::eR16G16B16A16Sfloat;
    static constexpr vk::Format surface_format = vk::Format::eR32Uint;
    static constexpr vk::Format material_format = vk::Format::eR8G8Unorm;
    static constexpr vk::Format meta_format = vk::Format::eR32G32B32A32Uint;
    static constexpr vk::Format color_meta_format = vk::Format::eR32G32Uint;
    static constexpr vk::Format particle_format =
        vk::Format::eR16G16B16A16Sfloat;

    RenderTargetsVulkan(vk::PhysicalDevice physical_device, vk::Device device,
                        VmaAllocator_T* allocator);
    ~RenderTargetsVulkan();

    RenderTargetsVulkan(const RenderTargetsVulkan&) = delete;
    RenderTargetsVulkan& operator=(const RenderTargetsVulkan&) = delete;

    bool ensure(vk::Extent2D extent);
    void prepare_frame(vk::CommandBuffer command_buffer);

    [[nodiscard]] vk::Extent2D extent() const noexcept {
        return extent_;
    }
    [[nodiscard]] vk::Extent2D visibility_extent() const noexcept {
        return visibility_extent_of(extent_);
    }
    [[nodiscard]] static vk::Extent2D
    visibility_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + 1) / 2, (extent.height + 1) / 2};
    }
    [[nodiscard]] vk::Extent2D fog_extent() const noexcept {
        return fog_extent_of(extent_);
    }
    [[nodiscard]] static vk::Extent2D
    fog_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + fog_scale - 1) / fog_scale,
                            (extent.height + fog_scale - 1) / fog_scale};
    }
    [[nodiscard]] vk::Extent2D cloud_extent() const noexcept {
        return cloud_extent_of(extent_);
    }
    [[nodiscard]] static vk::Extent2D
    cloud_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + cloud_scale - 1) / cloud_scale,
                            (extent.height + cloud_scale - 1) / cloud_scale};
    }
    [[nodiscard]] std::uint32_t generation() const noexcept {
        return generation_;
    }
    [[nodiscard]] const TargetImage& position() const noexcept {
        return position_;
    }
    [[nodiscard]] const TargetImage& albedo() const noexcept {
        return albedo_;
    }
    [[nodiscard]] const TargetImage& surface() const noexcept {
        return surface_;
    }
    [[nodiscard]] const TargetImage& material() const noexcept {
        return material_;
    }
    [[nodiscard]] const TargetImage& irradiance() const noexcept {
        return irradiance_;
    }
    [[nodiscard]] const TargetImage& specular() const noexcept {
        return specular_;
    }
    [[nodiscard]] const TargetImage& visibility_noisy() const noexcept {
        return visibility_noisy_;
    }
    [[nodiscard]] const TargetImage&
    history_visibility(std::uint32_t parity) const noexcept {
        return history_visibility_[parity & 1U];
    }
    [[nodiscard]] const TargetImage&
    history_meta(std::uint32_t parity) const noexcept {
        return history_meta_[parity & 1U];
    }
    [[nodiscard]] const TargetImage& filter_a() const noexcept {
        return filter_a_;
    }
    [[nodiscard]] const TargetImage& filter_b() const noexcept {
        return filter_b_;
    }
    [[nodiscard]] const TargetImage& particles() const noexcept {
        return particles_;
    }
    [[nodiscard]] const TargetImage& reflection() const noexcept {
        return reflection_;
    }
    [[nodiscard]] const TargetImage& weather_layer() const noexcept {
        return weather_layer_;
    }
    [[nodiscard]] const TargetImage& fog_noisy() const noexcept {
        return fog_noisy_;
    }
    [[nodiscard]] const TargetImage&
    fog_history(std::uint32_t parity) const noexcept {
        return fog_history_[parity & 1U];
    }
    [[nodiscard]] const TargetImage& fog_resolved() const noexcept {
        return fog_resolved_;
    }
    [[nodiscard]] const TargetImage& cloud_light() const noexcept {
        return cloud_light_;
    }
    [[nodiscard]] const TargetImage& cloud_sky_visibility() const noexcept {
        return cloud_sky_visibility_;
    }
    [[nodiscard]] const TargetImage&
    cloud_history_light(std::uint32_t parity) const noexcept {
        return cloud_history_light_[parity & 1U];
    }
    [[nodiscard]] const TargetImage&
    cloud_history_visibility(std::uint32_t parity) const noexcept {
        return cloud_history_visibility_[parity & 1U];
    }
    [[nodiscard]] const TargetImage& cloud_resolved_light() const noexcept {
        return cloud_resolved_light_;
    }
    [[nodiscard]] const TargetImage&
    cloud_resolved_visibility() const noexcept {
        return cloud_resolved_visibility_;
    }
    [[nodiscard]] const TargetImage& color_current() const noexcept {
        return color_current_;
    }
    [[nodiscard]] vk::Extent2D
    bloom_extent(std::uint32_t level) const noexcept {
        vk::Extent2D result = extent_;
        for (std::uint32_t i = 0; i <= level; ++i) {
            result.width = (result.width + 1) / 2;
            result.height = (result.height + 1) / 2;
        }
        return result;
    }
    [[nodiscard]] const TargetImage&
    bloom_down(std::uint32_t level) const noexcept {
        return bloom_down_[level];
    }
    [[nodiscard]] const TargetImage&
    bloom_up(std::uint32_t level) const noexcept {
        return bloom_up_[level];
    }
    [[nodiscard]] const TargetImage&
    color_history(std::uint32_t parity) const noexcept {
        return color_history_[parity & 1U];
    }
    [[nodiscard]] const TargetImage&
    color_meta(std::uint32_t parity) const noexcept {
        return color_meta_[parity & 1U];
    }

  private:
    void create(vk::Extent2D extent);
    void destroy() noexcept;
    [[nodiscard]] TargetImage create_image(vk::Format format,
                                           vk::ImageUsageFlags usage,
                                           vk::Extent2D extent) const;
    void destroy_image(TargetImage& image) noexcept;
    void require_format(vk::Format format,
                        vk::FormatFeatureFlags features) const;

    vk::PhysicalDevice physical_device_{};
    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::Extent2D extent_{};
    std::uint32_t generation_{};
    bool clear_history_{};
    TargetImage position_{};
    TargetImage albedo_{};
    TargetImage surface_{};
    TargetImage material_{};
    TargetImage irradiance_{};
    TargetImage specular_{};
    TargetImage visibility_noisy_{};
    std::array<TargetImage, 2> history_visibility_{};
    std::array<TargetImage, 2> history_meta_{};
    TargetImage filter_a_{};
    TargetImage filter_b_{};
    TargetImage particles_{};
    TargetImage weather_layer_{};
    TargetImage reflection_{};
    TargetImage fog_noisy_{};
    std::array<TargetImage, 2> fog_history_{};
    TargetImage fog_resolved_{};
    TargetImage cloud_light_{};
    TargetImage cloud_sky_visibility_{};
    std::array<TargetImage, 2> cloud_history_light_{};
    std::array<TargetImage, 2> cloud_history_visibility_{};
    TargetImage cloud_resolved_light_{};
    TargetImage cloud_resolved_visibility_{};
    TargetImage color_current_{};
    std::array<TargetImage, bloom_levels> bloom_down_{};
    std::array<TargetImage, bloom_levels - 1> bloom_up_{};
    std::array<TargetImage, 2> color_history_{};
    std::array<TargetImage, 2> color_meta_{};
};

} // namespace voxel
