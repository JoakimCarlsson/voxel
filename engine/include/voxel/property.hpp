#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

namespace voxel {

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

[[nodiscard]] std::string_view property_type_key(PropertyType type) noexcept;
[[nodiscard]] PropertyType property_type_from_key(std::string_view key);

struct AssetReference {
    Guid asset{};
    std::string last_known_path;

    [[nodiscard]] bool
    operator==(const AssetReference&) const noexcept = default;
};

struct EntityReference {
    std::vector<Guid> instances;
    Guid entity{};

    [[nodiscard]] bool valid() const noexcept {
        return entity.valid();
    }
    [[nodiscard]] bool
    operator==(const EntityReference&) const noexcept = default;
};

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

[[nodiscard]] PropertyValue make_bool(bool value);
[[nodiscard]] PropertyValue make_int(std::int64_t value);
[[nodiscard]] PropertyValue make_float(float value);
[[nodiscard]] PropertyValue make_string(std::string value);
[[nodiscard]] PropertyValue make_enum(std::string option_key);
[[nodiscard]] PropertyValue make_vec3(Vec3 value);
[[nodiscard]] PropertyValue make_color(Color value);
[[nodiscard]] PropertyValue make_rotation(Quat value);
[[nodiscard]] PropertyValue make_transform(const Transform& value);
[[nodiscard]] PropertyValue make_asset_ref(AssetReference value);
[[nodiscard]] PropertyValue make_entity_ref(EntityReference value);
[[nodiscard]] PropertyValue make_component_ref(EntityReference owner,
                                               Guid component);
[[nodiscard]] PropertyValue make_array(std::vector<PropertyValue> items);

[[nodiscard]] PropertyValue default_value_of(PropertyType type);

struct PropertyEntry {
    std::string key;
    PropertyValue value{};

    [[nodiscard]] bool
    operator==(const PropertyEntry&) const noexcept = default;
};

} // namespace voxel
