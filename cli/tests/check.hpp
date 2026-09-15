#pragma once

#include "output/value.hpp"

#include <cstdio>
#include <string>
#include <string_view>

namespace voxel::cli::test {

inline int& failures() noexcept {
    static int count = 0;
    return count;
}

inline void report(bool passed, const char* expression, const char* file,
                   int line) noexcept {
    if (!passed) {
        ++failures();
        std::fprintf(stderr, "%s:%d: check failed: %s\n", file, line,
                     expression);
    }
}

[[nodiscard]] inline bool contains(std::string_view text,
                                   std::string_view needle) noexcept {
    return text.find(needle) != std::string_view::npos;
}

[[nodiscard]] inline std::string text_at(const Value& value,
                                         std::string_view key) {
    const Value* found = value.find(key);
    return found == nullptr ? std::string{} : found->scalar_text();
}

[[nodiscard]] inline std::int64_t number_at(const Value& value,
                                            std::string_view key) {
    const Value* found = value.find(key);
    return found == nullptr ? 0 : found->as_int();
}

[[nodiscard]] inline bool flag_at(const Value& value, std::string_view key) {
    const Value* found = value.find(key);
    return found != nullptr && found->as_bool();
}

[[nodiscard]] inline std::size_t count_at(const Value& value,
                                          std::string_view key) {
    const Value* found = value.find(key);
    return found == nullptr ? 0 : found->size();
}

[[nodiscard]] inline const Value& at(const Value& value, std::string_view key) {
    static const Value empty;
    const Value* found = value.find(key);
    return found == nullptr ? empty : *found;
}

} // namespace voxel::cli::test

#define VOXEL_CHECK(expression)                                                \
    ::voxel::cli::test::report(static_cast<bool>(expression), #expression,     \
                               __FILE__, __LINE__)
