//! The project-level workflows of the editor, over [`EditorContext`]: opening a
//! project, saving and reloading documents, following file changes, the game
//! schema, building and playing, and dropped files.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use voxel_authoring::document::nodes::node_name;
use voxel_authoring::document::{
    Command, Document, DocumentKind, EntityRequest, ReloadOutcome, changed_on_disk, create_entity,
    creation_parent, document_extension, extracted_prefab, load_document, reload_document,
    save_document_file, vox_entity,
};
use voxel_authoring::paths::{absolute, generic, relative_to, weakly_canonical};
use voxel_authoring::registry::SchemaStatus;
use voxel_authoring::registry::read_schema_state;
use voxel_document::{
    AssetReference, EntityRecord, Guid, ensure_asset_meta, executable_identity, recover_asset_moves,
};
use voxel_project::{
    BehaviorRequest, EntryKind, TreeChangeKind, add_behavior, create_project,
    ensure_state_directory, load_project, project_binary, publish_steps, type_key,
};

use super::actions::EditorAction;
use super::context::{EditorContext, PublishJob};
use super::session::SessionPoll;
use super::settings::{KeyValueFile, project_state_directory, project_state_path};
use crate::run::game_launcher::{LaunchRequest, split_arguments};

/// How many recent projects are remembered.
const RECENT_PROJECT_LIMIT: usize = 8;
/// The title of the editor window.
const WINDOW_TITLE: &str = "Voxel Editor";

/// What a dropped file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropKind {
    /// A scene or prefab, which opens as a document.
    Document,
    /// A voxel model, which is added to the current document.
    VoxModel,
    /// Anything else, which is ignored.
    Ignored,
}

/// Whether a game was launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameStart {
    /// Nothing was launched; the console says why, or nothing was asked.
    NotStarted,
    /// The game runs; `embedded` tells whether its window sits in the editor.
    Started {
        /// Whether the game's window is embedded in the editor window.
        embedded: bool,
    },
}

/// Classifies a dropped file by its extension, ignoring case.
pub fn classify_drop(path: &Path) -> DropKind {
    let extension = path.extension().map_or_else(String::new, |extension| {
        extension.to_string_lossy().to_ascii_lowercase()
    });
    match extension.as_str() {
        "scene" | "prefab" => DropKind::Document,
        "vox" => DropKind::VoxModel,
        _ => DropKind::Ignored,
    }
}

/// Whether a project entry kind is a document.
fn is_document_entry(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Scene | EntryKind::Prefab | EntryKind::Ui)
}

/// Whether a project entry kind can be added to a document as an entity.
fn is_placeable_entry(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Vox
            | EntryKind::Prefab
            | EntryKind::Ui
            | EntryKind::Audio
            | EntryKind::AudioResource
            | EntryKind::Particles
    )
}

/// Whether a schema was exported by the executable at a path.
pub fn schema_matches_binary(schema: Option<&voxel_document::GameSchema>, binary: &Path) -> bool {
    match schema {
        Some(schema) if !binary.as_os_str().is_empty() => {
            let identity = executable_identity(binary);
            !identity.is_empty() && schema.build_id == identity
        }
        _ => false,
    }
}

/// The title of the editor window for a project and a document tab.
pub fn window_title(project_name: &str, tab_label: Option<&str>) -> String {
    let mut title = WINDOW_TITLE.to_owned();
    if !project_name.is_empty() {
        title.push_str(" - ");
        title.push_str(project_name);
    }
    if let Some(label) = tab_label {
        title.push_str(" - ");
        title.push_str(label);
    }
    title
}

/// The modification time of a file, the epoch when unknown.
fn modified_at(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// A path relative to a base as text with forward slashes.
fn relative_text(path: &Path, base: &Path) -> String {
    relative_to(path, base).map_or_else(String::new, |relative| generic(&relative))
}

impl EditorContext {
    /// Loads the user settings from their file, keeping defaults for absent
    /// keys.
    pub fn load_user_settings(&mut self) {
        let mut file = KeyValueFile::default();
        if file.load(&self.settings_file) {
            self.settings.read(&file);
        }
    }

    /// The path of the project's game executable.
    pub fn game_binary(&self) -> PathBuf {
        project_binary(&self.project_root, &self.project)
    }

    /// The directory where saves keep backups; empty when no project is open.
    pub fn backup_directory(&self) -> PathBuf {
        if self.project_root.as_os_str().is_empty() {
            PathBuf::new()
        } else {
            project_state_directory(&self.project_root).join("backups")
        }
    }

    /// Whether the loaded game schema was exported by the current executable.
    pub fn schema_matches_binary(&self) -> bool {
        schema_matches_binary(self.schema.as_ref(), &self.game_binary())
    }

    /// Opens a project directory: loads its settings, assets and saved
    /// documents, starts the attach session and records it as the last project;
    /// logs and returns false on failure.
    pub fn open_project(&mut self, root: &Path) -> bool {
        if !root.is_dir() {
            self.console
                .error(format!("Not a project directory: {}", root.display()));
            return false;
        }
        let project_root = absolute(root);
        if !project_root.join("project.voxel").exists() {
            self.console
                .error(format!("No project.voxel in {}", project_root.display()));
            return false;
        }
        self.persist_project_state();
        self.project_root = project_root;
        self.project = load_project(&self.project_root);

        let asset_root = weakly_canonical(&self.project_root.join(&self.project.asset_root));
        self.assets = (self.asset_factory)(&asset_root);
        self.preview_stale = true;
        self.project_tree.set_root(asset_root.clone());

        ensure_state_directory(&self.project_root);
        recover_asset_moves(&project_state_directory(&self.project_root));
        for clash in self.assets.index().duplicates() {
            self.console
                .error(format!("Duplicate asset identity: {clash}"));
        }

        self.project_state = super::settings::ProjectState::default();
        let mut state = KeyValueFile::default();
        if state.load(&project_state_path(&self.project_root)) {
            self.project_state.read(&state);
        }

        while !self.documents.is_empty() {
            self.documents.close(0);
        }
        for relative in self.project_state.open_documents.clone() {
            self.open_document(&asset_root.join(relative));
        }
        if !self.project_state.current_document.is_empty()
            && let Some(index) = self
                .documents
                .find(&asset_root.join(&self.project_state.current_document))
        {
            self.documents.set_current(index);
        }
        let startup = self.project.startup_scene.clone();
        if !startup.is_empty() && !asset_root.join(&startup).exists() {
            self.console.warning(format!(
                "The project's startup scene {startup} does not exist"
            ));
        } else if self.documents.is_empty() && !startup.is_empty() {
            self.open_document(&asset_root.join(&startup));
        }

        self.refresh_schema(true);

        self.session.set_allowed(self.settings.allow_attach);
        self.session.start(&self.project_root, &mut self.console);

        let recent = generic(&self.project_root);
        self.settings.last_project.clone_from(&self.project_root);
        self.settings
            .recent_projects
            .retain(|entry| *entry != recent);
        self.settings.recent_projects.insert(0, recent);
        self.settings.recent_projects.truncate(RECENT_PROJECT_LIMIT);
        self.persist_settings();
        self.project_revision += 1;
        self.console
            .success(format!("Opened project {}", self.project.name));
        true
    }

    /// Opens a document file, or switches to it when already open; logs on
    /// failure.
    pub fn open_document(&mut self, path: &Path) {
        if !path.exists() {
            self.console
                .error(format!("No such document: {}", path.display()));
            return;
        }
        if let Some(existing) = self.documents.find(path) {
            self.documents.set_current(existing);
            return;
        }
        match load_document(path) {
            Ok(mut document) => {
                document.set_saved_at(modified_at(path));
                self.documents.add(document);
                self.console.info(format!(
                    "Opened {}",
                    path.file_name()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
                ));
            }
            Err(problem) => self
                .console
                .error(format!("Could not open the document: {problem}")),
        }
    }

    /// Saves the document at an index to a path, refusing when the file changed
    /// on disk since it was opened; true when saved.
    pub fn save_document(&mut self, index: usize, path: &Path) -> bool {
        let Some(document) = self.documents.at(index) else {
            return false;
        };
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        if !document.path().as_os_str().is_empty()
            && document.path() == path
            && changed_on_disk(path, document.saved_at())
        {
            self.console.error(format!(
                "{name} changed on disk since it was opened; use Save As or reopen it"
            ));
            return false;
        }
        let backup = self.backup_directory();
        let backup = (!backup.as_os_str().is_empty()).then_some(backup.as_path());
        let saved = save_document_file(document, path, backup);
        let id = match saved {
            Ok(id) => id,
            Err(problem) => {
                self.console
                    .error(format!("Could not save the document: {problem}"));
                return false;
            }
        };
        if let Some(document) = self.documents.at_mut(index) {
            document.set_asset(id);
            document.set_path(path.to_path_buf());
            document.mark_saved();
            document.set_saved_at(modified_at(path));
        }
        self.console.success(format!("Saved {name}"));
        self.project_tree.scan();
        let relative = relative_text(path, self.assets.root());
        self.assets.index_mut().add(id, relative);
        self.assets.clear();
        true
    }

    /// Saves the current document where it is, or asks for Save As when it has
    /// no file yet.
    pub fn save_current_document(&mut self) {
        let Some(document) = self.documents.current() else {
            return;
        };
        if document.path().as_os_str().is_empty() {
            self.actions.request_plain(EditorAction::SaveDocumentAs);
        } else {
            let path = document.path().to_path_buf();
            let index = self.documents.current_index();
            self.save_document(index, &path);
        }
    }

    /// Saves the current document as a new file, adding the extension of its
    /// kind when the path has none; true when saved.
    pub fn save_current_document_as(&mut self, path: &Path) -> bool {
        let index = self.documents.current_index();
        let Some(document) = self.documents.current_mut() else {
            return false;
        };
        let target = if path.extension().is_none() {
            path.with_extension(document_extension(document.kind()).trim_start_matches('.'))
        } else {
            path.to_path_buf()
        };
        document.set_asset(Guid::NONE);
        self.save_document(index, &target)
    }

    /// Closes the current document, warning when it has unsaved changes.
    pub fn close_current_document(&mut self) {
        let Some(document) = self.documents.current() else {
            return;
        };
        if document.modified() {
            self.console
                .warning(format!("Closing {} with unsaved changes", document.title()));
        }
        self.documents.close(self.documents.current_index());
        self.preview_stale = true;
    }

    /// Writes the user settings when they changed since the last write.
    pub fn persist_settings(&mut self) {
        let mut file = KeyValueFile::default();
        self.settings.write(&mut file);
        let text = file.to_text();
        if text == self.saved_settings {
            return;
        }
        self.saved_settings = text;
        file.save(&self.settings_file);
    }

    /// Writes the per-project state, including the open documents, when it
    /// changed since the last write.
    pub fn persist_project_state(&mut self) {
        if self.project_root.as_os_str().is_empty() {
            return;
        }
        self.project_state.open_documents.clear();
        let current = self.documents.current_index();
        for (index, document) in self.documents.documents().iter().enumerate() {
            if document.path().as_os_str().is_empty() {
                continue;
            }
            let relative = relative_text(document.path(), self.assets.root());
            if index == current {
                self.project_state.current_document.clone_from(&relative);
            }
            self.project_state.open_documents.push(relative);
        }
        let mut file = KeyValueFile::default();
        self.project_state.write(&mut file);
        let text = file.to_text();
        if text == self.saved_project_state {
            return;
        }
        self.saved_project_state = text;
        ensure_state_directory(&self.project_root);
        file.save(&project_state_path(&self.project_root));
    }

    /// The new window title when it differs from the last one handed out.
    pub fn refresh_window_title(&mut self) -> Option<String> {
        let label = self.documents.current().map(Document::tab_label);
        let title = window_title(&self.project.name, label.as_deref());
        if title == self.window_title {
            return None;
        }
        self.window_title.clone_from(&title);
        Some(title)
    }

    /// Reloads an open document whose file changed and reports the outcome in
    /// the console.
    pub fn reload_open_document(&mut self, relative: &str) {
        let Some(index) = self.documents.find(&self.assets.root().join(relative)) else {
            return;
        };
        let Some(document) = self.documents.at_mut(index) else {
            return;
        };
        let reload = reload_document(document);
        match reload.outcome {
            ReloadOutcome::Reloaded => {
                self.preview_stale = true;
                self.console.info(reload.message);
            }
            ReloadOutcome::Conflict => self.console.warning(reload.message),
            ReloadOutcome::Failed => self.console.error(reload.message),
            ReloadOutcome::Unchanged => {}
        }
    }

    /// Applies file system changes under the asset root: forgets changed
    /// assets, reloads open documents and rescans the project when needed.
    /// `window_focused` lets a project without a working watch rescan when the
    /// window regains focus.
    pub fn poll_project_changes(&mut self, window_focused: bool) {
        let mut reloaded = 0_usize;
        let mut reindex = false;
        for change in self.project_tree.take_changes() {
            if change.kind == TreeChangeKind::Rescanned {
                self.assets.clear();
                self.assets.rescan();
                self.preview_stale = true;
                self.console
                    .warning("Many files changed at once; the project was rescanned");
                reloaded = 0;
                reindex = false;
                continue;
            }
            if change.entry_kind == EntryKind::Source {
                continue;
            }
            if change.kind != TreeChangeKind::Modified {
                reindex = true;
            }
            if !is_placeable_entry(change.entry_kind) && !is_document_entry(change.entry_kind) {
                continue;
            }
            self.assets.forget(&change.relative);
            self.preview_stale = true;
            reloaded += 1;
            if is_document_entry(change.entry_kind) {
                self.reload_open_document(&change.relative);
            }
        }
        if reindex {
            self.assets.rescan();
        }
        if reloaded != 0 {
            self.console
                .info(format!("Reloaded {reloaded} changed asset(s)"));
        }
        if window_focused && !self.was_focused && !self.project_tree.watching() {
            self.project_tree.scan();
            self.assets.clear();
            self.assets.rescan();
            self.preview_stale = true;
        }
        self.was_focused = window_focused;
    }

    /// Answers attached sessions against the open documents.
    pub fn poll_session(&mut self) -> SessionPoll {
        let root = self.assets.root().to_path_buf();
        self.session
            .poll(&mut self.documents, &root, &mut self.console)
    }

    /// Creates an entity of a component type, as a child of the selection when
    /// asked; returns the new node so the caller can start renaming it.
    pub fn add_entity(&mut self, component_type: &str, as_child: bool) -> Option<Guid> {
        let schemas = self.registry.schema_set();
        let document = self.documents.current_mut()?;
        let selected = document.selection().primary();
        if self.registry.is_ui_component(component_type)
            && document.content().find_instance(selected).is_some()
        {
            self.console.error(format!(
                "Open {} to add widgets to it: an instanced interface is a reference and cannot be changed from here",
                node_name(document.content(), selected)
            ));
            return None;
        }
        let parent = creation_parent(
            document.content(),
            schemas,
            selected,
            component_type,
            as_child,
        );
        let request = EntityRequest {
            parent,
            component_type: component_type.to_owned(),
            name: String::new(),
        };
        match create_entity(document, schemas, &request) {
            Ok(added) => Some(added),
            Err(problem) => {
                self.console.error(if problem.is_empty() {
                    "Could not create the entity".to_owned()
                } else {
                    problem
                });
                None
            }
        }
    }

    /// Saves the selected nodes as a prefab file and rescans the project.
    pub fn save_selection_as_prefab(&mut self, path: &Path) {
        let Some(document) = self.documents.current() else {
            return;
        };
        if document.selection().nodes().is_empty() {
            return;
        }
        let asset = match extracted_prefab(document.content(), document.selection().nodes()) {
            Ok(asset) => asset,
            Err(problem) => {
                self.console.error(problem);
                return;
            }
        };
        let prefab = Document::prefab(path.to_path_buf(), asset);
        let backup = self.backup_directory();
        let backup = (!backup.as_os_str().is_empty()).then_some(backup.as_path());
        match save_document_file(&prefab, path, backup) {
            Ok(id) => {
                self.project_tree.scan();
                self.assets.clear();
                self.assets.rescan();
                self.console.success(format!(
                    "Saved prefab {} ({})",
                    path.file_name()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
                    id.to_text()
                ));
            }
            Err(problem) => self
                .console
                .error(format!("Could not save the prefab: {problem}")),
        }
    }

    /// Saves the current scene and every modified prefab or interface document
    /// so the game sees them; false when Play must be cancelled.
    pub fn save_for_play(&mut self) -> bool {
        let Some(document) = self.documents.current() else {
            self.console
                .error("Open a scene document before pressing Play");
            return false;
        };
        if document.kind() != DocumentKind::Scene {
            self.console
                .error("Open a scene document before pressing Play");
            return false;
        }
        if document.path().as_os_str().is_empty() {
            self.console.error("Save the scene before pressing Play");
            self.actions.request_plain(EditorAction::SaveDocumentAs);
            return false;
        }
        let current = self.documents.current_index();
        if document.modified() {
            let path = document.path().to_path_buf();
            if !self.save_document(current, &path) {
                return false;
            }
        }
        for index in 0..self.documents.len() {
            let Some(other) = self.documents.at(index) else {
                continue;
            };
            if index == current || other.kind() == DocumentKind::Scene || !other.modified() {
                continue;
            }
            if other.path().as_os_str().is_empty() {
                self.console
                    .error(format!("Save {} before pressing Play", other.title()));
                return false;
            }
            let path = other.path().to_path_buf();
            if !self.save_document(index, &path) {
                return false;
            }
        }
        true
    }

    /// Loads the project's exported game schema and applies it to the component
    /// registry; `quiet` suppresses the warning for a missing schema and the
    /// success message.
    pub fn refresh_schema(&mut self, quiet: bool) {
        let state = read_schema_state(&self.project_root, &self.project);
        match (state.status, state.schema) {
            (SchemaStatus::Missing, _) => {
                self.schema_stale = self.schema.is_some();
                if !quiet {
                    self.console
                        .warning("No exported game schema; build the project");
                }
            }
            (SchemaStatus::Unreadable, _) => {
                self.schema_stale = true;
                self.console.error(state.message);
            }
            (_, Some(schema)) => {
                self.registry.apply_game_schema(&schema);
                let build = schema.build_id.clone();
                let count = schema.types.len();
                self.schema = Some(schema);
                self.schema_stale = !self.schema_matches_binary();
                self.preview_stale = true;
                if !quiet {
                    self.console
                        .success(format!("Loaded game schema {build} ({count} type(s))"));
                }
                if self.schema_stale {
                    self.console
                        .warning("The game schema is older than the executable");
                }
            }
            (_, None) => {}
        }
    }

    /// Starts building the project; true when the build started.
    pub fn build_project(&mut self) -> bool {
        self.builder
            .start(&self.project_root, &self.project, &mut self.console)
    }

    /// Advances a running build; after a successful one it reloads the game
    /// schema, publishes the game if Publish Game asked for it and starts the
    /// game if Build and Play did. A build that ends without success forgets
    /// the pending publish.
    pub fn poll_build(&mut self, embed_handle: Option<u64>) -> GameStart {
        self.builder.poll(&mut self.console);
        if !self.builder.take_succeeded() {
            if !self.builder.running() {
                self.publish_after_build = None;
            }
            return GameStart::NotStarted;
        }
        self.refresh_schema(false);
        if let Some(job) = self.publish_after_build.take() {
            self.finish_publish(&job);
        }
        if self.play_after_build {
            self.play_after_build = false;
            return self.start_game(embed_handle);
        }
        GameStart::NotStarted
    }

    /// Launches the project's game executable on the current document,
    /// embedding its window when a handle is given; logs and returns
    /// [`GameStart::NotStarted`] when the game is not runnable.
    pub fn start_game(&mut self, embed_handle: Option<u64>) -> GameStart {
        let Some(document) = self.documents.current() else {
            return GameStart::NotStarted;
        };
        if self.project.game_executable.is_empty() {
            self.console.error(
                "This project has no game_executable in project.voxel; set it to the program that runs the project",
            );
            return GameStart::NotStarted;
        }
        let binary = self.game_binary();
        if !binary.exists() {
            self.console
                .error("The game has not been built yet; use Build and Play");
            return GameStart::NotStarted;
        }
        if !self.schema_matches_binary() {
            self.console
                .error("The game schema does not match the built executable; use Build and Play");
            return GameStart::NotStarted;
        }
        let mut launch = LaunchRequest {
            executable: binary,
            working_directory: self.assets.root().to_path_buf(),
            arguments: split_arguments(&self.project.game_arguments),
            profile: PathBuf::new(),
            embed_handle,
            scene: document.path().to_path_buf(),
        };
        launch.arguments.push("--scene".to_owned());
        launch
            .arguments
            .push(relative_text(document.path(), self.assets.root()));
        if self.settings.profile_game {
            launch.profile = project_state_directory(&self.project_root)
                .join("profile")
                .join("play.vprof");
        }
        if let Some(schema) = &self.schema {
            self.console
                .info(format!("Playing build {}", schema.build_id));
        }
        if self.launcher.launch(&launch, &mut self.console) {
            self.launcher.sync_environment(
                document.path(),
                &document.settings().environment,
                &mut self.console,
            );
            GameStart::Started {
                embedded: self.launcher.embedded(),
            }
        } else {
            GameStart::NotStarted
        }
    }

    /// Saves for play and launches the game.
    pub fn play(&mut self, embed_handle: Option<u64>) -> GameStart {
        if self.save_for_play() {
            self.start_game(embed_handle)
        } else {
            GameStart::NotStarted
        }
    }

    /// Saves for play and builds, launching the game once the build succeeds.
    pub fn build_and_play(&mut self) {
        if self.save_for_play() {
            self.play_after_build = self.build_project();
        }
    }

    /// Builds the project, release or debug, and once the build succeeds
    /// publishes the game and the assets it uses, as they are on disk, into a
    /// folder that runs on its own.
    pub fn publish_game(&mut self, destination: &Path, debug: bool) {
        let steps = publish_steps(&self.project_root, &self.project, debug);
        let started = self.builder.start_steps(
            &self.project_root,
            &self.project.name,
            steps,
            &mut self.console,
        );
        self.publish_after_build = started.then(|| PublishJob {
            destination: destination.to_path_buf(),
            debug,
        });
    }

    /// Writes the built game and its asset pack into the job's folder and
    /// reports where they went and what was missing, or why nothing was
    /// written, in the console.
    fn finish_publish(&mut self, job: &PublishJob) {
        let published = voxel_project::publish_project(
            &self.project_root,
            &self.project,
            &job.destination,
            job.debug,
        );
        match published {
            Ok(published) => {
                for warning in &published.warnings {
                    self.console.warning(format!("Publish: {warning}"));
                }
                self.console.success(format!(
                    "Published {} {} with {} asset file(s) to {}",
                    self.project.name,
                    self.project.version,
                    published.files,
                    generic(&published.destination)
                ));
            }
            Err(problem) => self.console.error(format!("Publishing failed: {problem}")),
        }
    }

    /// Stops the running game.
    pub fn stop_game(&mut self) {
        self.launcher.stop(&mut self.console);
    }

    /// Scaffolds a new project in a directory and opens it.
    pub fn create_and_open_project(&mut self, root: &Path) -> bool {
        let made = create_project(root, &self.engine_directory);
        if !made.ok {
            self.console.error(made.message);
            return false;
        }
        self.console
            .success(format!("Created project {}", made.message));
        self.open_project(root)
    }

    /// Adds a game behaviour source to the project, rescans and starts a build;
    /// returns the path of the new source so the caller can open it.
    pub fn new_behavior(&mut self, name: &str) -> Option<PathBuf> {
        let request = BehaviorRequest {
            name: name.to_owned(),
            type_key: type_key(name),
            ..BehaviorRequest::default()
        };
        let scaffold = add_behavior(&self.project_root, &request);
        if !scaffold.ok {
            self.console.error(scaffold.message);
            return None;
        }
        self.project_tree.scan();
        self.console.success(format!(
            "Created {} as {}",
            scaffold.message, request.type_key
        ));
        self.build_project();
        Some(scaffold.source)
    }

    /// Opens a dropped scene or prefab, or adds a dropped vox model to the
    /// current document; other files are ignored with a warning.
    pub fn file_dropped(&mut self, path: &Path) {
        match classify_drop(path) {
            DropKind::Document => self.open_document(path),
            DropKind::Ignored => self.console.warning(format!(
                "Ignored dropped file {}",
                path.file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
            )),
            DropKind::VoxModel => self.add_dropped_model(path),
        }
    }

    /// Adds a vox model to the current document as one undo entry and selects
    /// it.
    fn add_dropped_model(&mut self, path: &Path) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let relative = relative_text(path, self.assets.root());
        let meta = match ensure_asset_meta(path, false) {
            Ok(meta) => meta,
            Err(problem) => {
                self.console.error(problem);
                return;
            }
        };
        self.assets.index_mut().add(meta.id, relative.clone());
        let mut next = document.state().clone();
        let stem = path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        let entity: EntityRecord = vox_entity(
            self.registry.schema_set(),
            next.content.unique_node_name(&stem),
            &AssetReference {
                asset: meta.id,
                last_known_path: relative.clone(),
            },
        );
        let added = entity.id;
        next.content.entities.push(entity);
        document.apply(Command::replace_state(next, "Add Vox", added));
        document.selection_mut().set(added);
        self.console.info(format!("Added {relative}"));
    }
}

#[cfg(test)]
mod tests {
    use voxel_authoring::document::{make_entity, nodes::node_name};
    use voxel_document::{ProjectSettings, SceneAsset, write_scene_text};

    use super::*;
    use crate::testing::ScratchDirectory;

    /// A project on disk with one scene and a context that stores its settings
    /// in the same scratch directory.
    struct Fixture {
        /// Owns the directory.
        directory: ScratchDirectory,
        /// The context under test.
        context: EditorContext,
        /// The entity in the scene.
        entity: Guid,
    }

    impl Fixture {
        /// The project root.
        fn root(&self) -> PathBuf {
            self.directory.path().join("project")
        }

        /// The scene file.
        fn scene(&self) -> PathBuf {
            self.root().join("scenes").join("main.scene")
        }
    }

    /// Writes a project named Demo with a startup scene and returns a context
    /// that has not opened it.
    fn fixture(label: &str) -> Fixture {
        let directory = ScratchDirectory::new(label);
        let root = directory.path().join("project");
        std::fs::create_dir_all(root.join("scenes")).expect("create scenes");
        let settings = ProjectSettings {
            name: "Demo".to_owned(),
            startup_scene: "scenes/main.scene".to_owned(),
            ..ProjectSettings::default()
        };
        assert!(voxel_project::save_project(&root, &settings));
        let entity = make_entity("Root");
        let id = entity.id;
        let mut asset = SceneAsset::default();
        asset.content.entities.push(entity);
        std::fs::write(root.join("scenes/main.scene"), write_scene_text(&asset))
            .expect("write scene");
        let mut context = EditorContext::new();
        context.settings_file = directory.path().join("config").join("editor.ini");
        context.settings.allow_attach = false;
        Fixture {
            directory,
            context,
            entity: id,
        }
    }

    /// Whether the console holds a line with the text.
    fn logged(context: &EditorContext, text: &str) -> bool {
        context
            .console
            .lines()
            .iter()
            .any(|line| line.text.contains(text))
    }

    /// A build of one shell script named after the fixture's project.
    #[cfg(unix)]
    fn begin_build(fixture: &mut Fixture, script: &str) {
        let step = voxel_project::BuildStep {
            executable: "/bin/sh".to_owned(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
            working_directory: fixture.root(),
            description: "Running".to_owned(),
            failure_message: "The step failed".to_owned(),
        };
        let context = &mut fixture.context;
        assert!(
            context
                .builder
                .begin(vec![step], "Demo", &mut context.console)
        );
    }

    /// Polls the build until it stops or time runs out.
    #[cfg(unix)]
    fn finish_build(context: &mut EditorContext) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while context.builder.running() && std::time::Instant::now() < deadline {
            let _ = context.poll_build(None);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// A successful build publishes the game and its assets into the pending
    /// folder, and a failed one forgets the folder and publishes nothing.
    #[cfg(unix)]
    #[test]
    fn publishes_after_a_successful_build() {
        let mut fixture = fixture("publish");
        let root = fixture.root();
        std::fs::create_dir_all(root.join("bin")).expect("create bin");
        std::fs::write(root.join("bin/game"), "binary").expect("write game");
        fixture.context.project_root.clone_from(&root);
        fixture.context.project = ProjectSettings {
            game_executable: "bin/game".to_owned(),
            ..voxel_project::load_project(&root)
        };

        let failed = fixture.directory.path().join("failed");
        begin_build(&mut fixture, "exit 1");
        fixture.context.publish_after_build = Some(PublishJob {
            destination: failed.clone(),
            debug: false,
        });
        finish_build(&mut fixture.context);
        assert!(fixture.context.publish_after_build.is_none());
        assert!(!failed.exists());

        let shipped = fixture.directory.path().join("shipped");
        begin_build(&mut fixture, "true");
        fixture.context.publish_after_build = Some(PublishJob {
            destination: shipped.clone(),
            debug: false,
        });
        finish_build(&mut fixture.context);
        assert!(fixture.context.publish_after_build.is_none());
        assert!(logged(&fixture.context, "Published Demo"));
        assert!(shipped.join("Demo").is_file());
        assert!(shipped.join("project.voxel").is_file());
        assert!(shipped.join("assets.pak").is_file());
    }

    /// Dropped files are classified by extension, ignoring case.
    #[test]
    fn classifies_drops() {
        assert_eq!(
            classify_drop(Path::new("a/level.SCENE")),
            DropKind::Document
        );
        assert_eq!(
            classify_drop(Path::new("a/thing.prefab")),
            DropKind::Document
        );
        assert_eq!(classify_drop(Path::new("a/lamp.Vox")), DropKind::VoxModel);
        assert_eq!(classify_drop(Path::new("a/notes.txt")), DropKind::Ignored);
        assert_eq!(classify_drop(Path::new("noext")), DropKind::Ignored);
    }

    /// The title names the project and the document tab when present.
    #[test]
    fn titles_the_window() {
        assert_eq!(window_title("", None), "Voxel Editor");
        assert_eq!(window_title("Demo", None), "Voxel Editor - Demo");
        assert_eq!(
            window_title("Demo", Some("main.scene *")),
            "Voxel Editor - Demo - main.scene *"
        );
    }

    /// Without a schema or a binary there is no match.
    #[test]
    fn schema_needs_a_matching_binary() {
        assert!(!schema_matches_binary(None, Path::new("game")));
        let schema = voxel_document::GameSchema::default();
        assert!(!schema_matches_binary(Some(&schema), Path::new("")));
        assert!(!schema_matches_binary(
            Some(&schema),
            Path::new("definitely/not/here")
        ));
    }

    /// Opening a project loads the startup scene and records it as recent.
    #[test]
    fn opens_a_project_and_remembers_it() {
        let mut fixture = fixture("open-project");
        let root = fixture.root();
        let context = &mut fixture.context;
        assert!(context.open_project(&root));
        assert_eq!(context.project.name, "Demo");
        assert_eq!(context.documents.len(), 1);
        assert_eq!(context.settings.recent_projects.len(), 1);
        assert_eq!(context.settings.last_project, absolute(&root));
        assert_eq!(context.project_revision, 1);
        assert!(context.preview_stale);
        assert!(logged(context, "Opened project Demo"));
        assert!(context.settings_file.exists());

        for index in 0..10 {
            context
                .settings
                .recent_projects
                .push(format!("other{index}"));
        }
        assert!(context.open_project(&root));
        assert_eq!(context.settings.recent_projects.len(), RECENT_PROJECT_LIMIT);
        assert_eq!(
            context.settings.recent_projects[0],
            generic(&absolute(&root))
        );
        assert_eq!(
            context.refresh_window_title().as_deref(),
            Some("Voxel Editor - Demo - main.scene")
        );
        assert_eq!(context.refresh_window_title(), None);
    }

    /// A directory that is no project is refused with an error.
    #[test]
    fn refuses_a_directory_without_a_project() {
        let mut fixture = fixture("open-missing");
        let empty = fixture.directory.path().join("empty");
        std::fs::create_dir_all(&empty).expect("create directory");
        let context = &mut fixture.context;
        assert!(!context.open_project(&empty));
        assert!(!context.open_project(&empty.join("nothing")));
        assert_eq!(context.console.error_count(), 2);
        assert!(context.documents.is_empty());
    }

    /// Open documents and the current one survive a reopen.
    #[test]
    fn restores_open_documents() {
        let mut fixture = fixture("restore");
        let root = fixture.root();
        std::fs::write(
            root.join("scenes/second.scene"),
            write_scene_text(&SceneAsset::default()),
        )
        .expect("write second scene");
        let second = root.join("scenes/second.scene");
        let context = &mut fixture.context;
        assert!(context.open_project(&root));
        let asset_root = context.assets.root().to_path_buf();
        context.open_document(&asset_root.join("scenes/second.scene"));
        assert_eq!(context.documents.len(), 2);
        context.documents.set_current(1);
        context.persist_project_state();
        assert!(second.exists());

        let mut reopened = EditorContext::new();
        reopened.settings_file = context.settings_file.clone();
        reopened.settings.allow_attach = false;
        assert!(reopened.open_project(&root));
        assert_eq!(reopened.documents.len(), 2);
        assert_eq!(reopened.documents.current_index(), 1);
    }

    /// Saving refuses when the file changed on disk, and Save As takes the
    /// extension of the kind.
    #[test]
    fn saving_guards_against_disk_changes() {
        let mut fixture = fixture("save");
        let root = fixture.root();
        let scene = fixture.scene();
        let context = &mut fixture.context;
        assert!(context.open_project(&root));
        let index = context.documents.current_index();
        assert!(context.save_document(index, &scene));
        assert!(logged(context, "Saved main.scene"));

        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&scene, write_scene_text(&SceneAsset::default())).expect("rewrite scene");
        assert!(!context.save_document(index, &scene));
        assert!(logged(context, "changed on disk since it was opened"));

        let copy = root.join("scenes").join("copy");
        assert!(context.save_current_document_as(&copy));
        assert!(root.join("scenes/copy.scene").exists());
        assert_eq!(
            context.documents.current().map(|document| document.title()),
            Some("copy.scene".to_owned())
        );
    }

    /// Play needs a saved scene and saves modified ones first.
    #[test]
    fn play_saves_the_scene_first() {
        let mut fixture = fixture("play");
        let root = fixture.root();
        let entity = fixture.entity;
        let context = &mut fixture.context;
        assert!(!context.save_for_play());
        assert!(logged(
            context,
            "Open a scene document before pressing Play"
        ));

        context.documents.create(DocumentKind::Scene);
        assert!(!context.save_for_play());
        let queued = context.actions.take();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].action, EditorAction::SaveDocumentAs);

        context.documents.close(0);
        assert!(context.open_project(&root));
        let document = context.documents.current_mut().expect("scene");
        let mut next = document.state().clone();
        next.content.entities[0].name = "Edited".to_owned();
        document.apply(Command::replace_state(next, "Rename", entity));
        assert!(document.modified());
        assert!(context.save_for_play());
        assert!(!context.documents.current().expect("scene").modified());
        assert_eq!(context.start_game(None), GameStart::NotStarted);
        assert!(logged(context, "no game_executable"));
    }

    /// A dropped model becomes an entity in one undo entry; other files are
    /// ignored.
    #[test]
    fn drops_add_models_and_ignore_the_rest() {
        let mut fixture = fixture("drop");
        let root = fixture.root();
        let model = root.join("lamp.vox");
        std::fs::write(&model, b"VOX ").expect("write model");
        let context = &mut fixture.context;
        assert!(context.open_project(&root));
        let before = context
            .documents
            .current()
            .expect("scene")
            .content()
            .entities
            .len();

        let model = context.assets.root().join("lamp.vox");
        context.file_dropped(&model);
        let document = context.documents.current().expect("scene");
        assert_eq!(document.content().entities.len(), before + 1);
        assert_eq!(document.history().undo_name(), "Add Vox");
        let added = document.selection().primary();
        assert_eq!(node_name(document.content(), added), "lamp");
        assert!(logged(context, "Added lamp.vox"));

        context.file_dropped(Path::new("notes.txt"));
        assert!(logged(context, "Ignored dropped file notes.txt"));
        context.documents.current_mut().expect("scene").undo();
        assert_eq!(
            context
                .documents
                .current()
                .expect("scene")
                .content()
                .entities
                .len(),
            before
        );
    }

    /// Entities are created under the selection when asked.
    #[test]
    fn adds_entities_under_the_selection() {
        let mut fixture = fixture("add-entity");
        let root = fixture.root();
        let entity = fixture.entity;
        let context = &mut fixture.context;
        assert!(context.open_project(&root));
        context
            .documents
            .current_mut()
            .expect("scene")
            .selection_mut()
            .set(entity);
        let child = context.add_entity("", true).expect("child entity");
        let document = context.documents.current().expect("scene");
        assert_eq!(document.selection().primary(), child);
        assert_eq!(
            document
                .content()
                .find_entity(child)
                .map(|record| record.parent),
            Some(entity)
        );
    }
}
