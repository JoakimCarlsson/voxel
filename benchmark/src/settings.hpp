#pragma once

#include "types.hpp"

#include <array>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace voxel::bench {

/** How the suite measures: scores, thread scaling or display comparison. */
enum class RunMode : std::uint8_t { Score, ThreadSweep, DisplaySweep };

inline constexpr std::array<std::uint32_t, 4> sweep_thread_counts{1, 2, 4, 8};
inline constexpr std::array<DisplaySize, 5> resolution_presets{
    {{1280, 720}, {1600, 900}, {1920, 1080}, {2560, 1440}, {3840, 2160}}};
inline constexpr std::uint32_t settings_version = 1;

/** Everything the launcher and command line configure. */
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

/** Removes repeated names, keeping the first of each. */
void deduplicate(std::vector<std::string>& names);
/** Returns settings that run every scenario with default options. */
[[nodiscard]] BenchmarkSettings default_settings();
/** Returns the names of every scenario. */
[[nodiscard]] std::vector<std::string> all_scenarios();
/** Returns every combination of window mode and resolution. */
[[nodiscard]] std::vector<DisplayConfig>
display_configs(const BenchmarkSettings& settings);
/** Returns the display sweep when a score run spans several displays, otherwise
 * the chosen mode. */
[[nodiscard]] RunMode effective_mode(const BenchmarkSettings& settings);
/** Expands the settings into the ordered list of runs. */
[[nodiscard]] std::vector<RunSpec> make_runs(const BenchmarkSettings& settings);
/** Derives the run options from the settings. */
[[nodiscard]] BenchmarkOptions make_options(const BenchmarkSettings& settings);
/** Returns the name of a window mode. */
[[nodiscard]] std::string display_mode_name(DisplayMode mode);
/** Returns a label such as "windowed 1600x900". */
[[nodiscard]] std::string display_label(const DisplayConfig& display);
/** Returns the name of a run mode. */
[[nodiscard]] std::string run_mode_name(RunMode mode);

/** Serialises the settings as a versioned JSON document. */
[[nodiscard]] std::string settings_json(const BenchmarkSettings& settings);
/**
 * Parses a settings document over the defaults.
 * @param text The JSON document.
 * @param error Receives the reason when parsing fails.
 * @return The settings, or nothing when the document is invalid, has an unknown
 * name or has another version.
 */
[[nodiscard]] std::optional<BenchmarkSettings>
parse_settings(const std::string& text, std::string& error);
/**
 * Reads and parses a settings file.
 * @param error Receives the reason when the file cannot be read or parsed.
 */
[[nodiscard]] std::optional<BenchmarkSettings>
load_settings(const std::filesystem::path& path, std::string& error);
/** Writes the settings to a file, creating its directory; returns false when
 * the file cannot be written. */
bool save_settings(const std::filesystem::path& path,
                   const BenchmarkSettings& settings);
/** Returns the settings file in the per-user preference directory. */
[[nodiscard]] std::filesystem::path user_settings_path();

} // namespace voxel::bench
