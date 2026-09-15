#pragma once

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::authoring {

enum class ValueKind : std::uint8_t {
    Null,
    Bool,
    Int,
    Float,
    String,
    Array,
    Object,
};

class Value final {
  public:
    Value() = default;

    [[nodiscard]] static Value boolean(bool value);
    [[nodiscard]] static Value integer(std::int64_t value);
    [[nodiscard]] static Value number(double value);
    [[nodiscard]] static Value text(std::string value);
    [[nodiscard]] static Value array();
    [[nodiscard]] static Value object();

    [[nodiscard]] ValueKind kind() const noexcept;
    [[nodiscard]] bool is_null() const noexcept;
    [[nodiscard]] bool as_bool() const noexcept;
    [[nodiscard]] std::int64_t as_int() const noexcept;
    [[nodiscard]] double as_number() const noexcept;
    [[nodiscard]] const std::string& as_text() const noexcept;
    [[nodiscard]] std::string scalar_text() const;

    void push(Value value);
    void set(std::string key, Value value);
    void set(std::string key, std::string value);
    void set(std::string key, const char* value);
    void set(std::string key, bool value);
    void set(std::string key, std::int64_t value);
    void set(std::string key, double value);

    [[nodiscard]] const Value* find(std::string_view key) const noexcept;
    [[nodiscard]] Value* find(std::string_view key) noexcept;
    [[nodiscard]] std::span<const Value> items() const noexcept;
    [[nodiscard]] std::span<const std::pair<std::string, Value>>
    fields() const noexcept;
    [[nodiscard]] bool empty() const noexcept;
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

[[nodiscard]] std::string write_json(const Value& value, bool pretty = false);
[[nodiscard]] std::optional<Value> read_json(std::string_view source);

} // namespace voxel::authoring
