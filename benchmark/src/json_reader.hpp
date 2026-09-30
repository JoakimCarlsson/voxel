#pragma once

#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::bench {

struct JsonValue {
    enum class Kind { Null, Bool, Number, String, Array, Object };

    Kind kind{Kind::Null};
    bool boolean{};
    double number{};
    std::string string;
    std::vector<JsonValue> array;
    std::vector<std::string> keys;
    std::vector<JsonValue> members;

    [[nodiscard]] const JsonValue* find(std::string_view key) const;
    [[nodiscard]] double number_or(std::string_view key, double fallback) const;
    [[nodiscard]] std::string string_or(std::string_view key,
                                        const std::string& fallback) const;
};

[[nodiscard]] std::optional<JsonValue> parse_json(std::string_view text);
[[nodiscard]] std::optional<JsonValue> read_json_file(const std::string& path);

} // namespace voxel::bench
