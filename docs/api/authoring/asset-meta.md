# Asset metadata

```cpp
#include <voxel/asset_meta.hpp>
```

Every `.vox`, `.scene` and `.prefab` asset has a committed `<asset>.meta`
sidecar holding its [`Guid`](guid.md). References store that id; a path is kept
only for diagnostics and never silently substitutes for a missing id.

The sidecar is project data the player needs, not an editor preference, so it
lives beside the asset and not in `.voxel-editor/`.

## Sidecars

| Function | Notes |
| --- | --- |
| `std::filesystem::path asset_meta_path(const std::filesystem::path& asset)` | The asset path with `.meta` appended. |
| `bool is_asset_path(const std::filesystem::path& asset) noexcept` | True for `.vox`, `.scene` and `.prefab`, case-insensitively. |
| `std::optional<AssetMeta> load_asset_meta(const std::filesystem::path& asset)` | Empty when there is no sidecar; throws when one exists but has no usable id. |
| `void save_asset_meta(const std::filesystem::path& asset, const AssetMeta& meta)` | |
| `AssetMeta ensure_asset_meta(const std::filesystem::path& asset)` | Returns the existing identity, or writes a new one. |

`AssetMeta` also carries `audio_policy` for an audio file: `automatic`,
`decompressed` or `stream`. It is written into the sidecar only for audio
assets, and `automatic` lets
[`resolved_stream_policy`](../audio/audio-clip.md) decide from the clip's
duration and decoded size. Putting it here rather than on a component is what
makes one file behave the same way everywhere it is played.

## `AssetIndex`

Maps ids to paths by scanning the sidecars under a root. The index is
disposable: it is rebuilt from source metadata, never trusted as a cache. The
index lives in the Rust `voxel_project` crate; the C++ class holds its token and
a read copy of the entries, refreshed after every call that changes them. It can
be moved but not copied.

| Method | Notes |
| --- | --- |
| `void set_root(std::filesystem::path root)` | Clears the index. |
| `const std::filesystem::path& root() const noexcept` | |
| `void scan()` | Walks the root, skipping dot-directories. Assets with no sidecar are ignored. |
| `void add(Guid id, const std::string& relative)` | Registers an entry, recording a clash rather than overwriting. |
| `std::string path_for(Guid id) const` | Empty when unknown. |
| `std::filesystem::path absolute_for(Guid id) const` | |
| `Guid id_for(std::string_view relative) const noexcept` | |
| `std::span<const AssetIndexEntry> entries() const noexcept` | |
| `std::span<const std::string> duplicates() const noexcept` | One message per clash, naming both paths. Duplicates are errors to repair, never guessed remappings. |

## Moving and duplicating

| Function | Notes |
| --- | --- |
| `bool move_asset(const AssetMove& move, std::string& error)` | Moves the asset and its sidecar. Because that is two renames, it first writes a journal record so an interrupted move can be completed. |
| `Guid duplicate_asset(from, to, error)` | Copies the file and writes a new identity, so a duplicate is a new asset. |
| `void recover_asset_moves(const std::filesystem::path& journal_directory)` | Completes or discards interrupted moves. The editor runs it when a project opens. |

`AssetMove` carries `from`, `to` and the `journal_directory`. A rename is a
move within one directory; there is no separate rename. Creating and deleting
files, and listing them, are [project tree](../project-tree.md) operations.

See also: [Asset library](../asset-library.md),
[Document files](document-file.md), [Project tree](../project-tree.md).
