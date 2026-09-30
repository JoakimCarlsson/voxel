#include "scoring.hpp"

#include <array>
#include <charconv>
#include <cmath>
#include <cstdio>
#include <string_view>

namespace voxel::bench {

namespace {

constexpr double points_at_reference = 1000.0;

struct Reference {
    std::string_view scenario;
    double units;
    bool rendering;
};

constexpr std::array<Reference, 11> references{{
    {"pile", 40950.0, false},
    {"rain", 160.6, false},
    {"sparse", 2445.0, false},
    {"churn", 2955.0, false},
    {"barrage", 758.0, false},
    {"bullets", 4667.0, false},
    {"demolition", 125.9, false},
    {"city", 53317.0, true},
    {"lights", 11522.0, true},
    {"smoke", 1443.0, true},
    {"terrain", 3044.0, true},
}};

const Reference* find_reference(std::string_view scenario) {
    for (const Reference& reference : references) {
        if (reference.scenario == scenario) {
            return &reference;
        }
    }
    return nullptr;
}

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

std::string score_line(std::string_view scenario, double units) {
    char text[160];
    std::snprintf(text, sizeof text, "SCORE %s %.3f %.1f",
                  std::string{scenario}.c_str(), units,
                  points_for(scenario, units));
    return text;
}

bool parse_score_line(std::string_view line, ScoreEntry& entry) {
    constexpr std::string_view prefix = "SCORE ";
    if (!line.starts_with(prefix)) {
        return false;
    }
    line.remove_prefix(prefix.size());
    const std::size_t first = line.find(' ');
    const std::size_t second =
        first == std::string_view::npos ? first : line.find(' ', first + 1);
    if (second == std::string_view::npos) {
        return false;
    }
    entry.scenario = std::string{line.substr(0, first)};
    const std::string units{line.substr(first + 1, second - first - 1)};
    const std::string points{line.substr(second + 1)};
    entry.units = std::strtod(units.c_str(), nullptr);
    entry.points = std::strtod(points.c_str(), nullptr);
    return true;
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

void print_score_summary(const std::vector<ScoreEntry>& entries) {
    std::printf(
        "\n==================== Voxel benchmark ====================\n");
    for (const ScoreEntry& entry : entries) {
        std::printf("  %-12s %10.0f points   (%.1f units)\n",
                    entry.scenario.c_str(), entry.points, entry.units);
    }
    const ScoreSummary summary = summarize_scores(entries);
    std::printf("---------------------------------------------------------\n");
    std::printf("  Physics score    %8.0f\n", summary.physics);
    std::printf("  Rendering score  %8.0f\n", summary.rendering);
    std::printf("  OVERALL SCORE    %8.0f\n", summary.overall);
    std::printf("=========================================================\n");
}

void write_score_summary(const std::filesystem::path& directory,
                         const std::vector<ScoreEntry>& entries) {
    std::filesystem::create_directories(directory);
    const std::filesystem::path path = directory / "summary.json";
    std::FILE* file = std::fopen(path.string().c_str(), "w");
    if (file == nullptr) {
        return;
    }
    const ScoreSummary summary = summarize_scores(entries);
    std::fprintf(file,
                 "{\n  \"overall\": %.1f,\n  \"physics\": %.1f,\n  "
                 "\"rendering\": %.1f,\n  \"scenarios\": [\n",
                 summary.overall, summary.physics, summary.rendering);
    for (std::size_t i = 0; i < entries.size(); ++i) {
        std::fprintf(file,
                     "    {\"scenario\": \"%s\", \"units\": %.3f, "
                     "\"points\": %.1f}%s\n",
                     entries[i].scenario.c_str(), entries[i].units,
                     entries[i].points, i + 1 < entries.size() ? "," : "");
    }
    std::fprintf(file, "  ]\n}\n");
    std::fclose(file);
    std::printf("wrote %s\n", path.string().c_str());
}

} // namespace voxel::bench
