#include "scoring.hpp"

#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <cstdio>
#include <string_view>

namespace voxel::bench {

namespace {

constexpr double points_at_reference = 1000.0;

/** The reference load and category of a scenario. */
struct Reference {
    std::string_view scenario;
    double units;
    bool rendering;
};

constexpr std::array<Reference, 13> references{{
    {"pile", 40950.0, false},
    {"rain", 160.6, false},
    {"sparse", 2445.0, false},
    {"churn", 2955.0, false},
    {"barrage", 758.0, false},
    {"bullets", 7300.0, false},
    {"demolition", 125.9, false},
    {"city", 53317.0, true},
    {"lights", 11522.0, true},
    {"smoke", 1443.0, true},
    {"terrain", 20.5, true},
    {"clouds", 425.0, true},
    {"weather", 372.0, true},
}};

/** Finds the reference of a scenario, or returns null. */
const Reference* find_reference(std::string_view scenario) {
    for (const Reference& reference : references) {
        if (reference.scenario == scenario) {
            return &reference;
        }
    }
    return nullptr;
}

/** Returns the geometric mean of the values; zero when empty. */
double geometric_mean(const std::vector<double>& values) {
    if (values.empty()) {
        return 0.0;
    }
    double sum{};
    for (const double value : values) {
        sum += std::log(std::max(value, 1e-9));
    }
    return std::exp(sum / static_cast<double>(values.size()));
}

} // namespace

double interpolated_units(const std::vector<StageRecord>& stages,
                          double budget_ms) {
    double result{};
    for (std::size_t i = 0; i < stages.size(); ++i) {
        const StageRecord& stage = stages[i];
        if (stage.passed) {
            result = stage.units;
            continue;
        }
        if (!stage.valid) {
            return result;
        }
        const double over = stage.wall_mean_ms;
        if (i == 0) {
            return stage.units * budget_ms / std::max(over, 1e-9);
        }
        const StageRecord& before = stages[i - 1];
        const double span = over - before.wall_mean_ms;
        const double fraction =
            span > 1e-9 ? (budget_ms - before.wall_mean_ms) / span : 0.0;
        return before.units *
               std::pow(static_cast<double>(stage.units) / before.units,
                        std::clamp(fraction, 0.0, 1.0));
    }
    if (!stages.empty() && stages.back().passed) {
        const StageRecord& last = stages.back();
        return last.units * budget_ms / std::max(last.wall_mean_ms, 1e-9);
    }
    return result;
}

double fixed_units(const std::vector<StageRecord>& stages) {
    double worst{};
    for (const StageRecord& stage : stages) {
        worst = std::max(worst, stage.wall_mean_ms);
    }
    return worst > 1e-9 ? 1000.0 / worst : 0.0;
}

double reference_units(std::string_view scenario) {
    const Reference* reference = find_reference(scenario);
    return reference != nullptr ? reference->units : 1.0;
}

double points_for(std::string_view scenario, double units) {
    return points_at_reference * units / reference_units(scenario);
}

bool is_rendering_scenario(std::string_view scenario) {
    const Reference* reference = find_reference(scenario);
    return reference != nullptr && reference->rendering;
}

ScoreSummary summarize_scores(const std::vector<ScoreEntry>& entries) {
    std::vector<double> physics;
    std::vector<double> rendering;
    std::vector<double> all;
    for (const ScoreEntry& entry : entries) {
        (is_rendering_scenario(entry.scenario) ? rendering : physics)
            .push_back(entry.points);
        all.push_back(entry.points);
    }
    return {geometric_mean(physics), geometric_mean(rendering),
            geometric_mean(all)};
}

std::vector<AggregatedScore>
aggregate_results(const std::vector<ScenarioResult>& results) {
    std::vector<std::string> order;
    for (const ScenarioResult& result : results) {
        if (std::ranges::find(order, result.name) == order.end()) {
            order.push_back(result.name);
        }
    }
    std::vector<AggregatedScore> aggregated;
    aggregated.reserve(order.size());
    for (const std::string& name : order) {
        std::vector<std::size_t> runs;
        for (std::size_t i = 0; i < results.size(); ++i) {
            if (results[i].name == name) {
                runs.push_back(i);
            }
        }
        std::ranges::sort(runs, [&](std::size_t a, std::size_t b) {
            return results[a].units < results[b].units;
        });
        const std::size_t median = runs[runs.size() / 2];
        const double lowest = results[runs.front()].units;
        const double highest = results[runs.back()].units;
        AggregatedScore score;
        score.median_index = median;
        score.entry.scenario = name;
        score.entry.units = results[median].units;
        score.entry.points = points_for(name, score.entry.units);
        score.entry.spread_percent =
            score.entry.units > 0.0
                ? 100.0 * (highest - lowest) / score.entry.units
                : 0.0;
        aggregated.push_back(std::move(score));
    }
    return aggregated;
}

void print_score_summary(const std::vector<ScoreEntry>& entries) {
    std::printf(
        "\n==================== Voxel benchmark ====================\n");
    for (const ScoreEntry& entry : entries) {
        std::printf("  %-12s %10.0f points   (%.1f units)",
                    entry.scenario.c_str(), entry.points, entry.units);
        if (entry.spread_percent > 0.0) {
            std::printf("  +-%.1f%%", 0.5 * entry.spread_percent);
        }
        if (entry.has_change) {
            std::printf("  %+.1f%% vs baseline", entry.change_percent);
        }
        std::printf("   %s\n", entry.bottleneck.c_str());
    }
    const ScoreSummary summary = summarize_scores(entries);
    std::printf("---------------------------------------------------------\n");
    std::printf("  Physics score    %8.0f\n", summary.physics);
    std::printf("  Rendering score  %8.0f\n", summary.rendering);
    std::printf("  OVERALL SCORE    %8.0f\n", summary.overall);
    std::printf("=========================================================\n");
}

void write_score_summary(const std::filesystem::path& directory,
                         const std::vector<ScoreEntry>& entries,
                         const std::string& metadata_json) {
    std::filesystem::create_directories(directory);
    const std::filesystem::path path = directory / "summary.json";
    std::FILE* file = std::fopen(path.string().c_str(), "w");
    if (file == nullptr) {
        return;
    }
    const ScoreSummary summary = summarize_scores(entries);
    std::fprintf(
        file,
        "{\n  \"meta\": %s,\n  \"overall\": %.1f,\n  \"physics\": %.1f,\n  "
        "\"rendering\": %.1f,\n  \"scenarios\": [\n",
        metadata_json.c_str(), summary.overall, summary.physics,
        summary.rendering);
    for (std::size_t i = 0; i < entries.size(); ++i) {
        std::fprintf(file,
                     "    {\"scenario\": \"%s\", \"units\": %.3f, "
                     "\"points\": %.1f, \"spread_percent\": %.2f, "
                     "\"bottleneck\": \"%s\"}%s\n",
                     entries[i].scenario.c_str(), entries[i].units,
                     entries[i].points, entries[i].spread_percent,
                     entries[i].bottleneck.c_str(),
                     i + 1 < entries.size() ? "," : "");
    }
    std::fprintf(file, "  ]\n}\n");
    std::fclose(file);
    std::printf("wrote %s\n", path.string().c_str());
}

} // namespace voxel::bench
