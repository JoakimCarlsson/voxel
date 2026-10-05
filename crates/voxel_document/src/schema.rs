//! The data half of a registered component type, and the rules documents are
//! checked against: schema versions, property types, requirements and conflicts.

use std::collections::HashSet;

use crate::guid::Guid;
use crate::ops::MAX_DEPTH;
use crate::property::{PropertyType, PropertyValue};
use crate::records::{ComponentRecord, EntityDocument, EntityRecord};

/// One option of an enum property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnumOption {
    /// The serialised key.
    pub key: String,
    /// The display label.
    pub label: String,
}

/// The description of one property of a component type.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertySchema {
    /// The property key.
    pub key: String,
    /// The display label.
    pub label: String,
    /// The type of the value.
    pub kind: PropertyType,
    /// The value a new component starts with.
    pub default_value: PropertyValue,
    /// The options of an enum.
    pub options: Vec<EnumOption>,
    /// The type of the elements of an array.
    pub element_type: PropertyType,
    /// The most elements an array may hold; zero for no limit.
    pub max_items: u32,
    /// The least value of a number.
    pub minimum: f32,
    /// The greatest value of a number.
    pub maximum: f32,
    /// The editing step of a number.
    pub step: f32,
}

impl Default for PropertySchema {
    /// A float property with the engine's default editing step.
    fn default() -> Self {
        Self {
            key: String::new(),
            label: String::new(),
            kind: PropertyType::Float,
            default_value: PropertyValue::default(),
            options: Vec::new(),
            element_type: PropertyType::Float,
            max_items: 0,
            minimum: 0.0,
            maximum: 0.0,
            step: 0.01,
        }
    }
}

/// Where a component type comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ComponentSource {
    /// Registered by the engine.
    #[default]
    Engine = 0,
    /// Registered by a game.
    Game = 1,
}

/// The description of a component type.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentSchema {
    /// The registered type key.
    pub key: String,
    /// The display label.
    pub label: String,
    /// The category the editor files it under.
    pub category: String,
    /// The version properties are written against.
    pub schema_version: u32,
    /// Who registered the type.
    pub source: ComponentSource,
    /// Whether an entity may hold several.
    pub allow_multiple: bool,
    /// Whether the editor may remove it.
    pub removable: bool,
    /// Types the same entity must also hold.
    pub required_types: Vec<String>,
    /// Types the same entity must not hold.
    pub conflicting_types: Vec<String>,
    /// The properties in display order.
    pub properties: Vec<PropertySchema>,
}

impl Default for ComponentSchema {
    /// An engine type at schema version one that may be removed.
    fn default() -> Self {
        Self {
            key: String::new(),
            label: String::new(),
            category: String::new(),
            schema_version: 1,
            source: ComponentSource::Engine,
            allow_multiple: false,
            removable: true,
            required_types: Vec::new(),
            conflicting_types: Vec::new(),
            properties: Vec::new(),
        }
    }
}

impl ComponentSchema {
    /// The description of a property.
    pub fn find_property(&self, key: &str) -> Option<&PropertySchema> {
        self.properties.iter().find(|property| property.key == key)
    }
}

/// The component types an authoring session knows.
#[derive(Clone, Debug, Default)]
pub struct SchemaSet {
    /// The types in registration order.
    pub types: Vec<ComponentSchema>,
}

impl SchemaSet {
    /// The description of a type.
    pub fn find(&self, key: &str) -> Option<&ComponentSchema> {
        self.types.iter().find(|schema| schema.key == key)
    }

    /// A short digest of the types a document is written against: keys, versions,
    /// multiplicity, property keys and types and enum options, independent of
    /// registration order.
    pub fn fingerprint(&self) -> String {
        let mut lines: Vec<String> = self
            .types
            .iter()
            .map(|schema| {
                let mut line = format!(
                    "{}:{}:{}",
                    schema.key,
                    schema.schema_version,
                    if schema.allow_multiple { "m" } else { "s" }
                );
                for property in &schema.properties {
                    line.push_str(&format!("|{}={}", property.key, property.kind.key()));
                    for option in &property.options {
                        line.push(',');
                        line.push_str(&option.key);
                    }
                }
                line
            })
            .collect();
        lines.sort();
        hex_digest(lines.iter().map(String::as_str))
    }
}

/// The FNV-1a digest of lines, each followed by a newline, as 16 hexadecimal digits.
pub(crate) fn hex_digest<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut hash = FNV_OFFSET;
    for line in lines {
        for byte in line.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        hash ^= u64::from(b'\n');
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

/// The FNV-1a offset basis.
pub(crate) const FNV_OFFSET: u64 = 1_469_598_103_934_665_603;
/// The FNV-1a prime.
pub(crate) const FNV_PRIME: u64 = 1_099_511_628_211;

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Severity {
    /// The document loads; the data is inert or ignored.
    Warning = 0,
    /// The document breaks a rule.
    #[default]
    Error = 1,
}

/// A problem found in a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagnostic {
    /// How serious the problem is.
    pub severity: Severity,
    /// What is wrong.
    pub message: String,
    /// The entity concerned, unset when none.
    pub entity: Guid,
    /// The component concerned, unset when none.
    pub component: Guid,
}

/// Checks one component against its registered type.
fn validate_component(
    entity: &EntityRecord,
    component: &ComponentRecord,
    set: &SchemaSet,
    out: &mut Vec<Diagnostic>,
) {
    let report = |severity: Severity, message: String| Diagnostic {
        severity,
        message,
        entity: entity.id,
        component: component.id,
    };
    let Some(schema) = set.find(&component.kind) else {
        out.push(report(
            Severity::Warning,
            format!(
                "component type {} is unavailable; its data is preserved but inert",
                component.kind
            ),
        ));
        return;
    };
    if schema.schema_version != component.schema_version {
        out.push(report(
            Severity::Error,
            format!(
                "component {} has schema version {} but {} is required",
                component.kind, component.schema_version, schema.schema_version
            ),
        ));
    }
    for entry in &component.properties {
        match schema.find_property(&entry.key) {
            None => out.push(report(
                Severity::Warning,
                format!("property {} is not part of {}", entry.key, component.kind),
            )),
            Some(property) if property.kind != entry.value.kind => out.push(report(
                Severity::Error,
                format!(
                    "property {} of {} has the wrong value type",
                    entry.key, component.kind
                ),
            )),
            Some(_) => {}
        }
    }
    for required in &schema.required_types {
        if entity.find_component(required).is_none() {
            out.push(report(
                Severity::Error,
                format!("{} requires {required} on the same entity", component.kind),
            ));
        }
    }
    for conflict in &schema.conflicting_types {
        if entity.find_component(conflict).is_some() {
            out.push(report(
                Severity::Error,
                format!("{} cannot be combined with {conflict}", component.kind),
            ));
        }
    }
}

/// Checks a document: identifiers, parents, cycles, prefab references and every
/// component against its registered type.
pub fn validate_document(document: &EntityDocument, set: &SchemaSet) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut seen: HashSet<Guid> = HashSet::new();
    let mut claim = |id: Guid, what: String, owner: Guid, out: &mut Vec<Diagnostic>| {
        if !id.valid() {
            out.push(Diagnostic {
                severity: Severity::Error,
                message: format!("{what} has no identifier"),
                entity: owner,
                component: Guid::NONE,
            });
        } else if !seen.insert(id) {
            out.push(Diagnostic {
                severity: Severity::Error,
                message: format!("{what} reuses identifier {}", id.to_text()),
                entity: owner,
                component: Guid::NONE,
            });
        }
    };
    for entity in &document.entities {
        claim(
            entity.id,
            format!("entity {}", entity.name),
            entity.id,
            &mut out,
        );
        for component in &entity.components {
            claim(
                component.id,
                format!("component {}", component.kind),
                entity.id,
                &mut out,
            );
        }
    }
    for instance in &document.instances {
        claim(
            instance.id,
            format!("prefab instance {}", instance.name),
            instance.id,
            &mut out,
        );
    }
    let entity_diagnostic = |entity: &EntityRecord, message: String| Diagnostic {
        severity: Severity::Error,
        message,
        entity: entity.id,
        component: Guid::NONE,
    };
    for entity in &document.entities {
        if entity.parent.valid() && !document.has_node(entity.parent) {
            out.push(entity_diagnostic(
                entity,
                format!("entity {} has a missing parent", entity.name),
            ));
        }
        if document.node_depth(entity.id) >= MAX_DEPTH {
            out.push(entity_diagnostic(
                entity,
                format!("entity {} is part of a parent cycle", entity.name),
            ));
        }
        for component in &entity.components {
            validate_component(entity, component, set, &mut out);
        }
    }
    for instance in &document.instances {
        if instance.parent.valid() && !document.has_node(instance.parent) {
            out.push(Diagnostic {
                severity: Severity::Error,
                message: format!("prefab instance {} has a missing parent", instance.name),
                entity: instance.id,
                component: Guid::NONE,
            });
        }
        if !instance.prefab.asset.valid() {
            out.push(Diagnostic {
                severity: Severity::Error,
                message: format!(
                    "prefab instance {} does not reference a prefab asset",
                    instance.name
                ),
                entity: instance.id,
                component: Guid::NONE,
            });
        }
    }
    out
}

/// Whether any diagnostic is an error.
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}
