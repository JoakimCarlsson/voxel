# Animation clips

```rust
use voxel_document::{ClipAsset, read_clip_text, write_clip_text, validate_clip};
use voxel_animation::{Clip, Track, Key, Marker, Easing};
```

An animation clip is a `.anim` asset: UTF-8 JSON with a `.meta` sidecar, written by the same writer as `.scene` and `.audio`. `CLIP_FORMAT_VERSION` is 1, and a file naming another version is rejected rather than migrated.

The authored data types live in `voxel_animation` and the file wrapper in `voxel_document`.

```rust
pub struct ClipAsset {
    pub id: Guid,
    pub name: String,
    pub step_seconds: f32,
    pub clip: Clip,
}

pub struct Clip {
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub tracks: Vec<Track>,
    pub markers: Vec<Marker>,
}

pub struct Marker {
    pub name: String,
    pub time: f32,
}

pub struct Track {
    pub kind: TrackKind,
    pub interpolation: Interpolation,
    pub target: String,
    pub enabled: bool,
    pub keys: Vec<Key>,
}

pub struct Key {
    pub time: f32,
    pub vector: Vec3,
    pub rotation: Quat,
    pub flag: bool,
    pub event: String,
    pub easing: Easing,
}

pub struct Easing {
    pub transition: Transition,
    pub ease: Ease,
}
```

`ClipAsset::default()` is an unnamed one-second clip with no tracks and a `step_seconds` of `DEFAULT_STEP_SECONDS` (one thirtieth of a second). A `Key` defaults to time zero with `flag: true`.

A key carries the member its track's kind reads: `vector` for `Position` and `Scale`, `rotation` for `Rotation`, `flag` for `Active`, `event` for `Event`. The other members are written by neither the reader nor the writer.

`easing` shapes the segment that *starts* at this key: the blend towards the next key runs through `ease_curve` before the track interpolates. A `Linear` transition is the identity, so a key that eases nothing costs nothing and is left out of the file.

`name` is how a player addresses the clip, not the file name; the asset library falls back to the file stem when the field is empty. `id` comes from the `.meta` sidecar, never from the document.

| Enum | Keys in the file |
| --- | --- |
| `TrackKind` | `position`, `rotation`, `scale`, `active`, `event` |
| `Interpolation` | `linear`, `nearest`, `cubic` |
| `LoopMode` | `none`, `linear`, `pingpong` |
| `Transition` | `linear`, `sine`, `quad`, `cubic`, `expo`, `circ`, `back` |
| `Ease` | `in`, `out`, `in_out`, `out_in` |

An unknown key reads as the first value rather than failing.

## Keys and markers

Keys are kept sorted by time and markers by time; `read_clip_text` sorts both. Markers name a time in the clip, are unique by name, and are what `Player::play_section_with_markers` resolves against. `Clip::marker(name)` finds the first marker with a name. The editor and the `voxel` animation commands replace a key within a tenth of a millisecond of the given time and otherwise insert one, so writing the same time twice edits rather than duplicates.

## Sampling

```rust
pub fn sample_vector(keys: &[Key], interpolation: Interpolation, time: f32, fallback: Vec3) -> Vec3;
pub fn sample_rotation(keys: &[Key], interpolation: Interpolation, time: f32, fallback: Quat) -> Quat;
pub fn sample_flag(keys: &[Key], time: f32, fallback: bool) -> bool;
pub fn keys_in_range(keys: &[Key], range: &Range) -> Vec<usize>;
pub fn ease_curve(blend: f32, easing: Easing) -> f32;
```

An empty track samples as the fallback. Times outside the keyed range hold the nearest key. Rotations slerp; positions and scales lerp; flags step. `Cubic` interpolation runs a Catmull-Rom spline through the two neighbouring keys instead, clamping at the ends and renormalising rotations, so it overshoots where the linear form would corner.

`TrackKind::rest_vector()` is the value a vector track falls back to with no keys: zero for a position, one for a scale.

`Range { from, to, low, high, wrapped }` is one advance's traversal, `low` and `high` being the bounds it wraps between: the clip, or the played section. `keys_in_range` returns the indices of the keys crossed in `(from, to]`, in the order they were crossed, counting backwards when `to` precedes `from` and taking both sides of the boundary when `wrapped` is set. It is what turns event keys into `Trigger`s.

## Files

```rust
pub fn write_clip_text(asset: &ClipAsset) -> String;
pub fn read_clip_text(source: &str) -> Result<ClipAsset, String>;
pub fn validate_clip(asset: &ClipAsset) -> Vec<String>;
```

`read_clip_text` leaves `id` unset; `AssetLibrary::animation_clip` and `animation_clip_of` load a file with its sidecar identity and name fallback. Files are written with `replace_file` and the sidecar ensured with `ensure_asset_meta`, both from `voxel_document`. `validate_clip` reports an empty name, a non-positive duration or step, a clip or track with no tracks or keys, a key outside the duration, an unnamed event key, a zero scale key, a marker with no name, a marker outside the duration, a marker named twice, and two tracks writing the same target and kind.
