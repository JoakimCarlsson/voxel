//! The `particles` commands: creating a particle effect, showing it and writing
//! its settings by key path.

use std::path::{Path, PathBuf};

use voxel_document::{
    Guid, ParticleEffect, read_particle_text, validate_particle, write_particle_text,
};
use voxel_project::{
    AssetIndex, DocumentKind, EntryKind, create_document, ensure_state_directory, entry_kind_of,
};

use super::asset_text::{failed_fields, load_asset_text, save_asset_text};
use super::numbers::read_whole_double;
use crate::command::{
    ArgumentType, AssetKindCheck, CommandSpec, Context, Invocation, dry_run, locate_asset_file,
    many, required,
};
use crate::output::{
    ExitCode, Failure, OpResult, Value, ValueKind, failed_at, fields, read_json, write_json,
};

/// A particle effect file together with its loaded contents.
struct OpenEffect {
    /// The path relative to the asset root.
    relative: String,
    /// The absolute path.
    absolute: PathBuf,
    /// The effect.
    effect: ParticleEffect,
}

/// Locates and loads a particle effect.
fn open_effect(context: &mut Context, wanted: &str) -> Result<OpenEffect, Failure> {
    let file = locate_asset_file(
        context,
        wanted,
        &AssetKindCheck {
            kind: EntryKind::Particles,
            error: "not_a_particle_effect",
            noun: "a particle effect",
        },
    )?;
    let unreadable = |message: String| {
        Failure::at(
            ExitCode::Document,
            "unreadable_effect",
            message,
            file.relative.clone(),
        )
    };
    let (text, identity) = load_asset_text(&file.absolute).map_err(unreadable)?;
    let mut effect = read_particle_text(&text).map_err(unreadable)?;
    effect.id = identity;
    Ok(OpenEffect {
        relative: file.relative,
        absolute: file.absolute,
        effect,
    })
}

/// Saves a particle effect with a backup and refreshes the asset index.
fn write_effect(context: &mut Context, open: &OpenEffect) -> Option<Failure> {
    ensure_state_directory(context.root());
    if let Err(message) = save_asset_text(
        &open.absolute,
        &write_particle_text(&open.effect),
        open.effect.id,
        &context.state_directory(),
    ) {
        return Some(Failure::at(
            ExitCode::Operation,
            "write_failed",
            message,
            open.relative.clone(),
        ));
    }
    context.assets().scan();
    None
}

/// Converts an effect to its JSON object form.
fn effect_value(effect: &ParticleEffect) -> Value {
    read_json(&write_particle_text(effect)).unwrap_or_else(Value::object)
}

/// Describes an open effect: path, identity, contents and validation problems.
fn effect_fields(open: &OpenEffect) -> Value {
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("asset", open.effect.id.to_text());
    out.set("effect", effect_value(&open.effect));
    let mut problems = Value::array();
    for problem in validate_particle(&open.effect) {
        problems.push(Value::text(problem));
    }
    out.set("problems", problems);
    out
}

/// Parses comma-separated numbers into an array; `None` when any part is not a
/// number.
fn read_number_list(text: &str) -> Option<Value> {
    let mut list = Value::array();
    for part in text.split(',') {
        list.push(Value::number(read_whole_double(part)?));
    }
    Some(list)
}

/// Parses text as a value of the same kind as an existing one; text starting
/// with `[` or `{` is read as JSON.
fn read_like(current: &Value, text: &str) -> Option<Value> {
    if text.starts_with(['[', '{']) {
        return read_json(text);
    }
    match current.kind() {
        ValueKind::Bool => match text {
            "true" | "1" => Some(Value::boolean(true)),
            "false" | "0" => Some(Value::boolean(false)),
            _ => None,
        },
        ValueKind::Int | ValueKind::Float => read_whole_double(text).map(Value::number),
        ValueKind::String => Some(Value::text(text)),
        ValueKind::Array => read_number_list(text),
        ValueKind::Null | ValueKind::Object => None,
    }
}

/// Reports whether a value is an object holding exactly an asset identity and a
/// path.
fn is_asset_reference(value: &Value) -> bool {
    value.kind() == ValueKind::Object
        && value.find("asset").is_some()
        && value.find("path").is_some()
        && value.len() == 2
}

/// Builds an asset reference value from a project path, or an empty one for
/// none; `None` when the path is not an asset.
fn read_reference(index: &AssetIndex, text: &str) -> Option<Value> {
    let mut reference = Value::object();
    if text.is_empty() || text == "none" {
        reference.set("asset", Guid::NONE.to_text());
        reference.set("path", "");
        return Some(reference);
    }
    let asset = index.id_for(text);
    if !asset.valid() {
        return None;
    }
    reference.set("asset", asset.to_text());
    reference.set("path", text);
    Some(reference)
}

/// Applies a `key=value` assignment to the effect's JSON object, addressing
/// nested keys with dots.
fn assign(
    root: &mut Value,
    assignment: &str,
    relative: &str,
    index: &AssetIndex,
) -> Result<(), Failure> {
    let Some((key, text)) = assignment
        .split_once('=')
        .filter(|(key, _)| !key.is_empty())
    else {
        return Err(Failure::about(
            ExitCode::Usage,
            "bad_assignment",
            "Write assignments as <key>=<value>, for example draw.sprite=smoke",
            relative,
            assignment,
        ));
    };
    let parts: Vec<&str> = key.split('.').collect();
    let unknown = |message: String| {
        Failure::about(ExitCode::Validation, "unknown_key", message, relative, key)
    };
    let mut parent = root;
    for part in &parts[..parts.len() - 1] {
        match parent.find_mut(part) {
            Some(next) if next.kind() == ValueKind::Object => parent = next,
            _ => return Err(unknown(format!("A particle effect has no {key}"))),
        }
    }
    let leaf = parts[parts.len() - 1];
    let Some(current) = parent.find(leaf) else {
        return Err(unknown(format!("A particle effect has no settable {key}")));
    };
    if leaf == "format" || leaf == "format_version" {
        return Err(unknown(format!("A particle effect has no settable {key}")));
    }
    let literal = text.starts_with(['[', '{']);
    let value = if is_asset_reference(current) && !literal {
        read_reference(index, text)
    } else {
        read_like(current, text)
    };
    let Some(value) = value else {
        return Err(Failure::about(
            ExitCode::Validation,
            "bad_value",
            format!("Could not read {text} for {key}"),
            relative,
            key,
        ));
    };
    parent.set(leaf, value);
    Ok(())
}

/// Creates a particle effect file.
pub fn particles_new(context: &mut Context, call: &Invocation) -> OpResult {
    let relative = call.argument(0);
    let path = context.absolute(Path::new(relative));
    if path.exists() {
        return failed_at(
            ExitCode::Usage,
            "already_exists",
            format!("{relative} already exists"),
            relative,
            "",
        );
    }
    if entry_kind_of(&path) != EntryKind::Particles {
        return failed_at(
            ExitCode::Usage,
            "bad_extension",
            "A particle effect file ends in .particles",
            relative,
            "",
        );
    }
    let mut open = OpenEffect {
        relative: relative.to_owned(),
        absolute: path.clone(),
        effect: ParticleEffect::default(),
    };
    if context.options().dry_run {
        return dry_run(effect_fields(&open), "New Particle Effect");
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let made = create_document(&path, DocumentKind::Particles);
    if !made.ok {
        return failed_at(
            ExitCode::Operation,
            "create_failed",
            made.message,
            relative,
            "",
        );
    }
    context.assets().scan();
    open.effect.id = context.assets().id_for(relative);
    let mut out = effect_fields(&open);
    out.set("command", "New Particle Effect");
    fields(out)
}

/// Shows a particle effect and its validation problems.
pub fn particles_show(context: &mut Context, call: &Invocation) -> OpResult {
    match open_effect(context, call.argument(0)) {
        Ok(open) => fields(effect_fields(&open)),
        Err(failure) => failed_fields(failure),
    }
}

/// Writes particle effect settings by key path.
pub fn particles_set(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_effect(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let mut root = effect_value(&open.effect);
    for index in 1..call.count() {
        if let Err(failure) = assign(
            &mut root,
            call.argument(index),
            &open.relative,
            context.assets(),
        ) {
            return failed_fields(failure);
        }
    }
    let id = open.effect.id;
    match read_particle_text(&write_json(&root, false)) {
        Ok(effect) => open.effect = effect,
        Err(message) => {
            return failed_at(
                ExitCode::Validation,
                "bad_value",
                message,
                open.relative,
                "",
            );
        }
    }
    open.effect.id = id;
    let problems = validate_particle(&open.effect);
    if let Some(first) = problems.first() {
        return failed_at(
            ExitCode::Validation,
            "invalid_effect",
            format!("The effect would be invalid: {first}"),
            open.relative,
            "",
        );
    }
    let mut out = effect_fields(&open);
    if context.options().dry_run {
        return dry_run(out, "Set Particle Effect");
    }
    if let Some(failure) = write_effect(context, &open) {
        return failed_fields(failure);
    }
    out.set("command", "Set Particle Effect");
    fields(out)
}

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    let effect = || required("effect", ArgumentType::String, "A path or an asset Guid");
    vec![
        CommandSpec::new(
            "particles",
            "new",
            "Create a particle effect",
            particles_new,
        )
        .mutating()
        .with_arguments(vec![required(
            "path",
            ArgumentType::Path,
            "Where to create it, ending in .particles",
        )]),
        CommandSpec::new(
            "particles",
            "show",
            "A particle effect and its problems",
            particles_show,
        )
        .with_arguments(vec![effect()]),
        CommandSpec::new(
            "particles",
            "set",
            "Write particle effect settings by key path",
            particles_set,
        )
        .mutating()
        .with_arguments(vec![
            effect(),
            many(
                "assignment",
                ArgumentType::String,
                "<key>=<value>, such as draw.sprite=smoke",
            ),
        ]),
    ]
}
