# Asset metadata

```rust
use voxel_document::{AssetMeta, AudioPolicy, ensure_asset_meta, load_asset_meta, save_asset_meta};
use voxel_project::AssetIndex;
```

Every `.vox`, `.scene`, `.prefab`, `.ui`, `.audio`, `.anim`, `.particles` and
audio-clip asset has a committed `<asset>.meta` sidecar holding its
[`Guid`](guid.md). References store that id; a path is kept only for
diagnostics and never silently substitutes for a missing id.

The sidecar is project data the player needs, not an editor preference, so it
lives beside the asset and not in `.voxel-editor/`.

## Sidecars

| Function | Notes |
| --- | --- |
| `meta_path(asset: &Path) -> PathBuf` | The asset path with `.meta` appended. |
| `is_asset_path(path: &Path) -> bool` | `voxel_project`. True for the asset extensions above, case-insensitively. |
| `load_asset_meta(asset: &Path) -> Result<Option<AssetMeta>, String>` | `None` when there is no sidecar; an error when one exists but has no usable id. |
| `save_asset_meta(asset: &Path, meta: &AssetMeta, is_audio: bool) -> Result<(), String>` | |
| `ensure_asset_meta(asset: &Path, is_audio: bool) -> Result<AssetMeta, String>` | Returns the existing identity, or writes a new one. |

`AssetMeta` carries `id` and `audio_policy` for an audio file: `Automatic`,
`Decompressed` or `Stream`. It is written into the sidecar only when `is_audio`
is true, and `Automatic` lets
[`resolved_stream_policy`](../audio/audio-clip.md) decide from the clip's
duration and decoded size. Putting it here rather than on a component is what
makes one file behave the same way everywhere it is played.

## `AssetIndex`

Maps ids to paths by scanning the sidecars under a root. The index is
disposable: it is rebuilt from source metadata, never trusted as a cache.

| Method | Notes |
| --- | --- |
| `set_root(root: PathBuf)` | Clears the index. |
| `root() -> &Path` | |
| `scan()` | Walks the root, skipping dot-directories. Assets with no sidecar are ignored. |
| `add(id: Guid, relative: String)` | Registers an entry, recording a clash rather than overwriting. An unset id is ignored. |
| `path_for(id: Guid) -> &str` | Empty when unknown. |
| `id_for(relative: &str) -> Guid` | `Guid::NONE` when unknown. |
| `entries() -> &[IndexEntry]` | `id` and `relative`. |
| `duplicates() -> &[String]` | One message per clash, naming both paths. Duplicates are errors to repair, never guessed remappings. |

## Moving and duplicating

| Function | Notes |
| --- | --- |
| `move_asset(from: &Path, to: &Path, journal_directory: Option<&Path>) -> Result<(), String>` | Moves the asset and its sidecar. Because that is two renames, it first writes a journal record so an interrupted move can be completed. Refuses a missing source or an existing target. |
| `duplicate_asset(from: &Path, to: &Path, is_audio: bool) -> Result<Guid, String>` | Copies the file and writes a new identity, so a duplicate is a new asset. |
| `recover_asset_moves(journal_directory: &Path)` | Completes or discards interrupted moves. The editor runs it when a project opens. |

A rename is a move within one directory; there is no separate rename. Creating
and deleting files, and listing them, are [project tree](../project-tree.md)
operations.

See also: [Asset library](../asset-library.md),
[Document files](document-file.md), [Project tree](../project-tree.md).
