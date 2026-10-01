#pragma once

#include "settings.hpp"

#include <filesystem>
#include <optional>
#include <string>

namespace voxel::bench {

/** The parsed command line: effective settings, mode flags and any error. */
struct CommandLine {
    BenchmarkSettings settings;
    bool headless{};
    bool vsync{};
    bool run_now{};
    bool list{};
    bool help{};
    bool print_settings{};
    bool settings_given{};
    std::optional<std::filesystem::path> save_settings;
    std::string error;
};

/**
 * Parses the command line over a base set of settings.
 * @param base The settings that flags override.
 * @return The result; its error is non-empty when an argument was invalid.
 */
[[nodiscard]] CommandLine parse_command_line(int argc, char** argv,
                                             const BenchmarkSettings& base);
/** Prints the command line usage to standard output. */
void print_usage();
/** Prints each scenario with its category and unit. */
void print_scenarios();

} // namespace voxel::bench
