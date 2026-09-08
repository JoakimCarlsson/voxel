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

## Paths

Paths are normalized before use: backslashes become forward slashes and leading
separators are dropped, so `vox/cabin.vox`, `/vox/cabin.vox` and
`vox\cabin.vox` are one cache entry. An empty path, or one containing `..`,
throws `std::invalid_argument` — an asset path may not escape the root.

## Loading

| Method | Notes |
| --- | --- |
| `const std::filesystem::path& root() const noexcept` | |
| `const VoxModel& vox_model(std::string_view path)` | Loads on first use, then returns the cached model. |
| `const Prefab& prefab(std::string_view path)` | Loads on first use, resolving nested `Instance` nodes eagerly. |
| `void add_vox_model(std::string_view path, VoxModel model)` | Registers a model built in memory under that path. |
| `void add_prefab(std::string_view path, Prefab value)` | Registers a prefab built in memory under that path. |
| `void clear() noexcept` | Drops every cached asset. |

Returned references stay valid as more assets load, so a caller may hold one
across further loads — unlike the handles into `Scene`, whose storage moves.
`clear` invalidates all of them.

`prefab` tracks what it is loading and throws `std::runtime_error` if a prefab
reaches itself, directly or through a chain. Loading errors propagate from
[Vox model](voxel/vox-model.md) and [Prefab](voxel/prefab.md) unchanged, and a
failed load caches nothing.

The `add_*` methods exist so content generated at runtime, or built by a game's
own tools, can be instantiated and referenced by nested prefabs without being
written to disk first. They are also what lets the engine tests cover
instantiation without any data files.

## Example

```cpp
class DemoApp final : public voxel::App {
  public:
    void start(voxel::Scene& scene) override {
        const voxel::Prefab cabin = build_cabin(assets_);
        voxel::save_prefab(cabin, "prefab/cabin.fab");
        assets_.add_prefab("prefab/cabin.fab",
                           voxel::load_prefab("prefab/cabin.fab"));

        village_ = voxel::instantiate_prefab(
            scene, assets_, voxel::load_prefab("prefab/village.fab"),
            voxel::PrefabInstanceConfig{});
    }

  private:
    voxel::AssetLibrary assets_{"assets"};
    voxel::PrefabInstance village_{};
};
```

Note that the library's root is only ever read from. Writing a generated `.fab`
somewhere else, and registering it, keeps a read-only asset directory
read-only.

See also: [Vox model](voxel/vox-model.md), [Prefab](voxel/prefab.md),
[Prefab instance](voxel/prefab-instance.md), [Engine](engine.md),
[Architecture](../architecture.md).
