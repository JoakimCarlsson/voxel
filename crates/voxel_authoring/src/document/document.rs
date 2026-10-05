//! An open scene, prefab or interface document.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use voxel_document::{
    EntityAsset, EntityDocument, EntityRecord, Guid, PrefabInstanceRecord, SceneAsset,
    SceneSettings, write_entity_text, write_scene_text,
};

use crate::document::command::Command;
use crate::document::history::{History, HistoryStep};
use crate::document::kind::{DocumentChange, DocumentKind};
use crate::document::nodes::{find_entity_mut, find_instance_mut};
use crate::document::selection::Selection;
use crate::document::state::DocumentState;

/// An open scene, prefab or interface document with its history, selection,
/// file path and pending change notifications.
#[derive(Clone, Debug)]
pub struct Document {
    /// The document kind.
    kind: DocumentKind,
    /// The editable content and settings.
    state: DocumentState,
    /// The persistent asset identity.
    asset: Guid,
    /// The file path, empty when unsaved.
    path: PathBuf,
    /// The undo history.
    history: History,
    /// The node selection.
    selection: Selection,
    /// The strongest change noted since the last take.
    pending: DocumentChange,
    /// The node to focus since the last take.
    focus: Guid,
    /// The file timestamp recorded at the last save or load; the epoch means
    /// unknown.
    saved_at: SystemTime,
}

impl Default for Document {
    /// An empty scene document with no path.
    fn default() -> Self {
        Self::new(
            DocumentKind::Scene,
            PathBuf::new(),
            DocumentState::default(),
            Guid::NONE,
        )
    }
}

impl Document {
    /// Creates a document from its parts.
    pub fn new(kind: DocumentKind, path: PathBuf, state: DocumentState, asset: Guid) -> Self {
        Self {
            kind,
            state,
            asset,
            path,
            history: History::default(),
            selection: Selection::default(),
            pending: DocumentChange::None,
            focus: Guid::NONE,
            saved_at: SystemTime::UNIX_EPOCH,
        }
    }

    /// Creates a scene document from an asset.
    pub fn scene(path: PathBuf, asset: SceneAsset) -> Self {
        Self::new(
            DocumentKind::Scene,
            path,
            DocumentState {
                content: asset.content,
                settings: asset.settings,
            },
            asset.id,
        )
    }

    /// Creates a prefab document from an asset.
    pub fn prefab(path: PathBuf, asset: EntityAsset) -> Self {
        Self::new(
            DocumentKind::Prefab,
            path,
            DocumentState {
                content: asset.content,
                settings: SceneSettings::default(),
            },
            asset.id,
        )
    }

    /// Creates an interface document from an asset.
    pub fn ui(path: PathBuf, asset: EntityAsset) -> Self {
        Self::new(
            DocumentKind::Ui,
            path,
            DocumentState {
                content: asset.content,
                settings: SceneSettings::default(),
            },
            asset.id,
        )
    }

    /// The document kind.
    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    /// The entities and instances of the document.
    pub fn content(&self) -> &EntityDocument {
        &self.state.content
    }

    /// The scene settings; only scene documents author them.
    pub fn settings(&self) -> &SceneSettings {
        &self.state.settings
    }

    /// The whole editable state.
    pub fn state(&self) -> &DocumentState {
        &self.state
    }

    /// The persistent asset identity.
    pub fn asset(&self) -> Guid {
        self.asset
    }

    /// Sets the persistent asset identity.
    pub fn set_asset(&mut self, asset: Guid) {
        self.asset = asset;
    }

    /// The document as a scene asset.
    pub fn as_scene(&self) -> SceneAsset {
        SceneAsset {
            id: self.asset,
            content: self.state.content.clone(),
            settings: self.state.settings.clone(),
        }
    }

    /// The document as a prefab or interface asset.
    pub fn as_entity_asset(&self) -> EntityAsset {
        EntityAsset {
            id: self.asset,
            content: self.state.content.clone(),
        }
    }

    /// The document as a prefab asset.
    pub fn as_prefab(&self) -> EntityAsset {
        self.as_entity_asset()
    }

    /// The document as an interface asset.
    pub fn as_ui(&self) -> EntityAsset {
        self.as_entity_asset()
    }

    /// The file path, empty when the document was never saved.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sets the file path.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path;
    }

    /// The file name, or an Untitled name when there is no path.
    pub fn title(&self) -> String {
        if self.path.as_os_str().is_empty() {
            return match self.kind {
                DocumentKind::Scene => "Untitled Scene",
                DocumentKind::Prefab => "Untitled Prefab",
                DocumentKind::Ui => "Untitled Interface",
            }
            .to_owned();
        }
        self.path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    /// The title followed by an asterisk while there are unsaved changes.
    pub fn tab_label(&self) -> String {
        if self.modified() {
            format!("{} *", self.title())
        } else {
            self.title()
        }
    }

    /// Whether the document differs from its last saved state.
    pub fn modified(&self) -> bool {
        !self.history.saved()
    }

    /// The undo history.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The undo history, mutable.
    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// The node selection.
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// The node selection, mutable.
    pub fn selection_mut(&mut self) -> &mut Selection {
        &mut self.selection
    }

    /// Runs a command through the history, records the change it caused and
    /// prunes the selection.
    pub fn apply(&mut self, command: Command) {
        let step = self.history.push(&mut self.state, command);
        self.after(step);
    }

    /// Undoes the latest command and records the change it caused.
    pub fn undo(&mut self) {
        let step = self.history.undo(&mut self.state);
        self.after(step);
    }

    /// Redoes the latest undone command and records the change it caused.
    pub fn redo(&mut self) {
        let step = self.history.redo(&mut self.state);
        self.after(step);
    }

    /// Overwrites an entity record without an undo entry, as a live drag
    /// preview; unknown entities are ignored.
    pub fn preview_entity(&mut self, id: Guid, value: &EntityRecord) {
        let Some(record) = find_entity_mut(&mut self.state.content, id) else {
            return;
        };
        record.clone_from(value);
        self.note_change(DocumentChange::Node);
        self.focus = id;
    }

    /// Overwrites a prefab instance record without an undo entry; unknown
    /// instances are ignored.
    pub fn preview_instance(&mut self, id: Guid, value: &PrefabInstanceRecord) {
        let Some(record) = find_instance_mut(&mut self.state.content, id) else {
            return;
        };
        record.clone_from(value);
        self.note_change(DocumentChange::Node);
        self.focus = id;
    }

    /// The strongest change noted since the last call, which it resets.
    pub fn take_change(&mut self) -> DocumentChange {
        std::mem::take(&mut self.pending)
    }

    /// The node to focus since the last call, which it resets.
    pub fn take_focus(&mut self) -> Guid {
        std::mem::take(&mut self.focus)
    }

    /// Records that a change happened; a structural change outranks node
    /// changes.
    pub fn note_change(&mut self, change: DocumentChange) {
        if change == DocumentChange::Structure || self.pending == DocumentChange::None {
            self.pending = self.pending.max(change);
        }
    }

    /// Serializes the document to its file format.
    pub fn text(&self) -> String {
        match self.kind {
            DocumentKind::Scene => write_scene_text(&self.as_scene()),
            DocumentKind::Prefab | DocumentKind::Ui => {
                write_entity_text(self.kind.format(), &self.as_entity_asset())
            }
        }
    }

    /// Marks the current history position as the saved state.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// The file timestamp recorded at the last save or load; the epoch means
    /// unknown.
    pub fn saved_at(&self) -> SystemTime {
        self.saved_at
    }

    /// Records the file timestamp of the last save or load.
    pub fn set_saved_at(&mut self, stamp: SystemTime) {
        self.saved_at = stamp;
    }

    /// Notes the change a history step made, adopts its focus node and prunes
    /// the selection; unapplied steps are ignored.
    fn after(&mut self, step: HistoryStep) {
        if !step.applied {
            return;
        }
        self.note_change(step.change);
        if step.node.valid() {
            self.focus = step.node;
        }
        self.selection.retain_valid(&self.state.content);
    }
}
