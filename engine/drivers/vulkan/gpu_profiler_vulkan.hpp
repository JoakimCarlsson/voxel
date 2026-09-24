#pragma once

#include <cstdint>
#include <functional>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>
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
    bool pipeline_statistics{};
};

using GpuCounterReader = std::function<void(std::vector<ProfileCounter>&)>;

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
    void read_after_frame(GpuCounterReader reader);
    [[nodiscard]] bool recording() const noexcept {
        return recording_;
    }

    [[nodiscard]] tracy::VkCtx* tracy_context() const noexcept {
        return tracy_;
    }

  private:
    struct PendingZone {
        std::uint32_t name{};
        std::int32_t parent{-1};
        std::uint32_t begin_query{};
        std::uint32_t end_query{};
        std::int32_t statistics_query{-1};
    };

    void read_statistics(std::vector<ProfileCounter>& counters);
    [[nodiscard]] const std::pair<std::uint32_t, std::uint32_t>&
    statistic_names(std::uint32_t zone_name);

    vk::Device device_{};
    vk::QueryPool pool_{};
    vk::QueryPool statistics_pool_{};
    std::vector<std::uint64_t> statistics_;
    std::uint32_t next_statistics_query_{};
    std::vector<GpuCounterReader> readers_;
    std::unordered_map<std::uint32_t, std::pair<std::uint32_t, std::uint32_t>>
        statistic_names_;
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
