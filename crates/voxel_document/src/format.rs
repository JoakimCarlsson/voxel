//! The versioned JSON files of the authored data: `.scene`, `.prefab` and `.ui`.

use crate::guid::Guid;
use crate::json::{self, Value};
use crate::property::PropertyEntry;
use crate::property_json::{
    guid_text, read_asset_reference, read_guid, read_property_value, read_transform, string_of,
    write_asset_reference, write_property_value, write_transform,
};
use crate::records::{
    ComponentRecord, EntityDocument, EntityRecord, PrefabInstanceRecord, PropertyOverride,
};
use crate::settings::{SceneSettings, read_scene_settings, write_scene_settings};

/// The version every scene file is written at and read at.
pub const SCENE_FORMAT_VERSION: u32 = 1;
/// The version every prefab file is written at and read at.
pub const PREFAB_FORMAT_VERSION: u32 = 1;
/// The version every interface file is written at and read at.
pub const UI_FORMAT_VERSION: u32 = 1;

/// Which of the three document formats a file uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FormatKind {
    /// A `.scene` file.
    Scene = 0,
    /// A `.prefab` file.
    Prefab = 1,
    /// A `.ui` file.
    Ui = 2,
}

impl FormatKind {
    /// The format name stored in the file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Scene => "voxel.scene",
            Self::Prefab => "voxel.prefab",
            Self::Ui => "voxel.ui",
        }
    }

    /// The version the format is read and written at.
    pub const fn version(self) -> u32 {
        match self {
            Self::Scene => SCENE_FORMAT_VERSION,
            Self::Prefab => PREFAB_FORMAT_VERSION,
            Self::Ui => UI_FORMAT_VERSION,
        }
    }

    /// The format a wire code names.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Scene),
            1 => Some(Self::Prefab),
            2 => Some(Self::Ui),
            _ => None,
        }
    }
}

/// A scene file: its identity, entities and settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneAsset {
    /// The asset identity from the sidecar.
    pub id: Guid,
    /// The entities and prefab instances.
    pub content: EntityDocument,
    /// The scene settings.
    pub settings: SceneSettings,
}

/// A prefab or interface file: its identity and entities.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityAsset {
    /// The asset identity from the sidecar.
    pub id: Guid,
    /// The entities and prefab instances.
    pub content: EntityDocument,
}

/// Writes a component record.
fn write_component(component: &ComponentRecord) -> Value {
    let properties = component
        .properties
        .iter()
        .map(|entry| {
            let property = write_property_value(&entry.value);
            let mut ordered = Value::object();
            ordered.set("key", Value::text(entry.key.as_str()));
            ordered.set("type", property.find("type").cloned().unwrap_or_default());
            ordered.set("value", property.find("value").cloned().unwrap_or_default());
            ordered
        })
        .collect();
    let mut result = Value::object();
    result.set("id", guid_text(component.id));
    result.set("type", Value::text(component.kind.as_str()));
    result.set(
        "schema_version",
        Value::Number(f64::from(component.schema_version)),
    );
    result.set("enabled", Value::Bool(component.enabled));
    result.set("properties", Value::Array(properties));
    result
}

/// Reads a component record, defaulting missing fields.
fn read_component(source: &Value) -> Result<ComponentRecord, String> {
    let mut result = ComponentRecord {
        id: read_guid(source, "id")?,
        kind: source.string_or_empty("type").to_owned(),
        schema_version: source.number_or("schema_version", 1.0) as u32,
        enabled: source.bool_or("enabled", true),
        properties: Vec::new(),
    };
    if let Some(properties) = source.find("properties").filter(|found| found.is_array()) {
        for entry in properties.items() {
            result.properties.push(PropertyEntry {
                key: entry.string_or_empty("key").to_owned(),
                value: read_property_value(entry)?,
            });
        }
    }
    Ok(result)
}

/// Writes an entity record.
fn write_entity(entity: &EntityRecord) -> Value {
    let mut result = Value::object();
    result.set("id", guid_text(entity.id));
    result.set("name", Value::text(entity.name.as_str()));
    result.set("parent", guid_text(entity.parent));
    result.set("order", Value::Number(f64::from(entity.order)));
    result.set("active", Value::Bool(entity.active));
    result.set("transform", write_transform(&entity.transform));
    result.set(
        "groups",
        Value::Array(
            entity
                .groups
                .iter()
                .map(|group| Value::text(group.as_str()))
                .collect(),
        ),
    );
    result.set(
        "components",
        Value::Array(entity.components.iter().map(write_component).collect()),
    );
    result
}

/// Reads an entity record, defaulting missing fields.
fn read_entity(source: &Value) -> Result<EntityRecord, String> {
    let mut result = EntityRecord {
        id: read_guid(source, "id")?,
        name: source.string_or_empty("name").to_owned(),
        parent: read_guid(source, "parent")?,
        order: source.number_or("order", 0.0) as i32,
        active: source.bool_or("active", true),
        transform: read_transform(source.find("transform"))?,
        ..EntityRecord::default()
    };
    if let Some(groups) = source.find("groups").filter(|found| found.is_array()) {
        for group in groups.items() {
            result.groups.push(string_of(group)?.to_owned());
        }
    }
    if let Some(components) = source.find("components").filter(|found| found.is_array()) {
        for component in components.items() {
            result.components.push(read_component(component)?);
        }
    }
    Ok(result)
}

/// Writes a prefab property override.
fn write_override(value: &PropertyOverride) -> Value {
    let property = write_property_value(&value.value);
    let mut result = Value::object();
    result.set("entity", guid_text(value.entity));
    result.set("component", guid_text(value.component));
    result.set("property", Value::text(value.property.as_str()));
    result.set("type", property.find("type").cloned().unwrap_or_default());
    result.set("value", property.find("value").cloned().unwrap_or_default());
    result
}

/// Reads a prefab property override.
fn read_override(source: &Value) -> Result<PropertyOverride, String> {
    Ok(PropertyOverride {
        entity: read_guid(source, "entity")?,
        component: read_guid(source, "component")?,
        property: source.string_or_empty("property").to_owned(),
        value: read_property_value(source)?,
    })
}

/// Writes a prefab instance.
fn write_instance(instance: &PrefabInstanceRecord) -> Value {
    let mut result = Value::object();
    result.set("id", guid_text(instance.id));
    result.set("name", Value::text(instance.name.as_str()));
    result.set("parent", guid_text(instance.parent));
    result.set("order", Value::Number(f64::from(instance.order)));
    result.set("active", Value::Bool(instance.active));
    result.set("transform", write_transform(&instance.transform));
    result.set("prefab", write_asset_reference(&instance.prefab));
    result.set(
        "overrides",
        Value::Array(instance.overrides.iter().map(write_override).collect()),
    );
    result
}

/// Reads a prefab instance.
fn read_instance(source: &Value) -> Result<PrefabInstanceRecord, String> {
    let mut result = PrefabInstanceRecord {
        id: read_guid(source, "id")?,
        name: source.string_or_empty("name").to_owned(),
        parent: read_guid(source, "parent")?,
        order: source.number_or("order", 0.0) as i32,
        active: source.bool_or("active", true),
        transform: read_transform(source.find("transform"))?,
        prefab: read_asset_reference(source.find("prefab"))?,
        overrides: Vec::new(),
    };
    if let Some(overrides) = source.find("overrides").filter(|found| found.is_array()) {
        for value in overrides.items() {
            result.overrides.push(read_override(value)?);
        }
    }
    Ok(result)
}

/// Adds the entities and instances of a document to a file object.
fn write_content(document: &mut Value, content: &EntityDocument) {
    document.set(
        "entities",
        Value::Array(content.entities.iter().map(write_entity).collect()),
    );
    document.set(
        "instances",
        Value::Array(content.instances.iter().map(write_instance).collect()),
    );
}

/// Reads the entities and instances of a file object; missing arrays are empty.
fn read_content(source: &Value) -> Result<EntityDocument, String> {
    let mut result = EntityDocument::default();
    if let Some(entities) = source.find("entities").filter(|found| found.is_array()) {
        for entity in entities.items() {
            result.entities.push(read_entity(entity)?);
        }
    }
    if let Some(instances) = source.find("instances").filter(|found| found.is_array()) {
        for instance in instances.items() {
            result.instances.push(read_instance(instance)?);
        }
    }
    Ok(result)
}

/// Starts a file object with its format name and version.
fn start_file(kind: FormatKind) -> Value {
    let mut document = Value::object();
    document.set("format", Value::text(kind.name()));
    document.set("format_version", Value::Number(f64::from(kind.version())));
    document
}

/// Parses a file and checks its format name and version.
fn open_file(source: &str, kind: FormatKind) -> Result<Value, String> {
    let document = json::parse(source)?;
    let found = document.string_or_empty("format");
    if found != kind.name() {
        return Err(format!(
            "not a {} document (found \"{found}\")",
            kind.name()
        ));
    }
    let found_version = document.number_or("format_version", 0.0) as u32;
    if found_version != kind.version() {
        return Err(format!(
            "{} format version {found_version} is not supported; version {} is required",
            kind.name(),
            kind.version()
        ));
    }
    Ok(document)
}

/// Serialises a scene.
pub fn write_scene_text(asset: &SceneAsset) -> String {
    let mut document = start_file(FormatKind::Scene);
    document.set("settings", write_scene_settings(&asset.settings));
    write_content(&mut document, &asset.content);
    json::write(&document)
}

/// Parses a scene; the identity is left unset.
pub fn read_scene_text(source: &str) -> Result<SceneAsset, String> {
    let document = open_file(source, FormatKind::Scene)?;
    let settings = match document.find("settings") {
        Some(found) => read_scene_settings(found)?,
        None => SceneSettings::default(),
    };
    Ok(SceneAsset {
        id: Guid::NONE,
        content: read_content(&document)?,
        settings,
    })
}

/// Serialises a prefab or interface file.
pub fn write_entity_text(kind: FormatKind, asset: &EntityAsset) -> String {
    let mut document = start_file(kind);
    write_content(&mut document, &asset.content);
    json::write(&document)
}

/// Parses a prefab or interface file; the identity is left unset.
pub fn read_entity_text(kind: FormatKind, source: &str) -> Result<EntityAsset, String> {
    let document = open_file(source, kind)?;
    Ok(EntityAsset {
        id: Guid::NONE,
        content: read_content(&document)?,
    })
}
