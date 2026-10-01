#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "assets/property_json.hpp"

#include <array>
#include <stdexcept>
#include <system_error>
#include <utility>
#include <voxel/game_schema.hpp>

namespace voxel {
namespace {

/**
 * Value of the `format` member that identifies a game schema document.
 */
constexpr const char* schema_format = "voxel.game_schema";

[[nodiscard]] json::
    Value
    /**
     * @brief Encodes a property descriptor as a JSON object.
     * @param property Descriptor to encode.
     * @return The object value.
     */
    write_property_descriptor(const PropertyDescriptor& property) {
    json::Value options = json::Value::array();
    for (const PropertyEnumOption& option : property.options) {
        json::Value entry = json::Value::object();
        entry.set("key", json::Value::text(option.key));
        entry.set("label", json::Value::text(option.label));
        options.push(std::move(entry));
    }
    json::Value result = json::Value::object();
    result.set("key", json::Value::text(property.key));
    result.set("label", json::Value::text(property.label));
    result.set("type", json::Value::text(
                           std::string{property_type_key(property.type)}));
    result.set("default", write_property_value(property.default_value));
    result.set("options", std::move(options));
    result.set("element_type", json::Value::text(std::string{
                                   property_type_key(property.element_type)}));
    result.set("max_items", json::Value::number(property.max_items));
    result.set("minimum", json::Value::number(property.minimum));
    result.set("maximum", json::Value::number(property.maximum));
    result.set("step", json::Value::number(property.step));
    return result;
}

[[nodiscard]] PropertyDescriptor
/**
 * @brief Decodes a property descriptor, defaulting absent members.
 * @param source Object value.
 * @return The descriptor.
 * @throws std::runtime_error On an unknown property type key.
 */
read_property_descriptor(const json::Value& source) {
    PropertyDescriptor property;
    property.key = source.string_or("key", {});
    property.label = source.string_or("label", {});
    property.type = property_type_from_key(source.string_or("type", "float"));
    if (const json::Value* value = source.find("default")) {
        property.default_value = read_property_value(*value);
    }
    if (const json::Value* options = source.find("options");
        options != nullptr && options->is(json::Kind::Array)) {
        for (const json::Value& option : options->items()) {
            property.options.push_back(PropertyEnumOption{
                option.string_or("key", {}), option.string_or("label", {})});
        }
    }
    property.element_type =
        property_type_from_key(source.string_or("element_type", "float"));
    property.max_items =
        static_cast<std::uint32_t>(source.number_or("max_items", 0));
    property.minimum = static_cast<float>(source.number_or("minimum", 0.0));
    property.maximum = static_cast<float>(source.number_or("maximum", 0.0));
    property.step = static_cast<float>(source.number_or("step", 0.01));
    return property;
}

/**
 * @brief Encodes strings as a JSON array.
 * @param values Strings to encode.
 * @return The array value.
 */
[[nodiscard]] json::Value strings(const std::vector<std::string>& values) {
    json::Value result = json::Value::array();
    for (const std::string& value : values) {
        result.push(json::Value::text(value));
    }
    return result;
}

/**
 * @brief Decodes a JSON array of strings.
 * @param value Array value, may be null.
 * @return The strings; empty when absent or not an array.
 */
[[nodiscard]] std::vector<std::string> read_strings(const json::Value* value) {
    std::vector<std::string> result;
    if (value == nullptr || !value->is(json::Kind::Array)) {
        return result;
    }
    for (const json::Value& item : value->items()) {
        result.push_back(item.as_string());
    }
    return result;
}

/**
 * @brief Encodes a component type descriptor as a JSON object.
 * @param type Descriptor to encode.
 * @return The object value.
 */
[[nodiscard]] json::Value write_type(const ComponentTypeDescriptor& type) {
    json::Value properties = json::Value::array();
    for (const PropertyDescriptor& property : type.properties) {
        properties.push(write_property_descriptor(property));
    }
    json::Value result = json::Value::object();
    result.set("key", json::Value::text(type.key));
    result.set("label", json::Value::text(type.label));
    result.set("category", json::Value::text(type.category));
    result.set("schema_version", json::Value::number(type.schema_version));
    result.set("allow_multiple", json::Value::boolean(type.allow_multiple));
    result.set("removable", json::Value::boolean(type.removable));
    result.set("requires", strings(type.required_types));
    result.set("conflicts", strings(type.conflicting_types));
    result.set("properties", std::move(properties));
    return result;
}

/**
 * @brief Decodes a component type descriptor, marking it as game sourced.
 * @param source Object value.
 * @return The descriptor.
 */
[[nodiscard]] ComponentTypeDescriptor read_type(const json::Value& source) {
    ComponentTypeDescriptor type;
    type.key = source.string_or("key", {});
    type.label = source.string_or("label", {});
    type.category = source.string_or("category", "Behaviour");
    type.schema_version =
        static_cast<std::uint32_t>(source.number_or("schema_version", 1));
    type.source = ComponentSource::Game;
    type.allow_multiple = source.bool_or("allow_multiple", false);
    type.removable = source.bool_or("removable", true);
    type.required_types = read_strings(source.find("requires"));
    type.conflicting_types = read_strings(source.find("conflicts"));
    if (const json::Value* properties = source.find("properties");
        properties != nullptr && properties->is(json::Kind::Array)) {
        for (const json::Value& property : properties->items()) {
            type.properties.push_back(read_property_descriptor(property));
        }
    }
    return type;
}

} // namespace

std::string write_game_schema(const GameSchema& schema) {
    json::Value types = json::Value::array();
    for (const ComponentTypeDescriptor& type : schema.types) {
        types.push(write_type(type));
    }
    json::Value document = json::Value::object();
    document.set("format", json::Value::text(schema_format));
    document.set("protocol_version",
                 json::Value::number(schema.protocol_version));
    document.set("build_id", json::Value::text(schema.build_id));
    document.set("fingerprint", json::Value::text(schema.fingerprint));
    document.set("types", std::move(types));
    return json::write(document);
}

GameSchema read_game_schema(std::string_view source) {
    const json::Value document = json::parse(source);
    if (document.string_or("format", {}) != schema_format) {
        throw std::runtime_error{"not a game schema document"};
    }
    GameSchema schema;
    schema.protocol_version =
        static_cast<std::uint32_t>(document.number_or("protocol_version", 0));
    if (schema.protocol_version != schema_protocol_version) {
        throw std::runtime_error{"game schema protocol version " +
                                 std::to_string(schema.protocol_version) +
                                 " is not supported; version " +
                                 std::to_string(schema_protocol_version) +
                                 " is required"};
    }
    schema.build_id = document.string_or("build_id", {});
    schema.fingerprint = document.string_or("fingerprint", {});
    if (const json::Value* types = document.find("types");
        types != nullptr && types->is(json::Kind::Array)) {
        for (const json::Value& type : types->items()) {
            schema.types.push_back(read_type(type));
        }
    }
    return schema;
}

GameSchema export_game_schema(const ComponentRegistry& registry,
                              std::string build_id) {
    GameSchema schema;
    schema.build_id = std::move(build_id);
    schema.fingerprint = registry.fingerprint();
    for (const ComponentTypeDescriptor& type : registry.types()) {
        if (type.source == ComponentSource::Game) {
            schema.types.push_back(type);
        }
    }
    return schema;
}

void save_game_schema(const GameSchema& schema,
                      const std::filesystem::path& path) {
    replace_text_file(path, write_game_schema(schema), {});
}

GameSchema load_game_schema(const std::filesystem::path& path) {
    return read_game_schema(read_text_file(path));
}

void apply_game_schema(const GameSchema& schema, ComponentRegistry& registry) {
    registry.remove_source(ComponentSource::Game);
    for (const ComponentTypeDescriptor& type : schema.types) {
        registry.add(type);
    }
}

std::string executable_identity(const std::filesystem::path& executable) {
    std::error_code failed;
    const auto size = std::filesystem::file_size(executable, failed);
    const auto written = std::filesystem::last_write_time(executable, failed)
                             .time_since_epoch()
                             .count();
    if (failed) {
        return {};
    }
    std::uint64_t hash = 1469598103934665603ULL;
    const auto mix = [&hash](std::uint64_t value) {
        for (int shift = 0; shift < 64; shift += 8) {
            hash ^= (value >> shift) & 0xFFULL;
            hash *= 1099511628211ULL;
        }
    };
    mix(static_cast<std::uint64_t>(size));
    mix(static_cast<std::uint64_t>(written));
    std::string text;
    for (int shift = 60; shift >= 0; shift -= 4) {
        text.push_back("0123456789abcdef"[(hash >> shift) & 0xFULL]);
    }
    return text;
}

} // namespace voxel
