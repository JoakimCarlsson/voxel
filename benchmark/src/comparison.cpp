#include "comparison.hpp"

#include "json_reader.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <map>
#include <string>

namespace voxel::bench {

namespace {

constexpr double minimum_noise_percent = 3.0;
constexpr double zone_report_floor_ms = 0.05;
constexpr std::size_t zones_listed = 4;
constexpr double stage_report_percent = 10.0;

/** Reads run metadata from its JSON object. */
RunMetadata metadata_from(const JsonValue& meta) {
    RunMetadata metadata;
    metadata.commit = meta.string_or("commit", "");
    const JsonValue* dirty = meta.find("dirty");
    metadata.dirty = dirty != nullptr && dirty->boolean;
    metadata.date = meta.string_or("date", "");
    metadata.cpu = meta.string_or("cpu", "");
    metadata.width = static_cast<std::uint32_t>(meta.number_or("width", 0));
    metadata.height = static_cast<std::uint32_t>(meta.number_or("height", 0));
    metadata.threads = static_cast<std::uint32_t>(meta.number_or("threads", 0));
    metadata.lanes = static_cast<std::uint32_t>(meta.number_or("lanes", 0));
    metadata.stage_frames =
        static_cast<std::uint32_t>(meta.number_or("stage_frames", 0));
    metadata.budget_ms = meta.number_or("budget_ms", 0.0);
    return metadata;
}

/** Returns the percentage change below which two scores count as the same. */
double noise_percent(const ScoreEntry& now, const ScoreEntry& before) {
    return std::max({minimum_noise_percent, 0.5 * now.spread_percent,
                     0.5 * before.spread_percent});
}

/** Finds the entry of a scenario, or returns null. */
const ScoreEntry* find_entry(const std::vector<ScoreEntry>& entries,
                             const std::string& scenario) {
    for (const ScoreEntry& entry : entries) {
        if (entry.scenario == scenario) {
            return &entry;
        }
    }
    return nullptr;
}

/** Returns the lowercase name of a verdict. */
const char* verdict_text(Verdict verdict) {
    switch (verdict) {
    case Verdict::Better:
        return "better";
    case Verdict::Worse:
        return "worse";
    default:
        return "same";
    }
}

/** Returns the percentage change from a value to another; zero when the start
 * is zero. */
double percent_change(double before, double after) {
    return before > 1e-9 ? 100.0 * (after - before) / before : 0.0;
}

/** Finds the stage of a scenario report with a given load, or returns null. */
const JsonValue* stage_with_units(const JsonValue& scenario, double units) {
    const JsonValue* stages = scenario.find("stages");
    if (stages == nullptr) {
        return nullptr;
    }
    for (const JsonValue& stage : stages->array) {
        if (stage.number_or("units", -1.0) == units) {
            return &stage;
        }
    }
    return nullptr;
}

/** The baseline and current reports of one scenario. */
struct RunPair {
    const JsonValue* before{};
    const JsonValue* now{};
};

/** Returns the largest load that both runs measured, or -1 when none. */
double largest_shared_units(const RunPair& runs) {
    double best = -1.0;
    const JsonValue* stages = runs.now->find("stages");
    if (stages == nullptr) {
        return best;
    }
    for (const JsonValue& stage : stages->array) {
        const double units = stage.number_or("units", -1.0);
        if (units > best && stage_with_units(*runs.before, units) != nullptr) {
            best = units;
        }
    }
    return best;
}

/** Reads a stage's top zones as self time by name. */
std::map<std::string, double> zone_table(const JsonValue& stage) {
    std::map<std::string, double> table;
    const JsonValue* zones = stage.find("top_zones");
    if (zones != nullptr) {
        for (const JsonValue& zone : zones->array) {
            table[zone.string_or("name", "")] = zone.number_or("self_ms", 0.0);
        }
    }
    return table;
}

/** Prints the frame time change of a stage and the zones that changed the most.
 */
void print_stage_change(const std::string& label, const JsonValue& before,
                        const JsonValue& now) {
    std::printf(
        "    %s: frame %.2f -> %.2f ms (%+.0f%%), GPU %.2f -> %.2f ms\n",
        label.c_str(), before.number_or("frame_mean_ms", 0),
        now.number_or("frame_mean_ms", 0),
        percent_change(before.number_or("frame_mean_ms", 0),
                       now.number_or("frame_mean_ms", 0)),
        before.number_or("gpu_mean_ms", 0), now.number_or("gpu_mean_ms", 0));
    const auto old_zones = zone_table(before);
    const auto new_zones = zone_table(now);
    std::vector<std::pair<std::string, std::pair<double, double>>> changes;
    for (const auto& [name, ms] : new_zones) {
        const auto found = old_zones.find(name);
        const double old_ms = found != old_zones.end() ? found->second : 0.0;
        if (std::abs(ms - old_ms) >= zone_report_floor_ms) {
            changes.push_back({name, {old_ms, ms}});
        }
    }
    for (const auto& [name, ms] : old_zones) {
        if (!new_zones.contains(name) && ms >= zone_report_floor_ms) {
            changes.push_back({name, {ms, 0.0}});
        }
    }
    std::ranges::sort(changes, [](const auto& a, const auto& b) {
        return std::abs(a.second.second - a.second.first) >
               std::abs(b.second.second - b.second.first);
    });
    changes.resize(std::min(changes.size(), zones_listed));
    for (const auto& [name, values] : changes) {
        std::printf("      %-24s %7.2f -> %7.2f ms (%+.0f%%)\n", name.c_str(),
                    values.first, values.second,
                    percent_change(values.first, values.second));
    }
}

/** Prints the stage changes of a scenario between the baseline and the current
 * run. */
void print_scenario_detail(const std::string& scenario,
                           const Baseline& baseline,
                           const std::filesystem::path& current) {
    const auto before =
        read_json_file((baseline.directory / (scenario + ".json")).string());
    const auto now = read_json_file((current / (scenario + ".json")).string());
    if (!before || !now) {
        return;
    }
    const JsonValue* fixed = now->find("fixed");
    if (fixed != nullptr && fixed->boolean) {
        const JsonValue* stages = now->find("stages");
        const JsonValue* old_stages = before->find("stages");
        if (stages == nullptr || old_stages == nullptr) {
            return;
        }
        for (std::size_t i = 0;
             i < std::min(stages->array.size(), old_stages->array.size());
             ++i) {
            const double before_ms =
                old_stages->array[i].number_or("frame_mean_ms", 0);
            const double now_ms =
                stages->array[i].number_or("frame_mean_ms", 0);
            if (std::abs(percent_change(before_ms, now_ms)) >=
                stage_report_percent) {
                print_stage_change(stages->array[i].string_or("note", ""),
                                   old_stages->array[i], stages->array[i]);
            }
        }
        return;
    }
    const double units = largest_shared_units({&*before, &*now});
    const JsonValue* old_stage = stage_with_units(*before, units);
    const JsonValue* new_stage = stage_with_units(*now, units);
    if (old_stage != nullptr && new_stage != nullptr) {
        char label[64];
        std::snprintf(label, sizeof label, "at %.0f %s", units,
                      now->string_or("unit", "units").c_str());
        print_stage_change(label, *old_stage, *new_stage);
    }
}

} // namespace

std::optional<Baseline> load_baseline(const std::filesystem::path& directory) {
    const auto summary = read_json_file((directory / "summary.json").string());
    if (!summary) {
        return std::nullopt;
    }
    Baseline baseline;
    baseline.directory = directory;
    if (const JsonValue* meta = summary->find("meta")) {
        baseline.metadata = metadata_from(*meta);
    }
    const JsonValue* scenarios = summary->find("scenarios");
    if (scenarios != nullptr) {
        for (const JsonValue& item : scenarios->array) {
            ScoreEntry entry;
            entry.scenario = item.string_or("scenario", "");
            entry.units = item.number_or("units", 0.0);
            entry.points = item.number_or("points", 0.0);
            entry.spread_percent = item.number_or("spread_percent", 0.0);
            baseline.entries.push_back(std::move(entry));
        }
    }
    return baseline;
}

Verdict verdict_for(const ScoreEntry& now, const ScoreEntry& before) {
    const double change = percent_change(before.units, now.units);
    if (std::abs(change) <= noise_percent(now, before)) {
        return Verdict::Same;
    }
    return change > 0.0 ? Verdict::Better : Verdict::Worse;
}

void apply_changes(std::vector<ScoreEntry>& entries, const Baseline& baseline) {
    for (ScoreEntry& entry : entries) {
        if (const ScoreEntry* before =
                find_entry(baseline.entries, entry.scenario)) {
            entry.change_percent = percent_change(before->units, entry.units);
            entry.has_change = true;
        }
    }
}

void print_comparison(const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline, const RunMetadata& current,
                      const std::filesystem::path& current_directory) {
    std::printf("\n=========== comparison with %s (commit %s%s -> %s%s) "
                "===========\n",
                baseline.directory.string().c_str(),
                baseline.metadata.commit.c_str(),
                baseline.metadata.dirty ? "+" : "", current.commit.c_str(),
                current.dirty ? "+" : "");
    const std::string differences =
        metadata_differences(baseline.metadata, current);
    if (!differences.empty()) {
        std::printf("  warning: the settings differ, so the runs may not be "
                    "comparable: %s\n",
                    differences.c_str());
    }
    std::printf("  %-12s %12s %12s %9s %8s  %s\n", "scenario", "before", "now",
                "change", "noise", "verdict");
    for (const ScoreEntry& entry : entries) {
        const ScoreEntry* before = find_entry(baseline.entries, entry.scenario);
        if (before == nullptr) {
            std::printf("  %-12s %12s %12.1f %9s %8s  new\n",
                        entry.scenario.c_str(), "-", entry.units, "", "");
            continue;
        }
        std::printf("  %-12s %12.1f %12.1f %+8.1f%% %+7.1f%%  %s\n",
                    entry.scenario.c_str(), before->units, entry.units,
                    percent_change(before->units, entry.units),
                    noise_percent(entry, *before),
                    verdict_text(verdict_for(entry, *before)));
    }
    for (const ScoreEntry& entry : entries) {
        const ScoreEntry* before = find_entry(baseline.entries, entry.scenario);
        if (before != nullptr && verdict_for(entry, *before) != Verdict::Same) {
            std::printf("  %s\n", entry.scenario.c_str());
            print_scenario_detail(entry.scenario, baseline, current_directory);
        }
    }
    std::printf("===================================================="
                "==================\n");
}

void write_comparison(const std::filesystem::path& directory,
                      const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline) {
    std::FILE* file =
        std::fopen((directory / "comparison.json").string().c_str(), "w");
    if (file == nullptr) {
        return;
    }
    std::fprintf(file, "{\n  \"baseline\": \"%s\",\n  \"scenarios\": [\n",
                 baseline.directory.string().c_str());
    bool first = true;
    for (const ScoreEntry& entry : entries) {
        const ScoreEntry* before = find_entry(baseline.entries, entry.scenario);
        if (before == nullptr) {
            continue;
        }
        std::fprintf(file,
                     "%s    {\"scenario\": \"%s\", \"before\": %.3f, \"now\": "
                     "%.3f, \"change_percent\": %.2f, \"noise_percent\": %.2f, "
                     "\"verdict\": \"%s\"}",
                     first ? "" : ",\n", entry.scenario.c_str(), before->units,
                     entry.units, percent_change(before->units, entry.units),
                     noise_percent(entry, *before),
                     verdict_text(verdict_for(entry, *before)));
        first = false;
    }
    std::fprintf(file, "\n  ]\n}\n");
    std::fclose(file);
}

} // namespace voxel::bench
