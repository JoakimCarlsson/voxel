#pragma once

#include "settings.hpp"

#include <filesystem>
#include <string>
#include <vector>

namespace voxel::bench {

struct SweepRow {
    std::string scenario;
    std::vector<double> units;
};

struct SweepTable {
    std::string title;
    std::string ratio_header;
    std::vector<std::string> columns;
    std::vector<SweepRow> rows;
};

[[nodiscard]] SweepTable
make_sweep_table(const std::vector<ScenarioResult>& results, RunMode mode);
void print_sweep_table(const SweepTable& table);
void write_sweep_json(const std::filesystem::path& directory,
                      const SweepTable& table);

} // namespace voxel::bench
