#pragma once

#include "benchmark_app.hpp"
#include "metadata.hpp"

#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::bench {

struct ScoreEntry {
    std::string scenario;
    double units{};
    double points{};
    std::string bottleneck;
    double spread_percent{};
    double change_percent{};
    bool has_change{};
};

struct AggregatedScore {
    ScoreEntry entry;
    std::size_t median_index{};
};

struct ScoreSummary {
    double physics{};
    double rendering{};
    double overall{};
};

[[nodiscard]] double interpolated_units(const std::vector<StageRecord>& stages,
                                        double budget_ms);
[[nodiscard]] double fixed_units(const std::vector<StageRecord>& stages);
[[nodiscard]] double reference_units(std::string_view scenario);
[[nodiscard]] double points_for(std::string_view scenario, double units);
[[nodiscard]] bool is_rendering_scenario(std::string_view scenario);
[[nodiscard]] ScoreSummary
summarize_scores(const std::vector<ScoreEntry>& entries);
[[nodiscard]] std::vector<AggregatedScore>
aggregate_results(const std::vector<ScenarioResult>& results);
void print_score_summary(const std::vector<ScoreEntry>& entries);
void write_score_summary(const std::filesystem::path& directory,
                         const std::vector<ScoreEntry>& entries,
                         const std::string& metadata_json);

} // namespace voxel::bench
