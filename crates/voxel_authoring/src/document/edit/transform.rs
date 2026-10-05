//! Live and committed transform edits of one node.

use voxel_document::Guid;
use voxel_math::Transform;

use crate::document::command::Command;
use crate::document::document::Document;
use crate::document::kind::DocumentChange;

/// Sets a node's transform without an undo entry, for live dragging.
pub fn preview_node_transform(document: &mut Document, node: Guid, transform: &Transform) {
    if let Some(record) = document.content().find_entity(node) {
        let mut updated = record.clone();
        updated.transform = *transform;
        document.preview_entity(node, &updated);
        return;
    }
    if let Some(record) = document.content().find_instance(node) {
        let mut updated = record.clone();
        updated.transform = *transform;
        document.preview_instance(node, &updated);
    }
}

/// Records a finished transform edit as one undo entry; nothing happens when
/// the transform is unchanged.
pub fn commit_node_transform(
    document: &mut Document,
    node: Guid,
    before: &Transform,
    after: &Transform,
    name: &str,
) {
    if before == after {
        return;
    }
    if let Some(record) = document.content().find_entity(node) {
        let mut original = record.clone();
        original.transform = *before;
        let mut updated = record.clone();
        updated.transform = *after;
        document.apply(Command::set_entity(
            original,
            updated,
            name,
            DocumentChange::Node,
        ));
        return;
    }
    if let Some(record) = document.content().find_instance(node) {
        let mut original = record.clone();
        original.transform = *before;
        let mut updated = record.clone();
        updated.transform = *after;
        document.apply(Command::set_instance(
            original,
            updated,
            name,
            DocumentChange::Node,
        ));
    }
}
