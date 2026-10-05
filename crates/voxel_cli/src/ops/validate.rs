//! The `validate` command: the whole project's identities, sidecars,
//! references, prefab overrides and the files of each kind.

use std::path::Path;

use voxel_authoring::document::orphaned_overrides;
use voxel_document::{
    EntityDocument, PrefabInstanceRecord, PropertyEntry, PropertyType, SubEmitterMode,
    load_asset_meta, read_audio_text, read_clip_text, read_particle_text, read_text_file,
    validate_audio, validate_clip, validate_particle,
};
use voxel_project::{EntryKind, ProjectTree, is_asset_path};

use super::asset::load_audio_clip;
use super::document_checks::{diagnostic_address, document_diagnostics, severity_key};
use crate::command::{CommandSpec, Context, Invocation, format_address};
use crate::output::{ExitCode, Failure, OpResult, Value, rows, uncaught};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec::new(
        "validate",
        "",
        "The whole project: identities, sidecars, references and overrides",
        validate_project,
    )]
}

/// Appends a finding as a row of severity, message and address.
fn add_problem(
    out: &mut Value,
    severity: &str,
    message: impl Into<String>,
    address: impl Into<String>,
) {
    let mut row = Value::object();
    row.set("severity", severity);
    row.set("message", message.into());
    row.set("address", address.into());
    out.push(row);
}

/// The document and entity a property belongs to, with its component type.
struct PropertySite<'a> {
    /// The document path.
    relative: &'a str,
    /// The entity identity.
    entity: voxel_document::Guid,
    /// The component type key.
    component: &'a str,
}

/// Reports an asset or entity reference that points at nothing.
fn check_property(
    out: &mut Value,
    context: &mut Context,
    document: &EntityDocument,
    site: &PropertySite<'_>,
    entry: &PropertyEntry,
) {
    let value = &entry.value;
    let path = format!("{}.{}", site.component, entry.key);
    let address = format_address(site.relative, site.entity, voxel_document::Guid::NONE);
    if value.kind == PropertyType::AssetRef
        && value.asset.asset.valid()
        && context.assets().path_for(value.asset.asset).is_empty()
    {
        let missing = if value.asset.last_known_path.is_empty() {
            value.asset.asset.to_text()
        } else {
            value.asset.last_known_path.clone()
        };
        add_problem(
            out,
            "error",
            format!("{path} points at a missing asset {missing}"),
            address.as_str(),
        );
    }
    if matches!(
        value.kind,
        PropertyType::EntityRef | PropertyType::ComponentRef
    ) && value.entity.entity.valid()
        && value.entity.instances.is_empty()
        && !document.has_node(value.entity.entity)
    {
        add_problem(
            out,
            "error",
            format!("{path} points at a node this document does not have"),
            address,
        );
    }
}

/// Reports a prefab instance whose prefab is missing or whose overrides no
/// longer match it.
fn check_instance(
    out: &mut Value,
    context: &mut Context,
    relative: &str,
    instance: &PrefabInstanceRecord,
) {
    let address = format_address(relative, instance.id, voxel_document::Guid::NONE);
    let source_path = if instance.prefab.asset.valid() {
        context.assets().path_for(instance.prefab.asset).to_owned()
    } else {
        instance.prefab.last_known_path.clone()
    };
    if source_path.is_empty() {
        add_problem(
            out,
            "error",
            "The prefab instance points at a missing prefab",
            address,
        );
        return;
    }
    let source = match context.document(&source_path) {
        Ok(handle) => context.open_document(handle).document.content().clone(),
        Err(problem) => {
            add_problem(out, "error", problem.message, address);
            return;
        }
    };
    for problem in orphaned_overrides(instance, &source, context.registry().schema_set()) {
        add_problem(
            out,
            "error",
            problem.message,
            format_address(relative, instance.id, problem.value.entity),
        );
    }
}

/// Validates a scene, prefab or interface: structure, domain diagnostics,
/// references and prefab instances.
fn check_document(out: &mut Value, context: &mut Context, relative: &str) {
    let document = match context.document(relative) {
        Ok(handle) => context.open_document(handle).document.content().clone(),
        Err(problem) => {
            add_problem(out, "error", problem.message, relative);
            return;
        }
    };
    for problem in document_diagnostics(&document, context.registry()) {
        add_problem(
            out,
            severity_key(problem.severity),
            problem.message.as_str(),
            diagnostic_address(relative, &problem),
        );
    }
    for entity in &document.entities {
        for record in &entity.components {
            let site = PropertySite {
                relative,
                entity: entity.id,
                component: &record.kind,
            };
            for entry in &record.properties {
                check_property(out, context, &document, &site, entry);
            }
        }
    }
    for instance in &document.instances {
        check_instance(out, context, relative, instance);
    }
}

/// Reports the validation problems of an animation clip file.
fn check_animation_clip(out: &mut Value, absolute: &Path, relative: &str) {
    match read_text_file(absolute).and_then(|text| read_clip_text(&text)) {
        Ok(clip) => {
            for problem in validate_clip(&clip) {
                add_problem(out, "error", problem, relative);
            }
        }
        Err(problem) => add_problem(out, "error", problem, relative),
    }
}

/// Reports the validation problems of a particle effect file and a missing sub
/// emitter effect.
fn check_particle_effect(out: &mut Value, context: &mut Context, absolute: &Path, relative: &str) {
    let effect = match read_text_file(absolute).and_then(|text| read_particle_text(&text)) {
        Ok(effect) => effect,
        Err(problem) => {
            add_problem(out, "error", problem, relative);
            return;
        }
    };
    for problem in validate_particle(&effect) {
        add_problem(out, "error", problem, relative);
    }
    let sub = &effect.sub_emitter.effect;
    if effect.sub_emitter.mode != SubEmitterMode::Disabled
        && sub.asset.valid()
        && context.assets().path_for(sub.asset).is_empty()
    {
        add_problem(
            out,
            "error",
            format!(
                "The sub emitter points at a missing effect {}",
                sub.last_known_path
            ),
            relative,
        );
    }
}

/// Reports the validation problems of an audio resource file and entries with
/// missing clips.
fn check_audio_resource(out: &mut Value, context: &mut Context, absolute: &Path, relative: &str) {
    let asset = match read_text_file(absolute).and_then(|text| read_audio_text(&text)) {
        Ok(asset) => asset,
        Err(problem) => {
            add_problem(out, "error", problem, relative);
            return;
        }
    };
    for problem in validate_audio(&asset) {
        add_problem(out, "error", problem, relative);
    }
    for entry in &asset.entries {
        if entry.clip.asset.valid() && context.assets().path_for(entry.clip.asset).is_empty() {
            add_problem(
                out,
                "error",
                format!(
                    "The selection entry points at a missing clip {}",
                    entry.clip.last_known_path
                ),
                relative,
            );
        }
    }
}

/// Reports an audio clip that cannot be decoded or has no samples.
fn check_audio_clip(out: &mut Value, absolute: &Path, relative: &str) {
    match load_audio_clip(absolute) {
        Ok(clip) => {
            if clip.frames() <= 0 {
                add_problem(out, "warning", "The clip has no samples", relative);
            }
        }
        Err(problem) => add_problem(out, "error", problem, relative),
    }
}

/// Reports assets without a `.meta` sidecar and sidecars whose asset is gone;
/// the reason a sidecar could not be read ends the check.
fn check_sidecars(out: &mut Value, tree: &ProjectTree) -> Result<(), String> {
    for entry in tree.files() {
        let absolute = tree.root().join(&entry.relative);
        if is_asset_path(&absolute) {
            if load_asset_meta(&absolute)?.is_none() {
                add_problem(
                    out,
                    "warning",
                    "No .meta sidecar, so nothing can reference it",
                    entry.relative.as_str(),
                );
            }
            continue;
        }
        if absolute.extension().and_then(|text| text.to_str()) != Some("meta") {
            continue;
        }
        if !absolute.with_extension("").exists() {
            add_problem(
                out,
                "error",
                "Orphaned .meta: its asset is gone",
                entry.relative.as_str(),
            );
        }
    }
    Ok(())
}

/// Checks the whole project and reports every finding, failing when any is an
/// error.
fn validate_project(context: &mut Context, _call: &Invocation) -> OpResult {
    let mut out = Value::array();
    let duplicates: Vec<String> = context.assets().duplicates().to_vec();
    for duplicate in duplicates {
        add_problem(
            &mut out,
            "error",
            format!("Two assets carry the same identity: {duplicate}"),
            duplicate.as_str(),
        );
    }
    let mut tree = ProjectTree::new();
    tree.set_root(context.asset_root());
    tree.scan();
    if let Err(problem) = check_sidecars(&mut out, &tree) {
        return uncaught(problem);
    }
    for entry in tree.files() {
        let absolute = tree.root().join(&entry.relative);
        match entry.kind {
            EntryKind::Scene | EntryKind::Prefab | EntryKind::Ui => {
                check_document(&mut out, context, &entry.relative);
            }
            EntryKind::AudioResource => {
                check_audio_resource(&mut out, context, &absolute, &entry.relative);
            }
            EntryKind::Audio => check_audio_clip(&mut out, &absolute, &entry.relative),
            EntryKind::Animation => check_animation_clip(&mut out, &absolute, &entry.relative),
            EntryKind::Particles => {
                check_particle_effect(&mut out, context, &absolute, &entry.relative);
            }
            _ => {}
        }
    }
    let mut result = rows(out);
    if result.value.items().iter().any(|row| {
        row.find("severity")
            .is_some_and(|severity| severity.as_text() == "error")
    }) {
        result.failure = Some(Failure::new(
            ExitCode::Validation,
            "project_invalid",
            "The project has errors",
        ));
    }
    result
}
