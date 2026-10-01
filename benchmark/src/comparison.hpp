#pragma once

#include "scoring.hpp"

#include <filesystem>
#include <optional>
#include <vector>

namespace voxel::bench {

/** The scores and metadata of an earlier run. */
struct Baseline {
    std::filesystem::path directory;
    RunMetadata metadata;
    std::vector<ScoreEntry> entries;
};

/** Whether a score is within noise of, better than, or worse than its baseline.
 */
enum class Verdict { Same, Better, Worse };

/**
 * Loads the summary of an earlier run.
 * @return The baseline, or nothing when the directory has no readable summary.
 */
[[nodiscard]] std::optional<Baseline>
load_baseline(const std::filesystem::path& directory);
/** Compares a score with its baseline against the larger of the noise floor and
 * half the measured spreads. */
[[nodiscard]] Verdict verdict_for(const ScoreEntry& now,
                                  const ScoreEntry& before);
/** Records the percentage change from the baseline on each entry that has one.
 */
void apply_changes(std::vector<ScoreEntry>& entries, const Baseline& baseline);
/** Prints the comparison with the baseline and the details of every changed
 * scenario. */
void print_comparison(const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline, const RunMetadata& current,
                      const std::filesystem::path& current_directory);
/** Writes comparison.json into the directory. */
void write_comparison(const std::filesystem::path& directory,
                      const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline);

} // namespace voxel::bench
