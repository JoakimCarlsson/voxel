#pragma once

#include <optional>
#include <string_view>

namespace voxel::editor {

[[nodiscard]] std::optional<float> subsequence_score(std::string_view query,
                                                     std::string_view target);

[[nodiscard]] bool matches_query(std::string_view query,
                                 std::string_view target);

} // namespace voxel::editor
