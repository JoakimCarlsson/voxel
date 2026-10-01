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

/** Device handles the GPU profiler needs. */
struct GpuProfilerDevice {
    vk::PhysicalDevice physical_device;
    vk::Device device;
    vk::Queue queue;
    std::uint32_t queue_family{};
    vk::CommandBuffer command_buffer;
    bool pipeline_statistics{};
};

/** Callback that appends counters once a frame's results are available. */
using GpuCounterReader = std::function<void(std::vector<ProfileCounter>&)>;

/** Records GPU timestamp zones and pipeline statistics per frame and submits
 * them to the frame profiler. */
class GpuProfilerVulkan final {
  public:
    /** @brief Creates the query pools and Tracy context; profiling stays off if
     * timestamps are unsupported. */
    explicit GpuProfilerVulkan(const GpuProfilerDevice& device);
    /** @brief Destroys the query pools and Tracy context. */
    ~GpuProfilerVulkan();

    GpuProfilerVulkan(const GpuProfilerVulkan&) = delete;
    GpuProfilerVulkan& operator=(const GpuProfilerVulkan&) = delete;
    GpuProfilerVulkan(GpuProfilerVulkan&&) = delete;
    GpuProfilerVulkan& operator=(GpuProfilerVulkan&&) = delete;

    /** @brief Resets the queries and starts recording zones if a profiler is
     * recording. */
    void begin_frame(vk::CommandBuffer command_buffer);
    /** @brief Stops recording and marks the frame's results as pending. */
    void end_frame(vk::CommandBuffer command_buffer);
    /** @brief Reads the pending query results and submits the zones and
     * counters. Call after the frame's fence has signalled. */
    void collect();

    /**
     * @brief Writes a begin timestamp, nested under the current zone.
     * @param name Interned profile name id.
     * @return The zone handle, or -1 if not recording or out of queries.
     */
    [[nodiscard]] std::int32_t begin_zone(vk::CommandBuffer command_buffer,
                                          std::uint32_t name);
    /** @brief Writes the end timestamp of the innermost zone; ignored if zone
     * is not the innermost. */
    void end_zone(vk::CommandBuffer command_buffer, std::int32_t zone);
    /** @brief Queues a reader that adds counters when the frame is collected;
     * ignored unless recording. */
    void read_after_frame(GpuCounterReader reader);
    /** @brief Reports whether zones are being recorded this frame. */
    [[nodiscard]] bool recording() const noexcept {
        return recording_;
    }

    /** @brief Returns the Tracy Vulkan context, or nullptr without Tracy. */
    [[nodiscard]] tracy::VkCtx* tracy_context() const noexcept {
        return tracy_;
    }

  private:
    /** A recorded zone awaiting its query results. */
    struct PendingZone {
        std::uint32_t name{};
        std::int32_t parent{-1};
        std::uint32_t begin_query{};
        std::uint32_t end_query{};
        std::int32_t statistics_query{-1};
    };

    /** @brief Appends fragment and compute invocation counters of top-level
     * zones. */
    void read_statistics(std::vector<ProfileCounter>& counters);
    /** @brief Returns the interned counter names for a zone, creating them on
     * first use. */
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

/** Scope guard that records a GPU zone around a block. */
class GpuZoneScope final {
  public:
    /** @brief Begins a zone; does nothing if profiler is null. */
    GpuZoneScope(GpuProfilerVulkan* profiler, vk::CommandBuffer command_buffer,
                 const ProfileName& name);
    /** @brief Ends the zone. */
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
