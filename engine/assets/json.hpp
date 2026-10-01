#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::json {

/** The type of a JSON value. */
enum class Kind : std::uint8_t { Null, Bool, Number, String, Array, Object };

/** A JSON value: null, boolean, number, string, array or object. Objects keep
 * members in insertion order. */
class Value final {
  public:
    /** @brief Creates a null value. */
    Value() = default;
    /**
     * @brief Creates an empty value of the given kind.
     * @param kind Kind of the new value.
     */
    explicit Value(Kind kind) : kind_{kind} {}

    /**
     * @brief Creates a boolean value.
     * @param value The boolean.
     */
    [[nodiscard]] static Value boolean(bool value);
    /**
     * @brief Creates a number value.
     * @param value The number.
     */
    [[nodiscard]] static Value number(double value);
    /**
     * @brief Creates a string value.
     * @param value The string, moved in.
     */
    [[nodiscard]] static Value text(std::string value);
    /** @brief Creates an empty array value. */
    [[nodiscard]] static Value array();
    /** @brief Creates an empty object value. */
    [[nodiscard]] static Value object();

    /** @brief Returns the kind of this value. */
    [[nodiscard]] Kind kind() const noexcept {
        return kind_;
    }
    /**
     * @brief Tests the kind of this value.
     * @param kind Kind to compare against.
     * @return True when the kinds match.
     */
    [[nodiscard]] bool is(Kind kind) const noexcept {
        return kind_ == kind;
    }

    /**
     * @brief Returns the boolean.
     * @throws std::runtime_error If this is not a boolean.
     */
    [[nodiscard]] bool as_bool() const;
    /**
     * @brief Returns the number.
     * @throws std::runtime_error If this is not a number.
     */
    [[nodiscard]] double as_number() const;
    /**
     * @brief Returns the string.
     * @throws std::runtime_error If this is not a string.
     */
    [[nodiscard]] const std::string& as_string() const;
    /** @brief Returns the array elements; empty for any other kind. */
    [[nodiscard]] const std::vector<Value>& items() const;
    /** @brief Returns the object members in insertion order; empty for any
     * other kind. */
    [[nodiscard]] const std::vector<std::pair<std::string, Value>>&
    members() const;

    /**
     * @brief Appends an element and turns this value into an array.
     * @param value Element to append.
     */
    void push(Value value);
    /**
     * @brief Sets an object member, replacing an existing one, and turns this
     * value into an object.
     * @param key Member name.
     * @param value Member value.
     */
    void set(std::string key, Value value);
    /**
     * @brief Looks up an object member.
     * @param key Member name.
     * @return The member, or nullptr when absent.
     */
    [[nodiscard]] const Value* find(std::string_view key) const noexcept;

    /**
     * @brief Reads a boolean member.
     * @param key Member name.
     * @param fallback Returned when the member is absent or not a boolean.
     * @return The member or the fallback.
     */
    [[nodiscard]] bool bool_or(std::string_view key, bool fallback) const;
    /**
     * @brief Reads a number member.
     * @param key Member name.
     * @param fallback Returned when the member is absent or not a number.
     * @return The member or the fallback.
     */
    [[nodiscard]] double number_or(std::string_view key, double fallback) const;
    /**
     * @brief Reads a string member.
     * @param key Member name.
     * @param fallback Returned when the member is absent or not a string.
     * @return The member or the fallback.
     */
    [[nodiscard]] std::string string_or(std::string_view key,
                                        std::string fallback) const;

  private:
    Kind kind_{Kind::Null};
    bool boolean_{};
    double number_{};
    std::string text_;
    std::vector<Value> items_;
    std::vector<std::pair<std::string, Value>> members_;
};

/**
 * @brief Parses JSON text.
 * @param source The document.
 * @return The root value.
 * @throws std::runtime_error With the byte offset on malformed input, trailing
 * content or nesting deeper than 128.
 */
[[nodiscard]] Value parse(std::string_view source);
/**
 * @brief Serialises a value as indented JSON ending in a newline.
 * @param value The value to write.
 * @return The document text.
 */
[[nodiscard]] std::string write(const Value& value);

} // namespace voxel::json
