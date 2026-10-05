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

/** @brief The capture file format version this build reads and writes. */
inline constexpr std::uint32_t profile_capture_version = 1;

/** @brief The timeline a zone belongs to. */
enum class ProfileTrack : std::uint8_t { Cpu, Gpu, Worker };

/** @brief A timed zone, nested through its parent index. */
struct ProfileZone {
    std::uint32_t name{};
    std::int32_t parent{-1};
    double begin_ms{};
    double duration_ms{};
};

/** @brief A named value sampled in one frame. */
struct ProfileCounter {
    std::uint32_t name{};
    double value{};
};

/** @brief The zones and counters recorded for one frame. */
struct ProfileFrame {
    std::uint64_t index{};
    double begin_ms{};
    double duration_ms{};
    std::vector<ProfileZone> cpu;
    std::vector<ProfileZone> gpu;
    std::vector<ProfileZone> workers;
    std::vector<ProfileCounter> counters;
    bool warmup{};

    /** @return The span covered by the root GPU zones, 0 when there are none.
     */
    [[nodiscard]] double gpu_ms() const noexcept;
};

/** @brief A loaded capture: the name table, startup frame and frames. */
struct ProfileCapture {
    std::vector<std::string> names;
    std::optional<ProfileFrame> startup;
    std::deque<ProfileFrame> frames;

    /** @return The name for the id, or "?" when out of range. */
    [[nodiscard]] std::string_view name(std::uint32_t id) const noexcept;
};

/** @brief Incrementally parses newline-delimited JSON capture text. */
class ProfileCaptureReader final {
  public:
    /** @param frame_limit Maximum frames retained, 0 for unlimited. */
    explicit ProfileCaptureReader(std::size_t frame_limit = 0);
    /** @brief Releases the parser. */
    ~ProfileCaptureReader();

    ProfileCaptureReader(const ProfileCaptureReader&) = delete;
    ProfileCaptureReader& operator=(const ProfileCaptureReader&) = delete;
    ProfileCaptureReader(ProfileCaptureReader&&) = delete;
    ProfileCaptureReader& operator=(ProfileCaptureReader&&) = delete;

    /** @brief Appends text and parses every complete line; failures stop
     * parsing and set error(). */
    void feed(std::string_view text);
    /** @brief Discards the capture, pending text and error. */
    void clear();

    /** @return The capture parsed so far. */
    [[nodiscard]] const ProfileCapture& capture() const noexcept {
        return capture_;
    }
    /** @return The parse error, empty when none occurred. */
    [[nodiscard]] const std::string& error() const noexcept {
        return error_;
    }
    /** @return True once a valid header line has been read. */
    [[nodiscard]] bool has_header() const noexcept {
        return header_;
    }

  private:
    /** @brief Mirrors the changes the parser made into the capture and
     * refreshes the error and header state. */
    void sync();

    ProfileCapture capture_;
    std::string error_;
    std::size_t frame_limit_{};
    std::uint64_t token_{};
    bool header_{false};
};

/**
 * @brief Reads a capture file.
 * @throws std::runtime_error When the file is unreadable or not a capture.
 */
[[nodiscard]] ProfileCapture
load_profile_capture(const std::filesystem::path& path);

/** @brief Timing statistics for one zone path on one track. */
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

/** @brief Statistics of one counter across frames. */
struct ProfileCounterStatistic {
    std::string name;
    double mean{};
    double min{};
    double max{};
    double last{};
};

/** @brief Mean, spread and percentiles of a set of durations. */
struct ProfileDistribution {
    double mean_ms{};
    double stddev_ms{};
    double p50_ms{};
    double p95_ms{};
    double p99_ms{};
    double max_ms{};
};

/** @brief Aggregated statistics of a range of capture frames. */
struct ProfileSummary {
    std::size_t frames{};
    ProfileDistribution frame{};
    ProfileDistribution gpu{};
    std::vector<ProfileStatistic> zones;
    std::vector<ProfileCounterStatistic> counters;
};

/**
 * @brief Aggregates frames, skipping warmup frames.
 * @param first Index of the first frame to include.
 * @param count Number of frames to include, 0 for all remaining.
 */
[[nodiscard]] ProfileSummary summarize_profile(const ProfileCapture& capture,
                                               std::size_t first = 0,
                                               std::size_t count = 0);
/** @return The capture as Chrome trace event JSON. */
[[nodiscard]] std::string profile_trace_json(const ProfileCapture& capture);

} // namespace voxel
