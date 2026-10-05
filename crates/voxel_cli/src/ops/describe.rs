//! Turning values, properties, component types, components and nodes into the
//! trees results carry, and reading the text a user types back into them.

use std::f32::consts::PI;

use voxel_animation::{Interpolation, LoopMode, TrackKind};
use voxel_audio::SelectionMode;
use voxel_authoring::document::nodes::{
    NodeKind, find_node, node_active, node_name, node_transform,
};
use voxel_authoring::registry::Registry;
use voxel_document::{
    AssetReference, Color, ComponentRecord, ComponentSchema, ComponentSource, EntityDocument,
    EntityReference, Guid, PropertySchema, PropertyType, PropertyValue,
};
use voxel_math::{Basis, Quat, Transform, Vec3};
use voxel_project::AssetIndex;

use crate::command::{format_address, parse_address};
use crate::output::{ExitCode, Failure, Value, general_text};

/// A property value whose text is split into this many numbers is a transform.
const TRANSFORM_PARTS: usize = 9;

/// Converts radians to degrees in single precision.
fn degrees(radians: f32) -> f32 {
    radians * (180.0_f32 / PI)
}

/// Converts degrees to radians in single precision.
fn radians(degrees: f32) -> f32 {
    degrees * (PI / 180.0_f32)
}

/// The pitch, yaw and roll of a basis in degrees, as the editor shows a
/// rotation.
pub fn euler_degrees_from_basis(basis: &Basis) -> Vec3 {
    let pitch = (-basis.x.z).clamp(-1.0, 1.0).asin();
    let roll = basis.y.z.atan2(basis.z.z);
    let yaw = basis.x.y.atan2(basis.x.x);
    Vec3::new(degrees(roll), degrees(pitch), degrees(yaw))
}

/// The basis of a rotation given as pitch, yaw and roll in degrees.
pub fn basis_from_euler_degrees(euler: Vec3) -> Basis {
    let around_x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), radians(euler.x));
    let around_y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), radians(euler.y));
    let around_z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), radians(euler.z));
    (around_z * around_y * around_x).normalize().to_basis()
}

/// The key of an animation track kind.
pub const fn track_kind_key(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Position => "position",
        TrackKind::Rotation => "rotation",
        TrackKind::Scale => "scale",
        TrackKind::Active => "active",
        TrackKind::Event => "event",
    }
}

/// The key of an animation loop mode.
pub const fn loop_mode_key(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::Linear => "linear",
        LoopMode::PingPong => "pingpong",
        LoopMode::None => "none",
    }
}

/// The key of a track interpolation.
pub const fn interpolation_key(interpolation: Interpolation) -> &'static str {
    match interpolation {
        Interpolation::Nearest => "nearest",
        Interpolation::Cubic => "cubic",
        Interpolation::Linear => "linear",
    }
}

/// The key of an audio resource selection mode.
pub const fn selection_mode_key(mode: SelectionMode) -> &'static str {
    match mode {
        SelectionMode::Sequential => "sequential",
        SelectionMode::Shuffle => "shuffle",
        SelectionMode::Random => "random",
    }
}

/// Removes leading and trailing spaces and tabs.
fn trimmed(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

/// Splits text at a separator, keeping empty parts.
fn split(text: &str, separator: char) -> Vec<&str> {
    text.split(separator).collect()
}

/// Parses a whole string as a number; blanks around it are ignored.
pub fn read_float(text: &str) -> Option<f32> {
    let clean = trimmed(text);
    if clean.is_empty() {
        return None;
    }
    clean.parse::<f64>().ok().map(|parsed| parsed as f32)
}

/// Parses a whole string as an integer; blanks around it are ignored.
pub fn read_int(text: &str) -> Option<i64> {
    let clean = trimmed(text);
    if clean.is_empty() || clean.starts_with('+') {
        return None;
    }
    clean.parse().ok()
}

/// Parses a colour given as `#rrggbb` or as three comma-separated channels.
fn read_color(text: &str) -> Option<Color> {
    let clean = trimmed(text);
    if clean.len() == 7 && clean.starts_with('#') {
        let digits: String = clean[1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        if digits.is_empty() {
            return None;
        }
        let channels = u32::from_str_radix(&digits, 16).ok()?;
        let channel = |shift: u32| ((channels >> shift) & 0xFF) as f32 / 255.0;
        return Some(Color::new(channel(16), channel(8), channel(0)));
    }
    let parts = read_vector(clean)?;
    Some(Color::new(parts.x, parts.y, parts.z))
}

/// Parses three comma-separated numbers; `None` when there are not exactly
/// three valid numbers.
pub fn read_vector(text: &str) -> Option<Vec3> {
    let parts = split(text, ',');
    if parts.len() != 3 {
        return None;
    }
    Some(Vec3::new(
        read_float(parts[0])?,
        read_float(parts[1])?,
        read_float(parts[2])?,
    ))
}

/// Converts a vector to an array of three numbers.
pub fn from_vec3(value: Vec3) -> Value {
    let mut out = Value::array();
    out.push(Value::number(f64::from(value.x)));
    out.push(Value::number(f64::from(value.y)));
    out.push(Value::number(f64::from(value.z)));
    out
}

/// Converts a colour to an array of three numbers.
pub fn from_color(value: Color) -> Value {
    let mut out = Value::array();
    out.push(Value::number(f64::from(value.r)));
    out.push(Value::number(f64::from(value.g)));
    out.push(Value::number(f64::from(value.b)));
    out
}

/// Converts a transform to an object with position, rotation in degrees and
/// scale.
pub fn from_transform(value: &Transform) -> Value {
    let mut out = Value::object();
    out.set("position", from_vec3(value.origin));
    out.set(
        "rotation",
        from_vec3(euler_degrees_from_basis(&value.basis)),
    );
    out.set(
        "scale",
        from_vec3(Vec3::new(
            value.basis.x.length(),
            value.basis.y.length(),
            value.basis.z.length(),
        )),
    );
    out
}

/// Converts a property value to its JSON form.
pub fn from_property(value: &PropertyValue) -> Value {
    match value.kind {
        PropertyType::Bool => Value::boolean(value.boolean),
        PropertyType::Int => Value::integer(value.integer),
        PropertyType::Float => Value::number(f64::from(value.number)),
        PropertyType::String | PropertyType::Enum => Value::text(value.text.as_str()),
        PropertyType::Vec3 => from_vec3(value.vector),
        PropertyType::Color => from_color(value.color),
        PropertyType::Rotation => from_vec3(euler_degrees_from_basis(&value.rotation.to_basis())),
        PropertyType::Transform => from_transform(&value.transform),
        PropertyType::AssetRef => {
            let mut out = Value::object();
            out.set("asset", value.asset.asset.to_text());
            out.set("path", value.asset.last_known_path.as_str());
            out
        }
        PropertyType::EntityRef => Value::text(value.entity.entity.to_text()),
        PropertyType::ComponentRef => {
            let mut out = Value::object();
            out.set("entity", value.entity.entity.to_text());
            out.set("component", value.component.to_text());
            out
        }
        PropertyType::Array => {
            let mut out = Value::array();
            for item in &value.items {
                out.push(from_property(item));
            }
            out
        }
    }
}

/// Formats a property value as scalar text.
pub fn property_text(value: &PropertyValue) -> String {
    from_property(value).scalar_text()
}

/// Describes a property definition: key, label, type, default, range, options
/// and array limits.
pub fn describe_property_type(descriptor: &PropertySchema) -> Value {
    let mut out = Value::object();
    out.set("key", descriptor.key.as_str());
    out.set("label", descriptor.label.as_str());
    out.set("type", descriptor.kind.key());
    out.set("default", from_property(&descriptor.default_value));
    if descriptor.maximum > descriptor.minimum {
        out.set("minimum", Value::number(f64::from(descriptor.minimum)));
        out.set("maximum", Value::number(f64::from(descriptor.maximum)));
    }
    if !descriptor.options.is_empty() {
        let mut options = Value::array();
        for option in &descriptor.options {
            let mut entry = Value::object();
            entry.set("key", option.key.as_str());
            entry.set("label", option.label.as_str());
            options.push(entry);
        }
        out.set("options", options);
    }
    if descriptor.kind == PropertyType::Array {
        out.set("element_type", descriptor.element_type.key());
        out.set("max_items", i64::from(descriptor.max_items));
    }
    out
}

/// Describes a component type with its origin, rules and properties.
pub fn describe_component_type(schema: &ComponentSchema) -> Value {
    let mut out = Value::object();
    out.set("key", schema.key.as_str());
    out.set("label", schema.label.as_str());
    out.set("category", schema.category.as_str());
    out.set(
        "source",
        if schema.source == ComponentSource::Game {
            "game"
        } else {
            "engine"
        },
    );
    out.set("schema_version", i64::from(schema.schema_version));
    out.set("allow_multiple", schema.allow_multiple);
    out.set("removable", schema.removable);
    let mut required = Value::array();
    for entry in &schema.required_types {
        required.push(Value::text(entry.as_str()));
    }
    out.set("requires", required);
    let mut conflicting = Value::array();
    for entry in &schema.conflicting_types {
        conflicting.push(Value::text(entry.as_str()));
    }
    out.set("conflicts", conflicting);
    let mut properties = Value::array();
    for descriptor in &schema.properties {
        properties.push(describe_property_type(descriptor));
    }
    out.set("properties", properties);
    out
}

/// Describes a component record with its properties; a type missing from the
/// registry is marked unknown.
pub fn describe_component(record: &ComponentRecord, registry: &Registry) -> Value {
    let mut out = Value::object();
    out.set("id", record.id.to_text());
    out.set("type", record.kind.as_str());
    let schema = registry.find(&record.kind);
    out.set(
        "label",
        schema.map_or(record.kind.as_str(), |schema| schema.label.as_str()),
    );
    out.set("enabled", record.enabled);
    out.set("schema_version", i64::from(record.schema_version));
    if schema.is_none() {
        out.set("known", false);
    }
    let mut properties = Value::object();
    for entry in &record.properties {
        properties.set(entry.key.as_str(), from_property(&entry.value));
    }
    out.set("properties", properties);
    out
}

/// Describes an entity or prefab instance: address, name, parent, transform and
/// its groups and components or its overrides.
pub fn describe_node(
    document: &EntityDocument,
    node: Guid,
    relative: &str,
    registry: &Registry,
    with_components: bool,
) -> Value {
    let mut out = Value::object();
    let found = find_node(document, node);
    out.set("address", format_address(relative, node, Guid::NONE));
    out.set("name", node_name(document, node));
    out.set(
        "kind",
        if found.kind == NodeKind::Instance {
            "instance"
        } else {
            "entity"
        },
    );
    let parent = document.node_parent(node);
    out.set(
        "parent",
        if parent.valid() {
            format_address(relative, parent, Guid::NONE)
        } else {
            String::new()
        },
    );
    out.set("active", node_active(document, node));
    out.set("transform", from_transform(&node_transform(document, node)));
    if found.kind == NodeKind::Instance {
        if let Some(instance) = document.find_instance(node) {
            out.set("prefab", instance.prefab.last_known_path.as_str());
            let mut overrides = Value::array();
            for value in &instance.overrides {
                let mut entry = Value::object();
                entry.set("entity", value.entity.to_text());
                entry.set("component", value.component.to_text());
                entry.set("property", value.property.as_str());
                entry.set("value", from_property(&value.value));
                overrides.push(entry);
            }
            out.set("overrides", overrides);
        }
        return out;
    }
    let Some(entity) = document.find_entity(node) else {
        return out;
    };
    let mut groups = Value::array();
    for group in &entity.groups {
        groups.push(Value::text(group.as_str()));
    }
    out.set("groups", groups);
    if !with_components {
        return out;
    }
    let mut components = Value::array();
    for record in &entity.components {
        components.push(describe_component(record, registry));
    }
    out.set("components", components);
    out
}

/// A parsed `component.property=value` assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    /// The component type key before the last dot.
    pub component: String,
    /// The property key after the last dot.
    pub property: String,
    /// The text after the equals sign.
    pub text: String,
}

/// Splits text of the form `component.property=value`; `None` when there is no
/// equals sign, no dot before it, or either name is empty.
pub fn parse_assignment(text: &str) -> Option<Assignment> {
    let (path, value) = text.split_once('=')?;
    let (component, property) = path.rsplit_once('.')?;
    if component.is_empty() || property.is_empty() {
        return None;
    }
    Some(Assignment {
        component: component.to_owned(),
        property: property.to_owned(),
        text: value.to_owned(),
    })
}

/// The component and address a property value is read for, used in failures.
#[derive(Clone, Debug, Default)]
pub struct PropertyTarget {
    /// The component type key.
    pub component: String,
    /// The address of the entity.
    pub address: String,
}

/// Names a property as `component.key`.
fn property_path(target: &PropertyTarget, descriptor: &PropertySchema) -> String {
    format!("{}.{}", target.component, descriptor.key)
}

/// The failure for a number outside a property's range.
fn out_of_range(descriptor: &PropertySchema, target: &PropertyTarget) -> Failure {
    Failure::about(
        ExitCode::Validation,
        "property_out_of_range",
        format!(
            "{} is {} to {}",
            descriptor.label,
            general_text(f64::from(descriptor.minimum)),
            general_text(f64::from(descriptor.maximum))
        ),
        target.address.as_str(),
        property_path(target, descriptor),
    )
}

/// The failure for text that is not the expected kind of value.
fn bad_value(descriptor: &PropertySchema, target: &PropertyTarget, what: &str) -> Failure {
    Failure::about(
        ExitCode::Validation,
        "property_type_mismatch",
        format!("{} takes {what}", descriptor.label),
        target.address.as_str(),
        property_path(target, descriptor),
    )
}

/// Whether a property type's range is set and a number lies outside it.
fn outside(descriptor: &PropertySchema, number: f32) -> bool {
    descriptor.maximum > descriptor.minimum
        && (number < descriptor.minimum || number > descriptor.maximum)
}

/// A value of a type holding one field.
fn typed(kind: PropertyType, fill: impl FnOnce(&mut PropertyValue)) -> PropertyValue {
    let mut value = PropertyValue::of_kind(kind);
    fill(&mut value);
    value
}

/// Parses text as a value of a property's type and range; a validation failure
/// for a malformed, out-of-range or unknown value.
pub fn read_property(
    assets: &AssetIndex,
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    text: &str,
) -> Result<PropertyValue, Failure> {
    let clean = trimmed(text);
    match descriptor.kind {
        PropertyType::Bool => match clean {
            "true" | "1" => Ok(typed(PropertyType::Bool, |value| value.boolean = true)),
            "false" | "0" => Ok(typed(PropertyType::Bool, |value| value.boolean = false)),
            _ => Err(bad_value(descriptor, target, "true or false")),
        },
        PropertyType::Int => {
            let Some(whole) = read_int(clean) else {
                return Err(bad_value(descriptor, target, "a whole number"));
            };
            if outside(descriptor, whole as f32) {
                return Err(out_of_range(descriptor, target));
            }
            Ok(typed(PropertyType::Int, |value| value.integer = whole))
        }
        PropertyType::Float => {
            let Some(number) = read_float(clean) else {
                return Err(bad_value(descriptor, target, "a number"));
            };
            if outside(descriptor, number) {
                return Err(out_of_range(descriptor, target));
            }
            Ok(typed(PropertyType::Float, |value| value.number = number))
        }
        PropertyType::String => Ok(typed(PropertyType::String, |value| {
            value.text = text.to_owned();
        })),
        PropertyType::Enum => {
            if descriptor.options.iter().any(|option| option.key == clean) {
                return Ok(typed(PropertyType::Enum, |value| {
                    value.text = clean.to_owned();
                }));
            }
            let allowed = descriptor
                .options
                .iter()
                .map(|option| option.key.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Err(bad_value(descriptor, target, &format!("one of {allowed}")))
        }
        PropertyType::Vec3 => read_vector(clean)
            .map(|parts| typed(PropertyType::Vec3, |value| value.vector = parts))
            .ok_or_else(|| bad_value(descriptor, target, "x,y,z")),
        PropertyType::Color => read_color(clean)
            .map(|parts| typed(PropertyType::Color, |value| value.color = parts))
            .ok_or_else(|| bad_value(descriptor, target, "r,g,b or #rrggbb")),
        PropertyType::Rotation => read_vector(clean)
            .map(|euler| {
                typed(PropertyType::Rotation, |value| {
                    value.rotation = Quat::from_basis(basis_from_euler_degrees(euler));
                })
            })
            .ok_or_else(|| bad_value(descriptor, target, "pitch,yaw,roll in degrees")),
        PropertyType::Transform => read_transform(descriptor, target, clean),
        PropertyType::AssetRef => read_asset(assets, descriptor, target, clean),
        PropertyType::EntityRef => read_entity(descriptor, target, clean),
        PropertyType::ComponentRef => read_component(descriptor, target, clean),
        PropertyType::Array => read_array(assets, descriptor, target, clean),
    }
}

/// Reads a transform written as position, rotation in degrees and scale.
fn read_transform(
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    clean: &str,
) -> Result<PropertyValue, Failure> {
    const EXPECTED: &str = "px,py,pz,rx,ry,rz,sx,sy,sz";
    let parts = split(clean, ',');
    if parts.len() != TRANSFORM_PARTS {
        return Err(bad_value(descriptor, target, EXPECTED));
    }
    let mut numbers = [0.0_f32; TRANSFORM_PARTS];
    for (slot, part) in numbers.iter_mut().zip(&parts) {
        *slot = read_float(part).ok_or_else(|| bad_value(descriptor, target, EXPECTED))?;
    }
    let mut transform = Transform::IDENTITY;
    transform.origin = Vec3::new(numbers[0], numbers[1], numbers[2]);
    transform.basis = basis_from_euler_degrees(Vec3::new(numbers[3], numbers[4], numbers[5]));
    transform.basis.x *= numbers[6];
    transform.basis.y *= numbers[7];
    transform.basis.z *= numbers[8];
    Ok(typed(PropertyType::Transform, |value| {
        value.transform = transform;
    }))
}

/// Reads an asset reference written as an identity or a project path.
fn read_asset(
    assets: &AssetIndex,
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    clean: &str,
) -> Result<PropertyValue, Failure> {
    let mut reference = AssetReference::default();
    if let Some(identity) = Guid::from_text(clean) {
        reference.asset = identity;
        reference.last_known_path = assets.path_for(identity).to_owned();
    } else {
        reference.last_known_path = clean.to_owned();
        reference.asset = assets.id_for(clean);
    }
    if !reference.asset.valid() {
        return Err(Failure::about(
            ExitCode::Validation,
            "unknown_asset",
            format!("No asset in this project is {clean}"),
            target.address.as_str(),
            property_path(target, descriptor),
        ));
    }
    Ok(typed(PropertyType::AssetRef, |value| {
        value.asset = reference;
    }))
}

/// Reads an entity reference written as an address, or `none`.
fn read_entity(
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    clean: &str,
) -> Result<PropertyValue, Failure> {
    if clean.is_empty() || clean == "none" {
        return Ok(typed(PropertyType::EntityRef, |value| {
            value.entity = EntityReference::default();
        }));
    }
    let parsed = parse_address(clean)
        .filter(|address| address.entity.valid())
        .ok_or_else(|| bad_value(descriptor, target, "an entity address"))?;
    let mut reference = EntityReference {
        entity: parsed.entity,
        ..EntityReference::default()
    };
    if parsed.instance.valid() {
        reference.instances.push(parsed.instance);
    }
    Ok(typed(PropertyType::EntityRef, |value| {
        value.entity = reference;
    }))
}

/// Reads a component reference written as `entity:component`.
fn read_component(
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    clean: &str,
) -> Result<PropertyValue, Failure> {
    let mismatch = || bad_value(descriptor, target, "entity:component");
    let parts = split(clean, ':');
    if parts.len() != 2 {
        return Err(mismatch());
    }
    let owner = Guid::from_text(trimmed(parts[0])).ok_or_else(mismatch)?;
    let member = Guid::from_text(trimmed(parts[1])).ok_or_else(mismatch)?;
    Ok(typed(PropertyType::ComponentRef, |value| {
        value.entity = EntityReference {
            entity: owner,
            ..EntityReference::default()
        };
        value.component = member;
    }))
}

/// Reads an array written as elements separated by `;`.
fn read_array(
    assets: &AssetIndex,
    descriptor: &PropertySchema,
    target: &PropertyTarget,
    clean: &str,
) -> Result<PropertyValue, Failure> {
    let mut items = Vec::new();
    if !clean.is_empty() {
        let mut element = descriptor.clone();
        element.kind = descriptor.element_type;
        element.element_type = PropertyType::Float;
        for part in split(clean, ';') {
            if descriptor.max_items > 0 && items.len() >= descriptor.max_items as usize {
                return Err(bad_value(
                    descriptor,
                    target,
                    &format!("at most {} values separated by ;", descriptor.max_items),
                ));
            }
            items.push(read_property(assets, &element, target, part)?);
        }
    }
    Ok(typed(PropertyType::Array, |value| value.items = items))
}
