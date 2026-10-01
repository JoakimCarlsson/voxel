#pragma once

#include "benchmark_app.hpp"
#include "metadata.hpp"

#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::bench {

/** The score of one scenario. */
struct ScoreEntry {
    std::string scenario;
    double units{};
    double points{};
    std::string bottleneck;
    double spread_percent{};
    double change_percent{};
    bool has_change{};
};

/** A scenario's median score and the index of the result it came from. */
struct AggregatedScore {
    ScoreEntry entry;
    std::size_t median_index{};
};

/** The physics, rendering and overall scores. */
struct ScoreSummary {
    double physics{};
    double rendering{};
    double overall{};
};

/**
 * Estimates the load that fits the frame budget by interpolating between the
 * last passing and first failing stage.
 * @param stages The stages of a ramped run.
 * @param budget_ms The frame time budget.
 */
[[nodiscard]] double interpolated_units(const std::vector<StageRecord>& stages,
                                        double budget_ms);
/** Returns the frames per second of the slowest stage of a fixed run. */
[[nodiscard]] double fixed_units(const std::vector<StageRecord>& stages);
/** Returns the load that scores 1000 points for a scenario, or 1 when unknown.
 */
[[nodiscard]] double reference_units(std::string_view scenario);
/** Converts a load into points relative to the scenario's reference. */
[[nodiscard]] double points_for(std::string_view scenario, double units);
/** Reports whether a scenario counts toward the rendering score. */
[[nodiscard]] bool is_rendering_scenario(std::string_view scenario);
/** Takes the geometric mean of the points per category and overall. */
[[nodiscard]] ScoreSummary
summarize_scores(const std::vector<ScoreEntry>& entries);
/** Reduces repeated runs to the median result per scenario, with the spread
 * between the lowest and highest. */
[[nodiscard]] std::vector<AggregatedScore>
aggregate_results(const std::vector<ScenarioResult>& results);
/** Prints the scores and the physics, rendering and overall summary. */
void print_score_summary(const std::vector<ScoreEntry>& entries);
/** Writes summary.json into the directory. */
void write_score_summary(const std::filesystem::path& directory,
                         const std::vector<ScoreEntry>& entries,
                         const std::string& metadata_json);

} // namespace voxel::bench
