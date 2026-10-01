#pragma once

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

/** A 2D render target image with its allocation, view, format and first-use
 * flag. */
struct TargetImage {
    VkImage image{};
    VmaAllocation_T* allocation{};
    vk::ImageView view{};
    vk::Format format{};
    bool initialized{};
};

/** Owns every screen-sized render target of the renderer, recreated when the
 * resolution changes. */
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

    /** @brief Verifies the device supports every target format and throws
     * std::runtime_error naming the first unsupported one. */
    RenderTargetsVulkan(vk::PhysicalDevice physical_device, vk::Device device,
                        VmaAllocator_T* allocator);
    /** @brief Destroys all targets. */
    ~RenderTargetsVulkan();

    /** @brief Copying is disabled; the object owns GPU resources. */
    RenderTargetsVulkan(const RenderTargetsVulkan&) = delete;
    /** @brief Copy assignment is disabled; the object owns GPU resources. */
    RenderTargetsVulkan& operator=(const RenderTargetsVulkan&) = delete;

    /**
     * @brief Recreates all targets after waiting for the device when the extent
     * changed.
     * @return True when the targets were recreated and the generation advanced.
     */
    bool ensure(vk::Extent2D extent);
    /** @brief Transitions uninitialized targets to the general layout and
     * zeroes the history metadata after a recreation. */
    void prepare_frame(vk::CommandBuffer command_buffer);

    /** @brief Returns the full render resolution. */
    [[nodiscard]] vk::Extent2D extent() const noexcept {
        return extent_;
    }
    /** @brief Returns the half-resolution extent used by visibility and
     * filtering. */
    [[nodiscard]] vk::Extent2D visibility_extent() const noexcept {
        return visibility_extent_of(extent_);
    }
    /** @brief Returns the half-resolution extent for the given full extent,
     * rounded up. */
    [[nodiscard]] static vk::Extent2D
    visibility_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + 1) / 2, (extent.height + 1) / 2};
    }
    /** @brief Returns the fog target extent. */
    [[nodiscard]] vk::Extent2D fog_extent() const noexcept {
        return fog_extent_of(extent_);
    }
    /** @brief Returns the fog extent for the given full extent, divided by the
     * fog scale and rounded up. */
    [[nodiscard]] static vk::Extent2D
    fog_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + fog_scale - 1) / fog_scale,
                            (extent.height + fog_scale - 1) / fog_scale};
    }
    /** @brief Returns the cloud target extent. */
    [[nodiscard]] vk::Extent2D cloud_extent() const noexcept {
        return cloud_extent_of(extent_);
    }
    /** @brief Returns the cloud extent for the given full extent, divided by
     * the cloud scale and rounded up. */
    [[nodiscard]] static vk::Extent2D
    cloud_extent_of(vk::Extent2D extent) noexcept {
        return vk::Extent2D{(extent.width + cloud_scale - 1) / cloud_scale,
                            (extent.height + cloud_scale - 1) / cloud_scale};
    }
    /** @brief Returns a counter that increases whenever the targets are
     * recreated, so users can detect stale bindings. */
    [[nodiscard]] std::uint32_t generation() const noexcept {
        return generation_;
    }
    /** @brief Returns the world position G-buffer target. */
    [[nodiscard]] const TargetImage& position() const noexcept {
        return position_;
    }
    /** @brief Returns the albedo G-buffer target. */
    [[nodiscard]] const TargetImage& albedo() const noexcept {
        return albedo_;
    }
    /** @brief Returns the surface G-buffer target. */
    [[nodiscard]] const TargetImage& surface() const noexcept {
        return surface_;
    }
    /** @brief Returns the material G-buffer target. */
    [[nodiscard]] const TargetImage& material() const noexcept {
        return material_;
    }
    /** @brief Returns the diffuse irradiance target. */
    [[nodiscard]] const TargetImage& irradiance() const noexcept {
        return irradiance_;
    }
    /** @brief Returns the specular lighting target. */
    [[nodiscard]] const TargetImage& specular() const noexcept {
        return specular_;
    }
    /** @brief Returns the unfiltered visibility target. */
    [[nodiscard]] const TargetImage& visibility_noisy() const noexcept {
        return visibility_noisy_;
    }
    /** @brief Returns the temporal visibility history target for the parity. */
    [[nodiscard]] const TargetImage&
    history_visibility(std::uint32_t parity) const noexcept {
        return history_visibility_[parity & 1U];
    }
    /** @brief Returns the temporal visibility metadata target for the parity.
     */
    [[nodiscard]] const TargetImage&
    history_meta(std::uint32_t parity) const noexcept {
        return history_meta_[parity & 1U];
    }
    /** @brief Returns the first ping-pong target of the spatial filter. */
    [[nodiscard]] const TargetImage& filter_a() const noexcept {
        return filter_a_;
    }
    /** @brief Returns the second ping-pong target of the spatial filter. */
    [[nodiscard]] const TargetImage& filter_b() const noexcept {
        return filter_b_;
    }
    /** @brief Returns the particle color target. */
    [[nodiscard]] const TargetImage& particles() const noexcept {
        return particles_;
    }
    /** @brief Returns the surface reflection target. */
    [[nodiscard]] const TargetImage& reflection() const noexcept {
        return reflection_;
    }
    /** @brief Returns the sharp weather particle layer target. */
    [[nodiscard]] const TargetImage& weather_layer() const noexcept {
        return weather_layer_;
    }
    /** @brief Returns the unfiltered fog target. */
    [[nodiscard]] const TargetImage& fog_noisy() const noexcept {
        return fog_noisy_;
    }
    /** @brief Returns the fog history target for the parity. */
    [[nodiscard]] const TargetImage&
    fog_history(std::uint32_t parity) const noexcept {
        return fog_history_[parity & 1U];
    }
    /** @brief Returns the temporally resolved fog target. */
    [[nodiscard]] const TargetImage& fog_resolved() const noexcept {
        return fog_resolved_;
    }
    /** @brief Returns the unfiltered cloud light target. */
    [[nodiscard]] const TargetImage& cloud_light() const noexcept {
        return cloud_light_;
    }
    /** @brief Returns the unfiltered cloud sky visibility target. */
    [[nodiscard]] const TargetImage& cloud_sky_visibility() const noexcept {
        return cloud_sky_visibility_;
    }
    /** @brief Returns the cloud light history target for the parity. */
    [[nodiscard]] const TargetImage&
    cloud_history_light(std::uint32_t parity) const noexcept {
        return cloud_history_light_[parity & 1U];
    }
    /** @brief Returns the cloud visibility history target for the parity. */
    [[nodiscard]] const TargetImage&
    cloud_history_visibility(std::uint32_t parity) const noexcept {
        return cloud_history_visibility_[parity & 1U];
    }
    /** @brief Returns the temporally resolved cloud light target. */
    [[nodiscard]] const TargetImage& cloud_resolved_light() const noexcept {
        return cloud_resolved_light_;
    }
    /** @brief Returns the temporally resolved cloud visibility target. */
    [[nodiscard]] const TargetImage&
    cloud_resolved_visibility() const noexcept {
        return cloud_resolved_visibility_;
    }
    /** @brief Returns the HDR color target of the current frame. */
    [[nodiscard]] const TargetImage& color_current() const noexcept {
        return color_current_;
    }
    /** @brief Returns the extent of the bloom level, halved once more per level
     * starting from half resolution. */
    [[nodiscard]] vk::Extent2D
    bloom_extent(std::uint32_t level) const noexcept {
        vk::Extent2D result = extent_;
        for (std::uint32_t i = 0; i <= level; ++i) {
            result.width = (result.width + 1) / 2;
            result.height = (result.height + 1) / 2;
        }
        return result;
    }
    /** @brief Returns the bloom downsample target for the level. */
    [[nodiscard]] const TargetImage&
    bloom_down(std::uint32_t level) const noexcept {
        return bloom_down_[level];
    }
    /** @brief Returns the bloom upsample target for the level. */
    [[nodiscard]] const TargetImage&
    bloom_up(std::uint32_t level) const noexcept {
        return bloom_up_[level];
    }
    /** @brief Returns the anti-aliased color history target for the parity. */
    [[nodiscard]] const TargetImage&
    color_history(std::uint32_t parity) const noexcept {
        return color_history_[parity & 1U];
    }
    /** @brief Returns the color history metadata target for the parity. */
    [[nodiscard]] const TargetImage&
    color_meta(std::uint32_t parity) const noexcept {
        return color_meta_[parity & 1U];
    }

  private:
    /** @brief Creates every target at the given extent and schedules the
     * history clear. */
    void create(vk::Extent2D extent);
    /** @brief Destroys every target and resets the extent. */
    void destroy() noexcept;
    /** @brief Allocates a 2D color image of the given format, usage and extent
     * with its view. */
    [[nodiscard]] TargetImage create_image(vk::Format format,
                                           vk::ImageUsageFlags usage,
                                           vk::Extent2D extent) const;
    /** @brief Destroys the image's view and allocation and resets it to empty.
     */
    void destroy_image(TargetImage& image) noexcept;
    /** @brief Throws std::runtime_error unless the format supports the features
     * with optimal tiling. */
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
