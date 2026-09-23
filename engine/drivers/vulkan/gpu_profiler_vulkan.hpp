#pragma once

#include <cstdint>
#include <vector>
#include <voxel/profiler.hpp>
#include <vulkan/vulkan.hpp>

namespace tracy {
class VkCtx;
} // namespace tracy

namespace voxel {

struct GpuProfilerDevice {
    vk::PhysicalDevice physical_device;
    vk::Device device;
    vk::Queue queue;
    std::uint32_t queue_family{};
    vk::CommandBuffer command_buffer;
};

class GpuProfilerVulkan final {
  public:
    explicit GpuProfilerVulkan(const GpuProfilerDevice& device);
    ~GpuProfilerVulkan();

    GpuProfilerVulkan(const GpuProfilerVulkan&) = delete;
    GpuProfilerVulkan& operator=(const GpuProfilerVulkan&) = delete;
    GpuProfilerVulkan(GpuProfilerVulkan&&) = delete;
    GpuProfilerVulkan& operator=(GpuProfilerVulkan&&) = delete;

    void begin_frame(vk::CommandBuffer command_buffer);
    void end_frame(vk::CommandBuffer command_buffer);
    void collect();

    [[nodiscard]] std::int32_t begin_zone(vk::CommandBuffer command_buffer,
                                          std::uint32_t name);
    void end_zone(vk::CommandBuffer command_buffer, std::int32_t zone);

    [[nodiscard]] tracy::VkCtx* tracy_context() const noexcept {
        return tracy_;
    }

  private:
    struct PendingZone {
        std::uint32_t name{};
        std::int32_t parent{-1};
        std::uint32_t begin_query{};
        std::uint32_t end_query{};
    };

    vk::Device device_{};
    vk::QueryPool pool_{};
    double nanoseconds_per_tick_{};
    std::uint64_t valid_mask_{};
    std::vector<PendingZone> zones_;
    std::vector<std::int32_t> stack_;
    std::vector<std::uint64_t> results_;
    std::uint32_t next_query_{};
    std::uint64_t frame_{};
    bool recording_{false};
    bool pending_{false};
    tracy::VkCtx* tracy_{};
};

class GpuZoneScope final {
  public:
    GpuZoneScope(GpuProfilerVulkan* profiler, vk::CommandBuffer command_buffer,
                 const ProfileName& name);
    ~GpuZoneScope();

    GpuZoneScope(const GpuZoneScope&) = delete;
    GpuZoneScope& operator=(const GpuZoneScope&) = delete;
    GpuZoneScope(GpuZoneScope&&) = delete;
    GpuZoneScope& operator=(GpuZoneScope&&) = delete;

  private:
    GpuProfilerVulkan* profiler_{};
    vk::CommandBuffer command_buffer_{};
    std::int32_t zone_{-1};
};

} // namespace voxel
