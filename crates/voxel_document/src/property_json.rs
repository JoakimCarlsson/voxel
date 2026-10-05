//! The JSON form of property values and of the value types they hold.

use crate::guid::Guid;
use crate::json::Value;
use crate::property::{AssetReference, Color, EntityReference, PropertyType, PropertyValue};
use voxel_math::{Basis, Quat, Transform, Vec3};

/// The number a value holds, or the failure a mistyped value raises.
pub(crate) fn number_of(value: &Value) -> Result<f64, String> {
    value
        .as_number()
        .ok_or_else(|| "json value is not a number".to_owned())
}

/// The string a value holds, or the failure a mistyped value raises.
pub(crate) fn string_of(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .ok_or_else(|| "json value is not a string".to_owned())
}

/// Writes an identifier as text, empty when unset.
pub(crate) fn guid_text(value: Guid) -> Value {
    Value::String(if value.valid() {
        value.to_text()
    } else {
        String::new()
    })
}

/// Reads an identifier member, unset when absent or empty.
pub(crate) fn read_guid(parent: &Value, key: &str) -> Result<Guid, String> {
    let text = parent.string_or_empty(key);
    if text.is_empty() {
        return Ok(Guid::NONE);
    }
    Guid::from_text(text).ok_or_else(|| format!("malformed identifier {text}"))
}

/// Writes floats as a JSON array.
pub(crate) fn numbers(values: &[f32]) -> Value {
    Value::Array(
        values
            .iter()
            .map(|&n| Value::Number(f64::from(n)))
            .collect(),
    )
}

/// Reads up to `COUNT` floats from an array, zero where it is short or absent.
pub(crate) fn read_numbers<const COUNT: usize>(
    value: Option<&Value>,
) -> Result<[f32; COUNT], String> {
    let mut result = [0.0; COUNT];
    if let Some(array) = value.filter(|candidate| candidate.is_array()) {
        for (slot, item) in result.iter_mut().zip(array.items()) {
            *slot = number_of(item)? as f32;
        }
    }
    Ok(result)
}

/// Writes a vector.
pub(crate) fn write_vec3(value: Vec3) -> Value {
    numbers(&value.to_array())
}

/// Reads a vector.
pub(crate) fn read_vec3(value: Option<&Value>) -> Result<Vec3, String> {
    read_numbers::<3>(value).map(Vec3::from_array)
}

/// Writes a colour.
pub(crate) fn write_color(value: Color) -> Value {
    numbers(&[value.r, value.g, value.b])
}

/// Reads a colour.
pub(crate) fn read_color(value: Option<&Value>) -> Result<Color, String> {
    let [r, g, b] = read_numbers::<3>(value)?;
    Ok(Color::new(r, g, b))
}

/// Writes a quaternion.
pub(crate) fn write_quat(value: Quat) -> Value {
    numbers(&value.to_array())
}

/// Reads a quaternion.
pub(crate) fn read_quat(value: Option<&Value>) -> Result<Quat, String> {
    read_numbers::<4>(value).map(Quat::from_array)
}

/// Writes a transform.
pub(crate) fn write_transform(value: &Transform) -> Value {
    let basis = [value.basis.x, value.basis.y, value.basis.z].map(Vec3::to_array);
    let mut result = Value::object();
    result.set("basis", numbers(basis.as_flattened()));
    result.set("origin", write_vec3(value.origin));
    result
}

/// Reads a transform; the identity when absent.
pub(crate) fn read_transform(value: Option<&Value>) -> Result<Transform, String> {
    let Some(value) = value else {
        return Ok(Transform::IDENTITY);
    };
    let [a, b, c, d, e, f, g, h, i] = read_numbers::<9>(value.find("basis"))?;
    Ok(Transform {
        basis: Basis::new(Vec3::new(a, b, c), Vec3::new(d, e, f), Vec3::new(g, h, i)),
        origin: read_vec3(value.find("origin"))?,
    })
}

/// Writes an asset reference.
pub(crate) fn write_asset_reference(value: &AssetReference) -> Value {
    let mut result = Value::object();
    result.set("asset", guid_text(value.asset));
    result.set("path", Value::text(value.last_known_path.as_str()));
    result
}

/// Reads an asset reference.
pub(crate) fn read_asset_reference(value: Option<&Value>) -> Result<AssetReference, String> {
    let Some(value) = value else {
        return Ok(AssetReference::default());
    };
    Ok(AssetReference {
        asset: read_guid(value, "asset")?,
        last_known_path: value.string_or_empty("path").to_owned(),
    })
}

/// Writes an entity reference.
pub(crate) fn write_entity_reference(value: &EntityReference) -> Value {
    let mut result = Value::object();
    result.set(
        "instances",
        Value::Array(value.instances.iter().map(|&id| guid_text(id)).collect()),
    );
    result.set("entity", guid_text(value.entity));
    result
}

/// Reads an entity reference; malformed instance identifiers are skipped.
pub(crate) fn read_entity_reference(value: Option<&Value>) -> Result<EntityReference, String> {
    let Some(value) = value else {
        return Ok(EntityReference::default());
    };
    let mut result = EntityReference::default();
    if let Some(instances) = value.find("instances").filter(|found| found.is_array()) {
        for item in instances.items() {
            if let Some(id) = Guid::from_text(string_of(item)?) {
                result.instances.push(id);
            }
        }
    }
    result.entity = read_guid(value, "entity")?;
    Ok(result)
}

/// Encodes only the value part of a property value according to its type.
fn write_property_body(value: &PropertyValue) -> Value {
    match value.kind {
        PropertyType::Bool => Value::Bool(value.boolean),
        PropertyType::Int => Value::Number(value.integer as f64),
        PropertyType::Float => Value::Number(f64::from(value.number)),
        PropertyType::String | PropertyType::Enum => Value::text(value.text.as_str()),
        PropertyType::Vec3 => write_vec3(value.vector),
        PropertyType::Color => write_color(value.color),
        PropertyType::Rotation => write_quat(value.rotation),
        PropertyType::Transform => write_transform(&value.transform),
        PropertyType::AssetRef => write_asset_reference(&value.asset),
        PropertyType::EntityRef => write_entity_reference(&value.entity),
        PropertyType::ComponentRef => {
            let mut result = write_entity_reference(&value.entity);
            result.set("component", guid_text(value.component));
            result
        }
        PropertyType::Array => Value::Array(value.items.iter().map(write_property_value).collect()),
    }
}

/// Writes a typed property value as an object holding its type key and body.
pub(crate) fn write_property_value(value: &PropertyValue) -> Value {
    let mut result = Value::object();
    result.set("type", Value::text(value.kind.key()));
    result.set("value", write_property_body(value));
    result
}

/// Reads a typed property value written by [`write_property_value`].
pub(crate) fn read_property_value(source: &Value) -> Result<PropertyValue, String> {
    let key = source.string_or("type", "bool");
    let kind = PropertyType::from_key(key).ok_or_else(|| format!("unknown property type {key}"))?;
    let mut result = PropertyValue::of_kind(kind);
    let Some(body) = source.find("value") else {
        return Ok(result);
    };
    match kind {
        PropertyType::Bool => result.boolean = body.as_bool().unwrap_or(false),
        PropertyType::Int => result.integer = number_of(body)? as i64,
        PropertyType::Float => result.number = number_of(body)? as f32,
        PropertyType::String | PropertyType::Enum => result.text = string_of(body)?.to_owned(),
        PropertyType::Vec3 => result.vector = read_vec3(Some(body))?,
        PropertyType::Color => result.color = read_color(Some(body))?,
        PropertyType::Rotation => result.rotation = read_quat(Some(body))?,
        PropertyType::Transform => result.transform = read_transform(Some(body))?,
        PropertyType::AssetRef => result.asset = read_asset_reference(Some(body))?,
        PropertyType::EntityRef => result.entity = read_entity_reference(Some(body))?,
        PropertyType::ComponentRef => {
            result.entity = read_entity_reference(Some(body))?;
            result.component = read_guid(body, "component")?;
        }
        PropertyType::Array => {
            for item in body.items() {
                result.items.push(read_property_value(item)?);
            }
        }
    }
    Ok(result)
}
