//! Typed reads of the properties of a component record, with the fallback of
//! the C++ engine when a property is missing or of another type.

use voxel_document::{AssetReference, Color, ComponentRecord, PropertyType, PropertyValue};
use voxel_math::Vec3;

/// The value of a property, when the record has it.
pub fn property_of<'a>(record: &'a ComponentRecord, key: &str) -> Option<&'a PropertyValue> {
    record
        .properties
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| &entry.value)
}

/// A boolean property.
pub fn property_bool(record: &ComponentRecord, key: &str, fallback: bool) -> bool {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::Bool)
        .map_or(fallback, |value| value.boolean)
}

/// An integer property.
pub fn property_int(record: &ComponentRecord, key: &str, fallback: i64) -> i64 {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::Int)
        .map_or(fallback, |value| value.integer)
}

/// A float property.
pub fn property_float(record: &ComponentRecord, key: &str, fallback: f32) -> f32 {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::Float)
        .map_or(fallback, |value| value.number)
}

/// A string or enumeration property.
pub fn property_string(record: &ComponentRecord, key: &str, fallback: &str) -> String {
    property_of(record, key)
        .filter(|value| matches!(value.kind, PropertyType::String | PropertyType::Enum))
        .map_or_else(|| fallback.to_owned(), |value| value.text.clone())
}

/// A vector property.
pub fn property_vec3(record: &ComponentRecord, key: &str, fallback: Vec3) -> Vec3 {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::Vec3)
        .map_or(fallback, |value| value.vector)
}

/// A colour property.
pub fn property_color(record: &ComponentRecord, key: &str, fallback: Color) -> Color {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::Color)
        .map_or(fallback, |value| value.color)
}

/// An asset reference property; empty when missing.
pub fn property_asset(record: &ComponentRecord, key: &str) -> AssetReference {
    property_of(record, key)
        .filter(|value| value.kind == PropertyType::AssetRef)
        .map_or_else(AssetReference::default, |value| value.asset.clone())
}
