#pragma once

#include <cstdint>
#include <string>

namespace voxel::bench {

/** Describes where and how a benchmark run was made. */
struct RunMetadata {
    std::string commit;
    bool dirty{};
    std::string date;
    std::string cpu;
    std::uint32_t width{};
    std::uint32_t height{};
    std::uint32_t threads{};
    std::uint32_t lanes{};
    std::uint32_t stage_frames{};
    std::uint32_t repeats{1};
    double budget_ms{};
    bool headless{};
};

/**
 * Collects the commit, working tree state, date and CPU; settings fields are
 * left for the caller.
 */
[[nodiscard]] RunMetadata collect_metadata();
/** Serialises the metadata as a JSON object. */
[[nodiscard]] std::string metadata_json(const RunMetadata& metadata);
/**
 * Describes the settings and CPU that differ between two runs; empty when they
 * match.
 */
[[nodiscard]] std::string metadata_differences(const RunMetadata& baseline,
                                               const RunMetadata& current);

} // namespace voxel::bench
