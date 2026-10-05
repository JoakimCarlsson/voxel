# Project tree

```cpp
#include <voxel/project_tree.hpp>
```

The project's files as the editor browses them, and the changes the operating
system reports while it is open. `AssetIndex` maps identities to paths and sees
only `.vox`, `.scene` and `.prefab`; a `ProjectTree` sees everything a person
put in the project, including `src/*.cpp`, `CMakeLists.txt` and
`project.voxel`, because a project browser that hides the source is not a
project browser.

The listing, the watch and the merging of its events live in the Rust
`voxel_project` crate; `ProjectTree` holds the crate's tree by token and keeps a
read copy of the listing, refreshed whenever a change is reported.

Watching is the engine's job, not the editor's. The tree is scanned once when
the root is set and then kept current from native notifications
(inotify, `ReadDirectoryChangesW` or FSEvents, through the Rust `notify` crate), so a model edited in another application
reloads while the editor is visible rather than on the next focus change.
Where no backend exists `watching()` is false and the caller falls back to
calling `rescan()` itself.

## Entries

| Type | Notes |
| --- | --- |
| `EntryKind` | `Folder`, `Vox`, `Scene`, `Prefab`, `Ui`, `Audio`, `AudioResource`, `Animation`, `Particles`, `Source`, `Text`, `Other`. Decided by extension. `Particles` is placeable: placing one adds an entity with a particle emitter. |
| `DocumentAssetKind` | `Scene`, `Prefab`, `Ui`, `AudioResource`, `Animation`, `Particles`. What `create_document_asset` writes. |
| `ProjectEntry` | `relative` (generic, `/`-separated, from the root), `absolute`, `kind`. |

| Function | Notes |
| --- | --- |
| `EntryKind entry_kind_of(const std::filesystem::path& path)` | Case-insensitive on the extension. |
| `bool is_document_entry(EntryKind) noexcept` | A `.scene`, `.prefab` or `.ui`: something the editor can open as a document. |
| `bool is_placeable_entry(EntryKind) noexcept` | A `.vox`, `.prefab`, `.ui`, audio file, `.audio` or `.particles`: something that can be added to a document. |
| `bool is_editable_entry(EntryKind) noexcept` | Source or text: something an external editor opens. |
| `bool is_audio_entry(EntryKind) noexcept` | An audio file or a `.audio` resource document. |
| `bool is_ignored_directory(std::string_view name) noexcept` | `build`, `out` and any name beginning with `.`, which is what keeps `.git` and `.voxel-editor` out. |
| `bool is_ignored_relative(std::string_view relative) noexcept` | True when any segment is ignored. Applied to both the scan and the watcher, so a compile churning `build/` never reaches the queue. |

## Changes

| Type | Notes |
| --- | --- |
| `TreeChangeKind` | `Created`, `Modified`, `Removed`, `Rescanned`. |
| `TreeChange` | `kind`, `relative`, `entry_kind`. |

`Rescanned` means the watcher lost events and the tree was rebuilt: it is the
one change that says nothing about a particular path, and a consumer holding
caches keyed on paths must drop all of them. It arrives alone.

Bursts are coalesced before delivery. Every editor writes a file by creating a
temporary and renaming it over the target, so a single save is several
operations; changes for one path collapse to one, and a path created and
removed inside the window produces nothing at all.

## `ProjectTree`

Move-only, and not thread-safe: it is drained from the thread that owns it.
Any non-const call invalidates spans returned earlier.

| Method | Notes |
| --- | --- |
| `void set_root(std::filesystem::path root)` | Scans, then starts watching. Does nothing when the root is unchanged, so it is safe to call repeatedly. |
| `const std::filesystem::path& root() const noexcept` | |
| `void rescan()` | Walks the tree again. The fallback where nothing is watching. |
| `std::vector<TreeChange> take_changes()` | Everything settled since the last call. Empty when nothing is watched. |
| `std::span<const ProjectEntry> files() const noexcept` | Sorted by `relative`. `.meta` sidecars are not listed. |
| `std::span<const ProjectEntry> folders() const noexcept` | Sorted by `relative`. |
| `bool watching() const noexcept` | False when the platform has no backend, the root could not be opened, or the watch has stopped. |

## Creating and removing

Renaming, moving and duplicating an asset are
[`move_asset` and `duplicate_asset`](authoring/asset-meta.md), which already
carry the `.meta` sidecar and journal the move. These are the operations that
had no home.

| Function | Notes |
| --- | --- |
| `ProjectResult create_project_folder(const std::filesystem::path& folder)` | Refuses an existing path rather than merging into it. |
| `ProjectResult create_document_asset(const std::filesystem::path& path, DocumentAssetKind kind)` | An empty `.scene`, `.prefab`, `.ui`, `.audio` or `.anim` with its identity, the same call `create_project` uses. A new `.anim` is named after the file. |
| `ProjectResult remove_project_entry(const std::filesystem::path& path)` | Removes a file and its sidecar, or a folder and its contents. Permanent; there is no trash. |

## Example

```cpp
voxel::ProjectTree tree;
tree.set_root(project_root);

for (const voxel::TreeChange& change : tree.take_changes()) {
    if (change.kind == voxel::TreeChangeKind::Rescanned) {
        assets.clear();
        assets.rescan();
        continue;
    }
    if (voxel::is_placeable_entry(change.entry_kind)) {
        assets.forget(change.relative);
    }
}
```

See also: [Project](project.md), [Asset metadata](authoring/asset-meta.md),
[Asset library](asset-library.md), [Editor](../editor.md).
