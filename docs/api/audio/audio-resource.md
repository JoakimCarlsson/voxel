# Audio resources

```rust
use voxel_engine::audio::{Range, SelectionMode, Selector};
use voxel_engine::document::{AudioEntry, AudioResource};
```

A `.audio` file is an authored selection resource: an ordered list of clips
with weights, a selection mode, recent-repeat avoidance and gain and pitch
ranges. It is what footsteps, impacts, weapons, props, dialogue variants and
ambience all use, so the engine needs no footstep-specific policy and no
surface-material rules.

Selection happens when playback begins. The resource has no timer of its own
and never inspects the world: game code decides when to trigger it.

## The file

Like scenes and prefabs, a `.audio` file is versioned JSON with a committed
`.meta` sidecar. `AUDIO_RESOURCE_FORMAT_VERSION` is 1 and the file's `format`
is `voxel.audio`. Reading a file whose version differs returns an error naming
the version found and the version required; there are no migration chains.

```rust
pub fn write_audio_text(asset: &AudioResource) -> String;
pub fn read_audio_text(source: &str) -> Result<AudioResource, String>;
pub fn validate_audio(asset: &AudioResource) -> Vec<String>;
```

These live in `voxel_document`. `read_audio_text` leaves `id` unset; the id comes
from the sidecar. To write a file, pass `write_audio_text(&asset)` to
`replace_file(path, bytes, backup_directory)`, which writes through a temporary
file and keeps one backup when a backup directory is given, then call
`ensure_asset_meta(path, false)` to create the sidecar when the file is new and
read its `id`. To read one, use
[`AssetLibrary::audio_resource`](../asset-library.md), which fills in `id`.

## `AudioResource`

| Field | Default | Notes |
| --- | --- | --- |
| `id` | `Guid::NONE` | From the `.meta` sidecar. |
| `mode` | `Random` | `Sequential`, `Shuffle` or `Random`. |
| `avoid_recent` | 1 | How many recent entries a selection refuses to repeat. It is clamped so at least one entry stays available. |
| `gain` | 1 to 1 | `Range` multiplied into the chosen entry's own gain. |
| `pitch` | 1 to 1 | `Range` applied as a playback rate. |
| `bus` | 0 | Optional routing hint (a bus identifier); a source's own bus wins. |
| `entries` | empty | |

An `AudioEntry` is a stable `id`, an `AssetReference` `clip`, a `weight` and a
`gain`, both defaulting to 1. Reading orders an inverted `Range`.

## `Selector`

```rust
let mut selector = Selector::new(seed);
let chosen = selector.select(&shape);
```

`select` takes a `ResourceShape` (mode, `avoid_recent`, ranges and one
`EntryShape { weight, gain }` per entry), which is what the world builds from an
`AudioResource`. `Selection` carries the chosen entry `entry` and the `gain` and
`pitch` the ranges produced. `is_valid()` is false when the resource has no
entries.

Selection is deterministic in the seed, so two selectors built with the same
seed make the same choices and a test can assert an exact sequence:

- `Sequential` walks the entries in order and wraps.
- `Shuffle` deals a shuffled bag and refills it when it empties, avoiding an
  immediate repeat across the seam.
- `Random` draws by weight, skipping the recently used entries. When every
  remaining weight is zero the recent list is cleared rather than picking
  nothing.

`reset()` forgets the cursor, the bag and the recent list.

## Validation

`validate_audio(&asset)` returns a list of human-readable problems: no entries,
an entry with no clip, a negative weight or gain, every weight zero, an
`avoid_recent` that leaves nothing to choose, or an inverted gain or pitch
range. `voxel validate` reports the same list, and the editor's Audio Resource
panel shows it live.

## Example

```rust
let mut steps = AudioResource {
    mode: SelectionMode::Shuffle,
    avoid_recent: 2,
    pitch: Range { minimum: 0.95, maximum: 1.05 },
    ..AudioResource::default()
};
for path in ["audio/step_a.wav", "audio/step_b.wav"] {
    steps.entries.push(AudioEntry {
        id: Guid::generate(),
        clip: AssetReference {
            asset: assets.index().id_for(path),
            last_known_path: path.to_owned(),
        },
        ..AudioEntry::default()
    });
}
let target = root.join("audio/steps.audio");
replace_file(&target, write_audio_text(&steps).as_bytes(), None)?;
ensure_asset_meta(&target, false)?;
```

See also: [Audio values](audio.md), [Audio clips](audio-clip.md),
[Audio world](audio-world.md), [Property values](../authoring/property.md).
