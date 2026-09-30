#pragma once

#include "benchmark_app.hpp"

#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::bench {

struct ScoreEntry {
    std::string scenario;
    double units{};
    double points{};
};

struct ScoreSummary {
    double physics{};
    double rendering{};
    double overall{};
};

[[nodiscard]] double interpolated_units(const std::vector<StageRecord>& stages,
                                        double budget_ms);
[[nodiscard]] double reference_units(std::string_view scenario);
[[nodiscard]] double points_for(std::string_view scenario, double units);
[[nodiscard]] bool is_rendering_scenario(std::string_view scenario);
[[nodiscard]] std::string score_line(std::string_view scenario, double units);
[[nodiscard]] bool parse_score_line(std::string_view line, ScoreEntry& entry);
[[nodiscard]] ScoreSummary
summarize_scores(const std::vector<ScoreEntry>& entries);
void print_score_summary(const std::vector<ScoreEntry>& entries);
void write_score_summary(const std::filesystem::path& directory,
                         const std::vector<ScoreEntry>& entries);

} // namespace voxel::bench
