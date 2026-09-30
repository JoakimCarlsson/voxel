#pragma once

#include "analysis.hpp"
#include "benchmark_app.hpp"

#include <filesystem>
#include <string_view>
#include <vector>
#include <voxel/profile_capture.hpp>

namespace voxel::bench {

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

Analysis write_report(const ReportContext& base, const ProfileCapture& capture,
                      const ScenarioResult& result);

} // namespace voxel::bench
