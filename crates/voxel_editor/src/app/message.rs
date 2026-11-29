//! The messages of the application: everything the interface can ask for.
//!
//! A panel has its own message type nested in [`crate::panels::Message`], so
//! panels are written without touching this file. A panel added later by a
//! subsystem sends [`crate::panels::Message::Custom`].

use std::path::PathBuf;

use voxel_authoring::document::DocumentKind;

use voxel_gui::DockMsg;

use super::actions::{ActionRequest, EditorAction};
use super::dialogs::{PromptAnswer, SettingsMessage};
use super::publish::PublishMessage;
use crate::panels;
use crate::viewport;

/// Why a file dialog was opened, which decides what its answer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogPurpose {
    /// Open scenes or prefabs.
    OpenDocument,
    /// Save the current document under a new name.
    SaveDocumentAs(DocumentKind),
    /// Choose the folder of a new project.
    NewProject,
    /// Choose a project to open.
    OpenProject,
    /// Choose the folder the game is published into.
    PublishFolder,
    /// Save the selected nodes as a prefab.
    SaveSelectionAsPrefab,
    /// Load a profile capture into the Profiler panel.
    OpenProfile,
    /// Copy the profile capture to the chosen path.
    SaveProfile,
}

/// Everything the interface can ask the application to do.
#[derive(Clone)]
pub enum Message {
    /// Do an action, now.
    Action(ActionRequest),
    /// A message of the viewport.
    Viewport(viewport::ui::Message),
    /// A message of a panel.
    Panel(panels::Message),
    /// Something the user did to the dock.
    Dock(DockMsg),
    /// Show the document at an index.
    SelectDocument(usize),
    /// Close the document at an index, asking first when it has changes.
    CloseDocumentAt(usize),
    /// Show the next (positive) or previous (negative) document.
    CycleDocument(i32),
    /// The answer to the prompt about unsaved changes.
    Prompt(PromptAnswer),
    /// Show or hide the settings dialog.
    ShowSettings(bool),
    /// Show or hide the project settings dialog.
    ShowProjectSettings(bool),
    /// Store the fields of the project settings dialog.
    ApplyProjectSettings,
    /// Show or hide the Publish dialog.
    ShowPublish(bool),
    /// A change in the Publish dialog.
    Publish(PublishMessage),
    /// Accept or refuse attached sessions.
    SetAllowAttach(bool),
    /// A change in the settings dialog.
    Settings(SettingsMessage),
    /// Show or hide a panel.
    SetPanelVisible {
        /// The panel.
        panel: &'static str,
        /// Whether it is shown.
        visible: bool,
    },
    /// A file dialog was answered; the paths are empty when it was cancelled.
    DialogAnswered {
        /// Why the dialog was opened.
        purpose: DialogPurpose,
        /// What was chosen.
        paths: Vec<PathBuf>,
    },
    /// Open a recent project.
    OpenRecentProject(String),
    /// Nothing.
    Noop,
}

impl Message {
    /// The message that does an action without a payload.
    pub fn action(action: EditorAction) -> Self {
        Self::Action(ActionRequest {
            action,
            payload: String::new(),
        })
    }

    /// The message that does an action with a payload.
    pub fn action_with(action: EditorAction, payload: impl Into<String>) -> Self {
        Self::Action(ActionRequest {
            action,
            payload: payload.into(),
        })
    }
}
