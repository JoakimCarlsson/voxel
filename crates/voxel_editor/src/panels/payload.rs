//! What a drag between the panels carries.

use voxel_document::Guid;

/// The payload of a drag: nodes of the open document, or an asset of the
/// project by its project-relative path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dragged {
    /// Nodes dragged out of the hierarchy.
    Nodes(Vec<Guid>),
    /// An asset dragged out of the project panel.
    Asset(String),
}
