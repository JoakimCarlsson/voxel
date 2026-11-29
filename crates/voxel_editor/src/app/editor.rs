//! The editor application: its state, the update that applies messages, the
//! per-frame work between events and drawing, and the dispatch of actions.
//!
//! The host (`host.rs`) owns the window and the renderer and calls into this
//! type; nothing here knows either.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use voxel_gui::{PanelId, Theme};
use voxel_window::{FileDialog, Window, WindowRect, show_dialog};

use super::actions::{ActionRequest, EditorAction};
use super::assets::typed_library;
use super::context::EditorContext;
use super::dialogs::{Prompt, PromptAnswer};
use super::layout;
use super::message::{DialogPurpose, Message};
use super::options::Options;
use super::project::GameStart;
use super::publish::PublishMessage;
use super::settings::user_settings_directory;
use super::shortcuts::{ShortcutContext, poll_shortcuts};
use super::state::{EditorState, HostFacts, OpenDialog};
use super::theme::theme_for;
use crate::panels;
use crate::viewport::game_view::GameViewSettings;
use crate::viewport::transform_gizmo::GizmoMode;
use crate::viewport::{CentreView, FrameFacts, SceneAccess};

pub use super::theme::accent_of;

/// The `voxel_engine` crate directory a new project depends on, when this is a
/// checkout that has one.
pub fn engine_directory() -> PathBuf {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../voxel_engine");
    std::fs::canonicalize(checkout).unwrap_or_default()
}

/// The editor.
pub struct EditorApp {
    /// What panels read.
    pub state: EditorState,
    /// Whether settings and project state are written to disk.
    persist: bool,
    /// The scene and node the command line asked to open and select.
    startup: Options,
    /// A summary of what is on screen, to tell whether a frame is needed.
    signature: u64,
    /// The file the dock arrangement is kept in.
    layout_file: PathBuf,
    /// The arrangement text last written, to write only what changed.
    saved_layout: String,
    /// How many panels the dock was last made to agree with.
    known_panels: usize,
}

impl EditorApp {
    /// The editor an invocation asks for, not yet started, keeping its
    /// settings and layout in the user's configuration directory.
    pub fn new(options: &Options, persist: bool) -> Self {
        Self::in_directory(options, persist, &user_settings_directory())
    }

    /// The editor an invocation asks for, not yet started, keeping its
    /// settings and layout in `directory` when it persists.
    pub fn in_directory(options: &Options, persist: bool, directory: &Path) -> Self {
        let mut context = EditorContext::with_asset_factory(typed_library);
        context.engine_directory = engine_directory();
        context.settings_file = directory.join("editor.ini");
        if !persist {
            context.settings_file = scratch_settings_file();
            context.settings.allow_attach = false;
        }
        context.load_user_settings();
        if !persist {
            context.settings.allow_attach = false;
        }
        let theme = theme_for(&context.settings);
        let mut state = EditorState::new(context, theme);
        let layout_file = directory.join("layout.json");
        let mut saved_layout = String::new();
        if persist {
            match layout::load_dock(&layout_file) {
                Ok(Some(dock)) => {
                    state.dock = dock;
                    layout::adopt_panels(
                        &mut state.dock,
                        &state.panels,
                        &state.context.settings,
                        false,
                    );
                    saved_layout = state.dock.to_json();
                }
                Ok(None) => {}
                Err(problem) => state
                    .context
                    .console
                    .warning(format!("The saved layout was not used: {problem}")),
            }
        }
        *state.viewport.game_settings_mut() = GameViewSettings {
            resolution: state.context.settings.game_resolution,
            zoom: state.context.settings.game_zoom,
        };
        Self {
            state,
            persist,
            startup: options.clone(),
            signature: 0,
            layout_file,
            saved_layout,
            known_panels: 0,
        }
    }

    /// Opens what the invocation named, or the last project, makes the
    /// viewport's camera and opens an empty scene when nothing else is open.
    pub fn start(&mut self, window: Option<Arc<Window>>) {
        self.state.window = window;
        if let Err(problem) = self.state.viewport.attach(&mut self.state.session.stage) {
            self.state
                .context
                .console
                .error(format!("Could not make the editor camera: {problem}"));
        }
        let root = if self.startup.project.as_os_str().is_empty() {
            self.state.context.settings.last_project.clone()
        } else {
            self.startup.project.clone()
        };
        if root.as_os_str().is_empty() {
            self.state
                .context
                .console
                .info("No project open. Use File, Open Project to begin.");
        } else {
            self.state.context.open_project(&root);
        }
        if !self.startup.scene.as_os_str().is_empty() {
            let scene = if self.startup.scene.is_absolute() {
                self.startup.scene.clone()
            } else {
                self.state.context.assets.root().join(&self.startup.scene)
            };
            self.state.context.open_document(&scene);
        }
        if self.state.context.documents.is_empty() {
            self.state
                .context
                .documents
                .create(voxel_authoring::document::DocumentKind::Scene);
        }
        self.adopt_panels(true);
        self.apply_startup_choices();
        self.show_startup_dialog();
        self.refresh_title();
    }

    /// Opens the dialog the command line asked to see.
    fn show_startup_dialog(&mut self) {
        match self.startup.show.as_str() {
            "settings" => self.state.shell.settings_open = true,
            "project" => self.show_project_settings(true),
            "publish" => self.show_publish(true),
            "quit" => {
                self.state.shell.prompt = Some(Prompt::Quit);
            }
            _ => {}
        }
    }

    /// Applies the tool, tab and selection the command line asked for and
    /// frames the document.
    fn apply_startup_choices(&mut self) {
        match self.startup.tool.as_str() {
            "select" => self.state.viewport.set_mode(GizmoMode::Select),
            "rotate" => self.state.viewport.set_mode(GizmoMode::Rotate),
            "move" => self.state.viewport.set_mode(GizmoMode::Move),
            _ => {}
        }
        if !self.startup.effect.is_empty() {
            let effect = self.startup.effect.clone();
            crate::subsystems::particles::open_effect(&mut self.state, &effect);
        }
        if !self.startup.clip.is_empty() {
            let clip = self.startup.clip.clone();
            crate::subsystems::animation::panel::open_clip(&mut self.state, &clip);
        }
        if self.startup.game_tab {
            self.state.viewport.set_centre(CentreView::Game);
        }
        let context = &mut self.state.context;
        let Some(library) = context.assets.library_mut() else {
            return;
        };
        let Some(document) = context.documents.current_mut() else {
            return;
        };
        if !self.startup.select.is_empty() {
            let wanted = document
                .content()
                .entities
                .iter()
                .find(|entity| entity.name == self.startup.select)
                .map(|entity| entity.id);
            if let Some(node) = wanted {
                document.selection_mut().set(node);
            }
        }
        self.state
            .viewport
            .focus_selection(document, &context.registry, library);
    }

    /// The theme the interface is built with.
    pub fn theme(&self) -> &Theme {
        &self.state.theme
    }

    /// Whether the editor is to exit.
    pub const fn quit_requested(&self) -> bool {
        self.state.quit
    }

    /// Whether something animates that needs frames without events: a running
    /// game or build, particles, camera motion or a gizmo drag.
    pub fn animating(&self) -> bool {
        let state = &self.state;
        state.context.launcher.running()
            || state.context.builder.running()
            || state.viewport.navigating()
            || state.viewport.dragging_gizmo()
            || state.animation.timeline.playback.playing
            || !state.session.stage.particles().emitters().is_empty()
    }

    /// A number that changes when what the interface shows changes behind the
    /// events: the console, the documents and the selection.
    fn summary(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let context = &self.state.context;
        let mut hasher = DefaultHasher::new();
        context.console.revision().hash(&mut hasher);
        context.documents.len().hash(&mut hasher);
        context.documents.current_index().hash(&mut hasher);
        if let Some(document) = context.documents.current() {
            document.history().depth().hash(&mut hasher);
            document.modified().hash(&mut hasher);
            document.selection().nodes().hash(&mut hasher);
        }
        context.builder.running().hash(&mut hasher);
        context.launcher.running().hash(&mut hasher);
        hasher.finish()
    }

    /// Whether the summary changed since the last call.
    pub fn changed_behind_events(&mut self) -> bool {
        let now = self.summary();
        std::mem::replace(&mut self.signature, now) != now
    }

    /// Applies a message.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Action(request) => self.perform(&request),
            Message::Viewport(message) => crate::viewport::ui::update(&mut self.state, message),
            Message::Panel(message) => {
                let registry = self.state.panels.clone();
                panels::update(&mut self.state, message, &registry);
            }
            Message::Dock(message) => {
                layout::apply_dock(&mut self.state, &message);
            }
            Message::SetPanelVisible { panel, visible } => {
                let setter = self
                    .state
                    .panels
                    .find(panel)
                    .and_then(|entry| entry.set_visible);
                if let Some(setter) = setter {
                    setter(&mut self.state.context.settings, visible);
                }
                self.state.dock.set_visible(&PanelId::new(panel), visible);
            }
            Message::SelectDocument(index) => self.state.context.documents.set_current(index),
            Message::CloseDocumentAt(index) => self.request_close(index),
            Message::CycleDocument(step) => self.cycle_document(step),
            Message::Prompt(answer) => self.answer_prompt(answer),
            Message::ShowSettings(open) => self.state.shell.settings_open = open,
            Message::ShowProjectSettings(open) => self.show_project_settings(open),
            Message::ApplyProjectSettings => self.apply_project_settings(),
            Message::ShowPublish(open) => self.show_publish(open),
            Message::Publish(change) => self.update_publish(change),
            Message::SetAllowAttach(allowed) => self.set_allow_attach(allowed),
            Message::Settings(change) => change.apply(&mut self.state.context.settings),
            Message::DialogAnswered { purpose, paths } => self.dialog_answered(purpose, &paths),
            Message::OpenRecentProject(root) => {
                self.state.context.open_project(Path::new(&root));
            }
            Message::Noop => {}
        }
    }

    /// Applies a list of messages in order.
    pub fn update_all(&mut self, messages: impl IntoIterator<Item = Message>) {
        for message in messages {
            self.update(message);
        }
    }

    /// Opens a file dialog whose answer comes back as a message.
    fn open_dialog(
        &mut self,
        kind: voxel_window::DialogKind,
        dialog: &FileDialog,
        purpose: DialogPurpose,
    ) {
        let parent = self.state.window.as_deref();
        let pending = show_dialog(kind, dialog, parent);
        self.state.dialogs.push(OpenDialog { purpose, pending });
    }

    /// The messages of the dialogs answered since the last call.
    pub fn answered_dialogs(&mut self) -> Vec<Message> {
        let mut answered = Vec::new();
        self.state
            .dialogs
            .retain_mut(|open| match open.pending.poll() {
                Some(paths) => {
                    answered.push(Message::DialogAnswered {
                        purpose: open.purpose,
                        paths,
                    });
                    false
                }
                None => true,
            });
        answered
    }

    /// Does what the answer of a dialog was asked for.
    fn dialog_answered(&mut self, purpose: DialogPurpose, paths: &[PathBuf]) {
        let Some(first) = paths.first() else {
            return;
        };
        let context = &mut self.state.context;
        match purpose {
            DialogPurpose::OpenDocument => {
                for path in paths {
                    context.open_document(path);
                }
            }
            DialogPurpose::SaveDocumentAs(_) => {
                context.save_current_document_as(first);
            }
            DialogPurpose::NewProject => {
                context.create_and_open_project(first);
            }
            DialogPurpose::OpenProject => {
                context.open_project(first);
            }
            DialogPurpose::PublishFolder => {
                self.state
                    .shell
                    .publish
                    .set_folder(&first.to_string_lossy().replace('\\', "/"));
            }
            DialogPurpose::OpenProfile | DialogPurpose::SaveProfile => {
                crate::panels::profiler::dialog_answered(context, purpose, first);
            }
            DialogPurpose::SaveSelectionAsPrefab => {
                let path = if first.extension().is_none() {
                    first.with_extension("prefab")
                } else {
                    first.clone()
                };
                context.save_selection_as_prefab(&path);
            }
        }
    }

    /// Opens a file dropped on the window.
    pub fn file_dropped(&mut self, path: &Path) {
        self.state.context.file_dropped(path);
    }

    /// Starts the game and shows it when its window is embedded.
    fn finish_game_start(&mut self, start: GameStart) {
        if start == (GameStart::Started { embedded: true }) {
            self.state.viewport.set_centre(CentreView::Game);
        }
    }

    /// The native handle of the window to embed the game in, when the window
    /// can embed.
    fn embed_handle(&self) -> Option<u64> {
        self.state
            .window
            .as_ref()
            .filter(|window| window.embedding_supported())
            .map(|window| window.native_handle())
    }

    /// The work between events and drawing: polling the game, builds, files,
    /// the attached session and dialogs, then shortcuts and queued actions.
    pub fn tick(&mut self, facts: HostFacts) {
        self.state.frame = facts;
        {
            let state = &mut self.state;
            state.subsystems.update_frame(&mut state.context, &facts);
        }
        let embed = self.embed_handle();
        {
            let context = &mut self.state.context;
            context.launcher.poll(&mut context.console);
            if let (Some(process), Some(window)) =
                (context.launcher.take_released(), &self.state.window)
            {
                window.release_embedded_window(process);
            }
        }
        let started = self.state.context.poll_build(embed);
        self.finish_game_start(started);
        self.state.context.poll_project_changes(facts.focused);

        let presses: Vec<_> = self
            .state
            .input
            .key_presses()
            .iter()
            .filter(|press| !press.consumed)
            .map(|press| (press.key, press.modifiers))
            .collect();
        let shortcut_context = ShortcutContext {
            game_running: self.state.context.launcher.running(),
            navigating: self.state.viewport.navigating(),
            text_input: facts.text_input || self.state.shell.modal_open(),
        };
        poll_shortcuts(&mut self.state.context.actions, &presses, shortcut_context);
        self.run_actions();
        let answers = self.answered_dialogs();
        self.update_all(answers);

        let context = &mut self.state.context;
        if let Some(document) = context.documents.current() {
            context.launcher.sync_environment(
                document.path(),
                &document.settings().environment,
                &mut context.console,
            );
        }

        let polled = self.state.context.poll_session();
        if polled.raise_window
            && let Some(window) = &self.state.window
        {
            window.raise();
        }
        self.state.session.sync(&mut self.state.context);
        crate::subsystems::animation::panel::tick(&mut self.state);
        self.state.session.advance(facts.delta_seconds.min(0.1));
        crate::subsystems::particles::tick(&mut self.state);
        self.refresh_title();
        if self.known_panels != self.state.panels.entries().len() {
            self.adopt_panels(false);
        }
        layout::sync_visibility(
            &mut self.state.dock,
            &self.state.panels,
            &self.state.context.settings,
        );
        if self.persist {
            self.state.context.persist_project_state();
            self.persist_settings();
            layout::save_dock(&self.layout_file, &self.state.dock, &mut self.saved_layout);
        }
    }

    /// Makes the dock agree with the panels now registered; `prune` also drops
    /// the panels that are gone.
    pub fn adopt_panels(&mut self, prune: bool) {
        layout::adopt_panels(
            &mut self.state.dock,
            &self.state.panels,
            &self.state.context.settings,
            prune,
        );
        self.known_panels = self.state.panels.entries().len();
    }

    /// Writes what is kept and asks the host to exit.
    fn quit_now(&mut self) {
        if self.persist {
            self.state.context.persist_project_state();
            self.persist_settings();
            layout::save_dock(&self.layout_file, &self.state.dock, &mut self.saved_layout);
        }
        self.state.quit = true;
    }

    /// Closes the document at an index, after asking when it has changes.
    pub fn request_close(&mut self, index: usize) {
        let modified = self
            .state
            .context
            .documents
            .at(index)
            .map(voxel_authoring::document::Document::modified);
        match modified {
            Some(true) => self.state.shell.prompt = Some(Prompt::CloseDocument(index)),
            Some(false) => self.close_document(index),
            None => {}
        }
    }

    /// Closes the document at an index, whatever its state.
    fn close_document(&mut self, index: usize) {
        self.state.context.documents.close(index);
        self.state.context.preview_stale = true;
        let state = &mut self.state;
        state.subsystems.document_closed(&mut state.context);
    }

    /// Shows the next or previous document, unless the viewport is navigating.
    fn cycle_document(&mut self, step: i32) {
        let documents = &mut self.state.context.documents;
        let count = documents.len() as i32;
        if count < 2 || self.state.viewport.navigating() {
            return;
        }
        let next = (documents.current_index() as i32 + step).rem_euclid(count);
        documents.set_current(next as usize);
    }

    /// Saves the documents a prompt is about; false when one could not be
    /// saved, with the reason in the console.
    fn save_for_prompt(&mut self, prompt: Prompt) -> bool {
        let wanted: Vec<usize> = match prompt {
            Prompt::CloseDocument(index) => vec![index],
            Prompt::Quit => self
                .state
                .context
                .documents
                .documents()
                .iter()
                .enumerate()
                .filter(|(_, document)| document.modified())
                .map(|(index, _)| index)
                .collect(),
        };
        for index in wanted {
            let Some(document) = self.state.context.documents.at(index) else {
                continue;
            };
            if document.path().as_os_str().is_empty() {
                let title = document.title();
                self.state
                    .context
                    .console
                    .error(format!("Save {title} with a name before closing it"));
                self.state.context.documents.set_current(index);
                self.state
                    .context
                    .actions
                    .request_plain(EditorAction::SaveDocumentAs);
                return false;
            }
            let path = document.path().to_path_buf();
            if !self.state.context.save_document(index, &path) {
                return false;
            }
        }
        true
    }

    /// Does what the answer to a prompt says.
    fn answer_prompt(&mut self, answer: PromptAnswer) {
        let Some(prompt) = self.state.shell.prompt.take() else {
            return;
        };
        let proceed = match answer {
            PromptAnswer::Cancel => false,
            PromptAnswer::Discard => true,
            PromptAnswer::Save => self.save_for_prompt(prompt),
        };
        if !proceed {
            return;
        }
        match prompt {
            Prompt::CloseDocument(index) => self.close_document(index),
            Prompt::Quit => self.quit_now(),
        }
    }

    /// Opens or closes the project settings dialog, filling its fields.
    fn show_project_settings(&mut self, open: bool) {
        if open {
            let project = &self.state.context.project;
            self.state
                .shell
                .load_project_fields(&project.game_executable, &project.startup_scene);
        }
        self.state.shell.project_open = open;
    }

    /// Stores the project settings dialog's fields in the project file.
    fn apply_project_settings(&mut self) {
        let (executable, startup) = self.state.shell.project_fields();
        let context = &mut self.state.context;
        context.project.game_executable = executable;
        context.project.startup_scene = startup;
        if !context.project_root.as_os_str().is_empty()
            && !voxel_project::save_project(&context.project_root, &context.project)
        {
            context.console.error("Could not save project.voxel");
        }
        context.refresh_schema(true);
        self.state.shell.project_open = false;
    }

    /// Opens or closes the Publish dialog, filling it from the project, its
    /// scenes and the last publish.
    fn show_publish(&mut self, open: bool) {
        if open {
            let context = &self.state.context;
            let scenes = context
                .project_tree
                .files()
                .iter()
                .filter(|entry| entry.kind == voxel_project::EntryKind::Scene)
                .map(|entry| entry.relative.clone())
                .collect();
            self.state.shell.publish.load(
                &context.project,
                scenes,
                &context.project_state.publish_folder,
                context.project_state.publish_debug,
            );
        }
        self.state.shell.publish.open = open;
    }

    /// Applies a change made in the Publish dialog.
    fn update_publish(&mut self, change: PublishMessage) {
        let publish = &mut self.state.shell.publish;
        match change {
            PublishMessage::Scene(index, included) => {
                if let Some(scene) = publish.scenes.get_mut(index) {
                    scene.included = included;
                }
            }
            PublishMessage::First(index) => publish.first = index,
            PublishMessage::Debug(debug) => publish.debug = debug,
            PublishMessage::Browse => {
                let dialog = FileDialog {
                    title: "Publish Game To Folder".to_owned(),
                    ..FileDialog::default()
                };
                self.open_dialog(
                    voxel_window::DialogKind::OpenFolder,
                    &dialog,
                    DialogPurpose::PublishFolder,
                );
            }
            PublishMessage::Confirm => self.confirm_publish(),
        }
    }

    /// Stores the Publish dialog's choices in the project file and the
    /// project's editor state, then builds and publishes; a refused choice
    /// stays in the dialog with its reason.
    fn confirm_publish(&mut self) {
        let context = &mut self.state.context;
        let publish = &mut self.state.shell.publish;
        let folder = match publish.apply(&mut context.project) {
            Ok(folder) => folder,
            Err(problem) => {
                publish.problem = problem;
                return;
            }
        };
        if !voxel_project::save_project(&context.project_root, &context.project) {
            context.console.error("Could not save project.voxel");
        }
        context.project_state.publish_folder = folder.to_string_lossy().replace('\\', "/");
        context.project_state.publish_debug = publish.debug;
        publish.open = false;
        context.publish_game(&folder, publish.debug);
    }

    /// Accepts or refuses attached sessions and starts or stops listening.
    fn set_allow_attach(&mut self, allowed: bool) {
        let context = &mut self.state.context;
        context.settings.allow_attach = allowed;
        context.session.set_allowed(allowed);
        if allowed {
            context
                .session
                .start(&context.project_root, &mut context.console);
        } else {
            context.session.stop();
            context.console.info("Attached sessions refused");
        }
    }

    /// Runs the queued actions in order.
    pub fn run_actions(&mut self) {
        for request in self.state.context.actions.take() {
            self.perform(&request);
        }
    }

    /// Writes the settings, with the viewport's game view among them.
    fn persist_settings(&mut self) {
        let game = *self.state.viewport.game_settings();
        self.state.context.settings.game_resolution = game.resolution;
        self.state.context.settings.game_zoom = game.zoom;
        self.state.context.persist_settings();
    }

    /// Gives the window the title of the project and document.
    fn refresh_title(&mut self) {
        if let Some(title) = self.state.context.refresh_window_title()
            && let Some(window) = &self.state.window
        {
            window.set_title(&title);
        }
    }

    /// Runs the viewport's frame: camera, gizmo, picking and overlay.
    pub fn update_viewport(
        &mut self,
        pointer_blocked: bool,
        text_input: bool,
        overlays: &[voxel_gui::Rect],
    ) {
        let taken =
            crate::subsystems::ui::drive::drive(&mut self.state, pointer_blocked, text_input);
        let pointer_blocked = pointer_blocked || taken;
        let state = &mut self.state;
        let facts = FrameFacts {
            input: &state.input,
            delta_seconds: state.frame.delta_seconds,
            text_input,
            pointer_blocked,
            theme: &state.theme,
        };
        let context = &mut state.context;
        let assets = context.assets.library_mut();
        let scene = SceneAccess {
            stage: &mut state.session.stage,
            document: context.documents.current_mut(),
            registry: &context.registry,
            assets,
            settings: &context.settings,
        };
        state.viewport.update(&facts, scene, overlays);
    }

    /// Brings the stage in step with edits made since the last tick, such as a
    /// gizmo drag, so that the frame about to be drawn shows them.
    pub fn sync_preview(&mut self) {
        self.state.session.sync(&mut self.state.context);
    }

    /// Parks the game's window over the Game view, or hides it.
    pub fn place_game_window(&self) {
        let Some(window) = &self.state.window else {
            return;
        };
        let launcher = &self.state.context.launcher;
        if !launcher.running() || !launcher.embedded() {
            return;
        }
        let surface = self.state.viewport.game_surface();
        let showing = self.state.viewport.centre() == CentreView::Game
            && surface.visible
            && surface.size[0] >= 1.0
            && surface.size[1] >= 1.0;
        let rect = WindowRect {
            x: surface.min[0] as i32,
            y: surface.min[1] as i32,
            width: surface.size[0] as i32,
            height: surface.size[1] as i32,
        };
        let _ = window.place_embedded_window(
            launcher.process_id(),
            rect,
            showing,
            self.state.viewport.game_cutouts(),
        );
    }

    /// Does what an action asks.
    pub fn perform(&mut self, request: &ActionRequest) {
        match request.action {
            EditorAction::None => {}
            EditorAction::NewScene
            | EditorAction::NewPrefab
            | EditorAction::NewUi
            | EditorAction::OpenDocument
            | EditorAction::SaveDocument
            | EditorAction::SaveDocumentAs
            | EditorAction::NewProject
            | EditorAction::OpenProject
            | EditorAction::BuildProject
            | EditorAction::PublishProject
            | EditorAction::NewBehavior
            | EditorAction::RefreshSchema => self.perform_project_action(request),
            EditorAction::Undo
            | EditorAction::Redo
            | EditorAction::DeleteSelection
            | EditorAction::DuplicateSelection
            | EditorAction::CopySelection
            | EditorAction::CutSelection
            | EditorAction::PasteNodes
            | EditorAction::RenameSelection
            | EditorAction::SaveSelectionAsPrefab
            | EditorAction::AddEntity
            | EditorAction::AddChildEntity
            | EditorAction::CreateEmptyParent
            | EditorAction::PasteAsChild
            | EditorAction::SelectChildren
            | EditorAction::SetAsFirstSibling
            | EditorAction::SetAsLastSibling
            | EditorAction::ToggleActive => self.perform_edit_action(request),
            EditorAction::FocusSelection
            | EditorAction::FocusOrigin
            | EditorAction::ToolSelect
            | EditorAction::ToolMove
            | EditorAction::ToolRotate
            | EditorAction::ToggleLocalSpace => self.perform_view_action(request.action),
            EditorAction::CloseDocument => {
                if !self.state.context.documents.is_empty() {
                    self.request_close(self.state.context.documents.current_index());
                }
            }
            EditorAction::BuildAndPlay => self.state.context.build_and_play(),
            EditorAction::PlayGame => {
                let embed = self.embed_handle();
                let started = self.state.context.play(embed);
                self.finish_game_start(started);
            }
            EditorAction::StopGame => {
                self.state.context.stop_game();
                self.state.viewport.set_centre(CentreView::Scene);
            }
            EditorAction::ResetLayout => layout::reset_dock(
                &mut self.state.dock,
                &self.state.panels,
                &self.state.context.settings,
            ),
            EditorAction::ClearConsole => self.state.context.console.clear(),
            EditorAction::Quit => {
                if self.state.context.documents.any_modified() {
                    self.state.shell.prompt = Some(Prompt::Quit);
                } else {
                    self.quit_now();
                }
            }
        }
    }

    /// Document, project and build actions.
    fn perform_project_action(&mut self, request: &ActionRequest) {
        use voxel_authoring::document::{DocumentKind, document_extension, document_label};
        let root = self.state.context.assets.root().to_path_buf();
        match request.action {
            EditorAction::NewScene => {
                self.state.context.documents.create(DocumentKind::Scene);
            }
            EditorAction::NewPrefab => {
                self.state.context.documents.create(DocumentKind::Prefab);
            }
            EditorAction::NewUi => {
                self.state.context.documents.create(DocumentKind::Ui);
            }
            EditorAction::OpenDocument if !request.payload.is_empty() => {
                self.state
                    .context
                    .open_document(&root.join(&request.payload));
            }
            EditorAction::OpenDocument => {
                let dialog = FileDialog {
                    title: "Open Document".to_owned(),
                    directory: root,
                    filters: vec![
                        voxel_window::FileFilter::from_pattern("Scene", "scene"),
                        voxel_window::FileFilter::from_pattern("Prefab", "prefab"),
                    ],
                    allow_many: true,
                };
                self.open_dialog(
                    voxel_window::DialogKind::OpenFile,
                    &dialog,
                    DialogPurpose::OpenDocument,
                );
            }
            EditorAction::SaveDocument => self.state.context.save_current_document(),
            EditorAction::SaveDocumentAs => {
                let Some(kind) = self
                    .state
                    .context
                    .documents
                    .current()
                    .map(|document| document.kind())
                else {
                    return;
                };
                let label = document_label(kind);
                let dialog = FileDialog {
                    title: format!("Save {label} As"),
                    directory: root,
                    filters: vec![voxel_window::FileFilter::from_pattern(
                        label,
                        document_extension(kind).trim_start_matches('.'),
                    )],
                    allow_many: false,
                };
                self.open_dialog(
                    voxel_window::DialogKind::SaveFile,
                    &dialog,
                    DialogPurpose::SaveDocumentAs(kind),
                );
            }
            EditorAction::NewProject => {
                let dialog = FileDialog {
                    title: "New Project Folder".to_owned(),
                    ..FileDialog::default()
                };
                self.open_dialog(
                    voxel_window::DialogKind::OpenFolder,
                    &dialog,
                    DialogPurpose::NewProject,
                );
            }
            EditorAction::OpenProject => {
                let dialog = FileDialog {
                    title: "Open Project".to_owned(),
                    ..FileDialog::default()
                };
                self.open_dialog(
                    voxel_window::DialogKind::OpenFolder,
                    &dialog,
                    DialogPurpose::OpenProject,
                );
            }
            EditorAction::BuildProject => {
                self.state.context.build_project();
            }
            EditorAction::PublishProject => self.show_publish(true),
            EditorAction::NewBehavior => {
                if let Some(source) = self.state.context.new_behavior(&request.payload) {
                    let _ = voxel_window::open_path(&source);
                }
            }
            EditorAction::RefreshSchema => self.state.context.refresh_schema(false),
            _ => {}
        }
    }

    /// Edit and creation actions on the current document.
    fn perform_edit_action(&mut self, request: &ActionRequest) {
        let context = &mut self.state.context;
        match request.action {
            EditorAction::Undo => {
                if let Some(document) = context.documents.current_mut() {
                    document.undo();
                }
            }
            EditorAction::Redo => {
                if let Some(document) = context.documents.current_mut() {
                    document.redo();
                }
            }
            EditorAction::DeleteSelection => context.delete_selection("Delete"),
            EditorAction::DuplicateSelection => context.duplicate_selection(),
            EditorAction::CopySelection => context.copy_selection(),
            EditorAction::CutSelection => context.cut_selection(),
            EditorAction::PasteNodes => context.paste_nodes(),
            EditorAction::RenameSelection => {
                self.state.rename_request = context
                    .documents
                    .current()
                    .map(|document| document.selection().primary())
                    .filter(|node| node.valid());
            }
            EditorAction::SaveSelectionAsPrefab => {
                let has_selection = context
                    .documents
                    .current()
                    .is_some_and(|document| !document.selection().is_empty());
                if has_selection {
                    let dialog = FileDialog {
                        title: "Save Selection as Prefab".to_owned(),
                        directory: context.assets.root().to_path_buf(),
                        filters: vec![voxel_window::FileFilter::from_pattern("Prefab", "prefab")],
                        allow_many: false,
                    };
                    self.open_dialog(
                        voxel_window::DialogKind::SaveFile,
                        &dialog,
                        DialogPurpose::SaveSelectionAsPrefab,
                    );
                }
            }
            EditorAction::AddEntity => self.add_entity(&request.payload, false),
            EditorAction::AddChildEntity => self.add_entity(&request.payload, true),
            EditorAction::CreateEmptyParent => context.group_selection(),
            EditorAction::PasteAsChild => context.paste_as_child(),
            EditorAction::SelectChildren => context.select_children(),
            EditorAction::SetAsFirstSibling => context.move_to_sibling_end(true),
            EditorAction::SetAsLastSibling => context.move_to_sibling_end(false),
            EditorAction::ToggleActive => context.toggle_active(),
            _ => {}
        }
    }

    /// Creates an entity and asks the hierarchy to start renaming it.
    fn add_entity(&mut self, component_type: &str, as_child: bool) {
        if let Some(added) = self.state.context.add_entity(component_type, as_child) {
            self.state.rename_request = Some(added);
        }
    }

    /// Camera and tool actions.
    fn perform_view_action(&mut self, action: EditorAction) {
        let state = &mut self.state;
        match action {
            EditorAction::FocusSelection => {
                let context = &mut state.context;
                if let (Some(document), Some(library)) =
                    (context.documents.current(), context.assets.library_mut())
                {
                    state
                        .viewport
                        .focus_selection(document, &context.registry, library);
                }
            }
            EditorAction::FocusOrigin => state.viewport.focus_origin(),
            EditorAction::ToolSelect => state.viewport.set_mode(GizmoMode::Select),
            EditorAction::ToolMove => state.viewport.set_mode(GizmoMode::Move),
            EditorAction::ToolRotate => state.viewport.set_mode(GizmoMode::Rotate),
            EditorAction::ToggleLocalSpace => state.viewport.toggle_space(),
            _ => {}
        }
    }
}

/// The file the settings of a run that must not touch the user's are kept in.
fn scratch_settings_file() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(user_settings_directory);
    base.join("scratch")
        .join("voxel_editor")
        .join("settings.ini")
}
