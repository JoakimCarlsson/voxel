#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel::json {

enum class Kind : std::uint8_t { Null, Bool, Number, String, Array, Object };

class Value final {
  public:
    Value() = default;
    explicit Value(Kind kind) : kind_{kind} {}

    [[nodiscard]] static Value boolean(bool value);
    [[nodiscard]] static Value number(double value);
    [[nodiscard]] static Value text(std::string value);
    [[nodiscard]] static Value array();
    [[nodiscard]] static Value object();

    [[nodiscard]] Kind kind() const noexcept {
        return kind_;
    }
    [[nodiscard]] bool is(Kind kind) const noexcept {
        return kind_ == kind;
    }

    [[nodiscard]] bool as_bool() const;
    [[nodiscard]] double as_number() const;
    [[nodiscard]] const std::string& as_string() const;
    [[nodiscard]] const std::vector<Value>& items() const;
    [[nodiscard]] const std::vector<std::pair<std::string, Value>>&
    members() const;

    void push(Value value);
    void set(std::string key, Value value);
    [[nodiscard]] const Value* find(std::string_view key) const noexcept;

    [[nodiscard]] bool bool_or(std::string_view key, bool fallback) const;
    [[nodiscard]] double number_or(std::string_view key, double fallback) const;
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

[[nodiscard]] Value parse(std::string_view source);
[[nodiscard]] std::string write(const Value& value);

} // namespace voxel::json
