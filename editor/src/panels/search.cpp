#include "panels/search.hpp"

#include <cctype>
#include <cstddef>

namespace voxel::editor {
namespace {

constexpr float substring_bonus = 2.0F;
constexpr float prefix_bonus = 1.0F;
constexpr float word_start_bonus = 0.5F;
constexpr float length_penalty = 0.1F;

[[nodiscard]] char lowered(char value) noexcept {
    return static_cast<char>(std::tolower(static_cast<unsigned char>(value)));
}

[[nodiscard]] bool is_word_start(std::string_view target,
                                 std::size_t index) noexcept {
    if (index == 0) {
        return true;
    }
    const char previous = target[index - 1];
    return previous == '/' || previous == '\\' || previous == '_' ||
           previous == '-' || previous == ' ' || previous == '.';
}

} // namespace

std::optional<float> subsequence_score(std::string_view query,
                                       std::string_view target) {
    if (query.empty()) {
        return 1.0F;
    }
    if (target.empty()) {
        return std::nullopt;
    }

    float score = 0.0F;
    std::size_t cursor = 0;
    std::size_t previous_match = 0;
    bool first = true;
    for (const char wanted : query) {
        const char needle = lowered(wanted);
        bool found = false;
        while (cursor < target.size()) {
            if (lowered(target[cursor]) == needle) {
                found = true;
                break;
            }
            ++cursor;
        }
        if (!found) {
            return std::nullopt;
        }
        if (first) {
            score += cursor == 0 ? prefix_bonus : 0.0F;
            first = false;
        } else if (cursor == previous_match + 1) {
            score += substring_bonus;
        }
        if (is_word_start(target, cursor)) {
            score += word_start_bonus;
        }
        previous_match = cursor;
        ++cursor;
    }

    score -= static_cast<float>(target.size()) * length_penalty;
    return score;
}

bool matches_query(std::string_view query, std::string_view target) {
    return subsequence_score(query, target).has_value();
}

} // namespace voxel::editor
