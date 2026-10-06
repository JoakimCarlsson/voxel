# Scene audio

The seam between a [Scene](scene.md) and its [audio world](../audio/audio-world.md). Audio itself knows nothing about scenes; these `voxel_stage::Stage` methods are the things that need both.

## Resolving an asset

```rust
pub fn audio_resource_handle(
    &mut self,
    assets: &mut AssetLibrary,
    reference: &AssetReference,
) -> Result<Handle, StageError>;

pub fn audio_clip_handle(
    &mut self,
    assets: &mut AssetLibrary,
    reference: &AssetReference,
) -> Result<Handle, StageError>;
```

`audio_resource_handle` turns an authored asset reference into something playable. A `.audio` file becomes a selection resource with one clip per entry; any other supported audio file becomes a single-clip resource. Both the clips and the resource are cached by asset `Guid`, so referring to the same asset from ten sources loads it once. The clip data itself comes from [`AssetLibrary`](../asset-library.md), and long clips stream as the asset's audio policy and length decide. A reference with no asset returns the default (invalid) handle; one that does not resolve or load is an `Err`.

## Obstruction

```rust
pub struct SceneAudioStats {
    pub queries: usize,
    pub obstructed: usize,
}
```

Each frame the scene casts the rays [`AudioWorld::obstruction_queries`](../audio/audio-zone.md) asked for, from the listener to each audible spatial source, and submits the result. The scene's physics queries do the work, on the main thread; the audio callback never traces anything. The count is budgeted and staggered, so a scene with a hundred sources still casts only a handful of rays a frame. A ray blocked before `OBSTRUCTION_FRACTION` (0.995) of its length counts as obstructed.

## Per frame

```rust
fn submit_scene_audio(&mut self, delta_seconds: f32) -> SceneAudioStats;
fn submit_scene_audio_with(
    &mut self,
    delta_seconds: f32,
    blocked: impl FnMut(&mut Self, &ObstructionQuery) -> bool,
) -> SceneAudioStats;
```

Resolves obstruction and then advances the audio world. Call it once a frame, after `Scene::resolve_transforms` and `Scene::apply_transform_interpolation` and before the render frame is built, which is exactly where the engine's own loop calls it. Source, listener and zone poses have already arrived by then: `Scene` writes them into the audio world as it resolves transforms, the same way it feeds cameras and lights. Submitting audio never mutates the scene. `submit_scene_audio_with` takes the line-of-sight test as a closure, for a game that answers with its own geometry.

Structural removal invalidates audio state at the existing `structural_boundary` of the [scene runtime](scene-runtime.md): destroying an entity destroys its audio source, listener and zone, and any voice playing from that source finishes on the next update.

## Validating authored audio

`voxel validate` and `voxel scene validate` report the audio rules the generic schema cannot express: an inverted or non-positive distance range, an invalid cone range, an unknown bus, negative zone half extents, and more than one active `voxel.audio_listener` in the document, alongside the generic diagnostics.

See also: [Audio world](../audio/audio-world.md), [Audio zones](../audio/audio-zone.md), [Scene](scene.md), [Scene runtime](scene-runtime.md), [Authoring](../../authoring.md).
