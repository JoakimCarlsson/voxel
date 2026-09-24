#pragma once

#include "core/profile_workers.hpp"

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel {

class FrameProfiler final {
  public:
    explicit FrameProfiler(const std::filesystem::path& output);
    ~FrameProfiler();

    FrameProfiler(const FrameProfiler&) = delete;
    FrameProfiler& operator=(const FrameProfiler&) = delete;
    FrameProfiler(FrameProfiler&&) = delete;
    FrameProfiler& operator=(FrameProfiler&&) = delete;

    void begin_startup();
    void begin_frame(std::uint64_t index, bool warmup);
    void end_frame();
    void finish();

    [[nodiscard]] bool in_frame() const noexcept {
        return in_frame_;
    }
    [[nodiscard]] std::uint64_t frame_index() const noexcept {
        return frame_.index;
    }
    [[nodiscard]] double now_ms() const noexcept;

    [[nodiscard]] std::int32_t begin_zone(std::uint32_t name) noexcept;
    void end_zone(std::int32_t zone) noexcept;
    void resume_zone(std::int32_t zone) noexcept;
    void suspend_zone(std::int32_t zone, double elapsed_ms) noexcept;
    void counter(std::uint32_t name, double value);

    [[nodiscard]] bool begin_worker_zone(std::uint32_t name) noexcept;
    void end_worker_zone() noexcept;
    void name_worker_thread(std::uint32_t name);

    void expect_gpu() noexcept;
    void submit_gpu(std::uint64_t frame, std::vector<ProfileZone> zones,
                    std::span<const ProfileCounter> counters);

  private:
    using Clock = std::chrono::steady_clock;

    void open_frame(std::uint64_t index);
    void write(const ProfileFrame& frame, std::string_view kind);
    void write_new_names();

    std::FILE* file_{};
    Clock::time_point start_{};
    Clock::time_point frame_start_{};
    ProfileFrame frame_;
    std::optional<ProfileFrame> awaiting_gpu_;
    std::vector<std::int32_t> stack_;
    std::string line_;
    WorkerStreams workers_;
    std::size_t names_written_{};
    bool in_frame_{false};
    bool startup_{false};
    bool expects_gpu_{false};
};

[[nodiscard]] FrameProfiler* active_profiler() noexcept;
[[nodiscard]] FrameProfiler* recording_profiler() noexcept;
void set_active_profiler(FrameProfiler* profiler) noexcept;

void append_integer(std::string& out, std::int64_t value);
void append_fixed(std::string& out, double value, int precision);
[[nodiscard]] std::string quoted_json(std::string_view text);

[[nodiscard]] std::uint32_t intern_profile_name(std::string_view text);
[[nodiscard]] std::vector<std::string> profile_names_from(std::size_t first);
[[nodiscard]] std::string profile_name_text(std::uint32_t id);

} // namespace voxel
