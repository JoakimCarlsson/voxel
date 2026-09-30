#pragma once

#include "scoring.hpp"
#include "settings.hpp"
#include "sweep.hpp"

#include <filesystem>
#include <vector>

namespace voxel::bench {

struct SuiteOutcome {
    RunMode mode{RunMode::Score};
    std::vector<ScoreEntry> entries;
    SweepTable table;
    std::string message;
};

[[nodiscard]] SuiteOutcome
write_suite_reports(const BenchmarkSettings& settings,
                    const std::vector<ScenarioResult>& results,
                    const std::filesystem::path& capture_path, bool headless);

} // namespace voxel::bench
