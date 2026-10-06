# Document files

```rust
use voxel_document::{FormatKind, read_scene_text, write_scene_text};
```

Reads and writes `.scene`, `.prefab` and `.ui` as versioned UTF-8 JSON with
stable field ordering and deterministic formatting, so reviews, merges and
diffs are practical. Voxel payloads stay in their own `.vox` files.

## Versions

`SCENE_FORMAT_VERSION`, `PREFAB_FORMAT_VERSION` and `UI_FORMAT_VERSION` are the
container versions, and each component record carries its own `schema_version`.
Only the current versions are accepted. A mismatch is reported with the file,
the version found and the version required; there are no old readers, field
aliases, coercions or migration chains. `FormatKind` (`Scene`, `Prefab`, `Ui`)
names the format tag (`voxel.scene`, `voxel.prefab`, `voxel.ui`) and its
version.

## Text

| Function | Notes |
| --- | --- |
| `write_scene_text(&SceneAsset) -> String` | |
| `read_scene_text(&str) -> Result<SceneAsset, String>` | Fails on a wrong format tag or version. The `id` is left unset. |
| `write_entity_text(FormatKind, &EntityAsset) -> String` | For a prefab or a `.ui` document. |
| `read_entity_text(FormatKind, &str) -> Result<EntityAsset, String>` | |

Property values are written with their own type tag, so a component whose
schema is temporarily unavailable round-trips instead of being erased.

## Files

| Function | Notes |
| --- | --- |
| `voxel_engine::load_scene(&Path) -> EngineResult<SceneAsset>` | Fills `id` from the [`.meta` sidecar](asset-meta.md). |
| `AssetLibrary::prefab(path)` | A prefab or `.ui` document, cached, with nested prefab instances loaded too. |
| `voxel_authoring::document::load_document(&Path) -> Result<Document, String>` | The editable form of any of the three, with its history and selection. |
| `voxel_authoring::document::io::save_document_file(&Document, &Path, Option<&Path>) -> Result<Guid, String>` | Returns the identity written to the sidecar. |
| `replace_file(&Path, &[u8], Option<&Path>)` | The write underneath every save. |

A save writes the complete document to a uniquely named temporary file beside
the destination, then renames it over the target. The original is never
truncated first, and a failure leaves it untouched. When a backup directory is
given the previous version is copied there first, as `<name>.previous`.

## Example

```rust
let text = write_scene_text(&scene);
replace_file(&path, text.as_bytes(), Some(&backups))?;
let id = ensure_asset_meta(&path, false)?.id;
```

See also: [Scene assets](scene-asset.md), [Asset metadata](asset-meta.md).
