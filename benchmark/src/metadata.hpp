#pragma once

#include <cstdint>
#include <string>

namespace voxel::bench {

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

[[nodiscard]] RunMetadata collect_metadata();
[[nodiscard]] std::string metadata_json(const RunMetadata& metadata);
[[nodiscard]] std::string metadata_differences(const RunMetadata& baseline,
                                               const RunMetadata& current);

} // namespace voxel::bench
