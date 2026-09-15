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

[[nodiscard]] bool read_vector(std::string_view text, Vec3& value);

[[nodiscard]] Value from_vec3(Vec3 value);
[[nodiscard]] Value from_color(Color value);
[[nodiscard]] Value from_transform(const Transform& value);
[[nodiscard]] Value from_property(const PropertyValue& value);
[[nodiscard]] std::string property_text(const PropertyValue& value);

[[nodiscard]] Value
describe_property_type(const PropertyDescriptor& descriptor);
[[nodiscard]] Value
describe_component_type(const ComponentTypeDescriptor& type);
[[nodiscard]] Value describe_component(const ComponentRecord& record,
                                       const ComponentRegistry& registry);
[[nodiscard]] Value describe_node(const EntityDocument& document, Guid node,
                                  std::string_view relative,
                                  const ComponentRegistry& registry,
                                  bool with_components);

struct Assignment {
    std::string component;
    std::string property;
    std::string text;
};

[[nodiscard]] bool parse_assignment(std::string_view text,
                                    Assignment& assignment);

struct PropertyTarget {
    std::string component;
    std::string address;
};

[[nodiscard]] std::optional<Failure>
read_property(Context& context, const PropertyDescriptor& descriptor,
              const PropertyTarget& target, std::string_view text,
              PropertyValue& value);

} // namespace voxel::cli
