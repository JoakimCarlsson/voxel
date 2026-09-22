# Document files

```cpp
#include <voxel/document_file.hpp>
```

Reads and writes `.scene` and `.prefab` as versioned UTF-8 JSON with stable
field ordering and deterministic formatting, so reviews, merges and diffs are
practical. Voxel payloads stay in their own `.vox` files.

## Versions

`scene_format_version`, `prefab_format_version` and `ui_format_version` are the
container versions
and each component record carries its own `schema_version`. Only the current
versions are accepted. A mismatch is reported with the file, the version found
and the version required; there are no old readers, field aliases, coercions or
migration chains.

## Text

| Function | Notes |
| --- | --- |
| `std::string write_scene_text(const SceneAsset& asset)` | |
| `SceneAsset read_scene_text(std::string_view source)` | Throws `std::runtime_error` on a wrong format tag or version. |
| `std::string write_prefab_text(const PrefabAsset& asset)` | |
| `PrefabAsset read_prefab_text(std::string_view source)` | |
| `std::string write_ui_text(const UiAsset& asset)` | |
| `UiAsset read_ui_text(std::string_view source)` | |

Property values are written with their own type tag, so a component whose
schema is temporarily unavailable round-trips instead of being erased.

## Files

| Function | Notes |
| --- | --- |
| `SceneAsset load_scene(const std::filesystem::path& path)` | Fills `id` from the [`.meta` sidecar](asset-meta.md). |
| `PrefabAsset load_prefab(const std::filesystem::path& path)` | |
| `UiAsset load_ui(const std::filesystem::path& path)` | |
| `Guid save_scene(asset, path, backup_directory = {})` | Returns the identity written to the sidecar. |
| `Guid save_prefab(asset, path, backup_directory = {})` | |
| `Guid save_ui(asset, path, backup_directory = {})` | |

A save writes the complete document to a uniquely named temporary file in the
destination directory, flushes and closes it, then replaces the target through
the platform's replacement operation. The original is never truncated first,
and a failure leaves it untouched. When a `backup_directory` is given the
previous version is copied there first.

## Example

```cpp
voxel::SceneAsset scene = voxel::load_scene(root / "scenes/hall.scene");
scene.settings.environment.exposure = 1.2F;
const voxel::Guid id = voxel::save_scene(scene, root / "scenes/hall.scene",
                                         root / ".voxel-editor/backups");
```

See also: [Scene assets](scene-asset.md), [Asset metadata](asset-meta.md).
