//! The undoable content of a document.

use voxel_document::{EntityDocument, SceneSettings};

/// The undoable content of a document: its entities and its scene settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocumentState {
    /// The entities and prefab instances.
    pub content: EntityDocument,
    /// The scene settings; only scene documents author them.
    pub settings: SceneSettings,
}
