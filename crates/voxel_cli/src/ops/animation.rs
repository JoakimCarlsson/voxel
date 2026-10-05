//! The `anim` commands: creating an animation clip, showing it, and changing
//! its settings, tracks, keys and markers.

use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use voxel_animation::{
    Ease, Easing, Interpolation, Key, LoopMode, Marker, Track, TrackKind, Transition,
};
use voxel_document::{ClipAsset, read_clip_text, validate_clip, write_clip_text};
use voxel_math::{Quat, Vec3};
use voxel_project::{DocumentKind, EntryKind, create_document, ensure_state_directory};

use super::asset_text::{failed_fields, load_asset_text, save_asset_text};
use super::describe::{
    euler_degrees_from_basis, from_vec3, interpolation_key, loop_mode_key, read_vector,
    track_kind_key,
};
use super::numbers::read_whole_float;
use crate::command::{
    ArgumentType, AssetKindCheck, CommandSpec, Context, Invocation, choice_option, dry_run,
    locate_asset_file, required, value_option,
};
use crate::output::{ExitCode, Failure, OpResult, Value, failed_at, fields};

/// The time within which two keys count as the same key.
const KEY_TOLERANCE: f32 = 1e-4;

/// An animation clip file together with its loaded contents.
struct OpenClip {
    /// The path relative to the asset root.
    relative: String,
    /// The absolute path.
    absolute: PathBuf,
    /// The clip.
    asset: ClipAsset,
}

/// The track kind a key names; position for an unknown key.
fn track_kind_from_key(key: &str) -> TrackKind {
    match key {
        "rotation" => TrackKind::Rotation,
        "scale" => TrackKind::Scale,
        "active" => TrackKind::Active,
        "event" => TrackKind::Event,
        _ => TrackKind::Position,
    }
}

/// The interpolation a key names; linear for an unknown key.
fn interpolation_from_key(key: &str) -> Interpolation {
    match key {
        "nearest" => Interpolation::Nearest,
        "cubic" => Interpolation::Cubic,
        _ => Interpolation::Linear,
    }
}

/// The loop mode a key names; none for an unknown key.
fn loop_mode_from_key(key: &str) -> LoopMode {
    match key {
        "linear" => LoopMode::Linear,
        "pingpong" => LoopMode::PingPong,
        _ => LoopMode::None,
    }
}

/// The key of a transition.
const fn transition_key(transition: Transition) -> &'static str {
    match transition {
        Transition::Sine => "sine",
        Transition::Quad => "quad",
        Transition::Cubic => "cubic",
        Transition::Expo => "expo",
        Transition::Circ => "circ",
        Transition::Back => "back",
        Transition::Linear => "linear",
    }
}

/// The transition a key names; linear for an unknown key.
fn transition_from_key(key: &str) -> Transition {
    match key {
        "sine" => Transition::Sine,
        "quad" => Transition::Quad,
        "cubic" => Transition::Cubic,
        "expo" => Transition::Expo,
        "circ" => Transition::Circ,
        "back" => Transition::Back,
        _ => Transition::Linear,
    }
}

/// The key of an ease.
const fn ease_key(ease: Ease) -> &'static str {
    match ease {
        Ease::In => "in",
        Ease::Out => "out",
        Ease::OutIn => "out_in",
        Ease::InOut => "in_out",
    }
}

/// The ease a key names; in-out for an unknown key.
fn ease_from_key(key: &str) -> Ease {
    match key {
        "in" => Ease::In,
        "out" => Ease::Out,
        "out_in" => Ease::OutIn,
        _ => Ease::InOut,
    }
}

/// Locates and loads an animation clip.
fn open_clip(context: &mut Context, wanted: &str) -> Result<OpenClip, Failure> {
    let file = locate_asset_file(
        context,
        wanted,
        &AssetKindCheck {
            kind: EntryKind::Animation,
            error: "not_an_animation",
            noun: "an animation clip",
        },
    )?;
    let unreadable = |message: String| {
        Failure::at(
            ExitCode::Document,
            "unreadable_clip",
            message,
            file.relative.clone(),
        )
    };
    let (text, identity) = load_asset_text(&file.absolute).map_err(unreadable)?;
    let mut asset = read_clip_text(&text).map_err(unreadable)?;
    asset.id = identity;
    if asset.name.is_empty() {
        asset.name = file
            .absolute
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    }
    Ok(OpenClip {
        relative: file.relative,
        absolute: file.absolute,
        asset,
    })
}

/// Saves an animation clip with a backup and refreshes the asset index.
fn write_clip(context: &mut Context, open: &OpenClip) -> Option<Failure> {
    ensure_state_directory(context.root());
    if let Err(message) = save_asset_text(
        &open.absolute,
        &write_clip_text(&open.asset),
        open.asset.id,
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

/// Writes a changed clip and reports the fields, or reports them without writing
/// under `--dry-run`.
fn finish(context: &mut Context, open: &OpenClip, mut out: Value, command: &str) -> OpResult {
    if context.options().dry_run {
        return dry_run(out, command);
    }
    if let Some(failure) = write_clip(context, open) {
        return failed_fields(failure);
    }
    out.set("command", command);
    fields(out)
}

/// Parses a zero-based index, taking the leading digits of the text, that must
/// be below a count.
fn read_index(text: &str, count: usize) -> Option<usize> {
    let digits = &text[..text
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(text.len())];
    let parsed: usize = digits.parse().ok()?;
    (parsed < count).then_some(parsed)
}

/// Reads the index of a track of the clip, or the failure naming it.
fn read_track_index(open: &OpenClip, text: &str) -> Result<usize, Failure> {
    read_index(text, open.asset.clip.tracks.len()).ok_or_else(|| {
        Failure::at(
            ExitCode::Usage,
            "unknown_track",
            format!("No track {text} in {}", open.relative),
            open.relative.clone(),
        )
    })
}

/// Reads a time in seconds, or the failure naming it.
fn read_time(open: &OpenClip, text: &str) -> Result<f32, Failure> {
    read_whole_float(text).ok_or_else(|| {
        Failure::about(
            ExitCode::Usage,
            "bad_time",
            format!("Could not read the time {text}"),
            open.relative.clone(),
            "time",
        )
    })
}

/// Describes a key: time, value in the track's kind, transition and ease.
fn key_row(track: &Track, key: &Key) -> Value {
    let mut row = Value::object();
    row.set("time", f64::from(key.time));
    match track.kind {
        TrackKind::Position | TrackKind::Scale => row.set("value", from_vec3(key.vector)),
        TrackKind::Rotation => row.set(
            "value",
            from_vec3(euler_degrees_from_basis(&key.rotation.to_basis())),
        ),
        TrackKind::Active => row.set("value", key.flag),
        TrackKind::Event => row.set("value", key.event.as_str()),
    }
    row.set("transition", transition_key(key.easing.transition));
    row.set("ease", ease_key(key.easing.ease));
    row
}

/// Describes a track with its settings and keys.
fn track_row(track: &Track, index: usize) -> Value {
    let mut row = Value::object();
    row.set("track", Value::count(index));
    row.set("kind", track_kind_key(track.kind));
    row.set("target", track.target.as_str());
    row.set("interpolation", interpolation_key(track.interpolation));
    row.set("enabled", track.enabled);
    row.set("keys", Value::count(track.keys.len()));
    let mut keys = Value::array();
    for key in &track.keys {
        keys.push(key_row(track, key));
    }
    row.set("key_list", keys);
    row
}

/// Describes a clip with its markers and tracks.
fn clip_fields(asset: &ClipAsset) -> Value {
    let mut out = Value::object();
    out.set("name", asset.name.as_str());
    out.set("duration_seconds", f64::from(asset.clip.duration));
    out.set("loop", loop_mode_key(asset.clip.loop_mode));
    out.set("step_seconds", f64::from(asset.step_seconds));
    let mut markers = Value::array();
    for marker in &asset.clip.markers {
        let mut row = Value::object();
        row.set("name", marker.name.as_str());
        row.set("time", f64::from(marker.time));
        markers.push(row);
    }
    out.set("markers", markers);
    let mut tracks = Value::array();
    for (index, track) in asset.clip.tracks.iter().enumerate() {
        tracks.push(track_row(track, index));
    }
    out.set("tracks", tracks);
    out
}

/// Reads the value of a key according to its track kind: a vector, an axis and
/// angle in degrees, a flag or an event name.
fn read_key_value(track: &Track, text: &str, key: &mut Key) -> bool {
    match track.kind {
        TrackKind::Position | TrackKind::Scale => read_vector(text).is_some_and(|vector| {
            key.vector = vector;
            true
        }),
        TrackKind::Rotation => read_rotation(text).is_some_and(|rotation| {
            key.rotation = rotation;
            true
        }),
        TrackKind::Active => {
            key.flag = text == "true" || text == "1";
            key.flag || text == "false" || text == "0"
        }
        TrackKind::Event => {
            key.event = text.to_owned();
            !key.event.is_empty()
        }
    }
}

/// Reads `x,y,z,degrees` as a rotation around an axis; a zero axis is no
/// rotation.
fn read_rotation(text: &str) -> Option<Quat> {
    let split = text.rfind(',')?;
    let axis: Vec3 = read_vector(&text[..split])?;
    let angle = read_whole_float(&text[split + 1..])?;
    Some(if axis.length() > 0.0 {
        Quat::from_axis_angle(axis.normalize(), angle * (PI / 180.0_f32))
    } else {
        Quat::IDENTITY
    })
}

/// Finds the key of a track within the tolerance of a time.
fn find_key(track: &Track, time: f32) -> Option<usize> {
    track
        .keys
        .iter()
        .position(|key| (key.time - time).abs() <= KEY_TOLERANCE)
}

/// Writes a key into a track, replacing the key at its time or inserting it in
/// time order.
fn set_key(track: &mut Track, key: Key) {
    if let Some(found) = find_key(track, key.time) {
        track.keys[found] = key;
        return;
    }
    track.keys.push(key);
    track.keys.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Removes the key of a track at a time; false when there is none.
fn erase_key(track: &mut Track, time: f32) -> bool {
    find_key(track, time).is_some_and(|found| {
        track.keys.remove(found);
        true
    })
}

/// Names a time of a clip, moving an existing marker of the name, and keeps the
/// markers in time order.
fn set_marker(asset: &mut ClipAsset, marker: Marker) {
    match asset
        .clip
        .markers
        .iter_mut()
        .find(|candidate| candidate.name == marker.name)
    {
        Some(candidate) => candidate.time = marker.time,
        None => asset.clip.markers.push(marker),
    }
    asset.clip.markers.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Removes the markers of a name; false when there were none.
fn erase_marker(asset: &mut ClipAsset, name: &str) -> bool {
    let before = asset.clip.markers.len();
    asset
        .clip
        .markers
        .retain(|candidate| candidate.name != name);
    asset.clip.markers.len() != before
}

/// Creates an animation clip file.
pub fn animation_new(context: &mut Context, call: &Invocation) -> OpResult {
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
    let mut asset = ClipAsset {
        name: call.option("name").map_or_else(
            || {
                path.file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
            },
            str::to_owned,
        ),
        ..ClipAsset::default()
    };
    if let Some(duration) = call.option("duration") {
        match read_whole_float(duration) {
            Some(seconds) => asset.clip.duration = seconds,
            None => {
                return failed_at(
                    ExitCode::Usage,
                    "bad_duration",
                    format!("Could not read the duration {duration}"),
                    relative,
                    "duration",
                );
            }
        }
    }
    asset.clip.loop_mode = loop_mode_from_key(&call.option_or("loop", "none"));
    let mut out = clip_fields(&asset);
    out.set("path", relative);
    if context.options().dry_run {
        return dry_run(out, "New Animation");
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let made = create_document(&path, DocumentKind::Animation);
    if !made.ok {
        return failed_at(
            ExitCode::Operation,
            "create_failed",
            made.message,
            relative,
            "",
        );
    }
    asset.id = context.assets().id_for(relative);
    let open = OpenClip {
        relative: relative.to_owned(),
        absolute: path,
        asset,
    };
    if let Some(failure) = write_clip(context, &open) {
        return failed_fields(failure);
    }
    out.set("asset", context.assets().id_for(relative).to_text());
    out.set("command", "New Animation");
    fields(out)
}

/// Shows a clip, its tracks and keys, and its validation problems.
pub fn animation_show(context: &mut Context, call: &Invocation) -> OpResult {
    let open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let mut out = clip_fields(&open.asset);
    out.set("path", open.relative.as_str());
    out.set("asset", open.asset.id.to_text());
    let mut problems = Value::array();
    for problem in validate_clip(&open.asset) {
        problems.push(Value::text(problem));
    }
    out.set("problems", problems);
    fields(out)
}

/// Changes a clip's name, duration, loop mode or step.
pub fn animation_set(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    if let Some(name) = call.option("name") {
        open.asset.name = name.to_owned();
    }
    if let Some(duration) = call.option("duration") {
        match read_whole_float(duration) {
            Some(seconds) => open.asset.clip.duration = seconds,
            None => {
                return failed_at(
                    ExitCode::Usage,
                    "bad_duration",
                    format!("Could not read the duration {duration}"),
                    open.relative,
                    "duration",
                );
            }
        }
    }
    if let Some(mode) = call.option("loop") {
        open.asset.clip.loop_mode = loop_mode_from_key(mode);
    }
    if let Some(step) = call.option("step") {
        match read_whole_float(step) {
            Some(seconds) => open.asset.step_seconds = seconds,
            None => {
                return failed_at(
                    ExitCode::Usage,
                    "bad_step",
                    format!("Could not read the step {step}"),
                    open.relative,
                    "step",
                );
            }
        }
    }
    let mut out = clip_fields(&open.asset);
    out.set("path", open.relative.as_str());
    finish(context, &open, out, "Set Animation")
}

/// Adds a track to a clip.
pub fn animation_track_add(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    open.asset.clip.tracks.push(Track {
        kind: track_kind_from_key(call.argument(1)),
        interpolation: interpolation_from_key(&call.option_or("interpolation", "linear")),
        target: call.option_or("target", ""),
        enabled: true,
        keys: Vec::new(),
    });
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("track", Value::count(open.asset.clip.tracks.len() - 1));
    out.set("kind", call.argument(1));
    finish(context, &open, out, "Add Track")
}

/// Removes a track from a clip.
pub fn animation_track_remove(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let index = match read_track_index(&open, call.argument(1)) {
        Ok(index) => index,
        Err(failure) => return failure.into(),
    };
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("track", Value::count(index));
    open.asset.clip.tracks.remove(index);
    finish(context, &open, out, "Remove Track")
}

/// Writes a key on a track.
pub fn animation_key_set(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let index = match read_track_index(&open, call.argument(1)) {
        Ok(index) => index,
        Err(failure) => return failure.into(),
    };
    let time = match read_time(&open, call.argument(2)) {
        Ok(time) => time,
        Err(failure) => return failure.into(),
    };
    let mut key = Key {
        time,
        easing: Easing {
            transition: transition_from_key(&call.option_or("transition", "linear")),
            ease: ease_from_key(&call.option_or("ease", "in_out")),
        },
        ..Key::default()
    };
    let value = call.option_or("value", "");
    let track = &mut open.asset.clip.tracks[index];
    if !read_key_value(track, &value, &mut key) {
        let message = format!(
            "Could not read the value {value} for a {} track",
            track_kind_key(track.kind)
        );
        return failed_at(
            ExitCode::Usage,
            "bad_value",
            message,
            open.relative,
            "value",
        );
    }
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("track", Value::count(index));
    out.set("key", key_row(track, &key));
    set_key(track, key);
    finish(context, &open, out, "Set Key")
}

/// Removes a key from a track.
pub fn animation_key_remove(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let index = match read_track_index(&open, call.argument(1)) {
        Ok(index) => index,
        Err(failure) => return failure.into(),
    };
    let time = match read_time(&open, call.argument(2)) {
        Ok(time) => time,
        Err(failure) => return failure.into(),
    };
    if !erase_key(&mut open.asset.clip.tracks[index], time) {
        return failed_at(
            ExitCode::Usage,
            "unknown_key",
            format!(
                "Track {} has no key at {}",
                call.argument(1),
                call.argument(2)
            ),
            open.relative,
            "time",
        );
    }
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("track", Value::count(index));
    out.set("time", f64::from(time));
    finish(context, &open, out, "Remove Key")
}

/// Names a time in a clip.
pub fn animation_marker_set(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let name = call.argument(1);
    if name.is_empty() {
        return failed_at(
            ExitCode::Usage,
            "bad_marker",
            "A marker needs a name",
            open.relative,
            "name",
        );
    }
    let time = match read_time(&open, call.argument(2)) {
        Ok(time) => time,
        Err(failure) => return failure.into(),
    };
    set_marker(
        &mut open.asset,
        Marker {
            name: name.to_owned(),
            time,
        },
    );
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("name", name);
    out.set("time", f64::from(time));
    finish(context, &open, out, "Set Marker")
}

/// Removes a named time from a clip.
pub fn animation_marker_remove(context: &mut Context, call: &Invocation) -> OpResult {
    let mut open = match open_clip(context, call.argument(0)) {
        Ok(open) => open,
        Err(failure) => return failed_fields(failure),
    };
    let name = call.argument(1);
    if !erase_marker(&mut open.asset, name) {
        return failed_at(
            ExitCode::Usage,
            "unknown_marker",
            format!("{} has no marker {name}", open.relative),
            open.relative,
            "name",
        );
    }
    let mut out = Value::object();
    out.set("path", open.relative.as_str());
    out.set("name", name);
    finish(context, &open, out, "Remove Marker")
}

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    let clip = || required("clip", ArgumentType::String, "A path or an asset Guid");
    let track = || required("track", ArgumentType::Integer, "The track index");
    let time = || required("time", ArgumentType::Number, "Seconds into the clip");
    let name = || {
        value_option(
            "name",
            ArgumentType::String,
            "The clip name the player addresses",
        )
    };
    let duration = || value_option("duration", ArgumentType::Number, "Length in seconds");
    let looping = || {
        choice_option(
            "loop",
            "How the clip repeats",
            &["none", "linear", "pingpong"],
        )
    };
    vec![
        CommandSpec::new("anim", "new", "Create an animation clip", animation_new)
            .mutating()
            .with_arguments(vec![required(
                "path",
                ArgumentType::Path,
                "Where to create it",
            )])
            .with_options(vec![name(), duration(), looping()]),
        CommandSpec::new(
            "anim",
            "show",
            "A clip, its tracks and their keys",
            animation_show,
        )
        .with_arguments(vec![clip()]),
        CommandSpec::new(
            "anim",
            "set",
            "Change a clip name, duration, loop mode or step",
            animation_set,
        )
        .mutating()
        .with_arguments(vec![clip()])
        .with_options(vec![
            name(),
            duration(),
            looping(),
            value_option(
                "step",
                ArgumentType::Number,
                "The authoring snap in seconds",
            ),
        ]),
        CommandSpec::new("anim", "track-add", "Add a track to a clip", animation_track_add)
            .mutating()
            .with_arguments(vec![
                clip(),
                required(
                    "kind",
                    ArgumentType::Enum,
                    "position, rotation, scale, active or event",
                ),
            ])
            .with_options(vec![
                value_option(
                    "target",
                    ArgumentType::String,
                    "An entity path under the player",
                ),
                choice_option(
                    "interpolation",
                    "How keys are read between",
                    &["linear", "nearest", "cubic"],
                ),
            ]),
        CommandSpec::new(
            "anim",
            "track-remove",
            "Remove a track from a clip",
            animation_track_remove,
        )
        .mutating()
        .with_arguments(vec![clip(), track()]),
        CommandSpec::new("anim", "key-set", "Write a key on a track", animation_key_set)
            .mutating()
            .with_arguments(vec![clip(), track(), time()])
            .with_options(vec![
                value_option(
                    "value",
                    ArgumentType::String,
                    "x,y,z for position and scale, x,y,z,degrees for rotation, true or false for active, a name for event",
                ),
                choice_option(
                    "transition",
                    "The curve out of this key",
                    &["linear", "sine", "quad", "cubic", "expo", "circ", "back"],
                ),
                choice_option(
                    "ease",
                    "Which end the curve eases",
                    &["in", "out", "in_out", "out_in"],
                ),
            ]),
        CommandSpec::new(
            "anim",
            "key-remove",
            "Remove a key from a track",
            animation_key_remove,
        )
        .mutating()
        .with_arguments(vec![clip(), track(), time()]),
        CommandSpec::new(
            "anim",
            "marker-set",
            "Name a time in a clip",
            animation_marker_set,
        )
        .mutating()
        .with_arguments(vec![
            clip(),
            required("name", ArgumentType::String, "The marker name"),
            time(),
        ]),
        CommandSpec::new(
            "anim",
            "marker-remove",
            "Remove a named time from a clip",
            animation_marker_remove,
        )
        .mutating()
        .with_arguments(vec![
            clip(),
            required("name", ArgumentType::String, "The marker name"),
        ]),
    ]
}
