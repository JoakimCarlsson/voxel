//! The document as the transform gizmo's target: transforms are read from the
//! nodes, previewed live, and committed as one undo entry per drag.

use voxel_assets::AssetLibrary;
use voxel_authoring::document::nodes::{node_global_transform, node_transform};
use voxel_authoring::document::{Document, commit_node_transform, preview_node_transform};
use voxel_authoring::registry::Registry;
use voxel_document::Guid;
use voxel_math::{Basis, Transform, Vec3};
use voxel_stage::bounds;

use super::transform_gizmo::GizmoTarget;

/// The nodes of a document, with the pivot of the node being manipulated.
pub struct DocumentTarget<'a> {
    /// The document edited.
    pub document: &'a mut Document,
    /// The pivot of the node the handles are drawn at, found beforehand
    /// because finding it loads assets.
    pub pivot: Vec3,
}

impl GizmoTarget for DocumentTarget<'_> {
    type Node = Guid;

    /// Whether the document has the node.
    fn has_node(&self, node: Guid) -> bool {
        self.document.content().has_node(node)
    }

    /// The node's transform in document space.
    fn global_transform(&self, node: Guid) -> Transform {
        node_global_transform(self.document.content(), node)
    }

    /// The centre of the node and its descendants, in document space.
    fn pivot(&self, _node: Guid) -> Vec3 {
        self.pivot
    }

    /// The rotation of the node's parent, identity at the root.
    fn parent_basis(&self, node: Guid) -> Basis {
        let parent = self.document.content().node_parent(node);
        if parent.valid() {
            node_global_transform(self.document.content(), parent).basis
        } else {
            Basis::IDENTITY
        }
    }

    /// The node's transform relative to its parent.
    fn local_transform(&self, node: Guid) -> Transform {
        node_transform(self.document.content(), node)
    }

    /// Shows a transform without recording an edit.
    fn preview(&mut self, node: Guid, transform: &Transform) {
        preview_node_transform(self.document, node, transform);
    }

    /// Records the edit as one undo entry.
    fn commit(&mut self, node: Guid, before: &Transform, after: &Transform, label: &str) {
        commit_node_transform(self.document, node, before, after, label);
    }
}

/// The pivot of a node: the centre of its subtree in document space.
pub fn node_pivot(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &Document,
    node: Guid,
) -> Vec3 {
    bounds::node_pivot(registry, assets, document.content(), node)
}
