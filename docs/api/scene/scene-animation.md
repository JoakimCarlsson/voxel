# Scene animation

The scene layer's glue between authored documents and the [animation world](animation.md), matching [scene audio](scene-audio.md). It lives on `voxel_stage::Stage`, which the engine exports as `Scene`.

```rust
fn animation_clip_handle(
    &mut self,
    assets: &mut AssetLibrary,
    reference: &AssetReference,
) -> Result<Handle, StageError>;
fn add_animation_clip(&mut self, name: &str, clip: Clip) -> Handle;
fn animation_clip_name(&self, clip: Handle) -> Option<&str>;
```

`animation_clip_handle` returns the world's clip for an asset reference, loading it through the asset library the first time and binding it to the asset `Guid` so a clip shared by many players is loaded once. A reference with no asset returns the default (invalid) handle; one that does not resolve or load is an `Err`. `add_animation_clip` registers a clip that did not come from an asset under the name its players will know it by.

Document validation is part of the `voxel` command line: `voxel validate`, `voxel scene validate` and the editor's document diagnostics report a `voxel.animation_player` whose clip slot names no asset, one that autoplays with no clips at all, and a speed of zero, alongside the shared document checks.
