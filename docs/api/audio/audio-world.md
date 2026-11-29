# Audio world

```rust
use voxel_engine::audio::{AudioWorld, Backend, WorldConfig};
use voxel_audio_device::{AudioConfig, create_world};
```

`AudioWorld` owns clips, selection resources, sources, listeners, zones, mix
buses, playback voices and the boundary to the backend. A
[Scene](../scene/scene.md) owns one, reachable through `Scene::audio()` and
`Scene::audio_mut()`, exactly as it owns its physics world. Audio knows nothing
about the scene: the scene layer submits poses into it and reads queries back
out. Handles are `voxel_engine::Handle` values; the invalid default names
nothing.

## Configuration

```rust
pub struct WorldConfig {
    pub backend: Backend,          // Null
    pub sample_rate: u32,          // 48000
    pub voice_budget: u32,         // 64
    pub command_capacity: u32,     // 1024, at least 16
    pub stream_voices: u32,        // 4
    pub stream_buffer_frames: u32, // 16384, at least 1024
    pub ramp_seconds: f32,         // 0.02
}
```

| `Backend` | Who advances the mixer |
| --- | --- |
| `Null` | `update` advances it in real time and discards the output. Headless default. |
| `Offline` | Only an explicit `render` advances it, so tests get deterministic PCM. |
| `Device` | The device callback advances it on the audio thread. |

`voxel_audio_device::create_world(&AudioConfig) -> (Option<Output>, AudioWorld)`
builds a world that opens streamed files with `DecoderOpener`;
`create_world_with(&AudioConfig, Box<dyn StreamOpener>)` takes the opener, which
is how the scene's world streams from a published game's asset pack.
`AudioConfig` is a `WorldConfig` plus `device_name`. For
`Backend::Device` it opens the device first, because the device decides the
sample rate. A device that cannot be opened falls back to the default device and
then to `Null`, leaving `backend()` and `diagnostic()` to say so rather than
leaving a half-initialised world behind. Drop the returned `Output` before the
world.

`Scene::configure_audio(&AudioConfig)` replaces the scene's world and returns an
error once the scene owns audio objects. The engine's frame loop asks for
`Device` when it has a window; the editor never opens one.

`ramp_seconds` is how long a gain, filter or send change takes to reach its new
value, which is what keeps parameter changes from clicking.

`stream_voices` is how many streamed sounds can be audible at once and
`stream_buffer_frames` how far ahead each one decodes. A streamed playback that
cannot claim one of the rings stays virtualised until one frees up, exactly as
it would if the voice budget were full. Refilling happens on the main thread
inside `update`; the audio thread only pops frames, so it never reads a file
and never allocates. A ring that runs dry counts an underrun and the voice
plays silence rather than stuttering or blocking.

## Clips and resources

| Method | Notes |
| --- | --- |
| `add_clip(Clip) -> Handle` | Registers the decoded clip. |
| `add_streaming_clip(&Path) -> Result<Handle, Error>` | Reads the header and keeps the path. Each voice on it decodes into its own bounded ring instead of holding the whole file. Fails if the file cannot be opened or the world's opener cannot stream its format. |
| `clip_streams(handle)` | Whether that clip streams. |
| `has_clip`, `clip_exists`, `clip_info`, `clips` | `clip_info` returns `None` for a dead handle. |
| `destroy_clip` | Stops every voice on the clip and frees it once the mixer has released it. |
| `add_resource(ResourceShape, &[Handle])` | A selection resource, with one clip handle per authored entry. |
| `add_clip_resource(clip)` | One clip as a playable resource. |
| `has_resource`, `destroy_resource`, `resources`, `resource_clip` | |

The scene layer keeps a `Guid`-keyed cache so each asset loads once.
`Scene::audio_resource_handle(assets, &reference)` in
[scene audio](../scene/scene-audio.md) is the call a game actually makes.

## Buses

`create_bus(name) -> Result<u32, Error>` returns the existing identifier when the
name is already taken and fails when all 32 buses are in use. `bus(id)` and
`bus_mut(id)` give the `AudioBus` to read or change gain, mute, low-pass and
reverb send (`set_gain`, `set_muted`, `set_low_pass`, `set_reverb_send`);
`find_bus(name)`, `has_bus`, `buses()` and `master_bus()` complete the set. Gain
clamps at 0 and the filter and send clamp to [0, 1].

## Sources

`create_source() -> Handle` makes an `AudioSource` routed to the `effects` bus.
A source stores what it plays and how, never live voice state. Its
`SourceSettings` are:

| Group | Fields |
| --- | --- |
| What | `resource`, `bus`, `gain`, `pitch`, `looping`, `priority`, `enabled` |
| How far | `spatial`, `attenuation`, `cone` |
| Motion | `doppler`, `doppler_scale` |
| Environment | `reverb_send`, `occlusion_enabled` |

`source_mut(handle)` gives `set_settings`, which clamps every value into range.
The pose is separate: `set_transform`, `set_position`, `set_velocity` and
`teleport`. Velocity is derived from the pose over time when the game does not
supply one. `teleport` moves the source and clears the derived velocity, so a
jump does not become a Doppler spike.

## Listeners

`create_listener()` returns a `Handle` and makes the first listener active. A
listener holds a pose, a velocity and an output gain, and reports `forward()`,
`up()` and `right()`. Exactly one is active at a time: `set_active_listener`
chooses (an error for a handle that names no listener), `active_listener` and
`find_active_listener` report.

## Playback

```rust
pub fn play(&mut self, source: Handle) -> Handle;
pub fn play_scheduled(&mut self, source: Handle, start: i64) -> Handle;
pub fn play_one_shot(&mut self, shot: &OneShot) -> Handle;
```

Each returns the playback handle, or the invalid handle when the source is
missing, disabled or has nothing to play. `play_scheduled` starts the voice when
the mixer clock reaches `start` frames, which is sample-accurate rather than a
frame delay. Each call selects from the resource once, so a `.audio` resource
varies per shot.

`pause`, `resume`, `stop`, `stop_source` and `stop_all` are all main-thread
calls. A stopped playback is reclaimed on the next `update`; it appears in
`finished()` for that one frame and its handle then reports `Invalid`.
`status(handle)` reports state, virtualisation and position; `playbacks()` lists
the live ones.

### Voice budget

Voices are ranked by playback priority, then by computed audibility, then by
handle order, which keeps the outcome deterministic. The top `voice_budget`
entries hold mixer voices; the rest are virtualised, keep advancing their
position and are promoted the moment a voice frees up. Stealing a voice from a
quieter playback counts in `stats().stolen_voices`.

## Environment and obstruction

`set_default_environment` sets the scene's own acoustics, normally outdoor;
`environment()` is the blended result after the listener's zones and their
transition times are applied; `reset_environment()` snaps to the default
instead of crossfading. Zones themselves are [audio zones](audio-zone.md),
created with `create_zone` and reached with `zone`, `zone_mut`, `zones` and
`destroy_zone`.

`obstruction_settings_mut()` tunes the budget, the maximum distance, the attack
and release times, and how much a fully obstructed source loses in direct gain
and high frequencies. `obstruction_queries()` lists the listener-to-source rays
the scene layer should cast this frame, prioritised by audibility and staggered
across frames; `set_obstruction(source, value)` submits the answer. The audio
callback never performs a world query.

## Mix states

```rust
pub struct Mix {
    pub name: Vec<u8>,
    pub master_gain: f32,
    pub buses: Vec<MixBus>,
}
```

A mix is a whole-mixer state: pause, underwater, indoor, a cutscene duck. It
overlays the buses instead of replacing them, so a game's own bus settings
survive: a bus's published gain is its own multiplied by the mix's, its
published low-pass is the tighter of the two, and the sends add.

| Call | Notes |
| --- | --- |
| `set_mix(mix, seconds)` | Transitions from wherever the mix currently is, over `seconds`. Zero applies it at once. |
| `clear_mix(seconds)` | Transitions back to no overlay. |
| `mix()` | The blended state right now. |
| `target_mix()` | What it is heading for. |
| `mixing()` | Whether a transition is still running. |

`blend_mix(from, to, weight)` interpolates two mixes, filling in a resting bus
for any the other side does not mention, which is what lets a transition run
between two states that name different buses.

```rust
let mut underwater = Mix {
    name: b"underwater".to_vec(),
    master_gain: 0.8,
    ..Mix::default()
};
let effects = audio.find_bus(bus_names::EFFECTS);
underwater.set(effects, MixBus { bus: effects, gain: 0.7, low_pass: 0.2, reverb_send: 0.3 });
audio.set_mix(underwater, 0.4);
```

There is no arbitrary mixer graph here and no string-addressed DSP parameter:
a mix names buses by their stable identifier and carries typed values.

## Running it

```rust
pub fn update(&mut self, delta_seconds: f32);
pub fn render(&mut self, output: &mut [f32]) -> usize;
```

`update` runs on the main thread: it drains finished voices, derives
velocities, blends the environment, spatialises every playback, assigns voices
and publishes a bounded command queue. `render` fills an interleaved stereo
buffer and returns the frames written; the device backend calls it from the
audio thread and a test calls it directly. A game does not call `update` itself:
`Scene::submit_scene_audio(delta_seconds)` answers the obstruction queries from
the scene's physics, then updates the world.

`set_master_gain`, `master_gain`, `set_suspended`, `suspended`, `clock()`,
`sample_rate()`, `backend()`, `diagnostic()` and `stats()` complete the surface.

## Example

```rust
let machine = scene.create_audio_source(entity)?;
let audio = scene.audio_mut();
let clip = audio.add_clip(clip);
let hum = audio.add_clip_resource(clip);
if let Some(source) = audio.source_mut(machine) {
    source.set_settings(SourceSettings {
        resource: hum,
        looping: true,
        attenuation: Attenuation {
            rolloff: Rolloff::InverseDistance,
            minimum_distance: 1.5,
            maximum_distance: 25.0,
        },
        ..SourceSettings::default()
    });
}
audio.play(machine);
```

See also: [Audio values](audio.md), [Audio clips](audio-clip.md),
[Audio resources](audio-resource.md), [Audio zones](audio-zone.md),
[Scene audio](../scene/scene-audio.md), [Scene](../scene/scene.md).
