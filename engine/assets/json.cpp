#include "assets/json.hpp"

#include "assets/document_bridge.hpp"

#include <stdexcept>
#include <utility>

namespace voxel::json {
namespace {

/** Wire tag of each JSON kind; mirrors `document_layout.rs`. */
constexpr std::uint8_t tag_null = 0;
constexpr std::uint8_t tag_bool = 1;
constexpr std::uint8_t tag_number = 2;
constexpr std::uint8_t tag_string = 3;
constexpr std::uint8_t tag_array = 4;
constexpr std::uint8_t tag_object = 5;

/**
 * @brief Appends a value in the wire layout of the Rust JSON writer.
 * @param out Request being built.
 * @param value Value to append.
 */
void put_value(ByteWriter& out, const Value& value) {
    switch (value.kind()) {
    case Kind::Null:
        out.u8(tag_null);
        return;
    case Kind::Bool:
        out.u8(tag_bool);
        out.boolean(value.as_bool());
        return;
    case Kind::Number:
        out.u8(tag_number);
        out.f64(value.as_number());
        return;
    case Kind::String:
        out.u8(tag_string);
        out.string(value.as_string());
        return;
    case Kind::Array:
        out.u8(tag_array);
        out.count(value.items().size());
        for (const Value& item : value.items()) {
            put_value(out, item);
        }
        return;
    case Kind::Object:
        break;
    }
    out.u8(tag_object);
    out.count(value.members().size());
    for (const std::pair<std::string, Value>& member : value.members()) {
        out.string(member.first);
        put_value(out, member.second);
    }
}

/**
 * @brief Reads a value in the wire layout of the Rust JSON parser.
 * @param in Answer being read.
 * @return The value.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] Value get_value(ByteReader& in) {
    switch (in.u8()) {
    case tag_null:
        return Value{};
    case tag_bool:
        return Value::boolean(in.boolean());
    case tag_number:
        return Value::number(in.f64());
    case tag_string:
        return Value::text(in.string());
    case tag_array: {
        Value result = Value::array();
        const std::size_t count = in.count();
        for (std::size_t index = 0; index < count; ++index) {
            result.push(get_value(in));
        }
        return result;
    }
    case tag_object: {
        Value result = Value::object();
        const std::size_t count = in.count();
        for (std::size_t index = 0; index < count; ++index) {
            std::string key = in.string();
            result.set(std::move(key), get_value(in));
        }
        return result;
    }
    default:
        break;
    }
    throw std::runtime_error{"json answer has an unknown tag"};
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
    ByteWriter request;
    request.string(source);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::JsonParse, request);
    ByteReader reader{answer};
    return get_value(reader);
}

std::string write(const Value& value) {
    ByteWriter request;
    put_value(request, value);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::JsonWrite, request);
    return std::string{reinterpret_cast<const char*>(answer.data()),
                       answer.size()};
}

} // namespace voxel::json
