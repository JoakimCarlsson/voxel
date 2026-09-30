# Audio

Voxel owns the model — clips, playback handles, sources, listeners, buses,
acoustic zones and occlusion policy — and drives a private miniaudio backend
beneath it for decoding and device output. No miniaudio or SDL type appears
under `engine/include/voxel`, and no Steam Audio handle or bake format appears
anywhere: the boundary is shaped so an optional propagation processor can
arrive later without changing an authored component or the playback API.

What the first version aims at is useful stereo headphone and speaker playback:
interface and music sounds, spatial point and directional sources with
left/right panning, orientation and distance cues, one-shots that game code
triggers, smooth indoor and outdoor transitions, and inexpensive obstruction
that muffles a source behind geometry. Accurate front/rear and elevation
perception on headphones needs an HRTF spatializer, which panning alone does
not provide and this module does not claim.

## Layers

```text
game and authored components
            |
     public Voxel audio API
            |
scene audio coordination and acoustic environment
            |
 audio mixer model and command boundary
            |
   private miniaudio implementation
            |
      operating-system device
```

| Directory | Holds |
| --- | --- |
| `engine/audio/` | The reusable subsystem: clips, the mixer, spatial maths, zones, the world |
| `engine/drivers/audio/miniaudio/` | The device and decoder driver, built by `VOXEL_ENABLE_AUDIO` |
| `engine/drivers/audio/null/` | The silent driver that stands in when audio is off |
| `engine/scene/scene_audio.cpp` | The scene seam: asset resolution, obstruction rays, per-frame submission |
| `engine/assets/audio_resource.cpp` | The `.audio` selection resource file |
| `editor/src/subsystems/audio/` | Inspectors, gizmos, preview and the selection-resource editor |

The audio implementation does not know about `Scene`, the editor, authored
component records or gameplay rules. Headless operation opens no device:
`AudioBackendKind::Null` and `AudioBackendKind::Offline` keep every test
runnable without a window, a device or the miniaudio dependency.

## The frame

Audio is submitted once a frame, from `submit_scene_audio`, after
`Scene::resolve_transforms` and `Scene::apply_transform_interpolation` and
before the render frame is built. Source, listener and zone poses have already
landed by then, because `Scene` writes them as it resolves transforms, the same
way it feeds cameras and lights. Submission never mutates the scene.

`App::plays_audio` is the opt-out, alongside `App::simulates_physics`. A game
leaves it true, which opens a device and submits every frame. The editor
returns false: no device is opened, the scene's audio world is suspended and
submission is skipped, so an authored source sits inert in a document the way
an authored physics body does. Anything the editor makes audible is its own
preview mixer, never the scene's.

Creation, destruction, play, pause, stop and parameter updates all happen on
the main thread. The device callback drains a bounded command queue and renders
from an immutable clip; it does not allocate, lock an unbounded mutex, touch
the filesystem, log or look at `Scene`. Finished voices travel back through a
second bounded queue and are drained on the main thread, which is where
handles are reclaimed. When the command queue overflows, `AudioStats` says so
rather than the sound silently going wrong.

## Voices

A playback is one voice. Voices are ranked by playback priority, then by
computed audibility, then by handle order, so the outcome is the same on every
run. The top `voice_budget` playbacks hold mixer voices; the rest are
virtualised — still advancing, still finishing, reported as `virtualized`, and
promoted the moment a voice frees up. Gain, filter and send changes ramp over
`ramp_seconds`, which is what keeps a moving source from clicking.

## Clips and streams

Short effects are decoded once and held in memory. Long music and ambience are
streamed: the world keeps the path, each voice opens its own decoder, and the
main thread refills a bounded ring inside `submit_scene_audio` while the audio
thread pops frames from it. The audio thread therefore never opens a file,
never decodes and never allocates; a ring that runs dry plays silence and
counts an underrun instead of stalling.

The choice is asset metadata, not a source property, so the same file behaves
the same way wherever it is played. An asset's `.meta` sidecar carries an
explicit `audio_policy`, and the default `automatic` streams anything that runs
12 seconds or would take 2 MiB decoded.

`stream_voices` bounds how many streamed sounds are audible at once. A streamed
playback that cannot claim a ring is virtualised exactly as one that cannot
claim a voice, and is promoted, seeking to its tracked position, when one frees.

## Mix states

Zones say how a place sounds. A mix says how the whole mixer sounds: paused,
underwater, ducked under a cutscene. `AudioMix` is a small blendable value —
a master gain plus a gain, low-pass ceiling and reverb send per bus — that
overlays the buses rather than replacing them, so a game's own bus settings
survive a mix change. `AudioWorld::set_mix(mix, seconds)` crossfades into one
and `clear_mix` back out.

Deliberately absent: an arbitrary user-editable mixer graph and
string-addressed DSP parameters. Routing is the five stable buses plus whatever
a game adds, and a mix names them by identifier.

## Space

Voxel and miniaudio share a right-handed world with `+Y` up and local `-Z`
forward, so poses go straight from resolved entity transforms with no axis
conversion. Distances are metres. A spatial source has a position and optional
velocity, inverse, linear or no distance rolloff between a minimum and maximum
distance, gain and pitch, optional inner and outer cones, Doppler, looping or
one-shot playback, a bus and a priority.

Velocity is derived from resolved poses over time when the game supplies none.
`teleport` clears that derivation, so a jump does not become a pitch spike.

## Footsteps

The engine does not decide when an entity takes a step. Game code detects the
animation event or the movement cadence, asks the world what it is standing on,
picks a resource and calls the positional one-shot:

```cpp
voxel::AudioOneShot step;
step.resource = gravel_steps_;
step.position = foot_position;
step.bus = scene.audio().find_bus(voxel::audio_buses::effects);
static_cast<void>(scene.audio().play_one_shot(step));
```

A `.audio` selection resource supplies the weighted variants, the shuffle or
random order, the recent-repeat avoidance and the gain and pitch ranges. The
same resource shape serves impacts, weapons, props, dialogue variants and
ambience, so none of that is footstep policy inside the engine.

## Environment

A scene carries a default acoustic environment in `SceneSettings::acoustics`,
normally outdoor. A `voxel.audio_zone` is a box volume on an entity that
overrides it nearby. The listener's zones are evaluated every frame in priority
order, then handle order; their boundary weights are blended over the default
and the result follows the longest transition time in play. Walking through a
doorway is a crossfade, not a switch.

Obstruction casts one ray from the listener to each audible spatial source,
budgeted, prioritised by audibility and staggered across frames, and smoothed
with separate attack and release times. It drives direct gain and a low-pass
filter. The audio callback never performs a world query. Acoustic absorption
and transmission are separate authored material data and are not inferred from
voxel colour, visual roughness or physics density; until that contract exists
obstruction uses one global tuning profile.

## What is deliberately absent

Physics-based reflections, diffraction, propagation around corners and baked
acoustic probes are later work, as is an HRTF spatializer. They are candidates
for an optional Steam Audio processor once this module has been profiled in a
real game, and the mixer boundary already carries the per-source direct gain,
frequency damping and reverb send such a processor would need. A general
user-editable DSP graph is outside the scope of this module.

## Profiling it

`make micro-benchmark` includes `voxel_audio_benchmark`, which runs representative
outdoor, indoor and crowded scenes and reports per-frame coordination cost,
audible against virtualised voice counts, rays actually cast per frame and
dropped commands, then times the mixer alone against real time. It is where an
obstruction budget or a voice budget should be argued from rather than guessed.

## Building it

`VOXEL_ENABLE_AUDIO` is on by default and pins miniaudio, which decodes FLAC
and MP3 and opens the output device. With it off the engine still builds, still
decodes WAV, and still mixes — into memory rather than into a device. See
[Getting started](getting-started.md) for the option table.

See also: [Audio world](api/audio/audio-world.md),
[Audio zones](api/audio/audio-zone.md),
[Audio resources](api/audio/audio-resource.md),
[Scene audio](api/scene/scene-audio.md), [Architecture](architecture.md),
[Authoring](authoring.md), [Conventions](conventions.md).
