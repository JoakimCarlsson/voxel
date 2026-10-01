#include "assets/json.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <utility>

namespace voxel::json {
namespace {

/** Spaces per nesting level in written JSON. */
constexpr std::size_t indent_width = 2;

/** A recursive descent JSON parser over a string view. */
class Parser final {
  public:
    /**
     * @brief Creates a parser over the source.
     * @param source Text to parse; must outlive the parser.
     */
    explicit Parser(std::string_view source) noexcept : source_{source} {}

    /**
     * @brief Parses the whole source as one value.
     * @return The root value.
     * @throws std::runtime_error On malformed input or trailing content.
     */
    [[nodiscard]] Value run() {
        skip_space();
        Value value = parse_value(0);
        skip_space();
        if (offset_ != source_.size()) {
            fail("trailing content");
        }
        return value;
    }

  private:
    /**
     * @brief Throws a parse error naming the current byte offset.
     * @param reason Description of the problem.
     * @throws std::runtime_error Always.
     */
    [[noreturn]] void fail(const std::string& reason) const {
        throw std::runtime_error{"json at byte " + std::to_string(offset_) +
                                 ": " + reason};
    }

    /** @brief Advances past JSON whitespace. */
    void skip_space() {
        while (offset_ < source_.size()) {
            const char character = source_[offset_];
            if (character == ' ' || character == '\t' || character == '\n' ||
                character == '\r') {
                ++offset_;
                continue;
            }
            break;
        }
    }

    /**
     * @brief Returns the current character without consuming it.
     * @throws std::runtime_error At the end of input.
     */
    [[nodiscard]] char peek() const {
        if (offset_ >= source_.size()) {
            fail("unexpected end of input");
        }
        return source_[offset_];
    }

    /**
     * @brief Consumes the given character.
     * @param character Required character.
     * @throws std::runtime_error If the current character differs.
     */
    void expect(char character) {
        if (peek() != character) {
            fail(std::string{"expected "} + character);
        }
        ++offset_;
    }

    /**
     * @brief Consumes a keyword when the input continues with it.
     * @param word Keyword to match.
     * @return True when it matched and was consumed.
     */
    [[nodiscard]] bool literal(std::string_view word) {
        if (source_.substr(offset_, word.size()) != word) {
            return false;
        }
        offset_ += word.size();
        return true;
    }

    /**
     * @brief Parses any value at the current position.
     * @param depth Current nesting depth.
     * @return The value.
     * @throws std::runtime_error On bad syntax or depth over 128.
     */
    [[nodiscard]] Value parse_value(std::size_t depth) {
        if (depth > 128) {
            fail("nested too deeply");
        }
        switch (peek()) {
        case '{':
            return parse_object(depth);
        case '[':
            return parse_array(depth);
        case '"':
            return Value::text(parse_string());
        case 't':
            if (literal("true")) {
                return Value::boolean(true);
            }
            fail("invalid literal");
        case 'f':
            if (literal("false")) {
                return Value::boolean(false);
            }
            fail("invalid literal");
        case 'n':
            if (literal("null")) {
                return Value{};
            }
            fail("invalid literal");
        default:
            break;
        }
        return Value::number(parse_number());
    }

    /**
     * @brief Parses an object.
     * @param depth Current nesting depth.
     * @return The object value.
     */
    [[nodiscard]] Value parse_object(std::size_t depth) {
        expect('{');
        Value result = Value::object();
        skip_space();
        if (peek() == '}') {
            ++offset_;
            return result;
        }
        while (true) {
            skip_space();
            std::string key = parse_string();
            skip_space();
            expect(':');
            skip_space();
            result.set(std::move(key), parse_value(depth + 1));
            skip_space();
            if (peek() == ',') {
                ++offset_;
                continue;
            }
            expect('}');
            return result;
        }
    }

    /**
     * @brief Parses an array.
     * @param depth Current nesting depth.
     * @return The array value.
     */
    [[nodiscard]] Value parse_array(std::size_t depth) {
        expect('[');
        Value result = Value::array();
        skip_space();
        if (peek() == ']') {
            ++offset_;
            return result;
        }
        while (true) {
            skip_space();
            result.push(parse_value(depth + 1));
            skip_space();
            if (peek() == ',') {
                ++offset_;
                continue;
            }
            expect(']');
            return result;
        }
    }

    /**
     * @brief Parses a quoted string and decodes its escapes.
     * @return The decoded string.
     */
    [[nodiscard]] std::string parse_string() {
        expect('"');
        std::string result;
        while (true) {
            if (offset_ >= source_.size()) {
                fail("unterminated string");
            }
            const char character = source_[offset_++];
            if (character == '"') {
                return result;
            }
            if (character != '\\') {
                result.push_back(character);
                continue;
            }
            if (offset_ >= source_.size()) {
                fail("unterminated escape");
            }
            const char escape = source_[offset_++];
            switch (escape) {
            case '"':
            case '\\':
            case '/':
                result.push_back(escape);
                break;
            case 'b':
                result.push_back('\b');
                break;
            case 'f':
                result.push_back('\f');
                break;
            case 'n':
                result.push_back('\n');
                break;
            case 'r':
                result.push_back('\r');
                break;
            case 't':
                result.push_back('\t');
                break;
            case 'u':
                result.append(parse_escape_unit());
                break;
            default:
                fail("unknown escape");
            }
        }
    }

    /**
     * @brief Decodes the four hex digits of a unicode escape to UTF-8.
     * @return The UTF-8 bytes; surrogate pairs are not combined.
     */
    [[nodiscard]] std::string parse_escape_unit() {
        if (offset_ + 4 > source_.size()) {
            fail("short unicode escape");
        }
        std::uint32_t code = 0;
        for (std::size_t index = 0; index < 4; ++index) {
            const char digit = source_[offset_++];
            code <<= 4U;
            if (digit >= '0' && digit <= '9') {
                code |= static_cast<std::uint32_t>(digit - '0');
            } else if (digit >= 'a' && digit <= 'f') {
                code |= static_cast<std::uint32_t>(digit - 'a') + 10U;
            } else if (digit >= 'A' && digit <= 'F') {
                code |= static_cast<std::uint32_t>(digit - 'A') + 10U;
            } else {
                fail("invalid unicode escape");
            }
        }
        std::string out;
        if (code < 0x80U) {
            out.push_back(static_cast<char>(code));
        } else if (code < 0x800U) {
            out.push_back(static_cast<char>(0xC0U | (code >> 6U)));
            out.push_back(static_cast<char>(0x80U | (code & 0x3FU)));
        } else {
            out.push_back(static_cast<char>(0xE0U | (code >> 12U)));
            out.push_back(static_cast<char>(0x80U | ((code >> 6U) & 0x3FU)));
            out.push_back(static_cast<char>(0x80U | (code & 0x3FU)));
        }
        return out;
    }

    /**
     * @brief Parses a number token.
     * @return The number.
     * @throws std::runtime_error If no valid number is present.
     */
    [[nodiscard]] double parse_number() {
        const std::size_t start = offset_;
        if (offset_ < source_.size() && source_[offset_] == '-') {
            ++offset_;
        }
        while (offset_ < source_.size()) {
            const char character = source_[offset_];
            const bool numeric = (character >= '0' && character <= '9') ||
                                 character == '.' || character == 'e' ||
                                 character == 'E' || character == '+' ||
                                 character == '-';
            if (!numeric) {
                break;
            }
            ++offset_;
        }
        if (offset_ == start) {
            fail("expected a value");
        }
        const std::string text{source_.substr(start, offset_ - start)};
        try {
            return std::stod(text);
        } catch (const std::exception&) {
            fail("invalid number " + text);
        }
    }

    std::string_view source_;
    std::size_t offset_{};
};

/**
 * @brief Appends a quoted, escaped string.
 * @param out Output text.
 * @param text String to write.
 */
void write_string(std::string& out, const std::string& text) {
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
            if (static_cast<unsigned char>(character) < 0x20U) {
                std::array<char, 8> buffer{};
                std::snprintf(buffer.data(), buffer.size(), "\\u%04x",
                              static_cast<unsigned>(
                                  static_cast<unsigned char>(character)));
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
 * @brief Appends a number, as an integer when it is whole and below 1e15,
 * otherwise with nine significant digits.
 * @param out Output text.
 * @param value Number to write.
 */
void write_number(std::string& out, double value) {
    if (value == std::floor(value) && std::fabs(value) < 1e15) {
        out += std::to_string(static_cast<long long>(value));
        return;
    }
    std::array<char, 40> buffer{};
    std::snprintf(buffer.data(), buffer.size(), "%.9g", value);
    out += buffer.data();
}

void write_value(std::string& out, const Value& value, std::size_t depth);

/**
 * @brief Appends indentation for a nesting level.
 * @param out Output text.
 * @param depth Nesting level.
 */
void write_indent(std::string& out, std::size_t depth) {
    out.append(depth * indent_width, ' ');
}

/**
 * @brief Appends a value as indented JSON.
 * @param out Output text.
 * @param value Value to write.
 * @param depth Current nesting level.
 */
void write_value(std::string& out, const Value& value, std::size_t depth) {
    switch (value.kind()) {
    case Kind::Null:
        out += "null";
        return;
    case Kind::Bool:
        out += value.as_bool() ? "true" : "false";
        return;
    case Kind::Number:
        write_number(out, value.as_number());
        return;
    case Kind::String:
        write_string(out, value.as_string());
        return;
    case Kind::Array: {
        if (value.items().empty()) {
            out += "[]";
            return;
        }
        out += "[\n";
        for (std::size_t index = 0; index < value.items().size(); ++index) {
            write_indent(out, depth + 1);
            write_value(out, value.items()[index], depth + 1);
            out += index + 1 < value.items().size() ? ",\n" : "\n";
        }
        write_indent(out, depth);
        out += "]";
        return;
    }
    case Kind::Object:
        break;
    }
    if (value.members().empty()) {
        out += "{}";
        return;
    }
    out += "{\n";
    for (std::size_t index = 0; index < value.members().size(); ++index) {
        write_indent(out, depth + 1);
        write_string(out, value.members()[index].first);
        out += ": ";
        write_value(out, value.members()[index].second, depth + 1);
        out += index + 1 < value.members().size() ? ",\n" : "\n";
    }
    write_indent(out, depth);
    out += "}";
}

} // namespace

Value Value::boolean(bool value) {
    Value result{Kind::Bool};
    result.boolean_ = value;
    return result;
}

Value Value::number(double value) {
    Value result{Kind::Number};
    result.number_ = value;
    return result;
}

Value Value::text(std::string value) {
    Value result{Kind::String};
    result.text_ = std::move(value);
    return result;
}

Value Value::array() {
    return Value{Kind::Array};
}

Value Value::object() {
    return Value{Kind::Object};
}

bool Value::as_bool() const {
    if (kind_ != Kind::Bool) {
        throw std::runtime_error{"json value is not a boolean"};
    }
    return boolean_;
}

double Value::as_number() const {
    if (kind_ != Kind::Number) {
        throw std::runtime_error{"json value is not a number"};
    }
    return number_;
}

const std::string& Value::as_string() const {
    if (kind_ != Kind::String) {
        throw std::runtime_error{"json value is not a string"};
    }
    return text_;
}

const std::vector<Value>& Value::items() const {
    return items_;
}

const std::vector<std::pair<std::string, Value>>& Value::members() const {
    return members_;
}

void Value::push(Value value) {
    kind_ = Kind::Array;
    items_.push_back(std::move(value));
}

void Value::set(std::string key, Value value) {
    kind_ = Kind::Object;
    for (std::pair<std::string, Value>& member : members_) {
        if (member.first == key) {
            member.second = std::move(value);
            return;
        }
    }
    members_.emplace_back(std::move(key), std::move(value));
}

const Value* Value::find(std::string_view key) const noexcept {
    for (const std::pair<std::string, Value>& member : members_) {
        if (member.first == key) {
            return &member.second;
        }
    }
    return nullptr;
}

bool Value::bool_or(std::string_view key, bool fallback) const {
    const Value* value = find(key);
    return value != nullptr && value->is(Kind::Bool) ? value->as_bool()
                                                     : fallback;
}

double Value::number_or(std::string_view key, double fallback) const {
    const Value* value = find(key);
    return value != nullptr && value->is(Kind::Number) ? value->as_number()
                                                       : fallback;
}

std::string Value::string_or(std::string_view key, std::string fallback) const {
    const Value* value = find(key);
    if (value != nullptr && value->is(Kind::String)) {
        return value->as_string();
    }
    return fallback;
}

Value parse(std::string_view source) {
    return Parser{source}.run();
}

std::string write(const Value& value) {
    std::string out;
    write_value(out, value, 0);
    out.push_back('\n');
    return out;
}

} // namespace voxel::json
