#include "suite_report.hpp"

#include "comparison.hpp"
#include "report.hpp"

#include <algorithm>
#include <cstdio>
#include <exception>
#include <optional>

namespace voxel::bench {

namespace {

/**
 * Returns the report file name suffix that tells the runs of a scenario apart.
 */
std::string file_suffix(const BenchmarkSettings& settings,
                        const ScenarioResult& result) {
    switch (effective_mode(settings)) {
    case RunMode::ThreadSweep:
        return "-t" + std::to_string(result.threads);
    case RunMode::DisplaySweep:
        return "-" + display_label(result.display);
    default:
        return settings.repeats > 1 ? "-r" + std::to_string(result.repeat)
                                    : std::string{};
    }
}

/** Replaces spaces with hyphens. */
std::string file_safe(std::string text) {
    std::ranges::replace(text, ' ', '-');
    return text;
}

/** Collects the metadata and fills it from the settings. */
RunMetadata metadata_for(const BenchmarkSettings& settings, bool headless) {
    RunMetadata metadata = collect_metadata();
    const std::vector<DisplayConfig> configs = display_configs(settings);
    metadata.width = configs.empty() ? 0 : configs.front().width;
    metadata.height = configs.empty() ? 0 : configs.front().height;
    metadata.threads = settings.threads;
    metadata.lanes = settings.lanes;
    metadata.stage_frames = settings.stage_frames;
    metadata.repeats = settings.repeats;
    metadata.budget_ms = settings.budget_ms;
    metadata.headless = headless;
    return metadata;
}

} // namespace

SuiteOutcome write_suite_reports(const BenchmarkSettings& settings,
                                 const std::vector<ScenarioResult>& results,
                                 const std::filesystem::path& capture_path,
                                 bool headless) {
    SuiteOutcome outcome;
    const RunMode mode = effective_mode(settings);
    outcome.mode = mode;
    std::filesystem::create_directories(settings.output);
    std::optional<Baseline> baseline;
    if (!settings.baseline.empty()) {
        std::error_code failure;
        if (std::filesystem::equivalent(settings.baseline, settings.output,
                                        failure)) {
            outcome.message = "the baseline is the output directory, so it "
                              "was ignored";
        } else {
            baseline = load_baseline(settings.baseline);
            if (!baseline) {
                outcome.message = "cannot read " + settings.baseline.string() +
                                  "/summary.json";
            }
        }
    }
    ProfileCapture capture;
    try {
        capture = load_profile_capture(capture_path);
    } catch (const std::exception& problem) {
        std::fprintf(stderr, "cannot read %s: %s\n",
                     capture_path.string().c_str(), problem.what());
    }
    ReportContext context{};
    context.options = make_options(settings);
    context.headless = headless;
    context.output = settings.output;
    std::vector<Analysis> analyses;
    analyses.reserve(results.size());
    for (const ScenarioResult& result : results) {
        ReportContext run_context = context;
        run_context.options.threads = result.threads;
        run_context.width = result.display.width;
        run_context.height = result.display.height;
        run_context.display_mode = display_mode_name(result.display.mode);
        run_context.window_width = result.window_width;
        run_context.window_height = result.window_height;
        run_context.file_suffix = file_safe(file_suffix(settings, result));
        analyses.push_back(write_report(run_context, capture, result));
    }
    if (mode != RunMode::Score) {
        outcome.table = make_sweep_table(results, mode);
        print_sweep_table(outcome.table);
        write_sweep_json(settings.output, outcome.table);
        return outcome;
    }
    for (const AggregatedScore& score : aggregate_results(results)) {
        outcome.entries.push_back(score.entry);
        outcome.entries.back().bottleneck =
            analyses[score.median_index].headline;
        if (settings.repeats > 1) {
            const ScenarioResult& median = results[score.median_index];
            std::filesystem::copy_file(
                settings.output / (median.name + "-r" +
                                   std::to_string(median.repeat) + ".json"),
                settings.output / (median.name + ".json"),
                std::filesystem::copy_options::overwrite_existing);
        }
    }
    const RunMetadata metadata = metadata_for(settings, headless);
    if (baseline) {
        apply_changes(outcome.entries, *baseline);
    }
    if (!outcome.entries.empty()) {
        print_score_summary(outcome.entries);
        write_score_summary(settings.output, outcome.entries,
                            metadata_json(metadata));
        if (baseline) {
            print_comparison(outcome.entries, *baseline, metadata,
                             settings.output);
            write_comparison(settings.output, outcome.entries, *baseline);
        }
    }
    return outcome;
}

} // namespace voxel::bench
