//! The component types a game exports for the editor, as a JSON document.

use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::json::{self, Value};
use crate::property::PropertyType;
use crate::property_json::{read_property_value, string_of, write_property_value};
use crate::schema::{
    ComponentSchema, ComponentSource, EnumOption, FNV_OFFSET, FNV_PRIME, PropertySchema,
};

/// The protocol version a game schema is written at and read at.
pub const SCHEMA_PROTOCOL_VERSION: u32 = 1;
/// The format name stored in a game schema.
const FORMAT: &str = "voxel.game_schema";

/// The component types a game exports.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSchema {
    /// The protocol version of the document.
    pub protocol_version: u32,
    /// The identity of the executable that exported it.
    pub build_id: String,
    /// The digest of the registry the types came from.
    pub fingerprint: String,
    /// The exported types.
    pub types: Vec<ComponentSchema>,
}

impl Default for GameSchema {
    /// An empty schema at the current protocol version.
    fn default() -> Self {
        Self {
            protocol_version: SCHEMA_PROTOCOL_VERSION,
            build_id: String::new(),
            fingerprint: String::new(),
            types: Vec::new(),
        }
    }
}

/// Writes strings as a JSON array.
fn strings(values: &[String]) -> Value {
    Value::Array(
        values
            .iter()
            .map(|value| Value::text(value.as_str()))
            .collect(),
    )
}

/// Reads a JSON array of strings; empty when absent or not an array.
fn read_strings(value: Option<&Value>) -> Result<Vec<String>, String> {
    let Some(value) = value.filter(|found| found.is_array()) else {
        return Ok(Vec::new());
    };
    value
        .items()
        .iter()
        .map(|item| string_of(item).map(str::to_owned))
        .collect()
}

/// Writes a property description.
fn write_property(property: &PropertySchema) -> Value {
    let options = property
        .options
        .iter()
        .map(|option| {
            let mut entry = Value::object();
            entry.set("key", Value::text(option.key.as_str()));
            entry.set("label", Value::text(option.label.as_str()));
            entry
        })
        .collect();
    let mut result = Value::object();
    result.set("key", Value::text(property.key.as_str()));
    result.set("label", Value::text(property.label.as_str()));
    result.set("type", Value::text(property.kind.key()));
    result.set("default", write_property_value(&property.default_value));
    result.set("options", Value::Array(options));
    result.set("element_type", Value::text(property.element_type.key()));
    result.set("max_items", Value::Number(f64::from(property.max_items)));
    result.set("minimum", Value::Number(f64::from(property.minimum)));
    result.set("maximum", Value::Number(f64::from(property.maximum)));
    result.set("step", Value::Number(f64::from(property.step)));
    result
}

/// The property type a key names.
fn property_kind(key: &str) -> Result<PropertyType, String> {
    PropertyType::from_key(key).ok_or_else(|| format!("unknown property type {key}"))
}

/// Reads a property description, defaulting absent members.
fn read_property(source: &Value) -> Result<PropertySchema, String> {
    let mut property = PropertySchema {
        key: source.string_or_empty("key").to_owned(),
        label: source.string_or_empty("label").to_owned(),
        kind: property_kind(source.string_or("type", "float"))?,
        ..PropertySchema::default()
    };
    if let Some(value) = source.find("default") {
        property.default_value = read_property_value(value)?;
    }
    if let Some(options) = source.find("options").filter(|found| found.is_array()) {
        for option in options.items() {
            property.options.push(EnumOption {
                key: option.string_or_empty("key").to_owned(),
                label: option.string_or_empty("label").to_owned(),
            });
        }
    }
    property.element_type = property_kind(source.string_or("element_type", "float"))?;
    property.max_items = source.number_or("max_items", 0.0) as u32;
    property.minimum = source.number_or("minimum", 0.0) as f32;
    property.maximum = source.number_or("maximum", 0.0) as f32;
    property.step = source.number_or("step", 0.01) as f32;
    Ok(property)
}

/// Writes a component type.
fn write_type(schema: &ComponentSchema) -> Value {
    let mut result = Value::object();
    result.set("key", Value::text(schema.key.as_str()));
    result.set("label", Value::text(schema.label.as_str()));
    result.set("category", Value::text(schema.category.as_str()));
    result.set(
        "schema_version",
        Value::Number(f64::from(schema.schema_version)),
    );
    result.set("allow_multiple", Value::Bool(schema.allow_multiple));
    result.set("removable", Value::Bool(schema.removable));
    result.set("requires", strings(&schema.required_types));
    result.set("conflicts", strings(&schema.conflicting_types));
    result.set(
        "properties",
        Value::Array(schema.properties.iter().map(write_property).collect()),
    );
    result
}

/// Reads a component type, marking it as game sourced.
fn read_type(source: &Value) -> Result<ComponentSchema, String> {
    let mut schema = ComponentSchema {
        key: source.string_or_empty("key").to_owned(),
        label: source.string_or_empty("label").to_owned(),
        category: source.string_or("category", "Behaviour").to_owned(),
        schema_version: source.number_or("schema_version", 1.0) as u32,
        source: ComponentSource::Game,
        allow_multiple: source.bool_or("allow_multiple", false),
        removable: source.bool_or("removable", true),
        required_types: read_strings(source.find("requires"))?,
        conflicting_types: read_strings(source.find("conflicts"))?,
        properties: Vec::new(),
    };
    if let Some(properties) = source.find("properties").filter(|found| found.is_array()) {
        for property in properties.items() {
            schema.properties.push(read_property(property)?);
        }
    }
    Ok(schema)
}

/// Serialises a game schema.
pub fn write_game_schema(schema: &GameSchema) -> String {
    let mut document = Value::object();
    document.set("format", Value::text(FORMAT));
    document.set(
        "protocol_version",
        Value::Number(f64::from(schema.protocol_version)),
    );
    document.set("build_id", Value::text(schema.build_id.as_str()));
    document.set("fingerprint", Value::text(schema.fingerprint.as_str()));
    document.set(
        "types",
        Value::Array(schema.types.iter().map(write_type).collect()),
    );
    json::write(&document)
}

/// Parses a game schema.
pub fn read_game_schema(source: &str) -> Result<GameSchema, String> {
    let document = json::parse(source)?;
    if document.string_or_empty("format") != FORMAT {
        return Err("not a game schema document".to_owned());
    }
    let protocol_version = document.number_or("protocol_version", 0.0) as u32;
    if protocol_version != SCHEMA_PROTOCOL_VERSION {
        return Err(format!(
            "game schema protocol version {protocol_version} is not supported; version {SCHEMA_PROTOCOL_VERSION} is required"
        ));
    }
    let mut schema = GameSchema {
        protocol_version,
        build_id: document.string_or_empty("build_id").to_owned(),
        fingerprint: document.string_or_empty("fingerprint").to_owned(),
        types: Vec::new(),
    };
    if let Some(types) = document.find("types").filter(|found| found.is_array()) {
        for entry in types.items() {
            schema.types.push(read_type(entry)?);
        }
    }
    Ok(schema)
}

/// The modification time of a file in the ticks of the C++ standard library's
/// file clock: nanoseconds since 2174 on Linux, where libstdc++ counts from
/// then, 100 nanosecond ticks since 1601 on Windows and nanoseconds since 1970
/// elsewhere, so that identities already written stay valid.
fn file_clock_ticks(unix_nanoseconds: i128) -> i128 {
    if cfg!(windows) {
        unix_nanoseconds / 100 + 116_444_736_000_000_000
    } else if cfg!(target_os = "linux") {
        unix_nanoseconds - 6_437_664_000_i128 * 1_000_000_000
    } else {
        unix_nanoseconds
    }
}

/// A digest of an executable's size and modification time; empty when either is
/// unavailable.
pub fn executable_identity(executable: &Path) -> String {
    let Ok(metadata) = std::fs::metadata(executable) else {
        return String::new();
    };
    let Ok(written) = metadata.modified() else {
        return String::new();
    };
    let unix_nanoseconds = match written.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i128::try_from(elapsed.as_nanos()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
    };
    let ticks = file_clock_ticks(unix_nanoseconds);
    let mut hash = FNV_OFFSET;
    let mut mix = |value: u64| {
        for shift in (0..64).step_by(8) {
            hash ^= (value >> shift) & 0xFF;
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    mix(metadata.len());
    mix(i64::try_from(ticks).unwrap_or(i64::MAX) as u64);
    format!("{hash:016x}")
}
