#include "sweep.hpp"

#include <algorithm>
#include <cstdio>

namespace voxel::bench {

std::vector<SweepRow> sweep_rows(const std::vector<ScenarioResult>& results) {
    std::vector<SweepRow> rows;
    for (const ScenarioResult& result : results) {
        const auto found =
            std::ranges::find(rows, result.name, &SweepRow::scenario);
        SweepRow& row = found != rows.end()
                            ? *found
                            : rows.emplace_back(SweepRow{result.name, {}});
        row.units.push_back(result.units);
    }
    return rows;
}

void print_sweep_table(const std::vector<SweepRow>& rows) {
    std::printf(
        "\n=============== Voxel benchmark: thread scaling ===============\n");
    std::printf("  %-12s", "scenario");
    for (const std::uint32_t threads : sweep_thread_counts) {
        std::printf(" %9ut", threads);
    }
    std::printf("   speedup\n");
    for (const SweepRow& row : rows) {
        std::printf("  %-12s", row.scenario.c_str());
        for (const double units : row.units) {
            std::printf(" %10.1f", units);
        }
        const double first = row.units.empty() ? 0.0 : row.units.front();
        const double last = row.units.empty() ? 0.0 : row.units.back();
        std::printf("   %6.2fx\n", first > 0.0 ? last / first : 0.0);
    }
    std::printf(
        "===============================================================\n");
}

void write_sweep_json(const std::filesystem::path& directory,
                      const std::vector<SweepRow>& rows) {
    std::filesystem::create_directories(directory);
    const std::filesystem::path path = directory / "sweep.json";
    std::FILE* file = std::fopen(path.string().c_str(), "w");
    if (file == nullptr) {
        return;
    }
    std::fprintf(file, "{\n  \"threads\": [");
    for (std::size_t i = 0; i < sweep_thread_counts.size(); ++i) {
        std::fprintf(file, "%s%u", i == 0 ? "" : ", ", sweep_thread_counts[i]);
    }
    std::fprintf(file, "],\n  \"scenarios\": [\n");
    for (std::size_t r = 0; r < rows.size(); ++r) {
        std::fprintf(file, "    {\"scenario\": \"%s\", \"units\": [",
                     rows[r].scenario.c_str());
        for (std::size_t i = 0; i < rows[r].units.size(); ++i) {
            std::fprintf(file, "%s%.3f", i == 0 ? "" : ", ", rows[r].units[i]);
        }
        std::fprintf(file, "]}%s\n", r + 1 < rows.size() ? "," : "");
    }
    std::fprintf(file, "  ]\n}\n");
    std::fclose(file);
    std::printf("wrote %s\n", path.string().c_str());
}

} // namespace voxel::bench
