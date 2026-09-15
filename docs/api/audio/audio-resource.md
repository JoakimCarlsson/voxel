# Audio resources

```cpp
#include <voxel/audio_resource.hpp>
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
`.meta` sidecar. `audio_resource_format_version` is 1 and
`audio_resource_extension` is `".audio"`. Reading a file whose version differs
throws, naming the version found and the version required; there are no
migration chains.

```cpp
[[nodiscard]] std::string write_audio_resource_text(const AudioResourceAsset&);
[[nodiscard]] AudioResourceAsset read_audio_resource_text(std::string_view);
[[nodiscard]] AudioResourceAsset load_audio_resource(const std::filesystem::path&);
Guid save_audio_resource(const AudioResourceAsset&, const std::filesystem::path&,
                         const std::filesystem::path& backup_directory = {});
```

`save_audio_resource` writes through a temporary file, keeps one backup when a
backup directory is given, and returns the asset's `Guid`, creating the sidecar
when the file is new.

## `AudioResourceAsset`

| Member | Default | Notes |
| --- | --- | --- |
| `id` | invalid | From the `.meta` sidecar. |
| `mode` | `Random` | `Sequential`, `Shuffle` or `Random`. |
| `avoid_recent` | 1 | How many recent entries a selection refuses to repeat. It is clamped so at least one entry stays available. |
| `gain` | 1 to 1 | `AudioRange` multiplied into the chosen entry's own gain. |
| `pitch` | 1 to 1 | `AudioRange` applied as a playback rate. |
| `bus` | none | Optional routing hint; a source's own bus wins. |
| `entries` | empty | |

An `AudioResourceEntry` is a stable `id`, an `AssetReference` to a clip, a
`weight` and a `gain`.

## `AudioSelector`

```cpp
AudioSelector selector{seed};
const AudioSelection chosen = selector.select(asset);
```

`AudioSelection` carries the chosen entry index and the gain and pitch the
ranges produced. `valid()` is false when the resource has no entries.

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

`validate_audio_resource(asset)` returns a list of human-readable problems:
no entries, an entry with no clip, a negative weight or gain, every weight
zero, an `avoid_recent` that leaves nothing to choose, or an inverted gain or
pitch range. `voxel validate` reports the same list, and the editor's Audio
Resource panel shows it live.

## Example

```cpp
voxel::AudioResourceAsset steps;
steps.mode = voxel::AudioSelectionMode::Shuffle;
steps.avoid_recent = 2;
steps.pitch = voxel::AudioRange{0.95F, 1.05F};
for (const std::string& path : {"audio/step_a.wav", "audio/step_b.wav"}) {
    voxel::AudioResourceEntry entry;
    entry.id = voxel::generate_guid();
    entry.clip = voxel::AssetReference{assets.index().id_for(path), path};
    steps.entries.push_back(entry);
}
static_cast<void>(voxel::save_audio_resource(steps, root / "audio/steps.audio"));
```

See also: [Audio values](audio.md), [Audio clips](audio-clip.md),
[Audio world](audio-world.md), [Property values](../authoring/property.md).
