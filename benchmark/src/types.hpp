#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>
#include <voxel/desktop.hpp>

namespace voxel::bench {

/** A window mode and size. */
struct DisplayConfig {
    DisplayMode mode{DisplayMode::Windowed};
    std::uint32_t width{1600};
    std::uint32_t height{900};

    [[nodiscard]] bool
    operator==(const DisplayConfig&) const noexcept = default;
};

/** The measurement options of a suite. */
struct BenchmarkOptions {
    double budget_ms{1000.0 / 60.0};
    std::uint32_t stage_frames{300};
    std::uint32_t max_stages{24};
    std::uint32_t threads{};
    std::uint32_t lanes{};
    bool sleeping{true};
    bool continuous{true};
    std::filesystem::path capture;
    std::uint32_t repeats{1};
    std::filesystem::path baseline;
};

/** The measured result of one stage. */
struct StageRecord {
    std::uint32_t level{};
    std::uint32_t units{};
    std::uint64_t first_frame{};
    std::uint64_t frames{};
    double wall_mean_ms{};
    double wall_p95_ms{};
    double wall_max_ms{};
    bool passed{};
    bool valid{true};
    double checksum{};
    std::string note;
};

/** One scenario run to perform. */
struct RunSpec {
    std::string scenario;
    std::uint32_t threads{};
    std::uint32_t repeat{};
    DisplayConfig display;
};

/** The stages and score of one finished run. */
struct ScenarioResult {
    std::string name;
    std::uint32_t threads{};
    std::uint32_t repeat{};
    DisplayConfig display;
    std::uint32_t window_width{};
    std::uint32_t window_height{};
    bool fixed{};
    std::string unit;
    std::vector<StageRecord> stages;
    std::uint32_t score{};
    double units{};
    double points{};
    std::uint32_t solver_lanes{};
};

} // namespace voxel::bench
