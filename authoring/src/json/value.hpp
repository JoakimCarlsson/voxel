#pragma once

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::authoring {

/** @brief The type of data a Value holds. */
enum class ValueKind : std::uint8_t {
    Null,
    Bool,
    Int,
    Float,
    String,
    Array,
    Object,
};

/** @brief A JSON document node: null, boolean, integer, float, string, array or
 * object with insertion-ordered fields. */
class Value final {
  public:
    /** @brief Creates a null value. */
    Value() = default;

    /**
     * @brief Creates a boolean value.
     * @param value Boolean to hold.
     */
    [[nodiscard]] static Value boolean(bool value);
    /**
     * @brief Creates an integer value.
     * @param value Integer to hold.
     */
    [[nodiscard]] static Value integer(std::int64_t value);
    /**
     * @brief Creates a floating-point value.
     * @param value Number to hold.
     */
    [[nodiscard]] static Value number(double value);
    /**
     * @brief Creates a string value.
     * @param value String to hold.
     */
    [[nodiscard]] static Value text(std::string value);
    /** @brief Creates an empty array. */
    [[nodiscard]] static Value array();
    /** @brief Creates an empty object. */
    [[nodiscard]] static Value object();

    /** @brief Returns the kind of data held. */
    [[nodiscard]] ValueKind kind() const noexcept;
    /** @brief Tells whether the value is null. */
    [[nodiscard]] bool is_null() const noexcept;
    /** @brief Returns the boolean held; false for other kinds. */
    [[nodiscard]] bool as_bool() const noexcept;
    /** @brief Returns the integer held, truncating a float. */
    [[nodiscard]] std::int64_t as_int() const noexcept;
    /** @brief Returns the number held, converting an integer. */
    [[nodiscard]] double as_number() const noexcept;
    /** @brief Returns the string held; empty for other kinds. */
    [[nodiscard]] const std::string& as_text() const noexcept;
    /** @brief Returns a scalar as plain text, and an array or object as compact
     * JSON. */
    [[nodiscard]] std::string scalar_text() const;

    /**
     * @brief Appends an item, turning the value into an array.
     * @param value Item to append.
     */
    void push(Value value);
    /**
     * @brief Sets an object field, replacing an existing one and turning the
     * value into an object.
     * @param key Field name.
     * @param value Field value.
     */
    void set(std::string key, Value value);
    /**
     * @brief Sets an object field to a string.
     * @param key Field name.
     * @param value String to store.
     */
    void set(std::string key, std::string value);
    /**
     * @brief Sets an object field to a string.
     * @param key Field name.
     * @param value Null-terminated string to store.
     */
    void set(std::string key, const char* value);
    /**
     * @brief Sets an object field to a boolean.
     * @param key Field name.
     * @param value Boolean to store.
     */
    void set(std::string key, bool value);
    /**
     * @brief Sets an object field to an integer.
     * @param key Field name.
     * @param value Integer to store.
     */
    void set(std::string key, std::int64_t value);
    /**
     * @brief Sets an object field to a number.
     * @param key Field name.
     * @param value Number to store.
     */
    void set(std::string key, double value);

    /**
     * @brief Finds an object field.
     * @param key Field name.
     * @return The field, or nullptr when absent.
     */
    [[nodiscard]] const Value* find(std::string_view key) const noexcept;
    /**
     * @brief Finds an object field for modification.
     * @param key Field name.
     * @return The field, or nullptr when absent.
     */
    [[nodiscard]] Value* find(std::string_view key) noexcept;
    /** @brief Returns the array items. */
    [[nodiscard]] std::span<const Value> items() const noexcept;
    /** @brief Returns the object fields in insertion order. */
    [[nodiscard]] std::span<const std::pair<std::string, Value>>
    fields() const noexcept;
    /** @brief Tells whether the value has no items and no fields. */
    [[nodiscard]] bool empty() const noexcept;
    /** @brief Returns the field count of an object, or the item count
     * otherwise. */
    [[nodiscard]] std::size_t size() const noexcept;

  private:
    ValueKind kind_{ValueKind::Null};
    bool boolean_{};
    std::int64_t integer_{};
    double number_{};
    std::string text_;
    std::vector<Value> items_;
    std::vector<std::pair<std::string, Value>> fields_;
};

/**
 * @brief Serializes a value as JSON.
 * @param value Value to write.
 * @param pretty Indent with two spaces and break lines when true.
 */
[[nodiscard]] std::string write_json(const Value& value, bool pretty = false);
/**
 * @brief Parses a complete JSON document.
 * @param source JSON text.
 * @return The value, or nullopt on a syntax error or trailing text.
 */
[[nodiscard]] std::optional<Value> read_json(std::string_view source);

} // namespace voxel::authoring
