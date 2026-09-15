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
    std::uint32_t command_capacity{512};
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

## Clips and resources

| Method | Notes |
| --- | --- |
| `add_clip(AudioClip)` | Takes ownership and returns an `AudioClipHandle`. |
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
