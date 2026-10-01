#include "json_reader.hpp"

#include <cctype>
#include <cstdlib>
#include <fstream>
#include <sstream>

namespace voxel::bench {

namespace {

/** A recursive descent parser over a text view. */
class Parser {
  public:
    /** Creates a parser over the text. */
    explicit Parser(std::string_view text) : text_{text} {}

    /** Parses one value that must span the whole text. */
    std::optional<JsonValue> parse() {
        std::optional<JsonValue> value = value_at();
        skip();
        return position_ == text_.size() ? value : std::nullopt;
    }

  private:
    /** Advances past whitespace. */
    void skip() {
        while (position_ < text_.size() &&
               std::isspace(static_cast<unsigned char>(text_[position_])) !=
                   0) {
            ++position_;
        }
    }

    /**
     * Skips whitespace and advances past the expected character when it is
     * next.
     */
    bool consume(char expected) {
        skip();
        if (position_ < text_.size() && text_[position_] == expected) {
            ++position_;
            return true;
        }
        return false;
    }

    /** Advances past a keyword when the text continues with it. */
    bool literal(std::string_view word) {
        if (text_.substr(position_, word.size()) == word) {
            position_ += word.size();
            return true;
        }
        return false;
    }

    /**
     * Parses a quoted string, keeping the character after each backslash as is.
     */
    std::optional<std::string> string_at() {
        if (!consume('"')) {
            return std::nullopt;
        }
        std::string result;
        while (position_ < text_.size() && text_[position_] != '"') {
            char c = text_[position_++];
            if (c == '\\' && position_ < text_.size()) {
                c = text_[position_++];
            }
            result += c;
        }
        return consume('"') ? std::optional<std::string>{result} : std::nullopt;
    }

    /** Parses the value at the current position. */
    std::optional<JsonValue> value_at() {
        skip();
        if (position_ >= text_.size()) {
            return std::nullopt;
        }
        JsonValue value;
        const char c = text_[position_];
        if (c == '{') {
            return object_at();
        }
        if (c == '[') {
            return array_at();
        }
        if (c == '"') {
            value.kind = JsonValue::Kind::String;
            const auto text = string_at();
            if (!text) {
                return std::nullopt;
            }
            value.string = *text;
            return value;
        }
        const bool is_true = literal("true");
        if (is_true || literal("false")) {
            value.kind = JsonValue::Kind::Bool;
            value.boolean = is_true;
            return value;
        }
        if (literal("null")) {
            return value;
        }
        const std::string rest{text_.substr(position_, 40)};
        char* end = nullptr;
        value.number = std::strtod(rest.c_str(), &end);
        if (end == rest.c_str()) {
            return std::nullopt;
        }
        position_ += static_cast<std::size_t>(end - rest.c_str());
        value.kind = JsonValue::Kind::Number;
        return value;
    }

    /** Parses an object. */
    std::optional<JsonValue> object_at() {
        JsonValue value;
        value.kind = JsonValue::Kind::Object;
        consume('{');
        if (consume('}')) {
            return value;
        }
        do {
            skip();
            auto key = string_at();
            if (!key || !consume(':')) {
                return std::nullopt;
            }
            auto member = value_at();
            if (!member) {
                return std::nullopt;
            }
            value.keys.push_back(std::move(*key));
            value.members.push_back(std::move(*member));
        } while (consume(','));
        return consume('}') ? std::optional<JsonValue>{std::move(value)}
                            : std::nullopt;
    }

    /** Parses an array. */
    std::optional<JsonValue> array_at() {
        JsonValue value;
        value.kind = JsonValue::Kind::Array;
        consume('[');
        if (consume(']')) {
            return value;
        }
        do {
            auto element = value_at();
            if (!element) {
                return std::nullopt;
            }
            value.array.push_back(std::move(*element));
        } while (consume(','));
        return consume(']') ? std::optional<JsonValue>{std::move(value)}
                            : std::nullopt;
    }

    std::string_view text_;
    std::size_t position_{};
};

} // namespace

const JsonValue* JsonValue::find(std::string_view key) const {
    for (std::size_t i = 0; i < keys.size(); ++i) {
        if (keys[i] == key) {
            return &members[i];
        }
    }
    return nullptr;
}

double JsonValue::number_or(std::string_view key, double fallback) const {
    const JsonValue* value = find(key);
    return value != nullptr && value->kind == Kind::Number ? value->number
                                                           : fallback;
}

std::string JsonValue::string_or(std::string_view key,
                                 const std::string& fallback) const {
    const JsonValue* value = find(key);
    return value != nullptr && value->kind == Kind::String ? value->string
                                                           : fallback;
}

std::optional<JsonValue> parse_json(std::string_view text) {
    return Parser{text}.parse();
}

std::optional<JsonValue> read_json_file(const std::string& path) {
    std::ifstream file{path};
    if (!file) {
        return std::nullopt;
    }
    std::ostringstream text;
    text << file.rdbuf();
    return parse_json(text.str());
}

} // namespace voxel::bench
