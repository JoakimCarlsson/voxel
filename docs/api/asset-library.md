# Asset library

```rust
use voxel_engine::AssetLibrary;
```

Loads and caches assets under one root directory. The game owns the library,
because the game author owns the content; the engine owns the reading, caching
and composing. `AppContext::assets` hands it to the game.

`AssetLibrary` is the only part of the engine that reads files at runtime, and
it is deliberately not part of `Scene` (`voxel_stage::Stage`): that keeps the
scene, the voxel grid, physics and the core free of a filesystem root and
keeps the tests headless.

## Construction

```rust
pub fn new(root: PathBuf) -> AssetLibrary;
```

Every asset path is relative to `root`. The cache's bookkeeping lives in
`voxel_project`: path normalisation, which path of which kind is cached and in
which slot, the marks that catch a prefab instancing itself, and the messages of
an unresolvable reference. Loaded values are shared as `Arc<T>`, so a returned
handle stays valid until it is dropped, whether or not the library later calls
`forget` or `clear`.

In a [published game](project.md#publishing) the root is the mounted asset
pack, and every read below it comes from the pack: nothing about the paths or
the calls changes. `voxel_assets::AssetStreamOpener` is the
`voxel_audio::StreamOpener` that opens streamed audio the same way, from a
file or from its byte range in the pack; the scene's audio world uses it.

## Paths

Paths are normalized before use: backslashes become forward slashes and leading
separators are dropped, so `vox/cabin.vox`, `/vox/cabin.vox` and
`vox\cabin.vox` are one cache entry. An empty path, or one containing `..`,
is an error (`KeyError`): an asset path may not escape the root.

## Loading

Every load returns `Result<_, String>`; the error describes the path and the
problem, and a failed load caches nothing.

| Method | Notes |
| --- | --- |
| `root() -> &Path` | |
| `index() -> &AssetIndex` | The [id-to-path index](authoring/asset-meta.md), scanned on construction. `index_mut()` changes it. |
| `rescan()` | Rebuilds the index from the sidecars on disk. |
| `resolve(&AssetReference) -> Result<String, String>` | The relative path for an asset id. Fails when the reference has no id, or when no asset carries it, naming the last known path. |
| `vox_model(path) -> Result<Arc<VoxModel>, String>` | Loads on first use, then returns the cached model. `vox_model_of(&AssetReference)` resolves the id first. |
| `prefab(path) -> Result<Arc<EntityAsset>, String>` | Loads on first use, resolving nested prefab instances eagerly. A `.ui` document loads the same way. `prefab_of(&AssetReference)`. |
| `audio_clip(path) -> Result<Arc<Clip>, String>` | Decodes and caches an audio file. `audio_clip_of(&AssetReference)`. |
| `audio_clip_info(path) -> Result<ClipInfo, String>` | Reads and caches just the file's header, which is how the scene layer decides whether to decode or stream without touching the samples. `audio_clip_info_of(&AssetReference)`. |
| `audio_resource(path) -> Result<Arc<AudioResource>, String>` | Reads a `.audio` selection resource, filling in its id from the sidecar. `audio_resource_of(&AssetReference)`. |
| `animation_clip(path) -> Result<Arc<ClipAsset>, String>` | Reads an `.anim` clip. `animation_clip_of(&AssetReference)`. |
| `particle_effect(path) -> Result<Arc<ParticleEffect>, String>` | Reads a `.particles` effect. `particle_effect_of(&AssetReference)`. |
| `vox_object`, `vox_local_bounds`, `vox_grid` | Pick one object of a voxel model by reference and name (the first when the name is empty), and return it, its box or a grid painted with it. |
| `add_vox_model`, `add_prefab`, `add_audio_clip`, `add_audio_resource`, `add_animation_clip`, `add_particle_effect` | Register a value built in memory under a path. |
| `forget(path)` | Drops every cached asset at one path. |
| `clear()` | Drops every cached asset. |
| `set_particle_hook(Option<ParticleHook>)` | A callback told of every particle effect the library gains or loses (`ParticleEvent::Loaded` and `Forgotten`), so a host can keep a runtime form beside the authored one. |

`prefab` tracks what it is loading and returns an error if a prefab reaches
itself, directly or through a chain. Loading errors propagate from
[Vox model](voxel/vox-model.md) and [Document files](authoring/document-file.md)
unchanged.

The `add_*` methods exist so content generated at runtime, or built by a game's
own tools, can be instantiated and referenced by nested prefabs without being
written to disk first. The ones that take a value with an identity also index
it. They are also what lets the engine tests cover instantiation without any
data files, and what lets the editor show an unsaved edit to anything that
realises an asset again.

The audio backend never opens a project path itself: it plays what the library
hands it. The scene layer loads each clip once per asset id; see
[scene animation](scene/scene-animation.md),
[scene particles](scene/scene-particles.md) and
[scene audio](scene/scene-audio.md).

`forget` is what a project watcher needs when a single file changed; `clear`
is for the case where the tree was rescanned and nothing is known to be
current. Neither touches the index.

The library's root is only ever read from.

## Example

```rust
let mut assets = AssetLibrary::new(project_root);
let crate_model = AssetReference {
    asset: crate_id,
    last_known_path: "crates/wooden.vox".to_owned(),
};
let model = assets.vox_model_of(&crate_model)?;
let door = assets.prefab_of(&AssetReference {
    asset: door_id,
    last_known_path: "prefabs/door.prefab".to_owned(),
})?;
```

See also: [Project tree](project-tree.md), [Vox model](voxel/vox-model.md),
[Audio clips](audio/audio-clip.md), [Audio resources](audio/audio-resource.md),
[Asset metadata](authoring/asset-meta.md),
[Document files](authoring/document-file.md),
[Scene realisation](scene/scene-realization.md), [Engine](engine.md),
[Architecture](../architecture.md).
