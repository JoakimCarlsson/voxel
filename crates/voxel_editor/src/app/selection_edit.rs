//! The edits of the Edit and Add menus over the selected nodes of the current
//! document: duplicate, copy, cut, paste, grouping, ordering and activation.

use voxel_authoring::document::nodes::{
    extracted_nodes, inserted_document, node_active, node_sibling_index, selection_roots,
    set_node_sibling_index, subtree_nodes,
};
use voxel_authoring::document::{
    Command, Document, create_empty_parent, insert_nodes, move_nodes, remove_nodes,
    set_nodes_active,
};
use voxel_document::Guid;

use super::context::EditorContext;

/// Replaces the selection with the given nodes.
fn select_nodes(document: &mut Document, nodes: &[Guid]) {
    let selection = document.selection_mut();
    selection.clear();
    for node in nodes {
        selection.add(*node);
    }
}

impl EditorContext {
    /// Removes the selected nodes as one undo entry named `name`.
    pub fn delete_selection(&mut self, name: &str) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let nodes = document.selection().nodes().to_vec();
        remove_nodes(document, &nodes, name);
    }

    /// Copies each selected root after itself as one undo entry and selects the
    /// copies.
    pub fn duplicate_selection(&mut self) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let roots = selection_roots(document.content(), document.selection().nodes());
        if roots.is_empty() {
            return;
        }
        let mut next = document.state().clone();
        let mut copies = Vec::new();
        for root in roots {
            let fragment = extracted_nodes(document.content(), &[root]);
            let parent = document.content().node_parent(root);
            let added = inserted_document(&mut next.content, &fragment, parent);
            let after = node_sibling_index(&next.content, root) + 1;
            for copy in &added {
                set_node_sibling_index(&mut next.content, *copy, after);
            }
            copies.extend(added);
        }
        document.apply(Command::replace_state(next, "Duplicate", Guid::NONE));
        select_nodes(document, &copies);
    }

    /// Copies the selected nodes to the editor's clipboard.
    pub fn copy_selection(&mut self) {
        let Some(document) = self.documents.current() else {
            return;
        };
        if document.selection().is_empty() {
            return;
        }
        self.clipboard = extracted_nodes(document.content(), document.selection().nodes());
    }

    /// Copies the selected nodes to the clipboard and removes them.
    pub fn cut_selection(&mut self) {
        self.copy_selection();
        if self
            .documents
            .current()
            .is_some_and(|document| !document.selection().is_empty())
        {
            self.delete_selection("Cut");
        }
    }

    /// Pastes the clipboard next to the primary selection, or at the root.
    pub fn paste_nodes(&mut self) {
        if self.clipboard.entities.is_empty() && self.clipboard.instances.is_empty() {
            return;
        }
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let primary = document.selection().primary();
        let parent = if document.content().has_node(primary) {
            document.content().node_parent(primary)
        } else {
            Guid::NONE
        };
        let mut next = document.state().clone();
        let added = inserted_document(&mut next.content, &self.clipboard, parent);
        document.apply(Command::replace_state(next, "Paste", Guid::NONE));
        select_nodes(document, &added);
    }

    /// Pastes the clipboard as children of the primary selection.
    pub fn paste_as_child(&mut self) {
        if self.clipboard.entities.is_empty() && self.clipboard.instances.is_empty() {
            return;
        }
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let parent = document.selection().primary();
        let added = insert_nodes(document, &self.clipboard, parent, "Paste As Child");
        select_nodes(document, &added);
    }

    /// Groups the selected nodes under a new empty parent.
    pub fn group_selection(&mut self) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        if document.selection().is_empty() {
            return;
        }
        let nodes = document.selection().nodes().to_vec();
        if !create_empty_parent(document, &nodes).valid() {
            self.console
                .error("Select nodes that share a parent before grouping them");
        }
    }

    /// Selects the selected nodes and every descendant.
    pub fn select_children(&mut self) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let mut wanted = Vec::new();
        for root in selection_roots(document.content(), document.selection().nodes()) {
            wanted.extend(
                subtree_nodes(document.content(), root)
                    .into_iter()
                    .map(|node| node.id),
            );
        }
        if !wanted.is_empty() {
            select_nodes(document, &wanted);
        }
    }

    /// Moves the primary selection to the start or the end of its siblings.
    pub fn move_to_sibling_end(&mut self, first: bool) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        let primary = document.selection().primary();
        if !document.content().has_node(primary) {
            return;
        }
        let parent = document.content().node_parent(primary);
        let index = if first {
            0
        } else {
            voxel_authoring::document::nodes::child_nodes(document.content(), parent).len()
        };
        move_nodes(document, &[primary], parent, index);
    }

    /// Flips the active flag of the selection by the state of the primary node.
    pub fn toggle_active(&mut self) {
        let Some(document) = self.documents.current_mut() else {
            return;
        };
        if document.selection().is_empty() {
            return;
        }
        let active = node_active(document.content(), document.selection().primary());
        let nodes = document.selection().nodes().to_vec();
        set_nodes_active(document, &nodes, !active);
    }
}

#[cfg(test)]
mod tests {
    use voxel_authoring::document::{DocumentKind, make_entity};

    use super::*;

    /// A context holding a scene with two named entities.
    fn context_with_two() -> (EditorContext, Guid, Guid) {
        let mut context = EditorContext::new();
        context.documents.create(DocumentKind::Scene);
        let document = context.documents.current_mut().expect("document");
        let first = make_entity("A");
        let second = make_entity("B");
        let (a, b) = (first.id, second.id);
        let mut next = document.state().clone();
        next.content.entities.push(first);
        next.content.entities.push(second);
        document.apply(Command::replace_state(next, "Setup", Guid::NONE));
        (context, a, b)
    }

    /// The number of entities of the current document.
    fn count(context: &EditorContext) -> usize {
        context
            .documents
            .current()
            .map_or(0, |document| document.content().entities.len())
    }

    /// Duplicating adds a copy after the original and selects it.
    #[test]
    fn duplicate_selects_the_copy() {
        let (mut context, a, _) = context_with_two();
        context
            .documents
            .current_mut()
            .expect("document")
            .selection_mut()
            .set(a);
        context.duplicate_selection();
        assert_eq!(count(&context), 3);
        let selection = context.documents.current().expect("document").selection();
        assert_eq!(selection.nodes().len(), 1);
        assert_ne!(selection.primary(), a);
    }

    /// Cut removes and paste restores nodes with new identities.
    #[test]
    fn cut_and_paste_round_trip() {
        let (mut context, a, _) = context_with_two();
        context
            .documents
            .current_mut()
            .expect("document")
            .selection_mut()
            .set(a);
        context.cut_selection();
        assert_eq!(count(&context), 1);
        context.paste_nodes();
        assert_eq!(count(&context), 2);
        let pasted = context
            .documents
            .current()
            .expect("document")
            .selection()
            .primary();
        assert_ne!(pasted, a);
    }

    /// Toggling the active flag undoes in one step.
    #[test]
    fn toggle_active_is_one_undo_entry() {
        let (mut context, a, _) = context_with_two();
        {
            let document = context.documents.current_mut().expect("document");
            document.selection_mut().set(a);
        }
        context.toggle_active();
        let document = context.documents.current_mut().expect("document");
        assert!(!node_active(document.content(), a));
        document.undo();
        assert!(node_active(document.content(), a));
    }

    /// Grouping nodes that share a parent adds a group.
    #[test]
    fn grouping_adds_a_parent() {
        let (mut context, a, b) = context_with_two();
        {
            let document = context.documents.current_mut().expect("document");
            document.selection_mut().set(a);
            document.selection_mut().add(b);
        }
        context.group_selection();
        assert_eq!(count(&context), 3);
    }
}
