//! Projects and their assets.
//!
//! Owns the listing of a project directory and the directory watch that keeps
//! it current, the index from asset identities to paths, the bookkeeping of the
//! asset library's cache, creating and deleting
//! project files, the `project.voxel` directory conventions, new-project
//! scaffolding, behaviour source generation, the Cargo steps that build a game
//! and publishing a built game with its assets.
//!
//! Nothing here knows a window, a device or an engine object. Documents are read and
//! written through `voxel_document`, directories are watched through
//! `voxel_platform`, and running a build step's process stays with the caller.
//!
//! Modules:
//!
//! - `kind`: classification of files by extension and the ignored directories
//! - `coalesce`: merging bursts of watch events into one change per path
//! - `tree`: the project listing and its watch
//! - `entries`: creating and deleting files and folders
//! - `index`: the asset identity index
//! - `cache`: the slots and loading marks behind the asset library's cache
//! - `behavior`: generating game behaviour sources
//! - `project`: settings, state directory, scaffolding and build steps
//! - `publish`: copying a built game and its assets into a directory that runs
//!   on its own

mod behavior;
mod cache;
mod coalesce;
mod entries;
mod index;
mod kind;
mod project;
mod publish;
mod tree;

pub use behavior::{
    BehaviorRecipe, BehaviorRequest, BehaviorScaffold, add_behavior, class_name, file_stem,
    recipes, source as behavior_source, type_key,
};
pub use cache::{AssetCache, AssetKind, KeyError, normalize_key, resolve_reference};
pub use coalesce::{Coalescer, QUIET_WINDOW_MS, TreeChange, TreeChangeKind};
pub use entries::{DocumentKind, Outcome, create_document, create_folder, remove_entry};
pub use index::{AssetIndex, IndexEntry};
pub use kind::{
    ANIMATION_EXTENSION, AUDIO_EXTENSIONS, AUDIO_RESOURCE_EXTENSION, EntryKind,
    PARTICLES_EXTENSION, asset_extensions, entry_kind_of, is_asset_path, is_audio_path,
    is_ignored_directory, is_ignored_relative,
};
pub use project::{
    BuildStep, build_steps, create_project, ensure_state_directory, load_project, project_binary,
    project_schema_path, save_project,
};
pub use publish::{PublishContent, Published, publish_project, publish_steps, published_files};
pub use tree::{Entry, ProjectTree};
