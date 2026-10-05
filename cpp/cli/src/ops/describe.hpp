#pragma once

#include "command/address.hpp"
#include "command/context.hpp"
#include "output/result.hpp"
#include "output/value.hpp"

#include <optional>
#include <string>
#include <string_view>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>
#include <voxel/property.hpp>

namespace voxel::cli {

/**
 * @brief Parses three comma-separated numbers.
 * @param text The text, such as 1,2,3.
 * @param value Receives the vector.
 * @return False when there are not exactly three valid numbers.
 */
[[nodiscard]] bool read_vector(std::string_view text, Vec3& value);

/** @brief Converts a vector to an array of three numbers. */
[[nodiscard]] Value from_vec3(Vec3 value);
/** @brief Converts a color to an array of three numbers. */
[[nodiscard]] Value from_color(Color value);
/**
 * @brief Converts a transform to an object with position, rotation in degrees
 * and scale.
 */
[[nodiscard]] Value from_transform(const Transform& value);
/** @brief Converts a property value to its JSON form. */
[[nodiscard]] Value from_property(const PropertyValue& value);
/** @brief Formats a property value as scalar text. */
[[nodiscard]] std::string property_text(const PropertyValue& value);

/**
 * @brief Describes a property definition: key, label, type, default, range,
 * options and array limits.
 */
[[nodiscard]] Value
describe_property_type(const PropertyDescriptor& descriptor);
/** @brief Describes a component type with its origin, rules and properties. */
[[nodiscard]] Value
describe_component_type(const ComponentTypeDescriptor& type);
/**
 * @brief Describes a component record with its properties; marks types missing
 * from the registry as unknown.
 * @param record The component.
 * @param registry The component types.
 */
[[nodiscard]] Value describe_component(const ComponentRecord& record,
                                       const ComponentRegistry& registry);
/**
 * @brief Describes an entity or prefab instance: address, name, parent,
 * transform, and its groups and components or its overrides.
 * @param document The document.
 * @param node The node identity.
 * @param relative The document path used in addresses.
 * @param registry The component types.
 * @param with_components Whether to include the entity's components.
 */
[[nodiscard]] Value describe_node(const EntityDocument& document, Guid node,
                                  std::string_view relative,
                                  const ComponentRegistry& registry,
                                  bool with_components);

/** @brief A parsed component.property=value assignment. */
struct Assignment {
    std::string component;
    std::string property;
    std::string text;
};

/**
 * @brief Splits text of the form component.property=value.
 * @param text The assignment.
 * @param assignment Receives the parts.
 * @return False when there is no equals sign, no dot before it, or either name
 * is empty.
 */
[[nodiscard]] bool parse_assignment(std::string_view text,
                                    Assignment& assignment);

/**
 * @brief The component and address a property value is read for, used in
 * failures.
 */
struct PropertyTarget {
    std::string component;
    std::string address;
};

/**
 * @brief Parses text as a value of a property's type and range.
 * @param context The command context, used to resolve asset references.
 * @param descriptor The property definition.
 * @param target The component and address named in failures.
 * @param text The text to parse.
 * @param value Receives the value on success.
 * @return A validation failure for a malformed, out-of-range or unknown value,
 * or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure>
read_property(Context& context, const PropertyDescriptor& descriptor,
              const PropertyTarget& target, std::string_view text,
              PropertyValue& value);

} // namespace voxel::cli
