#pragma once

#include "benchmark_app.hpp"

#include <array>
#include <filesystem>
#include <string>
#include <vector>

namespace voxel::bench {

inline constexpr std::array<std::uint32_t, 4> sweep_thread_counts{1, 2, 4, 8};

struct SweepRow {
    std::string scenario;
    std::vector<double> units;
};

[[nodiscard]] std::vector<SweepRow>
sweep_rows(const std::vector<ScenarioResult>& results);
void print_sweep_table(const std::vector<SweepRow>& rows);
void write_sweep_json(const std::filesystem::path& directory,
                      const std::vector<SweepRow>& rows);

} // namespace voxel::bench
