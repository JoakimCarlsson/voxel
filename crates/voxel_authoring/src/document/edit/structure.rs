//! Structural edits of the nodes of a document.

use voxel_document::{EntityDocument, Guid};

use crate::document::command::Command;
use crate::document::components::make_entity;
use crate::document::document::Document;
use crate::document::kind::DocumentChange;
use crate::document::nodes::{
    inserted_document, is_ancestor, move_node, node_name, node_sibling_index, node_transform,
    removed_nodes, selection_roots, set_node_active, set_node_sibling_index,
};
use voxel_math::Vec3;

/// Renames an entity or instance as one undo entry; empty or unchanged names
/// are ignored.
pub fn rename_node(document: &mut Document, node: Guid, wanted: &str) {
    if !document.content().has_node(node) || wanted.is_empty() {
        return;
    }
    if node_name(document.content(), node) == wanted {
        return;
    }
    if let Some(record) = document.content().find_entity(node).cloned() {
        let mut after = record.clone();
        after.name = wanted.to_owned();
        document.apply(Command::set_entity(
            record,
            after,
            "Rename",
            DocumentChange::Node,
        ));
        return;
    }
    let Some(record) = document.content().find_instance(node).cloned() else {
        return;
    };
    let mut after = record.clone();
    after.name = wanted.to_owned();
    document.apply(Command::set_instance(
        record,
        after,
        "Rename",
        DocumentChange::Node,
    ));
}

/// Removes the nodes and their descendants as one undo entry and clears the
/// selection.
pub fn remove_nodes(document: &mut Document, nodes: &[Guid], name: &str) {
    let roots = selection_roots(document.content(), nodes);
    if roots.is_empty() {
        return;
    }
    let mut next = document.state().clone();
    next.content = removed_nodes(&next.content, &roots);
    document.apply(Command::replace_state(next, name, Guid::NONE));
    document.selection_mut().clear();
}

/// Groups sibling nodes under a new Group entity as one undo entry and selects
/// it; returns the new group, or an unset identifier when the nodes have
/// different parents or none are valid.
pub fn create_empty_parent(document: &mut Document, nodes: &[Guid]) -> Guid {
    let roots = selection_roots(document.content(), nodes);
    let Some(first) = roots.first().copied() else {
        return Guid::NONE;
    };
    let parent = document.content().node_parent(first);
    if roots
        .iter()
        .any(|root| document.content().node_parent(*root) != parent)
    {
        return Guid::NONE;
    }
    let mut next = document.state().clone();
    let mut group = make_entity(next.content.unique_node_name("Group"));
    group.parent = parent;
    group.order = next.content.next_sibling_order(parent);
    let mut centre = Vec3::default();
    for root in &roots {
        centre += node_transform(&next.content, *root).origin;
    }
    group.transform.origin = centre * (1.0 / roots.len() as f32);
    let added = group.id;
    let index = node_sibling_index(&next.content, first);
    next.content.entities.push(group);
    set_node_sibling_index(&mut next.content, added, index);
    for (child, root) in roots.iter().enumerate() {
        move_node(&mut next.content, *root, added, child, true);
    }
    document.apply(Command::replace_state(next, "Create Empty Parent", added));
    document.selection_mut().set(added);
    added
}

/// Reparents and reorders nodes as one undo entry, skipping moves into their
/// own subtree.
pub fn move_nodes(document: &mut Document, nodes: &[Guid], parent: Guid, index: usize) {
    let roots = selection_roots(document.content(), nodes);
    if roots.is_empty() {
        return;
    }
    let mut next = document.state().clone();
    if parent.valid() && !next.content.has_node(parent) {
        return;
    }
    let mut slot = index;
    for root in roots {
        if root == parent || is_ancestor(&next.content, root, parent) {
            continue;
        }
        let same = next.content.node_parent(root) == parent;
        let from = node_sibling_index(&next.content, root);
        if same && from < slot {
            slot -= 1;
        }
        move_node(&mut next.content, root, parent, slot, true);
        slot += 1;
    }
    if next.content == *document.content() {
        return;
    }
    document.apply(Command::replace_state(next, "Reorder", Guid::NONE));
}

/// Sets the active flag of nodes as one undo entry, when anything changes.
pub fn set_nodes_active(document: &mut Document, nodes: &[Guid], active: bool) {
    let mut next = document.state().clone();
    for node in nodes {
        set_node_active(&mut next.content, *node, active);
    }
    if next.content == *document.content() {
        return;
    }
    document.apply(Command::replace_state(
        next,
        if active { "Activate" } else { "Deactivate" },
        Guid::NONE,
    ));
}

/// Copies a document's nodes under a parent as one undo entry; unknown parents
/// fall back to the root. Returns the new root nodes.
pub fn insert_nodes(
    document: &mut Document,
    source: &EntityDocument,
    parent: Guid,
    name: &str,
) -> Vec<Guid> {
    if source.entities.is_empty() && source.instances.is_empty() {
        return Vec::new();
    }
    let mut next = document.state().clone();
    let parent = if next.content.has_node(parent) {
        parent
    } else {
        Guid::NONE
    };
    let added = inserted_document(&mut next.content, source, parent);
    document.apply(Command::replace_state(next, name, Guid::NONE));
    added
}
