#pragma once

#include "types.hpp"

#include <array>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace voxel::bench {

enum class RunMode : std::uint8_t { Score, ThreadSweep, DisplaySweep };

inline constexpr std::array<std::uint32_t, 4> sweep_thread_counts{1, 2, 4, 8};
inline constexpr std::array<DisplaySize, 5> resolution_presets{
    {{1280, 720}, {1600, 900}, {1920, 1080}, {2560, 1440}, {3840, 2160}}};
inline constexpr std::uint32_t settings_version = 1;

struct BenchmarkSettings {
    std::vector<std::string> scenarios;
    RunMode mode{RunMode::Score};
    std::uint32_t threads{};
    std::uint32_t lanes{};
    double budget_ms{1000.0 / 60.0};
    std::uint32_t stage_frames{300};
    std::uint32_t max_stages{24};
    std::uint32_t repeats{1};
    bool sleeping{true};
    bool continuous{true};
    std::vector<DisplayMode> window_modes{DisplayMode::Windowed};
    std::vector<DisplaySize> resolutions{{1600, 900}};
    std::filesystem::path baseline;
    std::filesystem::path output{"benchmark-results"};
};

void deduplicate(std::vector<std::string>& names);
[[nodiscard]] BenchmarkSettings default_settings();
[[nodiscard]] std::vector<std::string> all_scenarios();
[[nodiscard]] std::vector<DisplayConfig>
display_configs(const BenchmarkSettings& settings);
[[nodiscard]] RunMode effective_mode(const BenchmarkSettings& settings);
[[nodiscard]] std::vector<RunSpec> make_runs(const BenchmarkSettings& settings);
[[nodiscard]] BenchmarkOptions make_options(const BenchmarkSettings& settings);
[[nodiscard]] std::string display_mode_name(DisplayMode mode);
[[nodiscard]] std::string display_label(const DisplayConfig& display);
[[nodiscard]] std::string run_mode_name(RunMode mode);

[[nodiscard]] std::string settings_json(const BenchmarkSettings& settings);
[[nodiscard]] std::optional<BenchmarkSettings>
parse_settings(const std::string& text, std::string& error);
[[nodiscard]] std::optional<BenchmarkSettings>
load_settings(const std::filesystem::path& path, std::string& error);
bool save_settings(const std::filesystem::path& path,
                   const BenchmarkSettings& settings);
[[nodiscard]] std::filesystem::path user_settings_path();

} // namespace voxel::bench
