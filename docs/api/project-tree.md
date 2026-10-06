# Project tree

```rust
use voxel_project::{EntryKind, ProjectTree, TreeChangeKind, is_asset_path};
```

The project's files as the editor browses them, and the changes the operating
system reports while it is open. `AssetIndex` maps identities to paths and sees
only the asset extensions (`.vox`, `.scene`, `.prefab`, `.ui`, `.audio`,
`.anim`, `.particles` and the audio formats); a `ProjectTree` sees everything a
person put in the project, including `src/*.rs`, `Cargo.toml` and
`project.voxel`, because a project browser that hides the source is not a
project browser.

Watching is the engine's job, not the editor's. The tree is scanned once when
the root is set and then kept current from native notifications (inotify,
`ReadDirectoryChangesW` or FSEvents, through the `notify` crate in
`voxel_platform`), so a model edited in another application reloads while the
editor is visible rather than on the next focus change. Where no backend exists
`watching()` is false and the caller falls back to calling `scan()` itself.

## Entries

| Type | Notes |
| --- | --- |
| `EntryKind` | `Folder`, `Vox`, `Scene`, `Prefab`, `Ui`, `Audio`, `AudioResource`, `Animation`, `Particles`, `Source`, `Text`, `Other`. Decided by extension; `.rs` and `.toml` are `Source`. `Particles` is placeable: placing one adds an entity with a particle emitter. |
| `DocumentKind` | `Scene`, `Prefab`, `Ui`, `AudioResource`, `Animation`, `Particles`. What `create_document` writes. |
| `Entry` | `relative` (`/`-separated, from the root) and `kind`. |

| Function | Notes |
| --- | --- |
| `entry_kind_of(path: &Path) -> EntryKind` | Case-insensitive on the extension. |
| `is_asset_path(path: &Path) -> bool` | An extension the asset index tracks. |
| `is_audio_path(path: &Path) -> bool` | `.wav`, `.flac` or `.mp3`. |
| `is_ignored_directory(name: &str) -> bool` | `build`, `target`, `out`, `.cache`, `.vs`, `.idea` and any name beginning with `.`, which is what keeps `.git` and `.voxel-editor` out. |
| `is_ignored_relative(relative: &str) -> bool` | True when any segment is ignored. Applied to both the scan and the watcher, so a compile churning `target/` never reaches the queue. |

## Changes

| Type | Notes |
| --- | --- |
| `TreeChangeKind` | `Created`, `Modified`, `Removed`, `Rescanned`. |
| `TreeChange` | `kind`, `relative`, `entry_kind`. |

`Rescanned` means the watcher lost events and the tree was rebuilt: it is the
one change that says nothing about a particular path, and a consumer holding
caches keyed on paths must drop all of them. It arrives alone.

Bursts are coalesced before delivery, over a quiet window of
`QUIET_WINDOW_MS` (150 ms). Every editor writes a file by creating a
temporary and renaming it over the target, so a single save is several
operations; changes for one path collapse to one, and a path created and
removed inside the window produces nothing at all.

## `ProjectTree`

Not thread-safe by design: it is drained from the thread that owns it.

| Method | Notes |
| --- | --- |
| `new()` | An empty tree with no root. |
| `set_root(root: PathBuf)` | Scans, then starts watching. Does nothing when the root is unchanged, so it is safe to call repeatedly. |
| `root() -> &Path` | |
| `scan()` | Walks the tree again. The fallback where nothing is watching. |
| `take_changes() -> Vec<TreeChange>` | Everything settled since the last call, already applied to the listing. Empty when nothing is watched. |
| `files() -> &[Entry]` | Sorted by `relative`. `.meta` sidecars are not listed. |
| `folders() -> &[Entry]` | Sorted by `relative`. |
| `watching() -> bool` | False when the platform has no backend, the root could not be opened, or the watch has stopped. |

## Creating and removing

Renaming, moving and duplicating an asset are
[`move_asset` and `duplicate_asset`](authoring/asset-meta.md), which already
carry the `.meta` sidecar and journal the move. These are the operations that
had no home. Each returns an `Outcome` with `ok` and a `message`.

| Function | Notes |
| --- | --- |
| `create_folder(folder: &Path) -> Outcome` | Refuses an existing path rather than merging into it. |
| `create_document(path: &Path, kind: DocumentKind) -> Outcome` | An empty `.scene`, `.prefab`, `.ui`, `.audio`, `.anim` or `.particles` with its identity, the same call `create_project` uses. A new `.anim` is named after the file. Refuses an existing path. |
| `remove_entry(path: &Path) -> Outcome` | Removes a file and its sidecar, or a folder and its contents. Permanent; there is no trash. |

## Example

```rust
let mut tree = ProjectTree::new();
tree.set_root(project_root);

for change in tree.take_changes() {
    if change.kind == TreeChangeKind::Rescanned {
        assets.clear();
        assets.rescan();
        continue;
    }
    if is_asset_path(Path::new(&change.relative)) {
        assets.forget(&change.relative);
    }
}
```

See also: [Project](project.md), [Asset metadata](authoring/asset-meta.md),
[Asset library](asset-library.md), [Editor](../editor.md).
