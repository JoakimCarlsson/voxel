//! The `asset` commands: the library listing, one asset's identity and what its
//! file holds, rescanning, and moving, removing and creating files.

use std::path::Path;

use voxel_audio::{ClipInfo, Format, StreamPolicy, resolved_stream_policy};
use voxel_document::{
    meta_path, read_audio_text, read_clip_text, read_text_file, validate_audio, validate_clip,
};
use voxel_project::{AssetIndex, EntryKind, entry_kind_of};

use super::asset_edit;
use super::describe::{loop_mode_key, selection_mode_key, track_kind_key};
use crate::command::paths::generic;
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, optional_argument, required, value_option,
};
use crate::output::{ExitCode, OpResult, Value, failed_at, fields, rows};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    let kind = || value_option("kind", ArgumentType::String, "Only assets of this kind");
    vec![
        CommandSpec::new("asset", "list", "Every asset in the project", asset_list)
            .with_options(vec![kind()]),
        CommandSpec::new(
            "asset",
            "find",
            "Assets whose path contains a needle",
            asset_find,
        )
        .with_arguments(vec![required(
            "needle",
            ArgumentType::String,
            "Part of a path",
        )])
        .with_options(vec![kind()]),
        CommandSpec::new(
            "asset",
            "show",
            "One asset and its .meta identity",
            asset_show,
        )
        .with_arguments(vec![required(
            "asset",
            ArgumentType::String,
            "A path or an asset Guid",
        )]),
        CommandSpec::new(
            "asset",
            "reimport",
            "Rescan an asset, or the whole library",
            asset_edit::asset_reimport,
        )
        .mutating()
        .with_arguments(vec![optional_argument(
            "path",
            ArgumentType::Path,
            "One asset, or nothing for all",
        )]),
        CommandSpec::new(
            "asset",
            "move",
            "Move an asset with its .meta, journalling the move",
            asset_edit::asset_move,
        )
        .mutating()
        .with_arguments(vec![
            required("from", ArgumentType::Path, "The asset"),
            required("to", ArgumentType::Path, "Its new path"),
        ]),
        CommandSpec::new(
            "asset",
            "remove",
            "Delete an asset and its .meta",
            asset_edit::asset_remove,
        )
        .mutating()
        .with_arguments(vec![required("path", ArgumentType::Path, "The asset")]),
        CommandSpec::new(
            "asset",
            "folder",
            "Create a folder in the project",
            asset_edit::asset_folder,
        )
        .mutating()
        .with_arguments(vec![required(
            "path",
            ArgumentType::Path,
            "Where to create it",
        )]),
    ]
}

/// The name of an entry kind.
const fn kind_key(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Folder => "folder",
        EntryKind::Vox => "vox",
        EntryKind::Scene => "scene",
        EntryKind::Prefab => "prefab",
        EntryKind::Ui => "ui",
        EntryKind::Audio => "audio",
        EntryKind::AudioResource => "audio_resource",
        EntryKind::Animation => "animation",
        EntryKind::Particles => "particles",
        EntryKind::Source => "source",
        EntryKind::Text => "text",
        EntryKind::Other => "other",
    }
}

/// Searches text for a substring ignoring ASCII case; an empty needle matches.
fn contains(text: &str, needle: &str) -> bool {
    needle.is_empty()
        || text
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
}

/// The name of a stream policy.
const fn stream_policy_key(policy: StreamPolicy) -> &'static str {
    match policy {
        StreamPolicy::Decompressed => "decompressed",
        StreamPolicy::Stream => "stream",
        StreamPolicy::Automatic => "automatic",
    }
}

/// Decodes an audio file into a clip, or the reason it cannot be.
pub(super) fn load_audio_clip(path: &Path) -> Result<voxel_audio::Clip, String> {
    let format = Format::of(path);
    if format == Format::Unknown {
        return Err(format!("unsupported audio file {}", generic(path)));
    }
    let bytes = std::fs::read(path).map_err(|_| format!("could not open {}", path.display()))?;
    let decoded = if format == Format::Wav {
        voxel_audio::decode_wav(&bytes)
    } else {
        voxel_audio_device::decode(&bytes, format)
    };
    decoded.map_err(|failure| format!("{}: {}", generic(path), failure.message()))
}

/// Adds an audio clip's format and measured properties, or the error.
fn describe_audio_clip(out: &mut Value, absolute: &Path) {
    out.set("audio_format", Format::of(absolute).key());
    match load_audio_clip(absolute) {
        Ok(clip) => {
            out.set("channels", i64::from(clip.channels()));
            out.set("sample_rate", i64::from(clip.sample_rate()));
            out.set("frames", clip.frames());
            out.set("duration_seconds", clip.info().duration_seconds());
            let policy: ClipInfo = *clip.info();
            out.set(
                "streaming",
                stream_policy_key(resolved_stream_policy(StreamPolicy::Automatic, &policy)),
            );
        }
        Err(problem) => out.set("error", problem),
    }
}

/// Lists problems as an array of text values.
fn problem_list(problems: &[String]) -> Value {
    let mut list = Value::array();
    for problem in problems {
        list.push(Value::text(problem.as_str()));
    }
    list
}

/// Adds an animation clip's name, duration, tracks and validation problems, or
/// the error.
fn describe_animation_clip(out: &mut Value, absolute: &Path) {
    let loaded = read_text_file(absolute).and_then(|text| read_clip_text(&text));
    let mut asset = match loaded {
        Ok(asset) => asset,
        Err(problem) => {
            out.set("error", problem);
            return;
        }
    };
    if asset.name.is_empty() {
        asset.name = absolute
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    }
    out.set("name", asset.name.as_str());
    out.set("duration_seconds", f64::from(asset.clip.duration));
    out.set("loop", loop_mode_key(asset.clip.loop_mode));
    let mut tracks = Value::array();
    for track in &asset.clip.tracks {
        let mut row = Value::object();
        row.set("kind", track_kind_key(track.kind));
        row.set("target", track.target.as_str());
        row.set("keys", Value::count(track.keys.len()));
        tracks.push(row);
    }
    out.set("tracks", tracks);
    out.set("problems", problem_list(&validate_clip(&asset)));
}

/// Adds an audio resource's selection settings, entries and validation
/// problems, or the error.
fn describe_audio_resource(out: &mut Value, assets: &AssetIndex, absolute: &Path) {
    let loaded = read_text_file(absolute).and_then(|text| read_audio_text(&text));
    let asset = match loaded {
        Ok(asset) => asset,
        Err(problem) => {
            out.set("error", problem);
            return;
        }
    };
    out.set("mode", selection_mode_key(asset.mode));
    out.set("avoid_recent", i64::from(asset.avoid_recent));
    out.set("gain_minimum", f64::from(asset.gain.minimum));
    out.set("gain_maximum", f64::from(asset.gain.maximum));
    out.set("pitch_minimum", f64::from(asset.pitch.minimum));
    out.set("pitch_maximum", f64::from(asset.pitch.maximum));
    let mut entries = Value::array();
    for entry in &asset.entries {
        let path = if entry.clip.asset.valid() {
            assets.path_for(entry.clip.asset).to_owned()
        } else {
            String::new()
        };
        let mut row = Value::object();
        row.set("entry", entry.id.to_text());
        row.set(
            "clip",
            if path.is_empty() {
                entry.clip.last_known_path.clone()
            } else {
                path.clone()
            },
        );
        row.set("weight", f64::from(entry.weight));
        row.set("gain", f64::from(entry.gain));
        row.set("missing", path.is_empty());
        entries.push(row);
    }
    out.set("entries", entries);
    out.set("problems", problem_list(&validate_audio(&asset)));
}

/// The substring and kind that asset rows must match; empty values match all.
struct AssetFilter {
    /// A substring of the path, ignoring case.
    needle: String,
    /// The kind key.
    kind: String,
}

/// Lists the project's assets that match a filter as rows of path, asset and
/// kind.
fn asset_rows(context: &mut Context, filter: &AssetFilter) -> Value {
    let mut out = Value::array();
    for entry in context.assets().entries() {
        if !contains(&entry.relative, &filter.needle) {
            continue;
        }
        let entry_kind = kind_key(entry_kind_of(Path::new(&entry.relative)));
        if !filter.kind.is_empty() && entry_kind != filter.kind {
            continue;
        }
        let mut row = Value::object();
        row.set("path", entry.relative.as_str());
        row.set("asset", entry.id.to_text());
        row.set("kind", entry_kind);
        out.push(row);
    }
    out
}

/// Every asset in the project.
fn asset_list(context: &mut Context, call: &Invocation) -> OpResult {
    let filter = AssetFilter {
        needle: String::new(),
        kind: call.option_or("kind", ""),
    };
    rows(asset_rows(context, &filter))
}

/// Assets whose path contains a needle.
fn asset_find(context: &mut Context, call: &Invocation) -> OpResult {
    let filter = AssetFilter {
        needle: call.argument(0).to_owned(),
        kind: call.option_or("kind", ""),
    };
    rows(asset_rows(context, &filter))
}

/// One asset and its `.meta` identity.
fn asset_show(context: &mut Context, call: &Invocation) -> OpResult {
    let wanted = call.argument(0);
    let identity = voxel_document::Guid::from_text(wanted);
    let mut relative = wanted.to_owned();
    if let Some(identity) = identity {
        relative = context.assets().path_for(identity).to_owned();
    }
    let asset = identity.unwrap_or_else(|| context.assets().id_for(&relative));
    if relative.is_empty() || !asset.valid() {
        return failed_at(
            ExitCode::Usage,
            "unknown_asset",
            format!("No asset in this project is {wanted}"),
            wanted,
            "",
        );
    }
    let absolute = context.absolute(Path::new(&relative));
    let mut out = Value::object();
    out.set("path", relative.as_str());
    out.set("asset", asset.to_text());
    out.set("kind", kind_key(entry_kind_of(&absolute)));
    out.set("absolute", generic(&absolute));
    out.set("exists", absolute.exists());
    let meta = meta_path(&absolute);
    out.set("meta", generic(&meta));
    out.set("has_meta", meta.exists());
    if absolute.is_file()
        && let Ok(metadata) = std::fs::metadata(&absolute)
    {
        out.set("size", i64::try_from(metadata.len()).unwrap_or(i64::MAX));
    }
    match entry_kind_of(&absolute) {
        EntryKind::Audio => describe_audio_clip(&mut out, &absolute),
        EntryKind::AudioResource => {
            describe_audio_resource(&mut out, context.assets(), &absolute);
        }
        EntryKind::Animation => describe_animation_clip(&mut out, &absolute),
        _ => {}
    }
    fields(out)
}
