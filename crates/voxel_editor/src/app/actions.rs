//! Every user-invokable editor command, whether from a menu, a shortcut or a
//! panel, with its menu label and shortcut text, and the queue that collects
//! the commands requested during a frame.

/// A user-invokable editor command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EditorAction {
    /// No action; requesting it does nothing.
    #[default]
    None,
    /// New scene.
    NewScene,
    /// New prefab.
    NewPrefab,
    /// New ui.
    NewUi,
    /// Open document.
    OpenDocument,
    /// Save document.
    SaveDocument,
    /// Save document as.
    SaveDocumentAs,
    /// Close document.
    CloseDocument,
    /// Open project.
    OpenProject,
    /// New project.
    NewProject,
    /// Build project.
    BuildProject,
    /// New behavior.
    NewBehavior,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Delete selection.
    DeleteSelection,
    /// Duplicate selection.
    DuplicateSelection,
    /// Copy selection.
    CopySelection,
    /// Cut selection.
    CutSelection,
    /// Paste nodes.
    PasteNodes,
    /// Rename selection.
    RenameSelection,
    /// Focus selection.
    FocusSelection,
    /// Focus origin.
    FocusOrigin,
    /// Tool select.
    ToolSelect,
    /// Tool move.
    ToolMove,
    /// Tool rotate.
    ToolRotate,
    /// Toggle local space.
    ToggleLocalSpace,
    /// Add entity.
    AddEntity,
    /// Add child entity.
    AddChildEntity,
    /// Create empty parent.
    CreateEmptyParent,
    /// Paste as child.
    PasteAsChild,
    /// Select children.
    SelectChildren,
    /// Set as first sibling.
    SetAsFirstSibling,
    /// Set as last sibling.
    SetAsLastSibling,
    /// Toggle active.
    ToggleActive,
    /// Save selection as prefab.
    SaveSelectionAsPrefab,
    /// Refresh schema.
    RefreshSchema,
    /// Build and play.
    BuildAndPlay,
    /// Play game.
    PlayGame,
    /// Stop game.
    StopGame,
    /// Publish the game into a folder that runs on its own.
    PublishProject,
    /// Reset layout.
    ResetLayout,
    /// Clear console.
    ClearConsole,
    /// Quit.
    Quit,
}

/// An action with its menu label and shortcut text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionBinding {
    /// The action.
    pub action: EditorAction,
    /// The menu label.
    pub label: &'static str,
    /// The shortcut text, when the action has one.
    pub shortcut: Option<&'static str>,
}

/// Shorthand for one row of [`ACTION_BINDINGS`].
const fn bind(
    action: EditorAction,
    label: &'static str,
    shortcut: Option<&'static str>,
) -> ActionBinding {
    ActionBinding {
        action,
        label,
        shortcut,
    }
}

/// Menu labels and shortcut text of every action with a binding, in menu order.
pub const ACTION_BINDINGS: [ActionBinding; 42] = [
    bind(EditorAction::NewScene, "New Scene", Some("Ctrl+N")),
    bind(EditorAction::NewPrefab, "New Prefab", None),
    bind(EditorAction::NewUi, "New Interface", None),
    bind(EditorAction::OpenDocument, "Open...", Some("Ctrl+O")),
    bind(EditorAction::SaveDocument, "Save", Some("Ctrl+S")),
    bind(
        EditorAction::SaveDocumentAs,
        "Save As...",
        Some("Ctrl+Shift+S"),
    ),
    bind(EditorAction::CloseDocument, "Close", Some("Ctrl+W")),
    bind(
        EditorAction::OpenProject,
        "Open Project...",
        Some("Ctrl+Shift+O"),
    ),
    bind(EditorAction::NewProject, "New Project...", None),
    bind(EditorAction::BuildProject, "Build Project", Some("Ctrl+B")),
    bind(EditorAction::NewBehavior, "New Behaviour", None),
    bind(EditorAction::Undo, "Undo", Some("Ctrl+Z")),
    bind(EditorAction::Redo, "Redo", Some("Ctrl+Y")),
    bind(EditorAction::DeleteSelection, "Delete", Some("Del")),
    bind(
        EditorAction::DuplicateSelection,
        "Duplicate",
        Some("Ctrl+D"),
    ),
    bind(EditorAction::CopySelection, "Copy", Some("Ctrl+C")),
    bind(EditorAction::CutSelection, "Cut", Some("Ctrl+X")),
    bind(EditorAction::PasteNodes, "Paste", Some("Ctrl+V")),
    bind(EditorAction::RenameSelection, "Rename", Some("F2")),
    bind(EditorAction::FocusSelection, "Focus Selection", Some("F")),
    bind(EditorAction::FocusOrigin, "Focus Origin", Some("O")),
    bind(EditorAction::ToolSelect, "Select Tool", Some("Q")),
    bind(EditorAction::ToolMove, "Move Tool", Some("W")),
    bind(EditorAction::ToolRotate, "Rotate Tool", Some("E or R")),
    bind(EditorAction::ToggleLocalSpace, "Local Space", Some("T")),
    bind(
        EditorAction::AddEntity,
        "Create Empty",
        Some("Ctrl+Shift+N"),
    ),
    bind(
        EditorAction::AddChildEntity,
        "Create Empty Child",
        Some("Alt+Shift+N"),
    ),
    bind(
        EditorAction::CreateEmptyParent,
        "Create Empty Parent",
        Some("Ctrl+Shift+G"),
    ),
    bind(
        EditorAction::PasteAsChild,
        "Paste As Child",
        Some("Ctrl+Shift+V"),
    ),
    bind(EditorAction::SelectChildren, "Select Children", None),
    bind(
        EditorAction::SetAsFirstSibling,
        "Set as First Sibling",
        None,
    ),
    bind(EditorAction::SetAsLastSibling, "Set as Last Sibling", None),
    bind(EditorAction::ToggleActive, "Toggle Active", None),
    bind(
        EditorAction::SaveSelectionAsPrefab,
        "Save as Prefab...",
        None,
    ),
    bind(EditorAction::RefreshSchema, "Refresh Game Schema", None),
    bind(
        EditorAction::BuildAndPlay,
        "Build and Play",
        Some("Ctrl+F5"),
    ),
    bind(EditorAction::PlayGame, "Play", Some("F5")),
    bind(EditorAction::StopGame, "Stop", Some("F5 or Esc")),
    bind(EditorAction::PublishProject, "Publish Game...", None),
    bind(EditorAction::ResetLayout, "Reset Layout", None),
    bind(EditorAction::ClearConsole, "Clear Console", None),
    bind(EditorAction::Quit, "Quit", Some("Alt+F4")),
];

/// Finds the binding of an action.
pub fn find_binding(action: EditorAction) -> Option<&'static ActionBinding> {
    ACTION_BINDINGS
        .iter()
        .find(|binding| binding.action == action)
}

/// The menu label of an action, or an empty string.
pub fn action_label(action: EditorAction) -> &'static str {
    find_binding(action).map_or("", |binding| binding.label)
}

/// The shortcut text of an action, when it has one.
pub fn action_shortcut(action: EditorAction) -> Option<&'static str> {
    find_binding(action).and_then(|binding| binding.shortcut)
}

/// A queued action with an optional string argument.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionRequest {
    /// The action to run.
    pub action: EditorAction,
    /// An argument such as a path or component type; may be empty.
    pub payload: String,
}

/// Actions requested during a frame, executed together once the frame's
/// interface is built.
#[derive(Clone, Debug, Default)]
pub struct ActionQueue {
    /// The requests in the order they were made.
    pending: Vec<ActionRequest>,
}

impl ActionQueue {
    /// Queues an action with a payload; [`EditorAction::None`] is ignored.
    pub fn request(&mut self, action: EditorAction, payload: impl Into<String>) {
        if action != EditorAction::None {
            self.pending.push(ActionRequest {
                action,
                payload: payload.into(),
            });
        }
    }

    /// Queues an action without a payload.
    pub fn request_plain(&mut self, action: EditorAction) {
        self.request(action, String::new());
    }

    /// Removes every queued request of an action.
    pub fn withdraw(&mut self, action: EditorAction) {
        self.pending.retain(|request| request.action != action);
    }

    /// Returns the queued requests in order and empties the queue.
    pub fn take(&mut self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.pending)
    }

    /// Whether nothing is queued.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bindings are found by action and carry label and shortcut.
    #[test]
    fn bindings_are_found_by_action() {
        assert_eq!(action_label(EditorAction::SaveDocument), "Save");
        assert_eq!(action_shortcut(EditorAction::SaveDocument), Some("Ctrl+S"));
        assert_eq!(action_shortcut(EditorAction::NewPrefab), None);
        assert_eq!(action_label(EditorAction::None), "");
        assert!(find_binding(EditorAction::None).is_none());
    }

    /// Requests keep their order and the queue empties when taken.
    #[test]
    fn queue_orders_withdraws_and_empties() {
        let mut queue = ActionQueue::default();
        assert!(queue.is_empty());
        queue.request_plain(EditorAction::None);
        assert!(queue.is_empty());

        queue.request(EditorAction::OpenDocument, "scenes/a.scene");
        queue.request_plain(EditorAction::Undo);
        queue.request_plain(EditorAction::OpenDocument);
        queue.withdraw(EditorAction::OpenDocument);
        queue.request_plain(EditorAction::Redo);

        let taken = queue.take();
        let actions: Vec<EditorAction> = taken.iter().map(|request| request.action).collect();
        assert_eq!(actions, [EditorAction::Undo, EditorAction::Redo]);
        assert!(queue.is_empty());
    }
}
