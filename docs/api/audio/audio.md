# Audio values

```cpp
#include <voxel/audio.hpp>
```

The small value types every other audio header builds on. Nothing here owns
anything, so these types are cheap to copy and safe to store in authored data
or game state.

## `AudioFrames`

A duration on the mixer clock, in output frames. It is the only time unit the
public API accepts, so scheduling never assumes a sample rate and never uses
the render-frame index.

```cpp
struct AudioFrames { std::int64_t value{}; };
```

`+`, `-` and the comparisons are defined. Convert with
`audio_frames_from_seconds(seconds, sample_rate)` and
`audio_seconds_from_frames(frames, sample_rate)`. Read the current clock with
[`AudioWorld::clock`](audio-world.md).

## `AudioBusId`

A stable identifier for a mix destination, derived from the bus's name with
`audio_bus_id(name)`. Names are compared case-insensitively, so `Master` and
`master` are the same bus. An identifier is never an editor display index, so
it survives reordering and serialisation.

The default buses are in `namespace audio_buses`: `master`, `music`,
`effects`, `ambient` and `ui`. [`AudioWorld`](audio-world.md) creates all five
and any bus a game adds.

## Attenuation and cones

| Type | Members | Notes |
| --- | --- | --- |
| `AudioRolloff` | `InverseDistance`, `Linear`, `None` | `None` keeps full gain at every distance. |
| `AudioAttenuation` | `rolloff`, `minimum_distance` (1 m), `maximum_distance` (100 m) | Gain is 1 within the minimum distance and 0 beyond the maximum. Distances are metres. |
| `AudioCone` | `inner_degrees` (360), `outer_degrees` (360), `outer_gain` (0) | Full cone angles, not half-angles. `directional()` is false while `outer_degrees` is 360, which is the non-directional default. |

Between the inner and outer cone the gain interpolates linearly from 1 to
`outer_gain`. Custom attenuation curves are later work: the property model has
no curve type yet.

## Playback status

```cpp
enum class AudioPlaybackState { Invalid, Playing, Paused, Finished };

struct AudioPlaybackStatus {
    AudioPlaybackState state{AudioPlaybackState::Invalid};
    bool virtualized{};
    AudioFrames position{};
};
```

`virtualized` is true while the voice is tracked but not physically mixed
because the voice budget is full. It makes voice-budget behaviour observable
instead of silently dropping sound. `Invalid` means the handle no longer names
a playback: it finished and was reclaimed, or it never existed.

## One-shots

`AudioOneShot` is the whole argument list of
[`AudioWorld::play_one_shot`](audio-world.md): a resource, a world position and
velocity, whether it is spatial, and bus, gain, pitch, priority, reverb send and
attenuation overrides. It is the natural call for footsteps and impacts, which
need no persistent source.

## Buses and reverb

| Type | Members |
| --- | --- |
| `AudioBusSettings` | `gain`, `muted`, `low_pass` (1 is open, 0 is fully damped), `reverb_send` |
| `AudioReverb` | `send`, `decay_seconds`, `damping` |

## Mix states

`AudioMixBus` is one bus's contribution to a whole-mix state: a `gain`
multiplier, a `low_pass` ceiling and an added `reverb_send`. A set of them plus
a master gain is an [`AudioMix`](audio-world.md), which is what pause,
underwater or indoor is expressed as. It is a typed value, not a string-addressed
DSP parameter, and it overlays the buses rather than replacing what a game set
on them.

## Streaming

`AudioStreamPolicy` is `Automatic`, `Decompressed` or `Stream`. It is asset
metadata rather than a source property, so the same clip streams the same way
wherever it is played. `Automatic` resolves through
[`resolved_stream_policy`](audio-clip.md).

## Stats

`AudioStats` reports sources, live voices, audible and virtual voices, stolen
voices, dropped commands, obstruction queries this frame and frames rendered
since startup. Dropped commands are the honest signal that the bounded
main-to-audio queue overflowed.

## Helpers

`audio_decibels_to_gain` and `audio_gain_to_decibels` convert between the two,
clamping at -80 dB. `audio_default_sample_rate` is 48000, `audio_channel_count`
is 2 and `audio_default_voice_budget` is 64.

See also: [Audio clips](audio-clip.md), [Audio resources](audio-resource.md),
[Audio world](audio-world.md), [Audio zones](audio-zone.md),
[Handle](../core/handle.md).
