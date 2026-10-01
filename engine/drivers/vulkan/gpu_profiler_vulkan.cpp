#include "drivers/vulkan/gpu_profiler_vulkan.hpp"

#include "core/profiler.hpp"
#include "drivers/vulkan/profiling_vulkan.hpp"

#include <algorithm>
#include <string>
#include <utility>

namespace voxel {
namespace {

constexpr std::uint32_t query_capacity = 512;
constexpr std::uint32_t statistics_capacity = 64;
constexpr std::uint32_t statistics_per_query = 2;
constexpr vk::QueryPipelineStatisticFlags statistics_flags =
    vk::QueryPipelineStatisticFlagBits::eFragmentShaderInvocations |
    vk::QueryPipelineStatisticFlagBits::eComputeShaderInvocations;
constexpr double nanoseconds_per_millisecond = 1.0e6;

/** @brief Returns a mask covering the valid low bits of a timestamp. */
[[nodiscard]] std::uint64_t valid_bits_mask(std::uint32_t bits) noexcept {
    return bits >= 64 ? ~std::uint64_t{0} : (std::uint64_t{1} << bits) - 1;
}

} // namespace

GpuProfilerVulkan::GpuProfilerVulkan(const GpuProfilerDevice& device)
    : device_{device.device} {
    const std::vector<vk::QueueFamilyProperties> families =
        device.physical_device.getQueueFamilyProperties();
    const std::uint32_t valid_bits =
        device.queue_family < families.size()
            ? families[device.queue_family].timestampValidBits
            : 0;
    const float period =
        device.physical_device.getProperties().limits.timestampPeriod;
    if (valid_bits != 0 && period > 0.0F) {
        valid_mask_ = valid_bits_mask(valid_bits);
        nanoseconds_per_tick_ = static_cast<double>(period);
        pool_ = device_.createQueryPool(vk::QueryPoolCreateInfo{
            {}, vk::QueryType::eTimestamp, query_capacity});
        results_.resize(query_capacity);
        if (device.pipeline_statistics) {
            statistics_pool_ = device_.createQueryPool(
                vk::QueryPoolCreateInfo{{},
                                        vk::QueryType::ePipelineStatistics,
                                        statistics_capacity,
                                        statistics_flags});
            statistics_.resize(static_cast<std::size_t>(statistics_capacity) *
                               statistics_per_query);
        }
    }
    tracy_ = VOXEL_PROFILE_GPU_CONTEXT(
        static_cast<VkPhysicalDevice>(device.physical_device),
        static_cast<VkDevice>(device.device),
        static_cast<VkQueue>(device.queue),
        static_cast<VkCommandBuffer>(device.command_buffer));
    VOXEL_PROFILE_GPU_CONTEXT_NAME(tracy_, "graphics", 8);
}

GpuProfilerVulkan::~GpuProfilerVulkan() {
    if (tracy_ != nullptr) {
        VOXEL_PROFILE_GPU_DESTROY(tracy_);
    }
    if (statistics_pool_) {
        device_.destroyQueryPool(statistics_pool_);
    }
    if (pool_) {
        device_.destroyQueryPool(pool_);
    }
}

void GpuProfilerVulkan::begin_frame(vk::CommandBuffer command_buffer) {
    FrameProfiler* profiler = recording_profiler();
    zones_.clear();
    stack_.clear();
    readers_.clear();
    next_query_ = 0;
    next_statistics_query_ = 0;
    recording_ = false;
    if (!pool_ || profiler == nullptr) {
        return;
    }
    recording_ = true;
    frame_ = profiler->frame_index();
    profiler->expect_gpu();
    command_buffer.resetQueryPool(pool_, 0, query_capacity);
    if (statistics_pool_) {
        command_buffer.resetQueryPool(statistics_pool_, 0, statistics_capacity);
    }
}

void GpuProfilerVulkan::end_frame(
    [[maybe_unused]] vk::CommandBuffer command_buffer) {
    VOXEL_PROFILE_GPU_COLLECT(tracy_,
                              static_cast<VkCommandBuffer>(command_buffer));
    pending_ = recording_ && next_query_ != 0;
    recording_ = false;
}

void GpuProfilerVulkan::collect() {
    if (!pending_) {
        return;
    }
    pending_ = false;
    const vk::Result result = device_.getQueryPoolResults(
        pool_, 0, next_query_, next_query_ * sizeof(std::uint64_t),
        results_.data(), sizeof(std::uint64_t), vk::QueryResultFlagBits::e64);
    FrameProfiler* profiler = active_profiler();
    if (result != vk::Result::eSuccess || profiler == nullptr) {
        return;
    }
    std::vector<ProfileCounter> counters;
    read_statistics(counters);
    for (const GpuCounterReader& reader : readers_) {
        reader(counters);
    }
    readers_.clear();
    std::uint64_t origin = results_[zones_.front().begin_query] & valid_mask_;
    for (const PendingZone& zone : zones_) {
        origin = std::min(origin, results_[zone.begin_query] & valid_mask_);
    }
    const auto to_ms = [this, origin](std::uint64_t ticks) {
        const std::uint64_t masked = ticks & valid_mask_;
        const std::uint64_t delta = masked >= origin ? masked - origin : 0;
        return static_cast<double>(delta) * nanoseconds_per_tick_ /
               nanoseconds_per_millisecond;
    };
    std::vector<ProfileZone> zones;
    zones.reserve(zones_.size());
    for (const PendingZone& zone : zones_) {
        const double begin = to_ms(results_[zone.begin_query]);
        const double end = to_ms(results_[zone.end_query]);
        zones.push_back(ProfileZone{zone.name, zone.parent, begin,
                                    end > begin ? end - begin : 0.0});
    }
    profiler->submit_gpu(frame_, std::move(zones), counters);
}

void GpuProfilerVulkan::read_after_frame(GpuCounterReader reader) {
    if (recording_) {
        readers_.push_back(std::move(reader));
    }
}

const std::pair<std::uint32_t, std::uint32_t>&
GpuProfilerVulkan::statistic_names(std::uint32_t zone_name) {
    const auto found = statistic_names_.find(zone_name);
    if (found != statistic_names_.end()) {
        return found->second;
    }
    const std::string pass = profile_name_text(zone_name);
    return statistic_names_
        .emplace(
            zone_name,
            std::pair{
                intern_profile_name("gpu/" + pass + " fragment invocations"),
                intern_profile_name("gpu/" + pass + " compute invocations")})
        .first->second;
}

void GpuProfilerVulkan::read_statistics(std::vector<ProfileCounter>& counters) {
    if (!statistics_pool_ || next_statistics_query_ == 0) {
        return;
    }
    const std::size_t stride = statistics_per_query * sizeof(std::uint64_t);
    const vk::Result result = device_.getQueryPoolResults(
        statistics_pool_, 0, next_statistics_query_,
        next_statistics_query_ * stride, statistics_.data(), stride,
        vk::QueryResultFlagBits::e64);
    if (result != vk::Result::eSuccess) {
        return;
    }
    for (const PendingZone& zone : zones_) {
        if (zone.statistics_query < 0) {
            continue;
        }
        const auto base = static_cast<std::size_t>(zone.statistics_query) *
                          statistics_per_query;
        const std::uint64_t fragments = statistics_[base];
        const std::uint64_t compute = statistics_[base + 1];
        const auto& [fragment_name, compute_name] = statistic_names(zone.name);
        if (fragments != 0) {
            counters.push_back(
                ProfileCounter{fragment_name, static_cast<double>(fragments)});
        }
        if (compute != 0) {
            counters.push_back(
                ProfileCounter{compute_name, static_cast<double>(compute)});
        }
    }
}

std::int32_t GpuProfilerVulkan::begin_zone(vk::CommandBuffer command_buffer,
                                           std::uint32_t name) {
    if (!recording_ || next_query_ + 2 > query_capacity) {
        return -1;
    }
    const auto zone = static_cast<std::int32_t>(zones_.size());
    const std::uint32_t begin_query = next_query_;
    next_query_ += 2;
    std::int32_t statistics_query = -1;
    if (statistics_pool_ && stack_.size() == 1 &&
        next_statistics_query_ < statistics_capacity) {
        statistics_query = static_cast<std::int32_t>(next_statistics_query_++);
    }
    zones_.push_back(PendingZone{name, stack_.empty() ? -1 : stack_.back(),
                                 begin_query, begin_query + 1,
                                 statistics_query});
    stack_.push_back(zone);
    command_buffer.writeTimestamp(vk::PipelineStageFlagBits::eTopOfPipe, pool_,
                                  begin_query);
    if (statistics_query >= 0) {
        command_buffer.beginQuery(
            statistics_pool_, static_cast<std::uint32_t>(statistics_query), {});
    }
    return zone;
}

void GpuProfilerVulkan::end_zone(vk::CommandBuffer command_buffer,
                                 std::int32_t zone) {
    if (!recording_ || stack_.empty() || stack_.back() != zone) {
        return;
    }
    stack_.pop_back();
    const PendingZone& entry = zones_[static_cast<std::size_t>(zone)];
    if (entry.statistics_query >= 0) {
        command_buffer.endQuery(statistics_pool_, static_cast<std::uint32_t>(
                                                      entry.statistics_query));
    }
    command_buffer.writeTimestamp(vk::PipelineStageFlagBits::eBottomOfPipe,
                                  pool_, entry.end_query);
}

GpuZoneScope::GpuZoneScope(GpuProfilerVulkan* profiler,
                           vk::CommandBuffer command_buffer,
                           const ProfileName& name)
    : profiler_{profiler}, command_buffer_{command_buffer} {
    if (profiler_ != nullptr) {
        zone_ = profiler_->begin_zone(command_buffer_, name.id());
    }
}

GpuZoneScope::~GpuZoneScope() {
    if (profiler_ != nullptr && zone_ >= 0) {
        profiler_->end_zone(command_buffer_, zone_);
    }
}

} // namespace voxel
