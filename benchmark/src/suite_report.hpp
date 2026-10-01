#pragma once

#include "scoring.hpp"
#include "settings.hpp"
#include "sweep.hpp"

#include <filesystem>
#include <vector>

namespace voxel::bench {

/**
 * What the suite reports produced: the mode, scores or sweep table and any
 * message.
 */
struct SuiteOutcome {
    RunMode mode{RunMode::Score};
    std::vector<ScoreEntry> entries;
    SweepTable table;
    std::string message;
};

/**
 * Writes every scenario report, the summary, any sweep table and the baseline
 * comparison.
 * @param capture_path The profile capture the reports are measured from.
 * @param headless Whether the run had no window.
 */
[[nodiscard]] SuiteOutcome
write_suite_reports(const BenchmarkSettings& settings,
                    const std::vector<ScenarioResult>& results,
                    const std::filesystem::path& capture_path, bool headless);

} // namespace voxel::bench
