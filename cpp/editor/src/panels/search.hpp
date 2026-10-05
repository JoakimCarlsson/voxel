#pragma once

#include <optional>
#include <string_view>

namespace voxel::editor {

/**
 * @brief Scores how well `query` matches `target` as a case-insensitive
 * subsequence.
 * @param query Characters to find in order.
 * @param target Text searched.
 * @return A score, higher for consecutive, prefix and word-start matches and
 * shorter targets, or `std::nullopt` when `query` is not a subsequence. An
 * empty query scores 1.
 */
[[nodiscard]] std::optional<float> subsequence_score(std::string_view query,
                                                     std::string_view target);

/**
 * @brief Tells whether `query` is a case-insensitive subsequence of `target`.
 * @param query Characters to find in order.
 * @param target Text searched.
 * @return True when `subsequence_score` yields a score.
 */
[[nodiscard]] bool matches_query(std::string_view query,
                                 std::string_view target);

} // namespace voxel::editor
