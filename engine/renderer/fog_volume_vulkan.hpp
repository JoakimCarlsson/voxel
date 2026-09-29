#pragma once

#include "renderer/render_frame.hpp"

#include <array>
#include <cstdint>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

inline constexpr float fog_shadow_cell_meters = 0.5F;
inline constexpr std::uint32_t fog_shadow_cells_per_frame = 1U << 20;
inline constexpr std::uint32_t fog_shadow_max_phases = 8;

struct FogShadowConstants {
    Vec3 origin{};
    float cell{};
    std::array<std::uint32_t, 3> dims{};
    std::uint32_t enabled{};
    std::uint32_t slice_begin{};
    std::array<std::uint32_t, 3> reserved{};
};

static_assert(sizeof(FogShadowConstants) == 48);

[[nodiscard]] FogShadowConstants
make_fog_shadow_constants(const RenderFrame& frame) noexcept;

class FogVolumeVulkan final {
  public:
    static constexpr vk::Format format = vk::Format::eR32Sfloat;

    FogVolumeVulkan(vk::Device device, VmaAllocator_T* allocator,
                    vk::DescriptorSetLayout frame_layout);
    ~FogVolumeVulkan();
    FogVolumeVulkan(const FogVolumeVulkan&) = delete;
    FogVolumeVulkan& operator=(const FogVolumeVulkan&) = delete;

    bool ensure(const FogShadowConstants& constants);
    void record(vk::CommandBuffer command_buffer, vk::DescriptorSet frame_set,
                const FogShadowConstants& constants);

    [[nodiscard]] vk::ImageView view() const noexcept {
        return view_;
    }
    [[nodiscard]] std::uint32_t generation() const noexcept {
        return generation_;
    }

  private:
    void create(std::array<std::uint32_t, 3> dims);
    void destroy() noexcept;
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
