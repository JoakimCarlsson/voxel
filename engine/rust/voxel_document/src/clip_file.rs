//! The `.anim` file: an animation clip with its name, step and identity.

use voxel_animation::Transition;
use voxel_animation::{Clip, Ease, Easing, Interpolation, Key, LoopMode, Marker, Track, TrackKind};

use crate::guid::Guid;
use crate::json::{self, Value};
use crate::property_json::{read_quat, read_vec3, write_quat, write_vec3};

/// The version every clip file is written at and read at.
pub const CLIP_FORMAT_VERSION: u32 = 1;
/// The format name stored in a clip file.
const FORMAT: &str = "voxel.animation";
/// The default editing step of a clip in seconds.
pub const DEFAULT_STEP_SECONDS: f32 = 1.0 / 30.0;

/// An authored clip with the properties of its file.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipAsset {
    /// The asset identity from the sidecar.
    pub id: Guid,
    /// The display name; empty names the file stem on load.
    pub name: String,
    /// The editing step in seconds.
    pub step_seconds: f32,
    /// The tracks, markers, length and looping.
    pub clip: Clip,
}

impl Default for ClipAsset {
    /// An unnamed one-second clip without tracks.
    fn default() -> Self {
        Self {
            id: Guid::NONE,
            name: String::new(),
            step_seconds: DEFAULT_STEP_SECONDS,
            clip: Clip {
                duration: 1.0,
                loop_mode: LoopMode::None,
                tracks: Vec::new(),
                markers: Vec::new(),
            },
        }
    }
}

/// The key of a track kind.
fn track_kind_key(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Position => "position",
        TrackKind::Rotation => "rotation",
        TrackKind::Scale => "scale",
        TrackKind::Active => "active",
        TrackKind::Event => "event",
    }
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

/// The key of an interpolation.
fn interpolation_key(interpolation: Interpolation) -> &'static str {
    match interpolation {
        Interpolation::Nearest => "nearest",
        Interpolation::Cubic => "cubic",
        Interpolation::Linear => "linear",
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

/// The key of a loop mode.
fn loop_mode_key(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::Linear => "linear",
        LoopMode::PingPong => "pingpong",
        LoopMode::None => "none",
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
fn transition_key(transition: Transition) -> &'static str {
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
fn ease_key(ease: Ease) -> &'static str {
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

/// Orders keys by time, keeping the order of equal times.
fn sort_keys(keys: &mut [Key]) {
    keys.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Writes a key of a track.
fn write_key(kind: TrackKind, key: &Key) -> Value {
    let mut row = Value::object();
    row.set("time", Value::Number(f64::from(key.time)));
    match kind {
        TrackKind::Position | TrackKind::Scale => row.set("value", write_vec3(key.vector)),
        TrackKind::Rotation => row.set("value", write_quat(key.rotation)),
        TrackKind::Active => row.set("value", Value::Bool(key.flag)),
        TrackKind::Event => row.set("event", Value::text(key.event.as_str())),
    }
    if key.easing != Easing::default() {
        row.set(
            "transition",
            Value::text(transition_key(key.easing.transition)),
        );
        row.set("ease", Value::text(ease_key(key.easing.ease)));
    }
    row
}

/// Reads a key of a track.
fn read_key(kind: TrackKind, entry: &Value) -> Result<Key, String> {
    let mut key = Key {
        time: entry.number_or("time", 0.0) as f32,
        ..Key::default()
    };
    match kind {
        TrackKind::Position | TrackKind::Scale => key.vector = read_vec3(entry.find("value"))?,
        TrackKind::Rotation => key.rotation = read_quat(entry.find("value"))?,
        TrackKind::Active => key.flag = entry.bool_or("value", true),
        TrackKind::Event => key.event = entry.string_or_empty("event").to_owned(),
    }
    key.easing.transition = transition_from_key(entry.string_or("transition", "linear"));
    key.easing.ease = ease_from_key(entry.string_or("ease", "in_out"));
    Ok(key)
}

/// Serialises a clip file.
pub fn write_clip_text(asset: &ClipAsset) -> String {
    let tracks = asset
        .clip
        .tracks
        .iter()
        .map(|track| {
            let mut row = Value::object();
            row.set("kind", Value::text(track_kind_key(track.kind)));
            row.set("target", Value::text(track.target.as_str()));
            row.set(
                "interpolation",
                Value::text(interpolation_key(track.interpolation)),
            );
            row.set("enabled", Value::Bool(track.enabled));
            row.set(
                "keys",
                Value::Array(
                    track
                        .keys
                        .iter()
                        .map(|key| write_key(track.kind, key))
                        .collect(),
                ),
            );
            row
        })
        .collect();
    let markers = asset
        .clip
        .markers
        .iter()
        .map(|marker| {
            let mut row = Value::object();
            row.set("name", Value::text(marker.name.as_str()));
            row.set("time", Value::Number(f64::from(marker.time)));
            row
        })
        .collect();
    let mut document = Value::object();
    document.set("format", Value::text(FORMAT));
    document.set(
        "format_version",
        Value::Number(f64::from(CLIP_FORMAT_VERSION)),
    );
    document.set("name", Value::text(asset.name.as_str()));
    document.set(
        "duration_seconds",
        Value::Number(f64::from(asset.clip.duration)),
    );
    document.set("loop", Value::text(loop_mode_key(asset.clip.loop_mode)));
    document.set("step_seconds", Value::Number(f64::from(asset.step_seconds)));
    document.set("markers", Value::Array(markers));
    document.set("tracks", Value::Array(tracks));
    json::write(&document)
}

/// Parses a clip file; the identity is left unset.
pub fn read_clip_text(source: &str) -> Result<ClipAsset, String> {
    let document = json::parse(source)?;
    let found = document.string_or_empty("format");
    if found != FORMAT {
        return Err(format!("not a {FORMAT} clip (found \"{found}\")"));
    }
    let version = document.number_or("format_version", 0.0) as u32;
    if version != CLIP_FORMAT_VERSION {
        return Err(format!(
            "{FORMAT} format version {version} is not supported; version {CLIP_FORMAT_VERSION} is required"
        ));
    }
    let mut asset = ClipAsset {
        name: document.string_or_empty("name").to_owned(),
        step_seconds: document.number_or("step_seconds", f64::from(DEFAULT_STEP_SECONDS)) as f32,
        ..ClipAsset::default()
    };
    asset.clip.duration = document.number_or("duration_seconds", 1.0) as f32;
    asset.clip.loop_mode = loop_mode_from_key(document.string_or("loop", "none"));
    if let Some(markers) = document.find("markers").filter(|found| found.is_array()) {
        for row in markers.items() {
            asset.clip.markers.push(Marker {
                name: row.string_or_empty("name").to_owned(),
                time: row.number_or("time", 0.0) as f32,
            });
        }
        asset.clip.markers.sort_by(|left, right| {
            left.time
                .partial_cmp(&right.time)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let Some(tracks) = document.find("tracks").filter(|found| found.is_array()) else {
        return Ok(asset);
    };
    for row in tracks.items() {
        let kind = track_kind_from_key(row.string_or("kind", "position"));
        let mut track = Track {
            kind,
            interpolation: interpolation_from_key(row.string_or("interpolation", "linear")),
            target: row.string_or_empty("target").to_owned(),
            enabled: row.bool_or("enabled", true),
            keys: Vec::new(),
        };
        if let Some(keys) = row.find("keys").filter(|found| found.is_array()) {
            for entry in keys.items() {
                track.keys.push(read_key(kind, entry)?);
            }
        }
        sort_keys(&mut track.keys);
        asset.clip.tracks.push(track);
    }
    Ok(asset)
}

/// The problems of a clip, each as a sentence.
pub fn validate_clip(asset: &ClipAsset) -> Vec<String> {
    let clip = &asset.clip;
    let mut problems = Vec::new();
    if asset.name.is_empty() {
        problems.push("the clip has no name".to_owned());
    }
    if clip.duration <= 0.0 {
        problems.push("the clip duration is not positive".to_owned());
    }
    if asset.step_seconds <= 0.0 {
        problems.push("the clip step is not positive".to_owned());
    }
    if clip.tracks.is_empty() {
        problems.push("the clip has no tracks".to_owned());
    }
    for (index, marker) in clip.markers.iter().enumerate() {
        if marker.name.is_empty() {
            problems.push("a marker has no name".to_owned());
        }
        if marker.time < 0.0 || marker.time > clip.duration {
            problems.push(format!("marker {} is outside the duration", marker.name));
        }
        if clip
            .markers
            .iter()
            .skip(index + 1)
            .any(|other| other.name == marker.name)
        {
            problems.push(format!("marker {} is named twice", marker.name));
        }
    }
    for (index, track) in clip.tracks.iter().enumerate() {
        let place = format!("track {index}");
        if track.keys.is_empty() {
            problems.push(format!("{place} has no keys"));
        }
        if track
            .keys
            .iter()
            .any(|key| key.time < 0.0 || key.time > clip.duration)
        {
            problems.push(format!("{place} has a key outside the duration"));
        }
        if track.kind == TrackKind::Scale
            && track
                .keys
                .iter()
                .any(|key| key.vector.x == 0.0 || key.vector.y == 0.0 || key.vector.z == 0.0)
        {
            problems.push(format!("{place} has a zero scale key"));
        }
        if track.kind == TrackKind::Event && track.keys.iter().any(|key| key.event.is_empty()) {
            problems.push(format!("{place} has an unnamed event key"));
        }
        let duplicate = clip
            .tracks
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, other)| {
                other.kind == track.kind
                    && other.target == track.target
                    && track.kind != TrackKind::Event
            });
        if let Some((other, _)) = duplicate {
            problems.push(format!("{place} duplicates track {other}"));
        }
    }
    problems
}
