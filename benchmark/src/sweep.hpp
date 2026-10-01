#pragma once

#include "settings.hpp"

#include <filesystem>
#include <string>
#include <vector>

namespace voxel::bench {

/** One scenario and its score under each column. */
struct SweepRow {
    std::string scenario;
    std::vector<double> units;
};

/** Scores of each scenario across thread counts or displays. */
struct SweepTable {
    std::string title;
    std::string ratio_header;
    std::vector<std::string> columns;
    std::vector<SweepRow> rows;
};

/**
 * Arranges the results as a table with a column per thread count or display.
 */
[[nodiscard]] SweepTable
make_sweep_table(const std::vector<ScenarioResult>& results, RunMode mode);
/** Prints the table to standard output. */
void print_sweep_table(const SweepTable& table);
/** Writes sweep.json into the directory. */
void write_sweep_json(const std::filesystem::path& directory,
                      const SweepTable& table);

} // namespace voxel::bench
