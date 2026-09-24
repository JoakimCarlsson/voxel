#pragma once

#include <cstddef>
#include <cstdint>
#include <deque>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace voxel {

inline constexpr std::uint32_t profile_capture_version = 2;

enum class ProfileTrack : std::uint8_t { Cpu, Gpu, Worker };

struct ProfileZone {
    std::uint32_t name{};
    std::int32_t parent{-1};
    double begin_ms{};
    double duration_ms{};
};

struct ProfileCounter {
    std::uint32_t name{};
    double value{};
};

struct ProfileFrame {
    std::uint64_t index{};
    double begin_ms{};
    double duration_ms{};
    std::vector<ProfileZone> cpu;
    std::vector<ProfileZone> gpu;
    std::vector<ProfileZone> workers;
    std::vector<ProfileCounter> counters;
    bool warmup{};

    [[nodiscard]] double gpu_ms() const noexcept;
};

struct ProfileCapture {
    std::vector<std::string> names;
    std::optional<ProfileFrame> startup;
    std::deque<ProfileFrame> frames;

    [[nodiscard]] std::string_view name(std::uint32_t id) const noexcept;
};

class ProfileCaptureReader final {
  public:
    explicit ProfileCaptureReader(std::size_t frame_limit = 0);

    void feed(std::string_view text);
    void clear();

    [[nodiscard]] const ProfileCapture& capture() const noexcept {
        return capture_;
    }
    [[nodiscard]] const std::string& error() const noexcept {
        return error_;
    }
    [[nodiscard]] bool has_header() const noexcept {
        return header_;
    }

  private:
    void read_line(std::string_view line);

    ProfileCapture capture_;
    std::string pending_;
    std::string error_;
    std::size_t frame_limit_{};
    bool header_{false};
};

[[nodiscard]] ProfileCapture
load_profile_capture(const std::filesystem::path& path);

struct ProfileStatistic {
    std::string path;
    std::string name;
    ProfileTrack track{ProfileTrack::Cpu};
    std::size_t depth{};
    double calls{};
    double mean_ms{};
    double self_ms{};
    double stddev_ms{};
    double p50_ms{};
    double p95_ms{};
    double p99_ms{};
    double max_ms{};
};

struct ProfileCounterStatistic {
    std::string name;
    double mean{};
    double min{};
    double max{};
    double last{};
};

struct ProfileDistribution {
    double mean_ms{};
    double stddev_ms{};
    double p50_ms{};
    double p95_ms{};
    double p99_ms{};
    double max_ms{};
};

struct ProfileSummary {
    std::size_t frames{};
    ProfileDistribution frame{};
    ProfileDistribution gpu{};
    std::vector<ProfileStatistic> zones;
    std::vector<ProfileCounterStatistic> counters;
};

[[nodiscard]] ProfileSummary summarize_profile(const ProfileCapture& capture,
                                               std::size_t first = 0,
                                               std::size_t count = 0);
[[nodiscard]] std::string profile_trace_json(const ProfileCapture& capture);

} // namespace voxel
