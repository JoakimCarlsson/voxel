# Scene audio

```cpp
#include <voxel/scene_audio.hpp>
```

The seam between a [Scene](scene.md) and its [AudioWorld](../audio/audio-world.md).
Audio itself knows nothing about scenes; this header holds the three things
that need both.

## Resolving an asset

```cpp
[[nodiscard]] AudioResourceHandle
audio_resource_handle(AudioWorld& audio, AssetLibrary& assets,
                      const AssetReference& reference);
```

Turns an authored asset reference into something playable. A `.audio` file
becomes a selection resource with one clip per entry; any other supported
audio file becomes a single-clip resource. Both the clips and the resource are
cached by asset `Guid` inside the world, so referring to the same asset from
ten sources loads it once. The clip data itself comes from
[`AssetLibrary`](../asset-library.md), never from a path the audio backend
opened itself.

## Obstruction

```cpp
struct SceneAudioStats {
    std::size_t queries{};
    std::size_t obstructed{};
};

[[nodiscard]] SceneAudioStats resolve_audio_obstruction(Scene& scene);
```

Casts the rays [`AudioWorld::obstruction_queries`](../audio/audio-zone.md)
asked for, from the listener to each audible spatial source, and submits the
result. The engine's existing world queries do the work, on the main thread;
the audio callback never traces anything. The count is budgeted and staggered,
so a scene with a hundred sources still casts only a handful of rays a frame.

## Per frame

```cpp
void submit_scene_audio(Scene& scene, float delta_seconds);
```

Resolves obstruction and then advances the audio world. Call it once a frame,
after `Scene::resolve_transforms` and `Scene::apply_transform_interpolation`
and before the render frame is built, which is exactly where the engine's own
loop calls it. Source, listener and zone poses have already arrived by then:
`Scene` writes them into the audio world as it resolves transforms, the same
way it feeds cameras and lights. Submitting audio never mutates the scene.

Structural removal invalidates audio state at the existing
`SceneRuntime::structural_boundary`: destroying an entity destroys its audio
source, listener and zone, and any voice playing from that source finishes on
the next update.

## Validating authored audio

```cpp
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_audio_document(const EntityDocument&, const ComponentRegistry&);
```

The audio rules the generic schema cannot express: an inverted or non-positive
distance range, an invalid cone range, an unknown bus, negative zone half
extents, and more than one active `voxel.audio_listener` in the document.
`voxel validate` and `voxel scene validate` report these alongside the generic
diagnostics.

See also: [Audio world](../audio/audio-world.md),
[Audio zones](../audio/audio-zone.md), [Scene](scene.md),
[Scene runtime](scene-runtime.md), [Authoring](../../authoring.md).
