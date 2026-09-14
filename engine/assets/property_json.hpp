#pragma once

#include "assets/json.hpp"

#include <span>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/property.hpp>

namespace voxel {

[[nodiscard]] json::Value guid_text(Guid value);
[[nodiscard]] Guid read_guid(const json::Value& parent, std::string_view key);
[[nodiscard]] json::Value numbers(std::span<const float> values);
[[nodiscard]] std::vector<float> read_numbers(const json::Value* value,
                                              std::size_t count);
[[nodiscard]] json::Value write_vec3(Vec3 value);
[[nodiscard]] Vec3 read_vec3(const json::Value* value);
[[nodiscard]] json::Value write_color(Color value);
[[nodiscard]] Color read_color(const json::Value* value);
[[nodiscard]] json::Value write_quat(Quat value);
[[nodiscard]] Quat read_quat(const json::Value* value);
[[nodiscard]] json::Value write_transform(const Transform& value);
[[nodiscard]] Transform read_transform(const json::Value* value);
[[nodiscard]] json::Value write_asset_reference(const AssetReference& value);
[[nodiscard]] AssetReference read_asset_reference(const json::Value* value);
[[nodiscard]] json::Value write_entity_reference(const EntityReference& value);
[[nodiscard]] EntityReference read_entity_reference(const json::Value* value);
[[nodiscard]] json::Value write_property_value(const PropertyValue& value);
[[nodiscard]] PropertyValue read_property_value(const json::Value& source);

} // namespace voxel
