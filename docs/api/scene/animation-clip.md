# Animation clips

```cpp
#include <voxel/animation_clip.hpp>
```

An animation clip is a `.anim` asset: UTF-8 JSON with a `.meta` sidecar, written
by the same writer as `.scene` and `.audio`. `animation_clip_format_version` is
1, and a file naming another version is rejected rather than migrated.

```cpp
struct AnimationClipAsset {
    Guid id{};
    std::string name;
    float duration_seconds{1.0F};
    AnimationLoopMode loop{AnimationLoopMode::None};
    float step_seconds{animation_default_step_seconds};
    std::vector<AnimationTrack> tracks;
    std::vector<AnimationMarker> markers;
};

struct AnimationMarker {
    std::string name;
    float time{};
};

struct AnimationTrack {
    AnimationTrackKind kind{AnimationTrackKind::Position};
    AnimationInterpolation interpolation{AnimationInterpolation::Linear};
    std::string target;
    bool enabled{true};
    std::vector<AnimationKey> keys;
};

struct AnimationKey {
    float time{};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
    std::string event;
    AnimationEasing easing{};
};

struct AnimationEasing {
    AnimationTransition transition{AnimationTransition::Linear};
    AnimationEase ease{AnimationEase::InOut};
};
```

A key carries the member its track's kind reads: `vector` for `Position` and
`Scale`, `rotation` for `Rotation`, `flag` for `Active`, `event` for `Event`.
The other members are written by neither the reader nor the writer.

`easing` shapes the segment that *starts* at this key: the blend towards the
next key runs through `animation_ease_curve` before the track interpolates. A
`Linear` transition is the identity, so a key that eases nothing costs nothing
and is left out of the file.

`name` is how a player addresses the clip, not the file name; `load_animation_clip`
falls back to the file stem when the field is empty. `id` comes from the `.meta`
sidecar, never from the document.

| Enum | Keys in the file |
| --- | --- |
| `AnimationTrackKind` | `position`, `rotation`, `scale`, `active`, `event` |
| `AnimationInterpolation` | `linear`, `nearest`, `cubic` |
| `AnimationLoopMode` | `none`, `linear`, `pingpong` |
| `AnimationTransition` | `linear`, `sine`, `quad`, `cubic`, `expo`, `circ`, `back` |
| `AnimationEase` | `in`, `out`, `in_out`, `out_in` |

Each has a `*_key` and a `*_from_key` function; an unknown key reads as the
first value rather than throwing.

## Keys

```cpp
void sort_animation_keys(AnimationTrack& track);
std::size_t set_animation_key(AnimationTrack& track, AnimationKey key);
bool erase_animation_key(AnimationTrack& track, float time);
std::size_t find_animation_key(const AnimationTrack& track, float time) noexcept;
```

```cpp
void sort_animation_markers(AnimationClipAsset& clip);
void set_animation_marker(AnimationClipAsset& clip, AnimationMarker marker);
bool erase_animation_marker(AnimationClipAsset& clip, std::string_view name);
const AnimationMarker* find_animation_marker(const AnimationClipAsset& clip,
                                             std::string_view name) noexcept;
```

Markers name a time in the clip. They are unique by name, kept sorted by time,
and are what `AnimationPlayer::play_section_with_markers` resolves against.

Keys are kept sorted by time. `set_animation_key` replaces a key within a
tenth of a millisecond of the given time and otherwise inserts one, so writing
the same time twice edits rather than duplicates. `find_animation_key` returns
`keys.size()` when there is none.

## Sampling

```cpp
Vec3 sample_animation_vector(const AnimationTrack& track, float time, Vec3 fallback) noexcept;
Quat sample_animation_rotation(const AnimationTrack& track, float time, Quat fallback) noexcept;
bool sample_animation_flag(const AnimationTrack& track, float time, bool fallback) noexcept;
std::vector<std::size_t> animation_keys_in_range(const AnimationTrack& track,
                                                 const AnimationRange& range);
float animation_ease_curve(float blend, AnimationEasing easing) noexcept;
bool animation_track_is_vector(AnimationTrackKind kind) noexcept;
Vec3 animation_track_rest_vector(AnimationTrackKind kind) noexcept;
```

The sampling functions marshal the track's keys to the Rust `voxel_animation`
crate, which does the evaluation. An empty track samples as the fallback. Times outside the keyed range hold the
nearest key. Rotations slerp; positions and scales lerp; flags step. `Cubic`
interpolation runs a Catmull-Rom spline through the two neighbouring keys
instead, clamping at the ends and renormalising rotations, so it overshoots
where the linear form would corner.

`animation_track_rest_vector` is the value a vector track falls back to with no
keys: zero for a position, one for a scale.

`AnimationRange{from, to, low, high, wrapped}` is one advance's traversal,
`low` and `high` being the bounds it wraps between — the clip, or the played
section.
`animation_keys_in_range` returns the keys crossed in `(from, to]`, in the order
they were crossed, counting backwards when `to` precedes `from` and taking both
sides of the boundary when `wrapped` is set. It is what turns event keys into
`AnimationTrigger`s.

## Files

```cpp
std::string write_animation_clip_text(const AnimationClipAsset& clip);
AnimationClipAsset read_animation_clip_text(std::string_view source);
AnimationClipAsset load_animation_clip(const std::filesystem::path& path);
Guid save_animation_clip(const AnimationClipAsset& clip,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory = {});
std::vector<std::string> validate_animation_clip(const AnimationClipAsset& clip);
```

`save_animation_clip` writes through the replace-and-keep-a-backup path and
ensures the `.meta` sidecar, returning the asset id. `validate_animation_clip`
reports an empty name, a non-positive duration or step, a track with no keys, a
key outside the duration, an unnamed event key, a zero scale key, a marker with
no name, a marker outside the duration, a marker named twice, and two tracks
writing the same target and kind.
