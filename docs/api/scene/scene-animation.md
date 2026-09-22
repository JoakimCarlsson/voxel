# Scene animation

```cpp
#include <voxel/scene_animation.hpp>
```

The scene layer's glue between authored documents and the
[AnimationWorld](animation.md), matching [scene audio](scene-audio.md).

```cpp
AnimationClipHandle animation_clip_handle(AnimationWorld& animations,
                                          AssetLibrary& assets,
                                          const AssetReference& reference);
std::vector<DocumentDiagnostic>
validate_animation_document(const EntityDocument& document,
                            const ComponentRegistry& registry);
```

`animation_clip_handle` returns the world's clip for an asset reference, loading
it through the asset library the first time and binding it to the asset `Guid`
so a clip shared by many players is loaded once. An invalid reference returns an
invalid handle.

`validate_animation_document` reports a `voxel.animation_player` whose clip slot
names no asset, one that autoplays with no clips at all, and a speed of zero. It
is run by `voxel validate`, by `voxel scene validate` and by the editor's
document diagnostics, alongside the shared `validate_document`.
