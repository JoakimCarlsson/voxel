#include "assets/property_json.hpp"

#include <array>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

namespace voxel {

[[nodiscard]] json::Value guid_text(Guid value) {
    return json::Value::text(value.valid() ? to_string(value) : std::string{});
}

[[nodiscard]] Guid read_guid(const json::Value& parent, std::string_view key) {
    const std::string text = parent.string_or(key, {});
    if (text.empty()) {
        return Guid{};
    }
    const std::optional<Guid> value = guid_from_string(text);
    if (!value.has_value()) {
        throw std::runtime_error{"malformed identifier " + text};
    }
    return *value;
}

[[nodiscard]] json::Value numbers(std::span<const float> values) {
    json::Value array = json::Value::array();
    for (const float value : values) {
        array.push(json::Value::number(value));
    }
    return array;
}

[[nodiscard]] std::vector<float> read_numbers(const json::Value* value,
                                              std::size_t count) {
    std::vector<float> result(count, 0.0F);
    if (value == nullptr || !value->is(json::Kind::Array)) {
        return result;
    }
    for (std::size_t index = 0; index < count && index < value->items().size();
         ++index) {
        result[index] = static_cast<float>(value->items()[index].as_number());
    }
    return result;
}

[[nodiscard]] json::Value write_vec3(Vec3 value) {
    const std::array<float, 3> parts{value.x, value.y, value.z};
    return numbers(parts);
}

[[nodiscard]] Vec3 read_vec3(const json::Value* value) {
    const std::vector<float> parts = read_numbers(value, 3);
    return Vec3{parts[0], parts[1], parts[2]};
}

[[nodiscard]] json::Value write_color(Color value) {
    const std::array<float, 3> parts{value.r, value.g, value.b};
    return numbers(parts);
}

[[nodiscard]] Color read_color(const json::Value* value) {
    const std::vector<float> parts = read_numbers(value, 3);
    return Color{parts[0], parts[1], parts[2]};
}

[[nodiscard]] json::Value write_quat(Quat value) {
    const std::array<float, 4> parts{value.x, value.y, value.z, value.w};
    return numbers(parts);
}

[[nodiscard]] Quat read_quat(const json::Value* value) {
    const std::vector<float> parts = read_numbers(value, 4);
    return Quat{parts[0], parts[1], parts[2], parts[3]};
}

[[nodiscard]] json::Value write_transform(const Transform& value) {
    const std::array<float, 9> basis{
        value.basis.x.x, value.basis.x.y, value.basis.x.z,
        value.basis.y.x, value.basis.y.y, value.basis.y.z,
        value.basis.z.x, value.basis.z.y, value.basis.z.z};
    json::Value result = json::Value::object();
    result.set("basis", numbers(basis));
    result.set("origin", write_vec3(value.origin));
    return result;
}

[[nodiscard]] Transform read_transform(const json::Value* value) {
    Transform result{};
    if (value == nullptr) {
        return result;
    }
    const std::vector<float> basis = read_numbers(value->find("basis"), 9);
    result.basis.x = Vec3{basis[0], basis[1], basis[2]};
    result.basis.y = Vec3{basis[3], basis[4], basis[5]};
    result.basis.z = Vec3{basis[6], basis[7], basis[8]};
    result.origin = read_vec3(value->find("origin"));
    return result;
}

[[nodiscard]] json::Value write_asset_reference(const AssetReference& value) {
    json::Value result = json::Value::object();
    result.set("asset", guid_text(value.asset));
    result.set("path", json::Value::text(value.last_known_path));
    return result;
}

[[nodiscard]] AssetReference read_asset_reference(const json::Value* value) {
    AssetReference result{};
    if (value == nullptr) {
        return result;
    }
    result.asset = read_guid(*value, "asset");
    result.last_known_path = value->string_or("path", {});
    return result;
}

[[nodiscard]] json::Value write_entity_reference(const EntityReference& value) {
    json::Value instances = json::Value::array();
    for (const Guid instance : value.instances) {
        instances.push(guid_text(instance));
    }
    json::Value result = json::Value::object();
    result.set("instances", std::move(instances));
    result.set("entity", guid_text(value.entity));
    return result;
}

[[nodiscard]] EntityReference read_entity_reference(const json::Value* value) {
    EntityReference result{};
    if (value == nullptr) {
        return result;
    }
    if (const json::Value* instances = value->find("instances");
        instances != nullptr && instances->is(json::Kind::Array)) {
        for (const json::Value& item : instances->items()) {
            const std::optional<Guid> id = guid_from_string(item.as_string());
            if (id.has_value()) {
                result.instances.push_back(*id);
            }
        }
    }
    result.entity = read_guid(*value, "entity");
    return result;
}

/**
 * @brief Encodes only the value part of a PropertyValue according to its type;
 * arrays recurse.
 * @param value The value to encode.
 * @return The encoded body.
 */
[[nodiscard]] json::Value write_property_body(const PropertyValue& value) {
    switch (value.type) {
    case PropertyType::Bool:
        return json::Value::boolean(value.boolean);
    case PropertyType::Int:
        return json::Value::number(static_cast<double>(value.integer));
    case PropertyType::Float:
        return json::Value::number(value.number);
    case PropertyType::String:
    case PropertyType::Enum:
        return json::Value::text(value.text);
    case PropertyType::Vec3:
        return write_vec3(value.vector);
    case PropertyType::Color:
        return write_color(value.color);
    case PropertyType::Rotation:
        return write_quat(value.rotation);
    case PropertyType::Transform:
        return write_transform(value.transform);
    case PropertyType::AssetRef:
        return write_asset_reference(value.asset);
    case PropertyType::EntityRef:
        return write_entity_reference(value.entity);
    case PropertyType::ComponentRef: {
        json::Value result = write_entity_reference(value.entity);
        result.set("component", guid_text(value.component));
        return result;
    }
    case PropertyType::Array:
        break;
    }
    json::Value items = json::Value::array();
    for (const PropertyValue& item : value.items) {
        items.push(write_property_value(item));
    }
    return items;
}

json::Value write_property_value(const PropertyValue& value) {
    json::Value result = json::Value::object();
    result.set("type",
               json::Value::text(std::string{property_type_key(value.type)}));
    result.set("value", write_property_body(value));
    return result;
}

[[nodiscard]] PropertyValue read_property_value(const json::Value& source) {
    PropertyValue result{};
    result.type = property_type_from_key(source.string_or("type", "bool"));
    const json::Value* body = source.find("value");
    if (body == nullptr) {
        return result;
    }
    switch (result.type) {
    case PropertyType::Bool:
        result.boolean = body->is(json::Kind::Bool) && body->as_bool();
        return result;
    case PropertyType::Int:
        result.integer = static_cast<std::int64_t>(body->as_number());
        return result;
    case PropertyType::Float:
        result.number = static_cast<float>(body->as_number());
        return result;
    case PropertyType::String:
    case PropertyType::Enum:
        result.text = body->as_string();
        return result;
    case PropertyType::Vec3:
        result.vector = read_vec3(body);
        return result;
    case PropertyType::Color:
        result.color = read_color(body);
        return result;
    case PropertyType::Rotation:
        result.rotation = read_quat(body);
        return result;
    case PropertyType::Transform:
        result.transform = read_transform(body);
        return result;
    case PropertyType::AssetRef:
        result.asset = read_asset_reference(body);
        return result;
    case PropertyType::EntityRef:
        result.entity = read_entity_reference(body);
        return result;
    case PropertyType::ComponentRef:
        result.entity = read_entity_reference(body);
        result.component = read_guid(*body, "component");
        return result;
    case PropertyType::Array:
        break;
    }
    if (body->is(json::Kind::Array)) {
        for (const json::Value& item : body->items()) {
            result.items.push_back(read_property_value(item));
        }
    }
    return result;
}

} // namespace voxel
