# Audio world

```cpp
#include <voxel/audio_world.hpp>
```

`AudioWorld` owns clips, selection resources, sources, listeners, zones, mix
buses, playback voices and the boundary to the backend. A [Scene](../scene/scene.md)
owns one, reachable through `Scene::audio()`, exactly as it owns its
`PhysicsWorld`. Audio knows nothing about `Scene`: the scene layer submits
poses into it and reads queries back out.

## Configuration

```cpp
struct AudioWorldConfig {
    AudioBackendKind backend{AudioBackendKind::Null};
    std::uint32_t sample_rate{48000};
    std::uint32_t voice_budget{64};
    std::uint32_t command_capacity{1024};
    std::uint32_t stream_voices{4};
    std::uint32_t stream_buffer_frames{16384};
    std::string device_name;
    float ramp_seconds{0.02F};
};
```

| `AudioBackendKind` | Who advances the mixer |
| --- | --- |
| `Null` | `update` advances it in real time and discards the output. Headless default. |
| `Offline` | Only an explicit `render` advances it, so tests get deterministic PCM. |
| `Device` | The device callback advances it on the audio thread. |

`Scene::configure_audio(config)` replaces the world, and throws once the scene
owns audio objects. The engine's frame loop asks for `Device` when it has a
window. A device that cannot be opened falls back to the named default device
and then to `Null`, leaving `backend()` and `diagnostic()` to say so rather
than leaving a half-initialised world behind.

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
| `add_clip(const AudioClip&)` | Copies the clip into the world and returns an `AudioClipHandle`. |
| `add_streaming_clip(path)` | Reads the header and keeps the path. Each voice on it decodes into its own bounded ring instead of holding the whole file. Throws if the file cannot be opened or this build cannot stream its format. |
| `clip_streams(handle)` | Whether that clip streams. |
| `has_clip`, `clip_info`, `clips` | `clip_info` throws for a dead handle. |
| `destroy_clip` | Stops every voice on the clip and frees it once the mixer has released it. |
| `add_resource(asset, clips)` | A selection resource, with one clip handle per authored entry. |
| `add_clip_resource(clip)` | One clip as a playable resource. |
| `has_resource`, `destroy_resource`, `resources`, `resource_clip` | |
| `find_asset_clip`, `bind_asset_clip`, `find_asset_resource`, `bind_asset_resource` | A `Guid`-keyed cache so the scene layer loads each asset once. `audio_resource_handle` in [scene audio](../scene/scene-audio.md) is the call a game actually makes. |

## Buses

`create_bus(name)` returns the existing identifier when the name is already
taken. `bus(id)` hands out the `AudioBus` to change gain, mute, low-pass and
reverb send; `find_bus(name)`, `has_bus`, `buses()` and `master_bus()` complete
the set. Gain clamps at 0 and the filter and send clamp to [0, 1].

## Sources

`create_source()` makes an `AudioSource` routed to the `effects` bus. A source
stores what it plays and how, never live voice state:

| Group | Members |
| --- | --- |
| What | `resource`, `bus`, `gain`, `pitch`, `looping`, `priority` |
| Where | `transform`, `position`, `velocity`, `teleport` |
| How far | `spatial`, `attenuation`, `cone` |
| Motion | `doppler`, `doppler_scale` |
| Environment | `reverb_send`, `obstruction`, `occlusion_enabled` |

Velocity is derived from the pose over time when the game does not supply one.
`teleport` moves the source and clears the derived velocity, so a jump does not
become a Doppler spike.

## Listeners

`create_listener()` returns an `AudioListenerHandle` and makes the first
listener active. A listener holds a pose, a velocity and an output gain, and
reports `forward`, `up` and `right`. Exactly one is active at a time:
`set_active_listener` chooses, `active_listener` and `find_active_listener`
report. More than one *authored* active listener is a validation error, which
`validate_audio_document` raises; the API itself simply lets a game choose.

## Playback

```cpp
[[nodiscard]] AudioPlaybackHandle play(AudioSourceHandle);
[[nodiscard]] AudioPlaybackHandle play_scheduled(AudioSourceHandle, AudioFrames start);
[[nodiscard]] AudioPlaybackHandle play_one_shot(const AudioOneShot&);
```

`play_scheduled` starts the voice when the mixer clock reaches `start`, which
is sample-accurate rather than a frame delay. Each call selects from the
resource once, so a `.audio` resource varies per shot.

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
instead of crossfading. Zones themselves are [audio zones](audio-zone.md).

`obstruction_settings()` tunes the budget, the maximum distance, the attack and
release times, and how much a fully obstructed source loses in direct gain and
high frequencies. `obstruction_queries()` lists the listener-to-source rays the
scene layer should cast this frame, prioritised by audibility and staggered
across frames; `set_obstruction(source, value)` submits the answer. The audio
callback never performs a world query.

## Mix states

```cpp
struct AudioMix {
    std::string name;
    float master_gain{1.0F};
    std::vector<AudioMixBus> buses;
};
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

`blend(from, to, weight)` interpolates two mixes, filling in a neutral bus for
any the other side does not mention, which is what lets a transition run
between two states that name different buses.

```cpp
voxel::AudioMix underwater;
underwater.name = "underwater";
underwater.master_gain = 0.8F;
underwater.set(audio.find_bus(voxel::audio_buses::effects),
               {{}, 0.7F, 0.2F, 0.3F});
audio.set_mix(underwater, 0.4F);
```

There is no arbitrary mixer graph here and no string-addressed DSP parameter:
a mix names buses by their stable identifier and carries typed values.

## Running it

```cpp
void update(float delta_seconds);
std::size_t render(std::span<float> interleaved_stereo);
```

`update` runs on the main thread: it drains finished voices, derives
velocities, blends the environment, spatialises every playback, assigns voices
and publishes a bounded command queue. `render` fills an interleaved stereo
buffer and returns the frames written; the device backend calls it from the
audio thread and a test calls it directly.

`set_master_gain`, `set_suspended`, `clock()`, `sample_rate()` and `stats()`
complete the surface.

## Example

```cpp
voxel::AudioWorld& audio = scene.audio();
const voxel::AudioClipHandle clip =
    audio.add_clip(voxel::load_audio_clip(root / "audio/hum.wav"));
const voxel::AudioResourceHandle hum = audio.add_clip_resource(clip);

const voxel::AudioSourceHandle machine = scene.create_audio_source(entity);
voxel::AudioSource& source = audio.source(machine);
source.set_resource(hum);
source.set_looping(true);
source.set_attenuation({voxel::AudioRolloff::InverseDistance, 1.5F, 25.0F});
static_cast<void>(audio.play(machine));
```

See also: [Audio values](audio.md), [Audio clips](audio-clip.md),
[Audio resources](audio-resource.md), [Audio zones](audio-zone.md),
[Scene audio](../scene/scene-audio.md), [Scene](../scene/scene.md).
