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
    static constexpr vk::Format position_format =
        vk::Format::eR32G32B32A32Sfloat;
    static constexpr vk::Format albedo_format = vk::Format::eR16G16B16A16Sfloat;
    static constexpr vk::Format irradiance_format =
        vk::Format::eR16G16B16A16Sfloat;
    static constexpr vk::Format surface_format = vk::Format::eR32Uint;
    static constexpr vk::Format material_format = vk::Format::eR8G8Unorm;
    static constexpr vk::Format meta_format = vk::Format::eR32G32B32A32Uint;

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
    [[nodiscard]] const TargetImage& irradiance_noisy() const noexcept {
        return irradiance_noisy_;
    }
    [[nodiscard]] const TargetImage& specular_noisy() const noexcept {
        return specular_noisy_;
    }
    [[nodiscard]] const TargetImage&
    history_irradiance(std::uint32_t parity) const noexcept {
        return history_irradiance_[parity & 1U];
    }
    [[nodiscard]] const TargetImage&
    history_specular(std::uint32_t parity) const noexcept {
        return history_specular_[parity & 1U];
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
    [[nodiscard]] const TargetImage& specular_filter_a() const noexcept {
        return specular_filter_a_;
    }
    [[nodiscard]] const TargetImage& specular_filter_b() const noexcept {
        return specular_filter_b_;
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
    TargetImage irradiance_noisy_{};
    TargetImage specular_noisy_{};
    std::array<TargetImage, 2> history_irradiance_{};
    std::array<TargetImage, 2> history_specular_{};
    std::array<TargetImage, 2> history_meta_{};
    TargetImage filter_a_{};
    TargetImage filter_b_{};
    TargetImage specular_filter_a_{};
    TargetImage specular_filter_b_{};
};

} // namespace voxel
