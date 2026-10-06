//! The diagnostics of a document: its structure and components, and the audio,
//! animation and particle rules of the engine's authored components.

use voxel_authoring::registry::Registry;
use voxel_document::builtin_schema::{
    ANIMATION_PLAYER, AUDIO_LISTENER, AUDIO_SOURCE, AUDIO_ZONE, PARTICLE_EMITTER,
};
use voxel_document::{
    AssetReference, ComponentRecord, Diagnostic, EntityDocument, Guid, PropertyType, PropertyValue,
    Severity, validate_document,
};
use voxel_math::Vec3;

use crate::command::format_address;
use crate::output::Value;

/// The buses an audio source may route to.
const AUDIO_BUSES: [&str; 5] = ["master", "music", "effects", "ambient", "ui"];

/// The value of a property of a component, when it has one.
pub fn property_of<'a>(component: &'a ComponentRecord, key: &str) -> Option<&'a PropertyValue> {
    component
        .properties
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| &entry.value)
}

/// A boolean property, or the fallback when it is missing or of another type.
fn property_bool(component: &ComponentRecord, key: &str, fallback: bool) -> bool {
    property_of(component, key)
        .filter(|value| value.kind == PropertyType::Bool)
        .map_or(fallback, |value| value.boolean)
}

/// A float property, or the fallback when it is missing or of another type.
fn property_float(component: &ComponentRecord, key: &str, fallback: f32) -> f32 {
    property_of(component, key)
        .filter(|value| value.kind == PropertyType::Float)
        .map_or(fallback, |value| value.number)
}

/// A string or enum property, or the fallback when it is missing or of another
/// type.
fn property_string(component: &ComponentRecord, key: &str, fallback: &str) -> String {
    property_of(component, key)
        .filter(|value| matches!(value.kind, PropertyType::String | PropertyType::Enum))
        .map_or_else(|| fallback.to_owned(), |value| value.text.clone())
}

/// A vector property, or the fallback when it is missing or of another type.
fn property_vec3(component: &ComponentRecord, key: &str, fallback: Vec3) -> Vec3 {
    property_of(component, key)
        .filter(|value| value.kind == PropertyType::Vec3)
        .map_or(fallback, |value| value.vector)
}

/// An asset property, empty when it is missing or of another type.
fn property_asset(component: &ComponentRecord, key: &str) -> AssetReference {
    property_of(component, key)
        .filter(|value| value.kind == PropertyType::AssetRef)
        .map_or_else(AssetReference::default, |value| value.asset.clone())
}

/// Builds a diagnostic about a component.
fn report(
    severity: Severity,
    message: String,
    entity: Guid,
    component: &ComponentRecord,
) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        entity,
        component: component.id,
    }
}

/// The distance, cone and bus rules of an audio source.
fn check_audio_source(
    out: &mut Vec<Diagnostic>,
    name: &str,
    entity: Guid,
    component: &ComponentRecord,
) {
    let minimum = property_float(component, "minimum_distance", 1.0);
    let maximum = property_float(component, "maximum_distance", 100.0);
    if minimum <= 0.0 || maximum < minimum {
        out.push(report(
            Severity::Error,
            format!("audio source {name} has an inverted or non-positive distance range"),
            entity,
            component,
        ));
    }
    let inner = property_float(component, "cone_inner_degrees", 360.0);
    let outer = property_float(component, "cone_outer_degrees", 360.0);
    if inner < 0.0 || outer < inner || outer > 360.0 {
        out.push(report(
            Severity::Error,
            format!("audio source {name} has an invalid cone range"),
            entity,
            component,
        ));
    }
    let bus = property_string(component, "bus", "");
    if !bus.is_empty() && !AUDIO_BUSES.contains(&bus.as_str()) {
        out.push(report(
            Severity::Error,
            format!("audio source {name} routes to unknown bus {bus}"),
            entity,
            component,
        ));
    }
}

/// The audio rules of a document: source ranges and buses, zone extents and a
/// single active listener.
fn audio_diagnostics(document: &EntityDocument, registry: &Registry) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut listeners = Vec::new();
    for entity in &document.entities {
        for component in &entity.components {
            if component.kind == AUDIO_LISTENER {
                if component.enabled && entity.active && property_bool(component, "active", true) {
                    listeners.push(entity.id);
                }
                continue;
            }
            if component.kind == AUDIO_SOURCE {
                check_audio_source(&mut out, &entity.name, entity.id, component);
                continue;
            }
            if component.kind != AUDIO_ZONE {
                continue;
            }
            let half = property_vec3(component, "half_extents", Vec3::new(2.0, 2.0, 2.0));
            if half.x < 0.0 || half.y < 0.0 || half.z < 0.0 {
                out.push(report(
                    Severity::Error,
                    format!("audio zone {} has negative half extents", entity.name),
                    entity.id,
                    component,
                ));
            }
        }
    }
    if registry.find(AUDIO_LISTENER).is_some() && listeners.len() > 1 {
        for entity in listeners {
            out.push(Diagnostic {
                severity: Severity::Error,
                message: "more than one audio listener is active in this document".to_owned(),
                entity,
                component: Guid::NONE,
            });
        }
    }
    out
}

/// The animation rules of a document: empty clip slots, autoplay without clips
/// and a speed of zero.
fn animation_diagnostics(document: &EntityDocument, registry: &Registry) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if registry.find(ANIMATION_PLAYER).is_none() {
        return out;
    }
    for entity in &document.entities {
        for component in &entity.components {
            if component.kind != ANIMATION_PLAYER {
                continue;
            }
            let clips = property_of(component, "clips").map_or(&[][..], |value| &value.items[..]);
            let mut named = 0_usize;
            for clip in clips {
                if clip.asset.asset.valid() {
                    named += 1;
                    continue;
                }
                out.push(report(
                    Severity::Warning,
                    format!("{} has an animation clip slot with no clip", entity.name),
                    entity.id,
                    component,
                ));
            }
            if !property_string(component, "autoplay", "").is_empty() && named == 0 {
                out.push(report(
                    Severity::Error,
                    format!("{} autoplays an animation but has no clips", entity.name),
                    entity.id,
                    component,
                ));
            }
            if property_float(component, "speed", 1.0) == 0.0 {
                out.push(report(
                    Severity::Warning,
                    format!("{} has an animation speed of zero", entity.name),
                    entity.id,
                    component,
                ));
            }
        }
    }
    out
}

/// The particle rules of a document: an emitter without an effect, and speed or
/// amount scales of zero.
fn particle_diagnostics(document: &EntityDocument, registry: &Registry) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if registry.find(PARTICLE_EMITTER).is_none() {
        return out;
    }
    for entity in &document.entities {
        for component in &entity.components {
            if component.kind != PARTICLE_EMITTER {
                continue;
            }
            if !property_asset(component, "effect").asset.valid() {
                out.push(report(
                    Severity::Warning,
                    format!("{} has a particle emitter with no effect", entity.name),
                    entity.id,
                    component,
                ));
            }
            if property_float(component, "speed_scale", 1.0) <= 0.0 {
                out.push(report(
                    Severity::Warning,
                    format!("{} has a particle speed scale of zero", entity.name),
                    entity.id,
                    component,
                ));
            }
            if property_float(component, "amount_ratio", 1.0) <= 0.0 {
                out.push(report(
                    Severity::Warning,
                    format!(
                        "{} emits no particles: its amount ratio is zero",
                        entity.name
                    ),
                    entity.id,
                    component,
                ));
            }
        }
    }
    out
}

/// Every diagnostic of a document: structure and components, then audio,
/// animation and particles.
pub fn document_diagnostics(document: &EntityDocument, registry: &Registry) -> Vec<Diagnostic> {
    let mut problems = validate_document(document, registry.schema_set());
    problems.extend(audio_diagnostics(document, registry));
    problems.extend(animation_diagnostics(document, registry));
    problems.extend(particle_diagnostics(document, registry));
    problems
}

/// The severity key of a diagnostic.
pub const fn severity_key(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

/// The address a diagnostic is about: its entity, or the document.
pub fn diagnostic_address(relative: &str, problem: &Diagnostic) -> String {
    if problem.entity.valid() {
        format_address(relative, problem.entity, Guid::NONE)
    } else {
        relative.to_owned()
    }
}

/// The rows of a document's diagnostics with severity, message, address and
/// component.
pub fn diagnostic_rows(document: &EntityDocument, relative: &str, registry: &Registry) -> Value {
    let mut out = Value::array();
    for problem in document_diagnostics(document, registry) {
        let mut row = Value::object();
        row.set("severity", severity_key(problem.severity));
        row.set("message", problem.message.as_str());
        row.set("address", diagnostic_address(relative, &problem));
        row.set(
            "component",
            if problem.component.valid() {
                problem.component.to_text()
            } else {
                String::new()
            },
        );
        out.push(row);
    }
    out
}
