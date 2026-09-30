#pragma once

#include "scoring.hpp"

#include <filesystem>
#include <optional>
#include <vector>

namespace voxel::bench {

struct Baseline {
    std::filesystem::path directory;
    RunMetadata metadata;
    std::vector<ScoreEntry> entries;
};

enum class Verdict { Same, Better, Worse };

[[nodiscard]] std::optional<Baseline>
load_baseline(const std::filesystem::path& directory);
[[nodiscard]] Verdict verdict_for(const ScoreEntry& now,
                                  const ScoreEntry& before);
void apply_changes(std::vector<ScoreEntry>& entries, const Baseline& baseline);
void print_comparison(const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline, const RunMetadata& current,
                      const std::filesystem::path& current_directory);
void write_comparison(const std::filesystem::path& directory,
                      const std::vector<ScoreEntry>& entries,
                      const Baseline& baseline);

} // namespace voxel::bench
