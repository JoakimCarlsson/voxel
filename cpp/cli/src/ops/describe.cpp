#include "ops/describe.hpp"

#include "document/document_edit.hpp"

#include <algorithm>
#include <array>
#include <charconv>
#include <cstdio>
#include <cstdlib>
#include <utility>
#include <vector>

namespace voxel::cli {
namespace {

/** @brief Formats a float compactly. */
[[nodiscard]] std::string number_text(float value) {
    std::array<char, 32> buffer{};
    const int written = std::snprintf(buffer.data(), buffer.size(), "%g",
                                      static_cast<double>(value));
    return std::string{buffer.data(), static_cast<std::size_t>(written)};
}

/**
 * @brief Splits text at a separator, keeping empty parts.
 * @param text The text.
 * @param separator The separator character.
 */
[[nodiscard]] std::vector<std::string_view> split(std::string_view text,
                                                  char separator) {
    std::vector<std::string_view> parts;
    std::size_t start = 0;
    while (start <= text.size()) {
        const std::size_t at = text.find(separator, start);
        if (at == std::string_view::npos) {
            parts.push_back(text.substr(start));
            break;
        }
        parts.push_back(text.substr(start, at - start));
        start = at + 1;
    }
    return parts;
}

/**
 * @brief Removes leading and trailing spaces and tabs.
 * @param text The text to trim.
 */
[[nodiscard]] std::string_view trimmed(std::string_view text) noexcept {
    while (!text.empty() && (text.front() == ' ' || text.front() == '\t')) {
        text.remove_prefix(1);
    }
    while (!text.empty() && (text.back() == ' ' || text.back() == '\t')) {
        text.remove_suffix(1);
    }
    return text;
}

/**
 * @brief Parses a whole string as a number.
 * @param text The text; surrounding blanks are ignored.
 * @param value Receives the number.
 * @return False when the text is empty or not entirely a number.
 */
[[nodiscard]] bool read_float(std::string_view text, float& value) {
    const std::string_view clean = trimmed(text);
    if (clean.empty()) {
        return false;
    }
    const std::string owned{clean};
    char* end = nullptr;
    const double parsed = std::strtod(owned.c_str(), &end);
    if (end == nullptr || *end != '\0') {
        return false;
    }
    value = static_cast<float>(parsed);
    return true;
}

/**
 * @brief Parses a whole string as an integer.
 * @param text The text; surrounding blanks are ignored.
 * @param value Receives the integer.
 * @return False when the text is empty or not entirely an integer.
 */
[[nodiscard]] bool read_int(std::string_view text, std::int64_t& value) {
    const std::string_view clean = trimmed(text);
    if (clean.empty()) {
        return false;
    }
    const auto result =
        std::from_chars(clean.data(), clean.data() + clean.size(), value);
    return result.ec == std::errc{} &&
           result.ptr == clean.data() + clean.size();
}

/**
 * @brief Parses a color as #rrggbb or as three comma-separated channels.
 * @param text The text.
 * @param value Receives the color.
 * @return False when the text is neither form.
 */
[[nodiscard]] bool read_color(std::string_view text, Color& value) {
    const std::string_view clean = trimmed(text);
    if (!clean.empty() && clean.front() == '#' && clean.size() == 7) {
        unsigned channels = 0;
        const auto result = std::from_chars(
            clean.data() + 1, clean.data() + clean.size(), channels, 16);
        if (result.ec != std::errc{}) {
            return false;
        }
        value.r = static_cast<float>((channels >> 16) & 0xFF) / 255.0F;
        value.g = static_cast<float>((channels >> 8) & 0xFF) / 255.0F;
        value.b = static_cast<float>(channels & 0xFF) / 255.0F;
        return true;
    }
    Vec3 parts{};
    if (!read_vector(clean, parts)) {
        return false;
    }
    value = Color{parts.x, parts.y, parts.z};
    return true;
}

/** @brief Names a property as component.key. */
[[nodiscard]] std::string property_path(const PropertyTarget& target,
                                        const PropertyDescriptor& descriptor) {
    std::string path = target.component;
    path += '.';
    path += descriptor.key;
    return path;
}

/**
 * @brief Builds the validation failure for a number outside a property's range.
 */
[[nodiscard]] Failure out_of_range(const PropertyDescriptor& descriptor,
                                   const PropertyTarget& target) {
    std::string message = descriptor.label;
    message += " is ";
    message += number_text(descriptor.minimum);
    message += " to ";
    message += number_text(descriptor.maximum);
    return Failure{ExitCode::Validation, "property_out_of_range",
                   std::move(message), target.address,
                   property_path(target, descriptor)};
}

/**
 * @brief Builds the validation failure for text that is not the expected kind
 * of value.
 * @param descriptor The property definition.
 * @param target The component and address.
 * @param what The description of the expected value.
 */
[[nodiscard]] Failure bad_value(const PropertyDescriptor& descriptor,
                                const PropertyTarget& target,
                                std::string_view what) {
    std::string message = descriptor.label;
    message += " takes ";
    message += what;
    return Failure{ExitCode::Validation, "property_type_mismatch",
                   std::move(message), target.address,
                   property_path(target, descriptor)};
}

} // namespace

bool read_vector(std::string_view text, Vec3& value) {
    const std::vector<std::string_view> parts = split(text, ',');
    if (parts.size() != 3) {
        return false;
    }
    return read_float(parts[0], value.x) && read_float(parts[1], value.y) &&
           read_float(parts[2], value.z);
}

Value from_vec3(Vec3 value) {
    Value out = Value::array();
    out.push(Value::number(value.x));
    out.push(Value::number(value.y));
    out.push(Value::number(value.z));
    return out;
}

Value from_color(Color value) {
    Value out = Value::array();
    out.push(Value::number(value.r));
    out.push(Value::number(value.g));
    out.push(Value::number(value.b));
    return out;
}

Value from_transform(const Transform& value) {
    Value out = Value::object();
    out.set("position", from_vec3(value.origin));
    out.set("rotation",
            from_vec3(authoring::euler_degrees_from_basis(value.basis)));
    out.set("scale",
            from_vec3(Vec3{length(value.basis.x), length(value.basis.y),
                           length(value.basis.z)}));
    return out;
}

Value from_property(const PropertyValue& value) {
    switch (value.type) {
    case PropertyType::Bool:
        return Value::boolean(value.boolean);
    case PropertyType::Int:
        return Value::integer(value.integer);
    case PropertyType::Float:
        return Value::number(value.number);
    case PropertyType::String:
    case PropertyType::Enum:
        return Value::text(value.text);
    case PropertyType::Vec3:
        return from_vec3(value.vector);
    case PropertyType::Color:
        return from_color(value.color);
    case PropertyType::Rotation:
        return from_vec3(authoring::euler_degrees_from_basis(
            basis_from_quat(value.rotation)));
    case PropertyType::Transform:
        return from_transform(value.transform);
    case PropertyType::AssetRef: {
        Value out = Value::object();
        out.set("asset", to_string(value.asset.asset));
        out.set("path", value.asset.last_known_path);
        return out;
    }
    case PropertyType::EntityRef:
        return Value::text(to_string(value.entity.entity));
    case PropertyType::ComponentRef: {
        Value out = Value::object();
        out.set("entity", to_string(value.entity.entity));
        out.set("component", to_string(value.component));
        return out;
    }
    case PropertyType::Array: {
        Value out = Value::array();
        for (const PropertyValue& item : value.items) {
            out.push(from_property(item));
        }
        return out;
    }
    }
    return Value{};
}

std::string property_text(const PropertyValue& value) {
    return from_property(value).scalar_text();
}

Value describe_property_type(const PropertyDescriptor& descriptor) {
    Value out = Value::object();
    out.set("key", descriptor.key);
    out.set("label", descriptor.label);
    out.set("type", std::string{property_type_key(descriptor.type)});
    out.set("default", from_property(descriptor.default_value));
    if (descriptor.maximum > descriptor.minimum) {
        out.set("minimum", static_cast<double>(descriptor.minimum));
        out.set("maximum", static_cast<double>(descriptor.maximum));
    }
    if (!descriptor.options.empty()) {
        Value options = Value::array();
        for (const PropertyEnumOption& option : descriptor.options) {
            Value entry = Value::object();
            entry.set("key", option.key);
            entry.set("label", option.label);
            options.push(std::move(entry));
        }
        out.set("options", std::move(options));
    }
    if (descriptor.type == PropertyType::Array) {
        out.set("element_type",
                std::string{property_type_key(descriptor.element_type)});
        out.set("max_items", static_cast<std::int64_t>(descriptor.max_items));
    }
    return out;
}

Value describe_component_type(const ComponentTypeDescriptor& type) {
    Value out = Value::object();
    out.set("key", type.key);
    out.set("label", type.label);
    out.set("category", type.category);
    out.set("source", type.source == ComponentSource::Game ? "game" : "engine");
    out.set("schema_version", static_cast<std::int64_t>(type.schema_version));
    out.set("allow_multiple", type.allow_multiple);
    out.set("removable", type.removable);
    Value required = Value::array();
    for (const std::string& entry : type.required_types) {
        required.push(Value::text(entry));
    }
    out.set("requires", std::move(required));
    Value conflicting = Value::array();
    for (const std::string& entry : type.conflicting_types) {
        conflicting.push(Value::text(entry));
    }
    out.set("conflicts", std::move(conflicting));
    Value properties = Value::array();
    for (const PropertyDescriptor& descriptor : type.properties) {
        properties.push(describe_property_type(descriptor));
    }
    out.set("properties", std::move(properties));
    return out;
}

Value describe_component(const ComponentRecord& record,
                         const ComponentRegistry& registry) {
    Value out = Value::object();
    out.set("id", to_string(record.id));
    out.set("type", record.type);
    const ComponentTypeDescriptor* type = registry.find(record.type);
    out.set("label", type == nullptr ? record.type : type->label);
    out.set("enabled", record.enabled);
    out.set("schema_version", static_cast<std::int64_t>(record.schema_version));
    if (type == nullptr) {
        out.set("known", false);
    }
    Value properties = Value::object();
    for (const PropertyEntry& entry : record.properties) {
        properties.set(entry.key, from_property(entry.value));
    }
    out.set("properties", std::move(properties));
    return out;
}

Value describe_node(const EntityDocument& document, Guid node,
                    std::string_view relative,
                    const ComponentRegistry& registry, bool with_components) {
    Value out = Value::object();
    const NodeRef found = find_node(document, node);
    out.set("address", format_address(relative, node));
    out.set("name", std::string{node_name(document, node)});
    out.set("kind", found.kind == NodeKind::Instance ? "instance" : "entity");
    const Guid parent = node_parent(document, node);
    out.set("parent",
            parent.valid() ? format_address(relative, parent) : std::string{});
    out.set("active", node_active(document, node));
    out.set("transform", from_transform(node_transform(document, node)));
    if (found.kind == NodeKind::Instance) {
        const PrefabInstanceRecord* instance = find_instance(document, node);
        if (instance != nullptr) {
            out.set("prefab", instance->prefab.last_known_path);
            Value overrides = Value::array();
            for (const PropertyOverride& value : instance->overrides) {
                Value entry = Value::object();
                entry.set("entity", to_string(value.entity));
                entry.set("component", to_string(value.component));
                entry.set("property", value.property);
                entry.set("value", from_property(value.value));
                overrides.push(std::move(entry));
            }
            out.set("overrides", std::move(overrides));
        }
        return out;
    }
    const EntityRecord* entity = find_entity(document, node);
    if (entity == nullptr) {
        return out;
    }
    Value groups = Value::array();
    for (const std::string& group : entity->groups) {
        groups.push(Value::text(group));
    }
    out.set("groups", std::move(groups));
    if (!with_components) {
        return out;
    }
    Value components = Value::array();
    for (const ComponentRecord& record : entity->components) {
        components.push(describe_component(record, registry));
    }
    out.set("components", std::move(components));
    return out;
}

bool parse_assignment(std::string_view text, Assignment& assignment) {
    const std::size_t equals = text.find('=');
    if (equals == std::string_view::npos) {
        return false;
    }
    const std::string_view path = text.substr(0, equals);
    const std::size_t dot = path.rfind('.');
    if (dot == std::string_view::npos) {
        return false;
    }
    assignment.component = std::string{path.substr(0, dot)};
    assignment.property = std::string{path.substr(dot + 1)};
    assignment.text = std::string{text.substr(equals + 1)};
    return !assignment.component.empty() && !assignment.property.empty();
}

std::optional<Failure> read_property(Context& context,
                                     const PropertyDescriptor& descriptor,
                                     const PropertyTarget& target,
                                     std::string_view text,
                                     PropertyValue& value) {
    const std::string_view clean = trimmed(text);
    switch (descriptor.type) {
    case PropertyType::Bool: {
        if (clean == "true" || clean == "1") {
            value = make_bool(true);
        } else if (clean == "false" || clean == "0") {
            value = make_bool(false);
        } else {
            return bad_value(descriptor, target, "true or false");
        }
        return std::nullopt;
    }
    case PropertyType::Int: {
        std::int64_t whole = 0;
        if (!read_int(clean, whole)) {
            return bad_value(descriptor, target, "a whole number");
        }
        if (descriptor.maximum > descriptor.minimum &&
            (static_cast<float>(whole) < descriptor.minimum ||
             static_cast<float>(whole) > descriptor.maximum)) {
            return out_of_range(descriptor, target);
        }
        value = make_int(whole);
        return std::nullopt;
    }
    case PropertyType::Float: {
        float number = 0.0F;
        if (!read_float(clean, number)) {
            return bad_value(descriptor, target, "a number");
        }
        if (descriptor.maximum > descriptor.minimum &&
            (number < descriptor.minimum || number > descriptor.maximum)) {
            return out_of_range(descriptor, target);
        }
        value = make_float(number);
        return std::nullopt;
    }
    case PropertyType::String:
        value = make_string(std::string{text});
        return std::nullopt;
    case PropertyType::Enum: {
        const auto found = std::ranges::find_if(
            descriptor.options, [&](const PropertyEnumOption& option) {
                return option.key == clean;
            });
        if (found == descriptor.options.end()) {
            std::string allowed;
            for (const PropertyEnumOption& option : descriptor.options) {
                if (!allowed.empty()) {
                    allowed += ", ";
                }
                allowed += option.key;
            }
            return bad_value(descriptor, target, "one of " + allowed);
        }
        value = make_enum(std::string{clean});
        return std::nullopt;
    }
    case PropertyType::Vec3: {
        Vec3 parts{};
        if (!read_vector(clean, parts)) {
            return bad_value(descriptor, target, "x,y,z");
        }
        value = make_vec3(parts);
        return std::nullopt;
    }
    case PropertyType::Color: {
        Color parts{};
        if (!read_color(clean, parts)) {
            return bad_value(descriptor, target, "r,g,b or #rrggbb");
        }
        value = make_color(parts);
        return std::nullopt;
    }
    case PropertyType::Rotation: {
        Vec3 euler{};
        if (!read_vector(clean, euler)) {
            return bad_value(descriptor, target, "pitch,yaw,roll in degrees");
        }
        value = make_rotation(
            quat_from_basis(authoring::basis_from_euler_degrees(euler)));
        return std::nullopt;
    }
    case PropertyType::Transform: {
        const std::vector<std::string_view> parts = split(clean, ',');
        if (parts.size() != 9) {
            return bad_value(descriptor, target, "px,py,pz,rx,ry,rz,sx,sy,sz");
        }
        std::array<float, 9> numbers{};
        for (std::size_t index = 0; index < numbers.size(); ++index) {
            if (!read_float(parts[index], numbers[index])) {
                return bad_value(descriptor, target,
                                 "px,py,pz,rx,ry,rz,sx,sy,sz");
            }
        }
        Transform transform;
        transform.origin = Vec3{numbers[0], numbers[1], numbers[2]};
        transform.basis = authoring::basis_from_euler_degrees(
            Vec3{numbers[3], numbers[4], numbers[5]});
        transform.basis.x = transform.basis.x * numbers[6];
        transform.basis.y = transform.basis.y * numbers[7];
        transform.basis.z = transform.basis.z * numbers[8];
        value = make_transform(transform);
        return std::nullopt;
    }
    case PropertyType::AssetRef: {
        AssetReference reference;
        const std::optional<Guid> identity = guid_from_string(clean);
        if (identity.has_value()) {
            reference.asset = *identity;
            reference.last_known_path =
                context.assets().index().path_for(*identity);
        } else {
            reference.last_known_path = std::string{clean};
            reference.asset =
                context.assets().index().id_for(reference.last_known_path);
        }
        if (!reference.asset.valid()) {
            std::string message = "No asset in this project is ";
            message += clean;
            return Failure{ExitCode::Validation, "unknown_asset",
                           std::move(message), target.address,
                           property_path(target, descriptor)};
        }
        value = make_asset_ref(std::move(reference));
        return std::nullopt;
    }
    case PropertyType::EntityRef: {
        if (clean.empty() || clean == "none") {
            value = make_entity_ref(EntityReference{});
            return std::nullopt;
        }
        Address parsed;
        if (!parse_address(clean, parsed) || !parsed.entity.valid()) {
            return bad_value(descriptor, target, "an entity address");
        }
        EntityReference reference;
        reference.entity = parsed.entity;
        if (parsed.instance.valid()) {
            reference.instances.push_back(parsed.instance);
        }
        value = make_entity_ref(std::move(reference));
        return std::nullopt;
    }
    case PropertyType::ComponentRef: {
        const std::vector<std::string_view> parts = split(clean, ':');
        if (parts.size() != 2) {
            return bad_value(descriptor, target, "entity:component");
        }
        const std::optional<Guid> owner = guid_from_string(trimmed(parts[0]));
        const std::optional<Guid> member = guid_from_string(trimmed(parts[1]));
        if (!owner.has_value() || !member.has_value()) {
            return bad_value(descriptor, target, "entity:component");
        }
        EntityReference reference;
        reference.entity = *owner;
        value = make_component_ref(std::move(reference), *member);
        return std::nullopt;
    }
    case PropertyType::Array: {
        std::vector<PropertyValue> items;
        if (!clean.empty()) {
            PropertyDescriptor element = descriptor;
            element.type = descriptor.element_type;
            element.element_type = PropertyType::Float;
            for (const std::string_view part : split(clean, ';')) {
                if (descriptor.max_items > 0 &&
                    items.size() >= descriptor.max_items) {
                    return bad_value(descriptor, target,
                                     "at most " +
                                         std::to_string(descriptor.max_items) +
                                         " values separated by ;");
                }
                PropertyValue item;
                if (std::optional<Failure> failure =
                        read_property(context, element, target, part, item);
                    failure.has_value()) {
                    return failure;
                }
                items.push_back(std::move(item));
            }
        }
        value = make_array(std::move(items));
        return std::nullopt;
    }
    }
    return bad_value(descriptor, target, "a supported value");
}

} // namespace voxel::cli
