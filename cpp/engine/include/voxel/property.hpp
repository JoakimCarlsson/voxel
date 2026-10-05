#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief The type of an authored property value. */
enum class PropertyType : std::uint8_t {
    Bool,
    Int,
    Float,
    String,
    Enum,
    Vec3,
    Color,
    Rotation,
    Transform,
    AssetRef,
    EntityRef,
    ComponentRef,
    Array,
};

/** @return The serialised key of the type. */
[[nodiscard]] std::string_view property_type_key(PropertyType type) noexcept;
/**
 * @brief Looks up a type by its serialised key.
 * @throws std::runtime_error When the key names no type.
 */
[[nodiscard]] PropertyType property_type_from_key(std::string_view key);

/** @brief A reference to an asset by Guid with its last known path. */
struct AssetReference {
    Guid asset{};
    std::string last_known_path;

    [[nodiscard]] bool
    operator==(const AssetReference&) const noexcept = default;
};

/** @brief A reference to an entity by Guid, through a chain of prefab
 * instances. */
struct EntityReference {
    std::vector<Guid> instances;
    Guid entity{};

    /** @return True when the entity Guid is set. */
    [[nodiscard]] bool valid() const noexcept {
        return entity.valid();
    }
    [[nodiscard]] bool
    operator==(const EntityReference&) const noexcept = default;
};

/** @brief A tagged property value; only the fields matching its type are
 * meaningful. */
struct PropertyValue {
    PropertyType type{PropertyType::Bool};
    bool boolean{};
    std::int64_t integer{};
    float number{};
    std::string text;
    Vec3 vector{};
    Color color{};
    Quat rotation{};
    Transform transform{};
    AssetReference asset{};
    EntityReference entity{};
    Guid component{};
    std::vector<PropertyValue> items;

    [[nodiscard]] bool
    operator==(const PropertyValue&) const noexcept = default;
};

/** @brief Makes a Bool value. */
[[nodiscard]] PropertyValue make_bool(bool value);
/** @brief Makes an Int value. */
[[nodiscard]] PropertyValue make_int(std::int64_t value);
/** @brief Makes a Float value. */
[[nodiscard]] PropertyValue make_float(float value);
/** @brief Makes a String value. */
[[nodiscard]] PropertyValue make_string(std::string value);
/** @brief Makes an Enum value holding the chosen option key. */
[[nodiscard]] PropertyValue make_enum(std::string option_key);
/** @brief Makes a Vec3 value. */
[[nodiscard]] PropertyValue make_vec3(Vec3 value);
/** @brief Makes a Color value. */
[[nodiscard]] PropertyValue make_color(Color value);
/** @brief Makes a Rotation value. */
[[nodiscard]] PropertyValue make_rotation(Quat value);
/** @brief Makes a Transform value. */
[[nodiscard]] PropertyValue make_transform(const Transform& value);
/** @brief Makes an AssetRef value. */
[[nodiscard]] PropertyValue make_asset_ref(AssetReference value);
/** @brief Makes an EntityRef value. */
[[nodiscard]] PropertyValue make_entity_ref(EntityReference value);
/**
 * @brief Makes a ComponentRef value.
 * @param owner The entity that owns the component.
 * @param component Guid of the referenced component.
 */
[[nodiscard]] PropertyValue make_component_ref(EntityReference owner,
                                               Guid component);
/** @brief Makes an Array value of the given items. */
[[nodiscard]] PropertyValue make_array(std::vector<PropertyValue> items);

/** @return A zero-initialised value tagged with the type. */
[[nodiscard]] PropertyValue default_value_of(PropertyType type);

/** @brief A property value stored under its key. */
struct PropertyEntry {
    std::string key;
    PropertyValue value{};

    [[nodiscard]] bool
    operator==(const PropertyEntry&) const noexcept = default;
};

} // namespace voxel
