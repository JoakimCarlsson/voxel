#include "core/profiler.hpp"

#include "core/profile_bridge.hpp"
#include "core/profile_wire.hpp"

#include <algorithm>
#include <stdexcept>
#include <string>
#include <voxel/profiler.hpp>

namespace voxel {
namespace {

constexpr std::size_t message_capacity = 256;

/**
 * @brief Views text as the bytes the bridge takes.
 * @param text Text to view.
 * @return A pointer to its first byte.
 */
[[nodiscard]] const std::uint8_t* bytes_of(std::string_view text) noexcept {
    return reinterpret_cast<const std::uint8_t*>(text.data());
}

} // namespace

FrameProfiler::FrameProfiler(const std::filesystem::path& output) {
    const std::u8string path = output.u8string();
    std::string storage(message_capacity, '\0');
    VoxelProfileBuffer message{reinterpret_cast<std::uint8_t*>(storage.data()),
                               storage.size(), 0};
    token_ = voxel_profiler_create(
        reinterpret_cast<const std::uint8_t*>(path.data()), path.size(),
        &message);
    if (token_ == 0) {
        storage.resize(std::min(message.length, storage.size()));
        throw std::runtime_error{storage};
    }
}

FrameProfiler::~FrameProfiler() {
    voxel_profiler_destroy(token_);
}

void FrameProfiler::begin_startup() const {
    voxel_profiler_begin_startup(token_);
}

void FrameProfiler::begin_frame(std::uint64_t index, bool warmup) const {
    voxel_profiler_begin_frame(token_, index, warmup ? 1U : 0U);
}

void FrameProfiler::end_frame() const {
    voxel_profiler_end_frame(token_);
}

void FrameProfiler::finish() const {
    voxel_profiler_finish(token_);
}

void FrameProfiler::bind() const {
    voxel_profiler_bind(token_);
}

void unbind_profiler() noexcept {
    voxel_profiler_bind(0);
}

bool profiler_bound() noexcept {
    return voxel_profile_bound() != 0;
}

std::uint64_t profile_frame_index() noexcept {
    return voxel_profile_frame_index();
}

void profile_expect_gpu() noexcept {
    voxel_profile_expect_gpu();
}

void profile_submit_gpu(std::uint64_t frame,
                        const std::vector<ProfileZone>& zones,
                        std::span<const ProfileCounter> counters) {
    std::vector<VoxelProfileZone> bridge_zones;
    bridge_zones.reserve(zones.size());
    for (const ProfileZone& zone : zones) {
        bridge_zones.push_back(VoxelProfileZone{
            zone.name, zone.parent, zone.begin_ms, zone.duration_ms});
    }
    std::vector<VoxelProfileCounter> bridge_counters;
    bridge_counters.reserve(counters.size());
    for (const ProfileCounter& counter : counters) {
        bridge_counters.push_back(
            VoxelProfileCounter{counter.name, 0, counter.value});
    }
    voxel_profile_submit_gpu(frame, bridge_zones.data(), bridge_zones.size(),
                             bridge_counters.data(), bridge_counters.size());
}

std::int32_t profile_zone_begin(std::uint32_t name) noexcept {
    return voxel_profile_scope_begin(name);
}

void profile_zone_end(std::int32_t zone) noexcept {
    voxel_profile_scope_end(zone);
}

void profile_zone_resume(std::int32_t zone) noexcept {
    voxel_profile_zone_resume(zone);
}

void profile_zone_suspend(std::int32_t zone, double elapsed_ms) noexcept {
    voxel_profile_zone_suspend(zone, elapsed_ms);
}

double profile_now_ms() noexcept {
    return voxel_profile_now_ms();
}

std::uint32_t intern_profile_name(std::string_view text) {
    return voxel_profile_intern(bytes_of(text), text.size());
}

ProfileName::ProfileName(std::string_view text)
    : id_{intern_profile_name(text)} {}

ProfileScope::ProfileScope(const ProfileName& name) noexcept
    : zone_{voxel_profile_scope_begin(name.id())} {}

ProfileScope::~ProfileScope() {
    if (zone_ != -1) {
        voxel_profile_scope_end(zone_);
    }
}

void profile_thread_name(std::string_view name) {
    voxel_profile_thread_name(intern_profile_name(name));
}

bool profiling() noexcept {
    return voxel_profile_recording() != 0;
}

void profile_counter(const ProfileName& name, double value) {
    voxel_profile_counter(name.id(), value);
}

void profile_counter(std::string_view name, double value) {
    if (profiling()) {
        voxel_profile_counter(intern_profile_name(name), value);
    }
}

} // namespace voxel
