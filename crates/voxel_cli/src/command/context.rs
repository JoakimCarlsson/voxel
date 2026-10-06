//! The state of one command run: its options, the opened project, the asset
//! index and the receiver of progress events.

use std::path::{Path, PathBuf};

use voxel_authoring::document::Command;
pub use voxel_authoring::registry::SchemaPolicy;
use voxel_authoring::registry::{Registry, SchemaState, load_registry};
use voxel_authoring::session::{SessionEntry, choose_session};
use voxel_document::{GameSchema, Guid, ProjectSettings};
use voxel_project::{AssetIndex, ensure_state_directory, load_project};

use super::address::resolve_document;
use super::paths::{absolute, generic, lexically_normal, relative_to};
use super::workspace::{OpenDocument, fetch_document, load_document, write_document};
use crate::output::{ExitCode, Failure, Format, Value};

/// The global options shared by every command.
#[derive(Clone, Debug)]
pub struct Options {
    /// The output format.
    pub format: Format,
    /// Whether `--format` named it.
    pub format_chosen: bool,
    /// Whether `--dry-run` was given.
    pub dry_run: bool,
    /// Whether `--attach` was given.
    pub attach: bool,
    /// Whether human output may use colour.
    pub color: bool,
    /// The session `--session` or `VOXEL_SESSION` named, or empty.
    pub session: String,
}

impl Default for Options {
    /// Human output with colour and no flags.
    fn default() -> Self {
        Self {
            format: Format::Human,
            format_chosen: false,
            dry_run: false,
            attach: false,
            color: true,
            session: String::new(),
        }
    }
}

/// The `VOXEL_*` environment variables read at startup, empty when unset.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    /// `VOXEL_PROJECT`.
    pub project: String,
    /// `VOXEL_FORMAT`.
    pub format: String,
    /// `VOXEL_SESSION`.
    pub session: String,
    /// `VOXEL_NO_COLOR`.
    pub no_color: String,
}

/// Reads an environment variable, empty when unset or not text.
fn from_environment(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// Reads `VOXEL_PROJECT`, `VOXEL_FORMAT`, `VOXEL_SESSION` and `VOXEL_NO_COLOR`.
pub fn read_environment() -> Environment {
    Environment {
        project: from_environment("VOXEL_PROJECT"),
        format: from_environment("VOXEL_FORMAT"),
        session: from_environment("VOXEL_SESSION"),
        no_color: from_environment("VOXEL_NO_COLOR"),
    }
}

/// Whether a directory holds a `project.voxel`.
pub fn is_project(root: &Path) -> bool {
    root.join("project.voxel").exists()
}

/// Finds the project directory that is, or is an ancestor of, a directory;
/// `VOXEL_PROJECT` overrides the search. `None` when there is none.
pub fn find_project_root(from: &Path) -> Option<PathBuf> {
    let override_root = from_environment("VOXEL_PROJECT");
    if !override_root.is_empty() {
        let candidate = PathBuf::from(override_root);
        return is_project(&candidate).then_some(candidate);
    }
    let mut directory = lexically_normal(&absolute(from));
    loop {
        if is_project(&directory) {
            return Some(directory);
        }
        let parent = directory.parent()?.to_path_buf();
        if parent.as_os_str().is_empty() || parent == directory {
            return None;
        }
        directory = parent;
    }
}

/// The receiver of events emitted while a command runs.
pub type Listener = Box<dyn Fn(&Value)>;

/// The place of an open document in a [`Context`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentHandle(usize);

/// The parts of a context an edit of one open document works with at once.
pub struct Workbench<'a> {
    /// The component types.
    pub registry: &'a Registry,
    /// The asset index.
    pub assets: &'a AssetIndex,
    /// The document being edited.
    pub open: &'a mut OpenDocument,
}

/// The state of one command run.
pub struct Context {
    /// Receives events as they are emitted.
    listener: Option<Listener>,
    /// The global options of the run.
    options: Options,
    /// The directory the project is searched from.
    working_directory: PathBuf,
    /// The project root, empty until opened.
    root: PathBuf,
    /// Whether a project has been opened.
    opened: bool,
    /// The opened project's settings.
    settings: ProjectSettings,
    /// The component types documents are validated against.
    registry: Registry,
    /// What loading found out about the game schema.
    schema_state: Option<SchemaState>,
    /// The asset index, scanned on first use.
    assets: Option<AssetIndex>,
    /// The documents opened by this run.
    documents: Vec<OpenDocument>,
    /// Whether edits wait for [`Context::save_open_documents`].
    deferred_saves: bool,
    /// The attached editor session.
    session: Option<SessionEntry>,
}

impl Context {
    /// Creates a context that has not opened a project.
    pub fn new(working_directory: PathBuf, options: Options) -> Self {
        Self {
            listener: None,
            options,
            working_directory,
            root: PathBuf::new(),
            opened: false,
            settings: ProjectSettings::default(),
            registry: Registry::builtin(),
            schema_state: None,
            assets: None,
            documents: Vec::new(),
            deferred_saves: false,
            session: None,
        }
    }

    /// The global options.
    pub const fn options(&self) -> &Options {
        &self.options
    }

    /// The global options for modification.
    pub const fn options_mut(&mut self) -> &mut Options {
        &mut self.options
    }

    /// The directory the project is searched from.
    pub fn working_directory(&self) -> &Path {
        &self.working_directory
    }

    /// Finds and loads the project and its exported game schema; does nothing
    /// when already open.
    pub fn open(&mut self, policy: SchemaPolicy) -> Option<Failure> {
        if self.opened {
            return None;
        }
        let Some(root) = find_project_root(&self.working_directory) else {
            return Some(Failure::new(
                ExitCode::NoProject,
                "no_project",
                format!(
                    "No project.voxel in {} or any directory above it",
                    generic(&self.working_directory)
                ),
            ));
        };
        self.root = root;
        self.settings = load_project(&self.root);
        self.opened = true;
        let loaded = load_registry(&self.root, &self.settings, policy);
        self.registry = loaded.registry;
        self.schema_state = Some(loaded.state);
        loaded.failure.map(|failure| {
            Failure::at(
                ExitCode::Document,
                failure.code,
                failure.message,
                generic(&failure.path),
            )
        })
    }

    /// Whether a project has been opened.
    pub const fn opened(&self) -> bool {
        self.opened
    }

    /// The project root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The opened project's settings.
    pub const fn settings(&self) -> &ProjectSettings {
        &self.settings
    }

    /// The project's asset directory.
    pub fn asset_root(&self) -> PathBuf {
        lexically_normal(&self.root.join(&self.settings.asset_root))
    }

    /// The project's per-project editor state directory.
    pub fn state_directory(&self) -> PathBuf {
        self.root.join(".voxel-editor")
    }

    /// The asset index, scanning the asset root on first use.
    pub fn assets(&mut self) -> &mut AssetIndex {
        if self.assets.is_none() {
            let mut index = AssetIndex::new();
            index.set_root(self.asset_root());
            index.scan();
            self.assets = Some(index);
        }
        self.assets.get_or_insert_with(AssetIndex::new)
    }

    /// The component type registry.
    pub const fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The loaded game schema, if any.
    pub fn schema(&self) -> Option<&GameSchema> {
        self.schema_state
            .as_ref()
            .and_then(|state| state.schema.as_ref())
    }

    /// Whether the game schema is older than the executable or unreadable.
    pub fn schema_stale(&self) -> bool {
        self.schema_state.as_ref().is_some_and(SchemaState::stale)
    }

    /// The human-readable state of the game schema.
    pub fn schema_message(&self) -> &str {
        self.schema_state
            .as_ref()
            .map_or("", |state| state.message.as_str())
    }

    /// Resolves a path against the asset root and normalises it.
    pub fn absolute(&self, relative: &Path) -> PathBuf {
        if relative.is_absolute() {
            return lexically_normal(relative);
        }
        lexically_normal(&self.asset_root().join(relative))
    }

    /// Expresses a path relative to the asset root, or as it is when no
    /// relative form exists.
    pub fn relative_of(&self, path: &Path) -> String {
        match relative_to(path, &self.asset_root()) {
            Some(relative) if !relative.as_os_str().is_empty() => generic(&relative),
            _ => generic(path),
        }
    }

    /// Sets the receiver of emitted events.
    pub fn set_listener(&mut self, listener: Option<Listener>) {
        self.listener = listener;
    }

    /// Sends an event to the listener, if one is set.
    pub fn emit(&self, event: &Value) {
        if let Some(listener) = &self.listener {
            listener(event);
        }
    }

    /// Returns the open copy of a document, loading it or fetching it from the
    /// attached editor first.
    pub fn document(&mut self, spec: &str) -> Result<DocumentHandle, Failure> {
        let located = resolve_document(self, spec)?;
        if let Some(index) = self
            .documents
            .iter()
            .position(|open| open.located.path == located.path)
        {
            return Ok(DocumentHandle(index));
        }
        let open = if self.session.is_some() {
            fetch_document(self, &located)?
        } else {
            load_document(self, &located.relative)?
        };
        self.documents.push(open);
        Ok(DocumentHandle(self.documents.len() - 1))
    }

    /// An open document.
    pub fn open_document(&self, handle: DocumentHandle) -> &OpenDocument {
        &self.documents[handle.0]
    }

    /// An open document for modification.
    pub fn open_document_mut(&mut self, handle: DocumentHandle) -> &mut OpenDocument {
        &mut self.documents[handle.0]
    }

    /// The registry, the asset index and one open document together, so an edit
    /// can read the first two while it changes the third.
    pub fn workbench(&mut self, handle: DocumentHandle) -> Workbench<'_> {
        self.assets();
        Workbench {
            registry: &self.registry,
            assets: self.assets.get_or_insert_with(AssetIndex::new),
            open: &mut self.documents[handle.0],
        }
    }

    /// Chooses whether edits wait for [`Context::save_open_documents`] instead
    /// of saving at once.
    pub const fn set_deferred_saves(&mut self, deferred: bool) {
        self.deferred_saves = deferred;
    }

    /// Whether saves are deferred.
    pub const fn deferred_saves(&self) -> bool {
        self.deferred_saves
    }

    /// Writes every dirty open document; the first failure ends it.
    pub fn save_open_documents(&mut self) -> Option<Failure> {
        for index in 0..self.documents.len() {
            if !self.documents[index].dirty {
                continue;
            }
            if let Some(problem) = write_document(self, DocumentHandle(index)) {
                return Some(problem);
            }
        }
        None
    }

    /// Lists the open documents with unsaved edits by their project-relative
    /// paths.
    pub fn dirty_documents(&self) -> Vec<String> {
        self.documents
            .iter()
            .filter(|open| open.dirty)
            .map(|open| open.located.relative.clone())
            .collect()
    }

    /// Replaces the edit history of each dirty document with one undo entry
    /// that carries the edited state; fails when a document cannot be reloaded.
    pub fn collapse_open_history(&mut self, name: &str) -> Option<Failure> {
        for index in 0..self.documents.len() {
            if !self.documents[index].dirty {
                continue;
            }
            let after = self.documents[index].document.state().clone();
            let relative = self.documents[index].located.relative.clone();
            let mut fresh = match load_document(self, &relative) {
                Ok(fresh) => fresh,
                Err(problem) => return Some(problem),
            };
            fresh
                .document
                .apply(Command::replace_state(after, name, Guid::NONE));
            let open = &mut self.documents[index];
            open.document = fresh.document;
            open.opened_at = fresh.opened_at;
        }
        None
    }

    /// Attaches to the running editor session of this project.
    pub fn attach(&mut self) -> Option<Failure> {
        match choose_session(&self.root, &self.options.session) {
            Ok(entry) => {
                self.session = Some(entry);
                None
            }
            Err(failure) => Some(Failure::new(
                ExitCode::NoSession,
                failure.code,
                failure.message,
            )),
        }
    }

    /// The attached editor session, or `None` when not attached.
    pub const fn session(&self) -> Option<&SessionEntry> {
        self.session.as_ref()
    }

    /// Creates the per-project editor state directory with its ignore file.
    pub fn ensure_state_directory(&self) {
        ensure_state_directory(&self.root);
    }
}
