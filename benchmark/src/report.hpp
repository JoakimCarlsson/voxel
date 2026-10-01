#pragma once

#include "analysis.hpp"
#include "benchmark_app.hpp"

#include <filesystem>
#include <string_view>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel::bench {

/**
 * What a scenario report needs to know about the run besides its stages.
 */
struct ReportContext {
    std::string_view scenario;
    std::string_view unit;
    BenchmarkOptions options;
    std::uint32_t width{};
    std::uint32_t height{};
    std::string display_mode;
    std::uint32_t window_width{};
    std::uint32_t window_height{};
    bool headless{};
    bool vsync{};
    std::uint32_t solver_lanes{};
    std::filesystem::path output;
    std::string file_suffix;
    bool fixed{};
};

/**
 * Prints the stage table and analysis of a scenario and writes its JSON report.
 * @param base The run context; its scenario, unit and solver lanes come from
 * the result.
 * @param capture The recorded profile.
 * @param result The scenario result to report.
 * @return The analysis of the result.
 */
Analysis write_report(const ReportContext& base, const ProfileCapture& capture,
                      const ScenarioResult& result);

} // namespace voxel::bench
