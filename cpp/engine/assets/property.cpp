#include <array>
#include <stdexcept>
#include <string>
#include <utility>
#include <voxel/property.hpp>

namespace voxel {
namespace {

/** Pairs a property type with its serialised key. */
struct TypeName {
    PropertyType type{};
    std::string_view key;
};

/** Every property type with its key; the table drives both key lookups. */
constexpr std::array<TypeName, 13> type_names{
    TypeName{PropertyType::Bool, "bool"},
    TypeName{PropertyType::Int, "int"},
    TypeName{PropertyType::Float, "float"},
    TypeName{PropertyType::String, "string"},
    TypeName{PropertyType::Enum, "enum"},
    TypeName{PropertyType::Vec3, "vec3"},
    TypeName{PropertyType::Color, "color"},
    TypeName{PropertyType::Rotation, "rotation"},
    TypeName{PropertyType::Transform, "transform"},
    TypeName{PropertyType::AssetRef, "asset"},
    TypeName{PropertyType::EntityRef, "entity"},
    TypeName{PropertyType::ComponentRef, "component"},
    TypeName{PropertyType::Array, "array"}};

} // namespace

std::string_view property_type_key(PropertyType type) noexcept {
    for (const TypeName& entry : type_names) {
        if (entry.type == type) {
            return entry.key;
        }
    }
    return "bool";
}

PropertyType property_type_from_key(std::string_view key) {
    for (const TypeName& entry : type_names) {
        if (entry.key == key) {
            return entry.type;
        }
    }
    throw std::runtime_error{"unknown property type " + std::string{key}};
}

PropertyValue make_bool(bool value) {
    PropertyValue result{};
    result.type = PropertyType::Bool;
    result.boolean = value;
    return result;
}

PropertyValue make_int(std::int64_t value) {
    PropertyValue result{};
    result.type = PropertyType::Int;
    result.integer = value;
    return result;
}

PropertyValue make_float(float value) {
    PropertyValue result{};
    result.type = PropertyType::Float;
    result.number = value;
    return result;
}

PropertyValue make_string(std::string value) {
    PropertyValue result{};
    result.type = PropertyType::String;
    result.text = std::move(value);
    return result;
}

PropertyValue make_enum(std::string option_key) {
    PropertyValue result{};
    result.type = PropertyType::Enum;
    result.text = std::move(option_key);
    return result;
}

PropertyValue make_vec3(Vec3 value) {
    PropertyValue result{};
    result.type = PropertyType::Vec3;
    result.vector = value;
    return result;
}

PropertyValue make_color(Color value) {
    PropertyValue result{};
    result.type = PropertyType::Color;
    result.color = value;
    return result;
}

PropertyValue make_rotation(Quat value) {
    PropertyValue result{};
    result.type = PropertyType::Rotation;
    result.rotation = value;
    return result;
}

PropertyValue make_transform(const Transform& value) {
    PropertyValue result{};
    result.type = PropertyType::Transform;
    result.transform = value;
    return result;
}

PropertyValue make_asset_ref(AssetReference value) {
    PropertyValue result{};
    result.type = PropertyType::AssetRef;
    result.asset = std::move(value);
    return result;
}

PropertyValue make_entity_ref(EntityReference value) {
    PropertyValue result{};
    result.type = PropertyType::EntityRef;
    result.entity = std::move(value);
    return result;
}

PropertyValue make_component_ref(EntityReference owner, Guid component) {
    PropertyValue result{};
    result.type = PropertyType::ComponentRef;
    result.entity = std::move(owner);
    result.component = component;
    return result;
}

PropertyValue make_array(std::vector<PropertyValue> items) {
    PropertyValue result{};
    result.type = PropertyType::Array;
    result.items = std::move(items);
    return result;
}

PropertyValue default_value_of(PropertyType type) {
    PropertyValue result{};
    result.type = type;
    return result;
}

} // namespace voxel
