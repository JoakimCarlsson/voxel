//! The editor state handed to panels and subsystems each frame: the open
//! documents and the services around them.

use std::path::{Path, PathBuf};

use voxel_authoring::document::DocumentList;
use voxel_authoring::registry::Registry;
use voxel_document::{EntityDocument, GameSchema, ProjectSettings};
use voxel_project::{AssetIndex, ProjectTree};

use super::actions::ActionQueue;
use super::console_log::ConsoleLog;
use super::session::AttachedSession;
use super::settings::{ProjectState, UserSettings, user_settings_path};
use crate::run::game_launcher::GameLauncher;
use crate::run::project_builder::ProjectBuilder;

/// The asset library as the editor's project workflows need it. The typed
/// stores of loaded assets live behind this trait so the workflows stay
/// headless.
pub trait AssetLibrary {
    /// The directory assets are found under.
    fn root(&self) -> &Path;
    /// The identities of the assets and the paths they were found at.
    fn index(&self) -> &AssetIndex;
    /// The identities of the assets, mutable.
    fn index_mut(&mut self) -> &mut AssetIndex;
    /// Drops every loaded asset.
    fn clear(&mut self);
    /// Drops the asset at a path relative to the root, so the next use loads it
    /// again.
    fn forget(&mut self, relative: &str);
    /// Walks the root again and rebuilds the index.
    fn rescan(&mut self);
    /// The typed library the stage realizes documents from, when this is one.
    fn library_mut(&mut self) -> Option<&mut voxel_assets::AssetLibrary> {
        None
    }
}

/// Creates the asset library of a project from its asset root.
pub type AssetLibraryFactory = fn(&Path) -> Box<dyn AssetLibrary>;

/// An asset library that holds only the identity index.
#[derive(Debug, Default)]
pub struct IndexedAssets {
    /// The identities of the assets.
    index: AssetIndex,
}

impl IndexedAssets {
    /// Indexes the assets under a root.
    pub fn new(root: &Path) -> Self {
        let mut index = AssetIndex::new();
        index.set_root(root.to_path_buf());
        index.scan();
        Self { index }
    }

    /// Indexes the assets under a root, boxed as an [`AssetLibrary`].
    pub fn boxed(root: &Path) -> Box<dyn AssetLibrary> {
        Box::new(Self::new(root))
    }
}

impl AssetLibrary for IndexedAssets {
    /// The indexed root.
    fn root(&self) -> &Path {
        self.index.root()
    }

    /// The index.
    fn index(&self) -> &AssetIndex {
        &self.index
    }

    /// The index, mutable.
    fn index_mut(&mut self) -> &mut AssetIndex {
        &mut self.index
    }

    /// Nothing is loaded, so nothing is dropped.
    fn clear(&mut self) {}

    /// Nothing is loaded, so nothing is dropped.
    fn forget(&mut self, _relative: &str) {}

    /// Scans the root again.
    fn rescan(&mut self) {
        self.index.scan();
    }
}

/// A publish waiting for its build: where the game goes and which build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishJob {
    /// The folder the game is published into.
    pub destination: PathBuf,
    /// Whether the debug build is shipped.
    pub debug: bool,
}

/// The state of the running editor: documents, project, services and the
/// bookkeeping the project workflows keep between frames.
pub struct EditorContext {
    /// The open documents.
    pub documents: DocumentList,
    /// The component schemas documents are checked against.
    pub registry: Registry,
    /// The assets of the open project.
    pub assets: Box<dyn AssetLibrary>,
    /// Creates the assets of a project when it opens.
    pub asset_factory: AssetLibraryFactory,
    /// The listing of the asset root and its watch.
    pub project_tree: ProjectTree,
    /// The console lines.
    pub console: ConsoleLog,
    /// The per-user preferences.
    pub settings: UserSettings,
    /// The open project's settings.
    pub project: ProjectSettings,
    /// The open project's editor state.
    pub project_state: ProjectState,
    /// Runs the game.
    pub launcher: GameLauncher,
    /// Builds the project.
    pub builder: ProjectBuilder,
    /// Serves attached command-line sessions.
    pub session: AttachedSession,
    /// The actions requested this frame.
    pub actions: ActionQueue,
    /// The nodes copied from a document.
    pub clipboard: EntityDocument,
    /// The open project's root; empty when none is open.
    pub project_root: PathBuf,
    /// The engine source directory, for scaffolding projects and behaviours.
    pub engine_directory: PathBuf,
    /// The exported game schema applied to the registry.
    pub schema: Option<GameSchema>,
    /// Whether the game schema is older than the executable or unreadable.
    pub schema_stale: bool,
    /// Whether the game starts when the running build succeeds.
    pub play_after_build: bool,
    /// The publish that runs when the running build succeeds.
    pub publish_after_build: Option<PublishJob>,
    /// Set whenever the previewed scene no longer matches the documents and
    /// must be rebuilt; the preview clears it.
    pub preview_stale: bool,
    /// Increments each time a project opens, for subsystems that cache by
    /// project.
    pub project_revision: u64,
    /// The file the user settings are stored in.
    pub settings_file: PathBuf,
    /// The window title last handed out.
    pub(crate) window_title: String,
    /// The user settings text last written.
    pub(crate) saved_settings: String,
    /// The project state text last written.
    pub(crate) saved_project_state: String,
    /// Whether the window was focused on the previous check.
    pub(crate) was_focused: bool,
}

impl Default for EditorContext {
    /// A context with no project open, the built-in component types and an
    /// index-only asset library.
    fn default() -> Self {
        Self {
            documents: DocumentList::default(),
            registry: Registry::builtin(),
            assets: IndexedAssets::boxed(Path::new("")),
            asset_factory: IndexedAssets::boxed,
            project_tree: ProjectTree::new(),
            console: ConsoleLog::default(),
            settings: UserSettings::default(),
            project: ProjectSettings::default(),
            project_state: ProjectState::default(),
            launcher: GameLauncher::new(),
            builder: ProjectBuilder::new(),
            session: AttachedSession::new(),
            actions: ActionQueue::default(),
            clipboard: EntityDocument::default(),
            project_root: PathBuf::new(),
            engine_directory: PathBuf::new(),
            schema: None,
            schema_stale: false,
            play_after_build: false,
            publish_after_build: None,
            preview_stale: false,
            project_revision: 0,
            settings_file: user_settings_path(),
            window_title: String::new(),
            saved_settings: String::new(),
            saved_project_state: String::new(),
            was_focused: true,
        }
    }
}

impl EditorContext {
    /// Creates a context with no project open.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a context whose projects load their assets through a factory.
    pub fn with_asset_factory(asset_factory: AssetLibraryFactory) -> Self {
        Self {
            assets: asset_factory(Path::new("")),
            asset_factory,
            ..Self::default()
        }
    }
}
