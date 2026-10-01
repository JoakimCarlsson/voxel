#pragma once

#include "assets/json.hpp"

#include <span>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/property.hpp>

namespace voxel {

/**
 * @brief Encodes a Guid as a JSON string.
 * @param value The Guid.
 * @return A string value.
 */
[[nodiscard]] json::Value guid_text(Guid value);
/**
 * @brief Reads a Guid stored as a string member.
 * @param parent Object holding the member.
 * @param key Member name.
 * @return The Guid, or the invalid Guid when the member is absent or empty.
 * @throws std::runtime_error If the text is not a valid Guid.
 */
[[nodiscard]] Guid read_guid(const json::Value& parent, std::string_view key);
/**
 * @brief Encodes numbers as a JSON array.
 * @param values Numbers to write.
 * @return An array value.
 */
[[nodiscard]] json::Value numbers(std::span<const float> values);
/**
 * @brief Reads a fixed-length array of numbers.
 * @param value Array value, may be null.
 * @param count Required length.
 * @return Exactly `count` numbers; missing entries are zero, and an absent or
 * non-array value gives all zeros.
 */
[[nodiscard]] std::vector<float> read_numbers(const json::Value* value,
                                              std::size_t count);
/**
 * @brief Encodes a Vec3 as a three-number array.
 */
[[nodiscard]] json::Value write_vec3(Vec3 value);
/**
 * @brief Decodes a Vec3 from a three-number array.
 * @param value Array value, may be null.
 * @return The vector; missing entries are zero.
 */
[[nodiscard]] Vec3 read_vec3(const json::Value* value);
/**
 * @brief Encodes a Color as a three-number array (r, g, b).
 */
[[nodiscard]] json::Value write_color(Color value);
/**
 * @brief Decodes a Color from a number array.
 * @param value Array value, may be null.
 * @return The color; missing entries are zero.
 */
[[nodiscard]] Color read_color(const json::Value* value);
/**
 * @brief Encodes a Quat as a four-number array.
 */
[[nodiscard]] json::Value write_quat(Quat value);
/**
 * @brief Decodes a Quat from a four-number array.
 * @param value Array value, may be null.
 * @return The quaternion; missing entries are zero.
 */
[[nodiscard]] Quat read_quat(const json::Value* value);
/**
 * @brief Encodes a Transform as an object with a nine-number basis and an
 * origin.
 */
[[nodiscard]] json::Value write_transform(const Transform& value);
/**
 * @brief Decodes a Transform from an object.
 * @param value Object value, may be null.
 * @return The transform; a null value gives the default transform.
 */
[[nodiscard]] Transform read_transform(const json::Value* value);
/**
 * @brief Encodes an AssetReference as an object.
 */
[[nodiscard]] json::Value write_asset_reference(const AssetReference& value);
/**
 * @brief Decodes an AssetReference from an object.
 * @param value Object value, may be null.
 * @return The reference; a null value gives an empty reference.
 */
[[nodiscard]] AssetReference read_asset_reference(const json::Value* value);
/**
 * @brief Encodes an EntityReference as an object.
 */
[[nodiscard]] json::Value write_entity_reference(const EntityReference& value);
/**
 * @brief Decodes an EntityReference from an object.
 * @param value Object value, may be null.
 * @return The reference; a null value gives an empty reference.
 */
[[nodiscard]] EntityReference read_entity_reference(const json::Value* value);
/**
 * @brief Encodes a PropertyValue as an object holding its type key and value.
 */
[[nodiscard]] json::Value write_property_value(const PropertyValue& value);
/**
 * @brief Decodes an object holding a type key and value into a PropertyValue.
 * @param source The encoded value.
 * @return The decoded value.
 */
[[nodiscard]] PropertyValue read_property_value(const json::Value& source);

} // namespace voxel
