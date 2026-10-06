# Audio values

```rust
use voxel_engine::audio::{Attenuation, Cone, Environment, Mix, MixBus, Rolloff};
```

`voxel_engine::audio` is the `voxel_audio` crate. Its small value types are
`Copy` where they can be and own nothing, so they are safe to store in authored
data or game state.

## Frames and units

Scheduling uses a duration on the mixer clock, counted in output frames as an
`i64`. It never assumes a sample rate and never uses the render-frame index.
Convert with `frames_from_seconds(seconds: f64, sample_rate: u32) -> i64` and
`seconds_from_frames(frames: i64, sample_rate: u32) -> f64`; a zero rate gives
zero. Read the current clock with [`AudioWorld::clock`](audio-world.md).

`decibels_to_gain` and `gain_to_decibels` convert between the two, clamping at
-80 dB. `DEFAULT_SAMPLE_RATE` is 48000, `CHANNELS` is 2 and
`DEFAULT_VOICE_BUDGET` is 64.

## Buses

A bus is identified by a `u32` derived from its name with `bus_id(name: &[u8])`,
an FNV-1a hash that ignores ASCII case, so `Master` and `master` are the same
bus. An identifier is never an editor display index, so it survives reordering
and serialisation. Zero means no bus.

The default buses are the constants in `bus_names`: `MASTER`, `MUSIC`,
`EFFECTS`, `AMBIENT` and `UI`, listed together in `BUILTIN`.
[`AudioWorld`](audio-world.md) creates all five and any bus a game adds, up to
`BUS_CAPACITY` (32).

| Type | Members |
| --- | --- |
| `BusSettings` | `gain`, `muted`, `low_pass` (1 is open, 0 is fully damped), `reverb_send` |
| `ReverbSettings` | `send`, `decay_seconds`, `damping` |

## Attenuation and cones

| Type | Members | Notes |
| --- | --- | --- |
| `Rolloff` | `InverseDistance`, `Linear`, `None` | `None` keeps full gain at every distance. |
| `Attenuation` | `rolloff`, `minimum_distance` (1 m), `maximum_distance` (100 m) | Gain is 1 within the minimum distance and 0 beyond the maximum. Distances are metres. |
| `Cone` | `inner_degrees` (360), `outer_degrees` (360), `outer_gain` (0) | Full cone angles, not half-angles. A cone is non-directional while `outer_degrees` is 360, which is the default. |

Between the inner and outer cone the gain interpolates linearly from 1 to
`outer_gain`. Custom attenuation curves are later work: the property model has
no curve type yet.

`distance_attenuation`, `cone_attenuation`, `doppler_rate` and
`spatialize(&SpatialInput) -> SpatialResult` are the stateless functions the
world uses, exposed for tests and tools. `SpatialResult` carries the left and
right gains, the combined gain, the Doppler rate and the distance.

## Playback status

```rust
pub enum PlaybackState { Invalid, Playing, Paused, Finished }

pub struct PlaybackStatus {
    pub state: PlaybackState,
    pub virtualized: bool,
    pub position: i64,
}
```

`virtualized` is true while the voice is tracked but not physically mixed
because the voice budget is full. It makes voice-budget behaviour observable
instead of silently dropping sound. `Invalid` means the handle no longer names
a playback: it finished and was reclaimed, or it never existed. `position` is in
source frames.

## One-shots

`OneShot` is the whole argument list of
[`AudioWorld::play_one_shot`](audio-world.md): a resource handle, a world
position and velocity, whether it is spatial, and bus, gain, pitch, priority,
reverb send and attenuation. `OneShot::new(resource)` gives a spatial shot at the
origin with unity gain and pitch on the master bus. It is the natural call for
footsteps and impacts, which need no persistent source.

## Environment

`Environment` is the blendable state an [audio zone](audio-zone.md)
contributes: reverb send, decay and damping, high-frequency damping and ambient
gain. `blend(from, to, weight)` interpolates it.

## Mix states

`MixBus` is one bus's contribution to a whole-mix state: a `gain` multiplier, a
`low_pass` ceiling and an added `reverb_send`. `MixBus::rest(bus)` changes
nothing. A set of them plus a master gain is a `Mix`, which is what pause,
underwater or indoor is expressed as. It is a typed value, not a
string-addressed DSP parameter, and it overlays the buses rather than replacing
what a game set on them. See [Audio world](audio-world.md#mix-states).

## Streaming

`StreamPolicy` is `Automatic`, `Decompressed` or `Stream`. It is asset metadata
rather than a source property, so the same clip streams the same way wherever it
is played. `Automatic` resolves through
[`resolved_stream_policy`](audio-clip.md).

## Stats

`Stats` reports sources, live voices, audible and virtual voices, stolen
voices, dropped commands, obstruction queries this frame and frames rendered
since startup. Dropped commands are the honest signal that the bounded
main-to-audio queue overflowed.

See also: [Audio clips](audio-clip.md), [Audio resources](audio-resource.md),
[Audio world](audio-world.md), [Audio zones](audio-zone.md),
[Handle](../core/handle.md).
