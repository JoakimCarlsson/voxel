# Asset library

```cpp
#include <voxel/asset_library.hpp>
```

Loads and caches assets under one root directory. The game owns the library,
because the game author owns the content; the engine owns the reading, caching
and composing.

`AssetLibrary` is the only part of the engine that reads files at runtime, and
it is deliberately not part of `Scene` — that keeps `Scene`, `voxel`, `physics`
and `core` free of a filesystem root and keeps the tests headless.

## Construction

```cpp
explicit AssetLibrary(std::filesystem::path root);
```

Move-only, with a pimpl. Every asset path is relative to `root`.

The cache's bookkeeping lives in the Rust crate `voxel_project`: path
normalisation, which path of which kind is cached and in which slot, the marks
that catch a prefab instancing itself, and the messages of an unresolvable
reference. The loaded values stay in C++, one heap allocation each, in the slots
Rust hands out, so a returned reference stays valid until `forget` or `clear`.

## Paths

Paths are normalized before use: backslashes become forward slashes and leading
separators are dropped, so `vox/cabin.vox`, `/vox/cabin.vox` and
`vox\cabin.vox` are one cache entry. An empty path, or one containing `..`,
throws `std::invalid_argument` — an asset path may not escape the root.

## Loading

| Method | Notes |
| --- | --- |
| `const std::filesystem::path& root() const noexcept` | |
| `AssetIndex& index() noexcept` | The [id-to-path index](authoring/asset-meta.md), scanned on construction. |
| `void rescan()` | Rebuilds the index from the sidecars on disk. |
| `std::string resolve(const AssetReference& reference) const` | The relative path for an asset id. Throws when the reference has no id, or when no asset carries it, naming the last known path. |
| `const VoxModel& vox_model(std::string_view path)` | Loads on first use, then returns the cached model. |
| `const VoxModel& vox_model(const AssetReference& reference)` | Resolves the id first. |
| `const PrefabAsset& prefab(std::string_view path)` | Loads on first use, resolving nested prefab instances eagerly. |
| `const PrefabAsset& prefab(const AssetReference& reference)` | |
| `void add_vox_model(std::string_view path, VoxModel model)` | Registers a model built in memory under that path. |
| `void add_prefab(std::string_view path, PrefabAsset value)` | Registers a prefab built in memory, indexing its id when it has one. |
| `void clear() noexcept` | Drops every cached asset. |

Returned references stay valid as more assets load, so a caller may hold one
across further loads — unlike the handles into `Scene`, whose storage moves.
`clear` invalidates all of them.

`prefab` tracks what it is loading and throws `std::runtime_error` if a prefab
reaches itself, directly or through a chain. Loading errors propagate from
[Vox model](voxel/vox-model.md) and [Document files](authoring/document-file.md)
unchanged, and a failed load caches nothing.

The `add_*` methods exist so content generated at runtime, or built by a game's
own tools, can be instantiated and referenced by nested prefabs without being
written to disk first. They are also what lets the engine tests cover
instantiation without any data files.

## Example

```cpp
voxel::AssetLibrary assets{project_root};
const voxel::AssetReference crate{crate_id, "crates/wooden.vox"};
const voxel::VoxModel& model = assets.vox_model(crate);
const voxel::PrefabAsset& door =
    assets.prefab(voxel::AssetReference{door_id, "prefabs/door.prefab"});
```

Note that the library's root is only ever read from.

`audio_clip_info` reads and caches just an audio file's header, which is how the
scene layer decides whether to decode it or stream it without touching the
samples. `audio_clip` decodes and caches an audio file and `audio_resource` reads a
`.audio` selection resource, both by path or by asset reference, with
`add_audio_clip` and `add_audio_resource` for data the caller already holds.
The audio backend never opens a project path itself: it plays what the library
hands it.

`animation_clip` reads and caches an `.anim` clip by path or by asset
reference, with `add_animation_clip` for data the caller already holds. The
scene layer loads each clip once per asset id; see
[scene animation](scene/scene-animation.md).

`particle_effect` reads and caches a `.particles` effect by path or by asset
reference, with `add_particle_effect` for data the caller already holds, which
is also how the editor shows an unsaved edit to anything that realises the
effect again; see [scene particles](scene/scene-particles.md).

`forget` drops one cached model, prefab, clip, audio resource, animation clip or particle effect by path, which is what a project
watcher needs when a single file changed; `clear` drops everything and is for
the case where the tree was rescanned and nothing is known to be current.
Neither touches the index.

See also: [Project tree](project-tree.md), [Vox model](voxel/vox-model.md),
[Audio clips](audio/audio-clip.md), [Audio resources](audio/audio-resource.md),
[Asset metadata](authoring/asset-meta.md),
[Document files](authoring/document-file.md),
[Scene realisation](scene/scene-realization.md), [Engine](engine.md),
[Architecture](../architecture.md).
