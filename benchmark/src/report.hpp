#pragma once

#include "benchmark_app.hpp"

#include <filesystem>
#include <string_view>
#include <vector>

namespace voxel::bench {

struct ReportContext {
    std::string_view scenario;
    std::string_view unit;
    BenchmarkOptions options;
    std::uint32_t width{};
    std::uint32_t height{};
    bool headless{};
    bool vsync{};
    std::uint32_t solver_lanes{};
    std::filesystem::path capture;
    std::filesystem::path output;
};

void write_report(const ReportContext& context,
                  const std::vector<StageRecord>& stages, std::uint32_t score);

} // namespace voxel::bench
