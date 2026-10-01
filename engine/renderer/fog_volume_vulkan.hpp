#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

/** Edge length in metres of one fog shadow volume cell. */
inline constexpr float fog_shadow_cell_meters = 0.5F;
/** Cell budget the fog shadow compute pass updates per frame. */
inline constexpr std::uint32_t fog_shadow_cells_per_frame = 1U << 20;
/** Maximum number of frames a full fog shadow refresh is spread over. */
inline constexpr std::uint32_t fog_shadow_max_phases = 8;

/** Push constants for the fog shadow pass: volume origin, cell size,
 * dimensions, enable flag and first slice to update. */
struct FogShadowConstants {
    Vec3 origin{};
    float cell{};
    std::array<std::uint32_t, 3> dims{};
    std::uint32_t enabled{};
    std::uint32_t slice_begin{};
    std::array<std::uint32_t, 3> reserved{};
};

static_assert(sizeof(FogShadowConstants) == 48);

/** @brief Derives the fog shadow volume from the frame's world volume and fog;
 * returns a disabled value when either is absent. */
[[nodiscard]] FogShadowConstants
make_fog_shadow_constants(const RenderFrame& frame) noexcept;

/** Owns the 3D fog shadow image and the compute pipeline that refreshes it in
 * slices. */
class FogVolumeVulkan final {
  public:
    static constexpr vk::Format format = vk::Format::eR32Sfloat;

    /** @brief Creates the descriptors, pipeline and a 1x1x1 placeholder volume;
     * cleans up and rethrows on failure. */
    FogVolumeVulkan(vk::Device device, VmaAllocator_T* allocator,
                    vk::DescriptorSetLayout frame_layout);
    /** @brief Releases the image, pipeline and descriptors. */
    ~FogVolumeVulkan();
    /** Not copyable: owns Vulkan handles. */
    FogVolumeVulkan(const FogVolumeVulkan&) = delete;
    /** Not copy-assignable: owns Vulkan handles. */
    FogVolumeVulkan& operator=(const FogVolumeVulkan&) = delete;

    /**
     * @brief Recreates the volume when the enabled constants request different
     * dimensions.
     * @return True when the image was replaced; the device is idled first.
     */
    bool ensure(const FogShadowConstants& constants);
    /**
     * @brief Records the update of the next slab of volume slices, or only the
     * initial layout transition when fog is disabled. A freshly created volume
     * is updated in a single phase.
     */
    void record(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set,
                const FogShadowConstants& constants);

    /** @brief View of the fog shadow volume. */
    [[nodiscard]] vk::ImageView view() const noexcept {
        return view_;
    }
    /** @brief Counter that increases each time the image is recreated, so
     * holders of the view can rebind. */
    [[nodiscard]] std::uint32_t generation() const noexcept {
        return generation_;
    }

  private:
    /** @brief Creates the image and view for the dimensions, rebinds the
     * storage descriptor and bumps the generation. */
    void create(std::array<std::uint32_t, 3> dims);
    /** @brief Destroys the image and view and marks the volume uninitialised.
     */
    void destroy() noexcept;
    /** @brief Destroys the volume and every other owned Vulkan object. */
    void cleanup() noexcept;

    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    vk::DescriptorSetLayout image_layout_{};
    vk::DescriptorPool pool_{};
    vk::DescriptorSet set_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    VkImage image_{};
    VmaAllocation_T* allocation_{};
    vk::ImageView view_{};
    std::array<std::uint32_t, 3> dims_{};
    std::uint32_t generation_{};
    std::uint32_t next_slice_{};
    bool initialized_{};
};

} // namespace voxel
