#pragma once

#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::bench {

/** A parsed JSON value of any kind. */
struct JsonValue {
    /** The JSON types a value can hold. */
    enum class Kind { Null, Bool, Number, String, Array, Object };

    Kind kind{Kind::Null};
    bool boolean{};
    double number{};
    std::string string;
    std::vector<JsonValue> array;
    std::vector<std::string> keys;
    std::vector<JsonValue> members;

    /** Finds an object member by key, or returns null. */
    [[nodiscard]] const JsonValue* find(std::string_view key) const;
    /**
     * Returns a numeric member, or the fallback when it is missing or not a
     * number.
     */
    [[nodiscard]] double number_or(std::string_view key, double fallback) const;
    /**
     * Returns a string member, or the fallback when it is missing or not a
     * string.
     */
    [[nodiscard]] std::string string_or(std::string_view key,
                                        const std::string& fallback) const;
};

/**
 * Parses a JSON document; returns nothing when it is malformed or has trailing
 * text.
 */
[[nodiscard]] std::optional<JsonValue> parse_json(std::string_view text);
/**
 * Reads and parses a JSON file; returns nothing when it cannot be read or
 * parsed.
 */
[[nodiscard]] std::optional<JsonValue> read_json_file(const std::string& path);

} // namespace voxel::bench
