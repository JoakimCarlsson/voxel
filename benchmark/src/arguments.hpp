#pragma once

#include "settings.hpp"

#include <filesystem>
#include <optional>
#include <string>

namespace voxel::bench {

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

[[nodiscard]] CommandLine parse_command_line(int argc, char** argv,
                                             const BenchmarkSettings& base);
void print_usage();
void print_scenarios();

} // namespace voxel::bench
