# Audio module plan

## Decision

Voxel will use miniaudio as a private implementation dependency for decoding,
streaming, voice mixing, basic effects, 3D spatialisation and device output.
The public API and authored data use Voxel types only. No miniaudio or SDL type
may appear under `engine/include/voxel`.

Voxel owns the higher-level model: clips, playback handles, sources, listeners,
buses, acoustic zones, occlusion policy and their integration with entities,
assets and authoring. Miniaudio is the machinery beneath that model; acoustic
zones are an engine feature implemented by controlling that machinery. Steam
Audio is not part of the first implementation. The boundary must permit a
future optional acoustic processor without changing authored component schemas
or the gameplay-facing playback API.

The first target is useful stereo headphone and speaker playback for:

- non-spatial interface and music sounds;
- spatial point and directional sources with left/right panning, orientation
  and distance cues;
- footsteps and other one-shot sounds selected and triggered by game code;
- smooth indoor, outdoor and other authored environmental transitions; and
- inexpensive obstruction that muffles a source behind world geometry.

Physics-based reflections, diffraction, propagation around corners and baked
acoustic probes are later work. They are candidates for an optional Steam
Audio processor after the basic module has been profiled in a real game.
Accurate front/rear and elevation perception on headphones requires an HRTF
spatializer; miniaudio's basic panning alone must not be presented as providing
that result. If listening tests establish binaural front/rear positioning as a
release requirement, the optional spatializer moves forward in the schedule.

## Lessons from Unity's public API

Unity 6 exposes audio primarily through `AudioResource`, `AudioClip`,
`AudioSource`, `AudioListener`, `AudioMixer`, `AudioMixerGroup`,
`AudioMixerSnapshot` and `AudioReverbZone`. Its
[AudioSource API](https://docs.unity3d.com/6000.0/ScriptReference/AudioSource.html)
combines a resource reference with playback state, routing, gain, pitch,
priority, looping, distance attenuation, Doppler, spread, reverb send and 2D
to 3D blending. It provides persistent playback, one-shots and static
positional playback as distinct operations.

The useful lessons for Voxel are:

- Keep the playable resource separate from the source that emits it. A source
  can then play either a single clip or a selection resource without changing
  its spatial API.
- Put spatial properties on the source, not the clip. Unity deprecated its
  clip-level 3D flag in favour of source-level spatial blending.
- Support both persistent sources and a cheap positional one-shot call. The
  latter is the natural public operation for footsteps and impacts.
- Expose minimum and maximum distance, rolloff model, Doppler, priority and
  reverb send as source properties. Custom attenuation curves remain later
  work because Voxel's property model does not yet have a curve type.
- Report whether playback is physically mixed or virtualised. Unity's
  `isVirtual` makes voice-budget behaviour observable.
- Treat sample-accurate scheduling as a mixer-clock operation rather than a
  frame delay. Unity schedules starts and ends against its DSP clock.

Unity's
[Audio Random Container](https://docs.unity3d.com/6000.0/Manual/AudioRandomContainer.html)
is intended for footsteps, impacts, weapons and props. It supports weighted
clips, shuffle and random modes, recent-repeat avoidance, and gain, pitch and
timing variation. This validates a reusable Voxel selection resource rather
than footstep-specific policy in the engine.

Unity's
[AudioReverbZone](https://docs.unity3d.com/6000.0/ScriptReference/AudioReverbZone.html)
gradually blends an environment according to listener distance and permits
overlapping zones. Voxel should use transformable box volumes rather than
Unity's centre-and-radius model so rooms align naturally with voxel buildings.

Unity's mixer separates scene emitters from category routing and captures
whole-mix states in snapshots. It can interpolate weighted states through
[`TransitionToSnapshots`](https://docs.unity3d.com/6000.0/ScriptReference/Audio.AudioMixer.TransitionToSnapshots.html).
Voxel should adopt stable bus routing and a small blendable `AudioMix` state
for pause, underwater, indoor and other global states. It should not initially
reproduce Unity's arbitrary mixer graph or string-addressed DSP parameters.

Unity makes HRTF spatialization an optional plugin rather than baking one
implementation into `AudioSource`. Voxel should preserve the same separation,
but expose a capability query and clear fallback. Unity's broad component API
is precedent, not a shape to copy exactly: Voxel keeps clip metadata immutable,
playback instances handle-based and authored source configuration separate
from live voice state.

## Dependency boundaries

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

The reusable audio subsystem belongs in `engine/audio/`. The miniaudio-specific
device, resource and graph implementation belongs in
`engine/drivers/audio/miniaudio/`. Scene components and their transform
coordination belong in `engine/scene/`. Audio file discovery and loading belong
in `engine/assets/`.

The audio implementation must not know about `Scene`, the editor, authored
component records or gameplay rules. Scene coordination submits listener,
source and environment state through a narrow driver-neutral audio interface.
The editor and CLI continue to depend downward through authoring and the public
engine API.

Headless operation must not open an audio device. Tests use a null backend or
an offline mixer that produces deterministic PCM into memory. Configuring and
building `engine/` by itself must remain supported.

## Runtime model

### Public types

The initial public API should contain small value types and generation-stamped
handles consistent with the rest of the engine:

- `AudioResourceHandle` identifies something playable without exposing whether
  it is a single clip or a selection resource.
- `AudioClipHandle` identifies immutable audio data when clip-specific metadata
  or PCM access is required.
- `AudioSourceHandle` identifies a persistent spatial or non-spatial source.
- `AudioPlaybackHandle` identifies one playback voice and becomes invalid when
  that voice finishes or is reclaimed.
- `AudioBusId` identifies a stable named mix destination.
- `AudioSource` stores clip, bus, gain, pitch, looping, spatial and attenuation
  settings.
- `AudioListener` stores the listener pose and output settings.
- `AudioWorld` owns sources, playback voices, buses and the backend command
  boundary.

Playback status distinguishes playing, paused, finished and virtualised. The
public mixer clock is expressed in audio frames or a typed duration;
scheduling must not assume 44.1 kHz or use the render-frame index.

Creation, destruction, play, pause, stop and parameter updates happen on the
main thread. The device callback consumes an immutable mixer snapshot or a
bounded command queue. It must not allocate, lock an unbounded mutex, access
the filesystem, log, or touch `Scene`.

Finished-voice notifications travel back through a bounded queue and are
drained on the main thread. Voice exhaustion follows a documented priority and
stealing rule instead of allocating without limit. Errors opening the selected
device fall back to the default device and then to the null backend with a
useful diagnostic; they do not leave partially initialised resources behind.

### Clips and playback

Short effects are decoded before use. Long music and ambience are streamed.
The choice is asset metadata, with an `automatic` default based on decoded
duration and size, rather than a property duplicated on every source.

The first supported source formats are WAV, FLAC and MP3, which miniaudio
decodes directly. Ogg Vorbis and Opus require an explicit decoder dependency
and are deferred until the project chooses its preferred shipping format.
Imported audio files receive committed `.meta` sidecars and stable `Guid`s like
other assets. `AssetLibrary` owns source lookup and caching; the audio backend
must not bypass it by opening arbitrary project paths.

An authored `.audio` selection resource contains stable entries referencing
clips, per-entry weights and gain, sequential, shuffle or random selection,
an avoid-recent count, and optional gain and pitch ranges. Selection occurs
when playback begins. It has no automatic footstep timer and does not inspect
surface materials. The same resource works for impacts, weapons, props,
dialogue variants and ambience. Like scenes and prefabs it is versioned,
receives a committed `.meta` sidecar and rejects incompatible versions.

The default buses are `master`, `music`, `effects`, `ambient` and `ui`. Buses
provide gain, mute and a small effect chain. Bus identifiers are stable keys,
not editor display indices. The first effects needed by environmental audio
are a low-pass filter and a reverb send. A general Godot-style user-editable
DSP graph is outside the initial scope.

### Spatial audio

Voxel and miniaudio both use a right-handed world with `+Y` up and local `-Z`
forward. Listener and directional-source poses can therefore be submitted from
resolved entity transforms without an axis conversion. Distances are metres.

A spatial source supports:

- position and optional velocity;
- inverse-distance attenuation with minimum and maximum distance;
- source gain and pitch;
- optional directional inner and outer cones;
- Doppler enablement and scale;
- looping and one-shot playback; and
- bus and playback priority.

Velocity is derived from resolved poses over time when the application does
not provide it. Teleports reset velocity so they do not create a pitch spike.
Parameter changes are ramped over a short interval to avoid clicks.

The first version supports one active listener. An authored
`voxel.audio_listener` component marks the listener explicitly. A game may
select another listener through the public API, but the engine does not infer
gameplay rules. More than one active authored listener is a validation error.

### Footsteps and surface sounds

The engine does not decide when an entity takes a step. Game code detects the
animation event or movement cadence, queries the contacted surface, selects a
clip and calls the positional one-shot API. This keeps characters, walking and
controls outside the engine.

The API must make that implementation inexpensive: an already loaded audio
resource can be played at a world position with bus, gain, pitch and priority
overrides in one call. An `.audio` selection resource provides weighted
variants, shuffle or random order, recent-repeat avoidance and gain and pitch
ranges. Game code still selects the surface-specific resource and decides when
to trigger it.

## Environmental acoustics

### Acoustic zones

`voxel.audio_zone` is an authored box volume attached to an entity. Its local
box follows the entity's resolved transform. It contains:

- half extents;
- priority for overlapping zones;
- transition distance and transition time;
- reverb send, decay and damping parameters;
- high-frequency damping;
- ambient bus gain; and
- an optional looping ambience clip.

The scene also has a default acoustic environment, normally outdoor. The
listener's containing and nearby zones are evaluated on the main thread.
Their boundary weights are combined, with priority resolving zones declared
mutually exclusive. Equal-priority evaluation uses stable entity-handle order.
Parameters crossfade continuously near boundaries and over the configured
transition time. Abrupt entry, teleport and scene replacement still ramp
unless explicitly requested otherwise.

Zones are an artistic control, not geometry simulation. A room can sound like
a room without tracing thousands of reflection rays, and a designer can make
a cave or underwater region sound deliberately exaggerated.

### Occlusion

The first occlusion system uses the engine's existing world queries. It casts
from the listener to selected audible spatial sources on the main thread and
submits smoothed obstruction values to audio. Obstruction controls direct gain
and a low-pass filter. The audio callback never performs physics queries.

Queries are budgeted and prioritised by audibility, distance and playback
priority. Results are cached briefly, staggered across frames and smoothed.
One binary ray is sufficient for the first version; multiple rays for partial
occlusion can follow after profiling.

Acoustic absorption and transmission are separate authored material data.
They must not be inferred permanently from voxel colour, visual roughness or
physics density. Until an acoustic material contract exists, obstruction uses
one global tuning profile.

### Future propagation processor

The mixer boundary should accept per-source direct gain, frequency damping,
reverb send and optional processed buffers. That is enough to add Steam Audio
later for HRTF rendering, material-dependent transmission, reflections,
diffraction and baked propagation. No Steam Audio handle or bake format belongs
in the initial public API or component records.

## Scene and authored components

The built-in registry gains these component types:

| Type key | Purpose | Rules |
| --- | --- | --- |
| `voxel.audio_source` | Persistent spatial or non-spatial emitter | One per entity; references an audio asset |
| `voxel.audio_listener` | Output listener pose | One per entity; only one active in a realised scene |
| `voxel.audio_zone` | Box-shaped acoustic environment | One per entity |

`voxel.audio_source` initially exposes resource, autoplay, loop, spatial, bus,
gain, pitch, minimum distance, maximum distance, attenuation, cone and priority
properties. Playback triggered by game code is runtime state and is never
written back into a `.scene` or `.prefab`.

Registered component adapters create and remove runtime audio objects and
apply preview property changes. The generic document, command, preview and
realisation paths remain free of audio type switches. Unavailable audio schema
is handled by the existing opaque-record preservation rules.

Audio consumes resolved transforms. Per frame, source and listener state is
submitted after `Scene::resolve_transforms` and transform interpolation. Audio
submission must not mutate the scene and must occur before a mixer snapshot is
published. Structural removal invalidates source state at the existing
`SceneRuntime::structural_boundary`.

Public headers added for these types require matching pages under `docs/api/`
and links from `README.md`. `docs/architecture.md`, `docs/authoring.md`,
`docs/conventions.md` and `docs/getting-started.md` must describe the final
boundaries, formats and build option when implementation begins.

## Editor support

Audio editor integration lives entirely in `editor/src/subsystems/audio/` and
is registered by `register_builtin_subsystems`. It contributes inspectors and
gizmos through the existing interfaces; it does not add audio switches to
`viewport/`, `document/` or shared panels.

The source gizmo draws:

- a speaker icon at the source origin;
- minimum and maximum distance wire spheres when spatialisation is enabled;
- inner and outer directional cones for a directional source; and
- muted, missing-asset and disabled states with distinct existing theme
  colours.

The listener gizmo draws an ear or listener icon plus forward and up
orientation marks. The zone gizmo draws its box, boundary blend distance and a
translucent selected fill. Gizmo dimensions use metres and read the resolved
preview transform.

The specialised inspectors provide asset selection, play and stop preview,
bus selection, spatial settings, attenuation distances, cone settings and zone
parameters. Property drags use `EntityEdit::track`, so each drag is one undo
entry and updates the preview live. Preview playback is editor-owned and never
serialised.

The Project panel recognises supported audio extensions and `.audio` selection
resources, displays audio icons and offers preview playback without opening
game code. The selection-resource editor supports ordered entries, weights,
selection mode, repeat avoidance and gain and pitch variation. Double-clicking
an audio resource selects and previews it. Dragging one into the viewport or
hierarchy creates an entity with `voxel.audio_source` and assigns the resource,
matching the useful part of Unity's workflow while keeping double-click
non-destructive. The Create menu obtains Audio Source, Audio Listener and Audio
Zone from registered component types in the same way it obtains cameras and
lights.

Editor preview has an explicit mute toggle and stops all preview voices when a
document closes or the project changes. The editor may open an output device
for auditioning, but it never simulates game-triggered playback. Starting the
separate game process ducks or mutes editor preview so two independent mixers
do not compete audibly.

## CLI support

The existing schema-driven commands cover component authoring without new
audio-specific mutation paths:

```text
voxel component add Levels/room.scene#<entity> voxel.audio_source
voxel component set Levels/room.scene#<entity> voxel.audio_source.resource=<asset>
voxel component set Levels/room.scene#<entity> voxel.audio_source.spatial=true
voxel component types
```

They retain the existing validation, dry-run, batching, attached-session and
undo semantics. Audio work must not duplicate these edits in a new command.

The asset commands gain audio classification and report format, duration,
channels, sample rate, streaming policy and metadata. They also describe and
validate `.audio` selection entries without introducing a second component
editing path. `voxel validate` and
`voxel scene validate` diagnose missing clips, unsupported formats, invalid
distance or cone ranges, unknown buses and multiple active listeners. Machine
formats return the same fields as human output.

The CLI remains headless and does not open an audio device for ordinary asset
inspection or validation. A future offline `voxel audio render` command is
reasonable for deterministic mixer tests, but interactive CLI playback is not
part of the initial module.

## Delivery stages

### 1. Backend and offline mixer

- Pin miniaudio in `engine/CMakeLists.txt` behind `VOXEL_ENABLE_AUDIO`.
- Add private miniaudio compilation and a null or offline backend.
- Implement clip decoding, handles, voices, buses and bounded main-to-audio
  communication.
- Test handle lifetime, voice stealing, mixing, ramps, looping and failure
  cleanup without a window or device.

### 2. Basic 3D scene audio

- Add the public audio API and its API documentation.
- Add source and listener components, schemas and adapters.
- Submit resolved and interpolated poses to the mixer.
- Add positional one-shots suitable for footsteps.
- Test attenuation, orientation, teleport velocity reset and scene teardown.

### 3. Assets and authoring

- Add audio asset metadata, cache integration and validation.
- Add the versioned `.audio` selection resource and deterministic selection
  tests.
- Add `editor/src/subsystems/audio/`, inspectors, source and listener gizmos
  and preview controls.
- Extend Project panel classification and CLI asset descriptions.
- Add editor and CLI tests for generic component edits, undo, dry-run,
  attached sessions and missing assets.

### 4. Environmental audio

- Add the default scene environment and `voxel.audio_zone`.
- Add box and blend gizmos plus live inspector preview.
- Add budgeted physics-assisted obstruction and smoothed filtering.
- Profile active-source counts and query budgets in representative indoor and
  outdoor scenes.

### 5. Advanced acoustics only when justified

- Define acoustic material and geometry-export contracts.
- Prototype Steam Audio behind the processor boundary.
- Compare HRTF, realtime reflections and baked propagation for quality, CPU,
  memory and authoring cost before committing a dependency or file format.

## Verification

Unit tests must remain headless and cover deterministic PCM output where
practical. Integration tests cover document round trips, schema validation,
asset identity, scene realisation, source destruction and device failure.
Editor tests cover inspector commands and gizmo contribution registration.
CLI tests cover human, JSON, NDJSON and TSV descriptions as well as dry-run and
attached-session edits.

Manual verification uses a scene with a moving listener, sources at every
cardinal direction, repeating footsteps, a building with a doorway, overlapping
zones and a sound behind a wall. Walking through the doorway must produce a
smooth environment transition; circling a source must preserve direction;
covering it with geometry must muffle it without clicks. Device removal,
minimise, project switching, Play, Stop and shutdown must cleanly release every
voice, stream, worker and device.

After each stage, run the relevant standalone engine build and headless tests.
Before completion, run `make build`, both documented CTest suites and
`make lint`, followed by an AddressSanitizer build and an interactive device
run on every supported desktop platform.
