//! The `.audio` file: a selection resource over several clips.

use voxel_audio::{Range, SelectionMode};

use crate::guid::Guid;
use crate::json::{self, Value};
use crate::property::AssetReference;
use crate::property_json::{guid_text, read_asset_reference, read_guid, write_asset_reference};

/// The version every audio resource file is written at and read at.
pub const AUDIO_RESOURCE_FORMAT_VERSION: u32 = 1;
/// The format name stored in an audio resource file.
const FORMAT: &str = "voxel.audio";

/// One clip a selection resource can choose.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioEntry {
    /// The entry identity.
    pub id: Guid,
    /// The clip asset.
    pub clip: AssetReference,
    /// The relative chance under random selection.
    pub weight: f32,
    /// The entry's own gain.
    pub gain: f32,
}

impl Default for AudioEntry {
    /// An entry with no clip, weight one and gain one.
    fn default() -> Self {
        Self {
            id: Guid::NONE,
            clip: AssetReference::default(),
            weight: 1.0,
            gain: 1.0,
        }
    }
}

/// An authored selection resource.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioResource {
    /// The asset identity from the sidecar.
    pub id: Guid,
    /// How entries are stepped through.
    pub mode: SelectionMode,
    /// How many recently played entries are skipped.
    pub avoid_recent: u32,
    /// The gain variation range.
    pub gain: Range,
    /// The pitch variation range.
    pub pitch: Range,
    /// The bus the resource plays on.
    pub bus: u32,
    /// The entries.
    pub entries: Vec<AudioEntry>,
}

impl Default for AudioResource {
    /// A random selection that avoids the last entry, with no variation.
    fn default() -> Self {
        Self {
            id: Guid::NONE,
            mode: SelectionMode::Random,
            avoid_recent: 1,
            gain: Range::default(),
            pitch: Range::default(),
            bus: 0,
            entries: Vec::new(),
        }
    }
}

/// The key of a selection mode.
const fn mode_key(mode: SelectionMode) -> &'static str {
    match mode {
        SelectionMode::Sequential => "sequential",
        SelectionMode::Shuffle => "shuffle",
        SelectionMode::Random => "random",
    }
}

/// The selection mode a key names; random for an unknown key.
fn mode_from_key(key: &str) -> SelectionMode {
    match key {
        "sequential" => SelectionMode::Sequential,
        "shuffle" => SelectionMode::Shuffle,
        _ => SelectionMode::Random,
    }
}

/// Writes a range.
fn write_range(range: Range) -> Value {
    let mut result = Value::object();
    result.set("minimum", Value::Number(f64::from(range.minimum)));
    result.set("maximum", Value::Number(f64::from(range.maximum)));
    result
}

/// Reads a range, defaulting absent bounds to one and ordering them.
fn read_range(source: Option<&Value>) -> Range {
    let Some(source) = source else {
        return Range::default();
    };
    let mut range = Range {
        minimum: source.number_or("minimum", 1.0) as f32,
        maximum: source.number_or("maximum", 1.0) as f32,
    };
    if range.maximum < range.minimum {
        std::mem::swap(&mut range.minimum, &mut range.maximum);
    }
    range
}

/// Serialises an audio resource file.
pub fn write_audio_text(asset: &AudioResource) -> String {
    let entries = asset
        .entries
        .iter()
        .map(|entry| {
            let mut row = Value::object();
            row.set("id", guid_text(entry.id));
            row.set("clip", write_asset_reference(&entry.clip));
            row.set("weight", Value::Number(f64::from(entry.weight)));
            row.set("gain", Value::Number(f64::from(entry.gain)));
            row
        })
        .collect();
    let mut document = Value::object();
    document.set("format", Value::text(FORMAT));
    document.set(
        "format_version",
        Value::Number(f64::from(AUDIO_RESOURCE_FORMAT_VERSION)),
    );
    document.set("mode", Value::text(mode_key(asset.mode)));
    document.set("avoid_recent", Value::Number(f64::from(asset.avoid_recent)));
    document.set("gain", write_range(asset.gain));
    document.set("pitch", write_range(asset.pitch));
    document.set("bus", Value::Number(f64::from(asset.bus)));
    document.set("entries", Value::Array(entries));
    json::write(&document)
}

/// Parses an audio resource file; the identity is left unset.
pub fn read_audio_text(source: &str) -> Result<AudioResource, String> {
    let document = json::parse(source)?;
    let found = document.string_or_empty("format");
    if found != FORMAT {
        return Err(format!("not a {FORMAT} resource (found \"{found}\")"));
    }
    let version = document.number_or("format_version", 0.0) as u32;
    if version != AUDIO_RESOURCE_FORMAT_VERSION {
        return Err(format!(
            "{FORMAT} format version {version} is not supported; version {AUDIO_RESOURCE_FORMAT_VERSION} is required"
        ));
    }
    let mut asset = AudioResource {
        mode: mode_from_key(document.string_or("mode", "random")),
        avoid_recent: document.number_or("avoid_recent", 1.0) as u32,
        gain: read_range(document.find("gain")),
        pitch: read_range(document.find("pitch")),
        bus: document.number_or("bus", 0.0) as u32,
        ..AudioResource::default()
    };
    if let Some(entries) = document.find("entries").filter(|found| found.is_array()) {
        for row in entries.items() {
            asset.entries.push(AudioEntry {
                id: read_guid(row, "id")?,
                clip: read_asset_reference(row.find("clip"))?,
                weight: row.number_or("weight", 1.0) as f32,
                gain: row.number_or("gain", 1.0) as f32,
            });
        }
    }
    Ok(asset)
}

/// The problems of an audio resource, each as a sentence.
pub fn validate_audio(asset: &AudioResource) -> Vec<String> {
    let mut problems = Vec::new();
    if asset.entries.is_empty() {
        problems.push("the selection resource has no entries".to_owned());
    }
    let mut total = 0.0_f32;
    for (index, entry) in asset.entries.iter().enumerate() {
        let place = format!("entry {index}");
        if !entry.clip.asset.valid() {
            problems.push(format!("{place} references no clip"));
        }
        if entry.weight < 0.0 {
            problems.push(format!("{place} has a negative weight"));
        }
        if entry.gain < 0.0 {
            problems.push(format!("{place} has a negative gain"));
        }
        total += entry.weight.max(0.0);
    }
    if !asset.entries.is_empty() && total <= 0.0 {
        problems.push("every entry weight is zero".to_owned());
    }
    let count = asset.entries.len();
    if usize::try_from(asset.avoid_recent).is_ok_and(|avoid| avoid >= count) && count > 1 {
        problems.push("avoid_recent must leave at least one entry available".to_owned());
    }
    if asset.gain.minimum < 0.0 || asset.gain.maximum < asset.gain.minimum {
        problems.push("the gain range is inverted or negative".to_owned());
    }
    if asset.pitch.minimum <= 0.0 || asset.pitch.maximum < asset.pitch.minimum {
        problems.push("the pitch range is inverted or not positive".to_owned());
    }
    problems
}
