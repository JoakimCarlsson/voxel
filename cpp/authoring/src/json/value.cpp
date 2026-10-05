#include "json/value.hpp"

#include <array>
#include <cctype>
#include <charconv>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <utility>

namespace voxel::authoring {
namespace {

/**
 * @brief Appends a quoted, escaped JSON string.
 * @param out Buffer to append to.
 * @param text Text to escape.
 */
void write_escaped(std::string& out, std::string_view text) {
    out.push_back('"');
    for (const char character : text) {
        switch (character) {
        case '"':
            out += "\\\"";
            break;
        case '\\':
            out += "\\\\";
            break;
        case '\n':
            out += "\\n";
            break;
        case '\r':
            out += "\\r";
            break;
        case '\t':
            out += "\\t";
            break;
        default:
            if (static_cast<unsigned char>(character) < 0x20) {
                std::array<char, 8> buffer{};
                std::snprintf(buffer.data(), buffer.size(), "\\u%04x",
                              static_cast<unsigned>(character));
                out += buffer.data();
            } else {
                out.push_back(character);
            }
            break;
        }
    }
    out.push_back('"');
}

/**
 * @brief Formats a double, keeping a trailing .0 on whole values.
 * @param value Number to format.
 */
[[nodiscard]] std::string number_text(double value) {
    std::array<char, 40> buffer{};
    const bool whole = value == std::floor(value) && std::abs(value) < 1e15;
    const int written = std::snprintf(buffer.data(), buffer.size(),
                                      whole ? "%.1f" : "%.6g", value);
    return std::string{buffer.data(), static_cast<std::size_t>(written)};
}

/**
 * @brief Appends the JSON for a value, recursing into arrays and objects.
 * @param out Buffer to append to.
 * @param value Value to write.
 * @param pretty Whether to indent and break lines.
 * @param depth Current nesting depth.
 */
void write_value(std::string& out, const Value& value, bool pretty, int depth) {
    const std::string pad =
        pretty ? std::string(static_cast<std::size_t>((depth + 1) * 2), ' ')
               : std::string{};
    const std::string close_pad =
        pretty ? std::string(static_cast<std::size_t>(depth * 2), ' ')
               : std::string{};
    switch (value.kind()) {
    case ValueKind::Null:
        out += "null";
        break;
    case ValueKind::Bool:
        out += value.as_bool() ? "true" : "false";
        break;
    case ValueKind::Int:
        out += std::to_string(value.as_int());
        break;
    case ValueKind::Float:
        out += number_text(value.as_number());
        break;
    case ValueKind::String:
        write_escaped(out, value.as_text());
        break;
    case ValueKind::Array: {
        if (value.items().empty()) {
            out += "[]";
            break;
        }
        out.push_back('[');
        bool first = true;
        for (const Value& item : value.items()) {
            if (!first) {
                out.push_back(',');
            }
            first = false;
            if (pretty) {
                out.push_back('\n');
                out += pad;
            }
            write_value(out, item, pretty, depth + 1);
        }
        if (pretty) {
            out.push_back('\n');
            out += close_pad;
        }
        out.push_back(']');
        break;
    }
    case ValueKind::Object: {
        if (value.fields().empty()) {
            out += "{}";
            break;
        }
        out.push_back('{');
        bool first = true;
        for (const auto& entry : value.fields()) {
            if (!first) {
                out.push_back(',');
            }
            first = false;
            if (pretty) {
                out.push_back('\n');
                out += pad;
            }
            write_escaped(out, entry.first);
            out.push_back(':');
            if (pretty) {
                out.push_back(' ');
            }
            write_value(out, entry.second, pretty, depth + 1);
        }
        if (pretty) {
            out.push_back('\n');
            out += close_pad;
        }
        out.push_back('}');
        break;
    }
    }
}

/** @brief Recursive-descent JSON parser over a string view. */
class Parser final {
  public:
    /**
     * @brief Creates a parser over the source, which must outlive it.
     * @param source JSON text.
     */
    explicit Parser(std::string_view source) : source_{source} {}

    /**
     * @brief Parses one value and requires only whitespace after it.
     * @return The value, or nullopt on error.
     */
    [[nodiscard]] std::optional<Value> parse() {
        skip();
        std::optional<Value> value = parse_value();
        if (!value.has_value()) {
            return std::nullopt;
        }
        skip();
        if (at_ != source_.size()) {
            return std::nullopt;
        }
        return value;
    }

  private:
    /** @brief Advances past whitespace. */
    void skip() {
        while (at_ < source_.size() &&
               (source_[at_] == ' ' || source_[at_] == '\t' ||
                source_[at_] == '\n' || source_[at_] == '\r')) {
            ++at_;
        }
    }

    /**
     * @brief Advances past one expected character if it is next.
     * @param expected Character to match.
     * @return True when it was consumed.
     */
    [[nodiscard]] bool consume(char expected) {
        if (at_ < source_.size() && source_[at_] == expected) {
            ++at_;
            return true;
        }
        return false;
    }

    /**
     * @brief Advances past an expected word if it is next.
     * @param text Word to match.
     * @return True when it was consumed.
     */
    [[nodiscard]] bool literal(std::string_view text) {
        if (source_.compare(at_, text.size(), text) != 0) {
            return false;
        }
        at_ += text.size();
        return true;
    }

    /**
     * @brief Parses a quoted string, decoding escapes (unicode escapes up to
     * U+FFFF).
     * @return The decoded text, or nullopt when malformed.
     */
    [[nodiscard]] std::optional<std::string> parse_string() {
        if (!consume('"')) {
            return std::nullopt;
        }
        std::string out;
        while (at_ < source_.size() && source_[at_] != '"') {
            char character = source_[at_++];
            if (character != '\\') {
                out.push_back(character);
                continue;
            }
            if (at_ >= source_.size()) {
                return std::nullopt;
            }
            character = source_[at_++];
            switch (character) {
            case 'n':
                out.push_back('\n');
                break;
            case 't':
                out.push_back('\t');
                break;
            case 'r':
                out.push_back('\r');
                break;
            case 'b':
                out.push_back('\b');
                break;
            case 'f':
                out.push_back('\f');
                break;
            case 'u': {
                if (at_ + 4 > source_.size()) {
                    return std::nullopt;
                }
                unsigned code = 0;
                const std::string_view digits = source_.substr(at_, 4);
                const auto result = std::from_chars(
                    digits.data(), digits.data() + digits.size(), code, 16);
                if (result.ec != std::errc{}) {
                    return std::nullopt;
                }
                at_ += 4;
                if (code < 0x80) {
                    out.push_back(static_cast<char>(code));
                } else if (code < 0x800) {
                    out.push_back(static_cast<char>(0xC0 | (code >> 6)));
                    out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
                } else {
                    out.push_back(static_cast<char>(0xE0 | (code >> 12)));
                    out.push_back(
                        static_cast<char>(0x80 | ((code >> 6) & 0x3F)));
                    out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
                }
                break;
            }
            default:
                out.push_back(character);
                break;
            }
        }
        if (!consume('"')) {
            return std::nullopt;
        }
        return out;
    }

    /** @brief Parses an object body after its opening brace. */
    [[nodiscard]] std::optional<Value> parse_object() {
        Value result = Value::object();
        skip();
        if (consume('}')) {
            return result;
        }
        while (true) {
            skip();
            std::optional<std::string> key = parse_string();
            if (!key.has_value()) {
                return std::nullopt;
            }
            skip();
            if (!consume(':')) {
                return std::nullopt;
            }
            skip();
            std::optional<Value> item = parse_value();
            if (!item.has_value()) {
                return std::nullopt;
            }
            result.set(std::move(*key), std::move(*item));
            skip();
            if (consume(',')) {
                continue;
            }
            if (consume('}')) {
                return result;
            }
            return std::nullopt;
        }
    }

    /** @brief Parses an array body after its opening bracket. */
    [[nodiscard]] std::optional<Value> parse_array() {
        Value result = Value::array();
        skip();
        if (consume(']')) {
            return result;
        }
        while (true) {
            skip();
            std::optional<Value> item = parse_value();
            if (!item.has_value()) {
                return std::nullopt;
            }
            result.push(std::move(*item));
            skip();
            if (consume(',')) {
                continue;
            }
            if (consume(']')) {
                return result;
            }
            return std::nullopt;
        }
    }

    /** @brief Parses an integer, or a float when it has a fraction or exponent.
     */
    [[nodiscard]] std::optional<Value> parse_number() {
        const std::size_t start = at_;
        while (at_ < source_.size() &&
               (std::isdigit(static_cast<unsigned char>(source_[at_])) != 0 ||
                source_[at_] == '-' || source_[at_] == '+' ||
                source_[at_] == '.' || source_[at_] == 'e' ||
                source_[at_] == 'E')) {
            ++at_;
        }
        if (start == at_) {
            return std::nullopt;
        }
        const std::string_view digits = source_.substr(start, at_ - start);
        if (digits.find_first_of(".eE") == std::string_view::npos) {
            std::int64_t whole = 0;
            const auto result = std::from_chars(
                digits.data(), digits.data() + digits.size(), whole);
            if (result.ec != std::errc{}) {
                return std::nullopt;
            }
            return Value::integer(whole);
        }
        const std::string text{digits};
        return Value::number(std::strtod(text.c_str(), nullptr));
    }

    /** @brief Parses any value, dispatching on its first character. */
    [[nodiscard]] std::optional<Value> parse_value() {
        if (at_ >= source_.size()) {
            return std::nullopt;
        }
        const char character = source_[at_];
        if (character == '"') {
            std::optional<std::string> text = parse_string();
            if (!text.has_value()) {
                return std::nullopt;
            }
            return Value::text(std::move(*text));
        }
        if (character == '{') {
            ++at_;
            return parse_object();
        }
        if (character == '[') {
            ++at_;
            return parse_array();
        }
        if (literal("true")) {
            return Value::boolean(true);
        }
        if (literal("false")) {
            return Value::boolean(false);
        }
        if (literal("null")) {
            return Value{};
        }
        return parse_number();
    }

    std::string_view source_;
    std::size_t at_{};
};

} // namespace

Value Value::boolean(bool value) {
    Value result;
    result.kind_ = ValueKind::Bool;
    result.boolean_ = value;
    return result;
}

Value Value::integer(std::int64_t value) {
    Value result;
    result.kind_ = ValueKind::Int;
    result.integer_ = value;
    return result;
}

Value Value::number(double value) {
    Value result;
    result.kind_ = ValueKind::Float;
    result.number_ = value;
    return result;
}

Value Value::text(std::string value) {
    Value result;
    result.kind_ = ValueKind::String;
    result.text_ = std::move(value);
    return result;
}

Value Value::array() {
    Value result;
    result.kind_ = ValueKind::Array;
    return result;
}

Value Value::object() {
    Value result;
    result.kind_ = ValueKind::Object;
    return result;
}

ValueKind Value::kind() const noexcept {
    return kind_;
}

bool Value::is_null() const noexcept {
    return kind_ == ValueKind::Null;
}

bool Value::as_bool() const noexcept {
    return boolean_;
}

std::int64_t Value::as_int() const noexcept {
    return kind_ == ValueKind::Float ? static_cast<std::int64_t>(number_)
                                     : integer_;
}

double Value::as_number() const noexcept {
    return kind_ == ValueKind::Int ? static_cast<double>(integer_) : number_;
}

const std::string& Value::as_text() const noexcept {
    return text_;
}

std::string Value::scalar_text() const {
    switch (kind_) {
    case ValueKind::Null:
        return {};
    case ValueKind::Bool:
        return boolean_ ? "true" : "false";
    case ValueKind::Int:
        return std::to_string(integer_);
    case ValueKind::Float:
        return number_text(number_);
    case ValueKind::String:
        return text_;
    case ValueKind::Array:
    case ValueKind::Object:
        break;
    }
    return write_json(*this);
}

void Value::push(Value value) {
    kind_ = ValueKind::Array;
    items_.push_back(std::move(value));
}

void Value::set(std::string key, Value value) {
    kind_ = ValueKind::Object;
    for (auto& entry : fields_) {
        if (entry.first == key) {
            entry.second = std::move(value);
            return;
        }
    }
    fields_.emplace_back(std::move(key), std::move(value));
}

void Value::set(std::string key, std::string value) {
    set(std::move(key), Value::text(std::move(value)));
}

void Value::set(std::string key, const char* value) {
    set(std::move(key), Value::text(std::string{value}));
}

void Value::set(std::string key, bool value) {
    set(std::move(key), Value::boolean(value));
}

void Value::set(std::string key, std::int64_t value) {
    set(std::move(key), Value::integer(value));
}

void Value::set(std::string key, double value) {
    set(std::move(key), Value::number(value));
}

const Value* Value::find(std::string_view key) const noexcept {
    for (const auto& entry : fields_) {
        if (entry.first == key) {
            return &entry.second;
        }
    }
    return nullptr;
}

Value* Value::find(std::string_view key) noexcept {
    for (auto& entry : fields_) {
        if (entry.first == key) {
            return &entry.second;
        }
    }
    return nullptr;
}

std::span<const Value> Value::items() const noexcept {
    return items_;
}

std::span<const std::pair<std::string, Value>> Value::fields() const noexcept {
    return fields_;
}

bool Value::empty() const noexcept {
    return items_.empty() && fields_.empty();
}

std::size_t Value::size() const noexcept {
    return kind_ == ValueKind::Object ? fields_.size() : items_.size();
}

std::string write_json(const Value& value, bool pretty) {
    std::string out;
    write_value(out, value, pretty, 0);
    return out;
}

std::optional<Value> read_json(std::string_view source) {
    Parser parser{source};
    return parser.parse();
}

} // namespace voxel::authoring
