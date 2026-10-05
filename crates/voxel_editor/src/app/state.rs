//! The state of the running editor that panels read and the application edits:
//! the context of the open project, the stage and the viewport, and the
//! bookkeeping of the window around them.

use std::sync::Arc;

use voxel_document::Guid;
use voxel_gui::{DockState, Theme};
use voxel_window::{PendingDialog, Window};

use super::context::EditorContext;
use super::dialogs::ShellState;
use super::message::DialogPurpose;
use super::subsystem::{SubsystemRegistry, register_builtin_subsystems};
use crate::panels::inspector_state::InspectorState;
use crate::panels::registry::PanelRegistry;
use crate::preview::session::PreviewSession;
use crate::subsystems::animation::panel::AnimationPanel;
use crate::viewport::Viewport;
use crate::viewport::input::RawInput;

/// A file dialog waiting for its answer.
pub struct OpenDialog {
    /// Why it was opened.
    pub purpose: DialogPurpose,
    /// Where the answer arrives.
    pub pending: PendingDialog,
}

/// What the host tells the application about the current frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostFacts {
    /// The seconds since the previous frame.
    pub delta_seconds: f32,
    /// Whether the window has the keyboard focus.
    pub focused: bool,
    /// Whether a text field has the keyboard.
    pub text_input: bool,
    /// Whether the interface has the pointer.
    pub pointer_blocked: bool,
}

impl Default for HostFacts {
    /// A sixtieth of a second, focused, with the interface idle.
    fn default() -> Self {
        Self {
            delta_seconds: 1.0 / 60.0,
            focused: true,
            text_input: false,
            pointer_blocked: false,
        }
    }
}

/// Everything a panel can read of the editor.
pub struct EditorState {
    /// The open project and documents.
    pub context: EditorContext,
    /// The look of the interface, as of the last frame.
    pub theme: Theme,
    /// The centre area.
    pub viewport: Viewport,
    /// The stage and what is realized on it.
    pub session: PreviewSession,
    /// The animation panel's clip and view.
    pub animation: AnimationPanel,
    /// The panels.
    pub panels: PanelRegistry,
    /// What the subsystems contribute.
    pub subsystems: SubsystemRegistry,
    /// What the inspector keeps between frames.
    pub inspector: InspectorState,
    /// Where the panels are docked.
    pub dock: DockState,
    /// The menus, document tabs and dialogs of the shell.
    pub shell: ShellState,
    /// The pointer and keyboard as the viewport reads them.
    pub input: RawInput,
    /// The window, when there is one.
    pub window: Option<Arc<Window>>,
    /// The file dialogs not answered yet.
    pub dialogs: Vec<OpenDialog>,
    /// A node the hierarchy is asked to start renaming.
    pub rename_request: Option<Guid>,
    /// Whether the editor is to exit.
    pub quit: bool,
    /// The current frame.
    pub frame: HostFacts,
}

impl EditorState {
    /// The state of an editor with no project open.
    pub fn new(context: EditorContext, theme: Theme) -> Self {
        let mut panels = PanelRegistry::builtin();
        let mut subsystems = SubsystemRegistry::default();
        register_builtin_subsystems(&mut subsystems);
        subsystems.install_panels(&mut panels);
        let mut viewport = Viewport::new();
        for gizmo in subsystems.gizmos() {
            viewport.add_contributor(gizmo.clone());
        }
        let dock = crate::app::layout::default_dock(&panels, &context.settings);
        Self {
            context,
            theme,
            viewport,
            session: PreviewSession::new(),
            animation: AnimationPanel::default(),
            panels,
            subsystems,
            inspector: InspectorState::default(),
            dock,
            shell: ShellState::default(),
            input: RawInput::default(),
            window: None,
            dialogs: Vec::new(),
            rename_request: None,
            quit: false,
            frame: HostFacts::default(),
        }
    }
}
