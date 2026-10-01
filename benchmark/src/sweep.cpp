#include "sweep.hpp"

#include <algorithm>
#include <cstdio>

namespace voxel::bench {

namespace {

/**
 * Returns the thread count or display label that heads a result's column.
 */
std::string column_label(const ScenarioResult& result, RunMode mode) {
    return mode == RunMode::ThreadSweep
               ? std::to_string(result.threads) + " threads"
               : display_label(result.display);
}

} // namespace

SweepTable make_sweep_table(const std::vector<ScenarioResult>& results,
                            RunMode mode) {
    SweepTable table;
    table.title =
        mode == RunMode::ThreadSweep ? "thread scaling" : "display comparison";
    table.ratio_header =
        mode == RunMode::ThreadSweep ? "speedup" : "last/first";
    for (const ScenarioResult& result : results) {
        const std::string label = column_label(result, mode);
        if (std::ranges::find(table.columns, label) == table.columns.end()) {
            table.columns.push_back(label);
        }
    }
    for (const ScenarioResult& result : results) {
        auto found =
            std::ranges::find(table.rows, result.name, &SweepRow::scenario);
        if (found == table.rows.end()) {
            table.rows.push_back(
                {result.name, std::vector<double>(table.columns.size(), 0.0)});
            found = table.rows.end() - 1;
        }
        const std::string label = column_label(result, mode);
        const auto column = static_cast<std::size_t>(
            std::ranges::find(table.columns, label) - table.columns.begin());
        found->units[column] = result.units;
    }
    return table;
}

void print_sweep_table(const SweepTable& table) {
    std::printf("\n=============== Voxel benchmark: %s ===============\n",
                table.title.c_str());
    std::printf("  %-12s", "scenario");
    for (const std::string& column : table.columns) {
        std::printf(" %20s", column.c_str());
    }
    std::printf("   %s\n", table.ratio_header.c_str());
    for (const SweepRow& row : table.rows) {
        std::printf("  %-12s", row.scenario.c_str());
        for (const double units : row.units) {
            std::printf(" %20.1f", units);
        }
        const double first = row.units.empty() ? 0.0 : row.units.front();
        const double last = row.units.empty() ? 0.0 : row.units.back();
        std::printf("   %6.2fx\n", first > 0.0 ? last / first : 0.0);
    }
    std::printf("=================================================\n");
}

void write_sweep_json(const std::filesystem::path& directory,
                      const SweepTable& table) {
    std::filesystem::create_directories(directory);
    const std::filesystem::path path = directory / "sweep.json";
    std::FILE* file = std::fopen(path.string().c_str(), "w");
    if (file == nullptr) {
        return;
    }
    std::fprintf(file, "{\n  \"title\": \"%s\",\n  \"columns\": [",
                 table.title.c_str());
    for (std::size_t i = 0; i < table.columns.size(); ++i) {
        std::fprintf(file, "%s\"%s\"", i == 0 ? "" : ", ",
                     table.columns[i].c_str());
    }
    std::fprintf(file, "],\n  \"scenarios\": [\n");
    for (std::size_t r = 0; r < table.rows.size(); ++r) {
        std::fprintf(file, "    {\"scenario\": \"%s\", \"units\": [",
                     table.rows[r].scenario.c_str());
        for (std::size_t i = 0; i < table.rows[r].units.size(); ++i) {
            std::fprintf(file, "%s%.3f", i == 0 ? "" : ", ",
                         table.rows[r].units[i]);
        }
        std::fprintf(file, "]}%s\n", r + 1 < table.rows.size() ? "," : "");
    }
    std::fprintf(file, "  ]\n}\n");
    std::fclose(file);
    std::printf("wrote %s\n", path.string().c_str());
}

} // namespace voxel::bench
