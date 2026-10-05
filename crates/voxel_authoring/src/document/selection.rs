//! The ordered set of selected nodes.

use voxel_document::{EntityDocument, Guid};

/// An ordered set of selected document nodes with one primary node, the most
/// recently selected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The selected nodes in selection order.
    nodes: Vec<Guid>,
    /// The primary node, or unset.
    primary: Guid,
}

impl Selection {
    /// Deselects every node.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.primary = Guid::NONE;
    }

    /// Replaces the selection with a single node; an unset identifier leaves it
    /// empty.
    pub fn set(&mut self, node: Guid) {
        self.nodes.clear();
        if !node.valid() {
            self.primary = Guid::NONE;
            return;
        }
        self.nodes.push(node);
        self.primary = node;
    }

    /// Adds a node and makes it primary; an already selected node only becomes
    /// primary.
    pub fn add(&mut self, node: Guid) {
        if !node.valid() || self.contains(node) {
            self.primary = node;
            return;
        }
        self.nodes.push(node);
        self.primary = node;
    }

    /// Removes a node; the last remaining node becomes primary.
    pub fn remove(&mut self, node: Guid) {
        let Some(position) = self.nodes.iter().position(|selected| *selected == node) else {
            return;
        };
        self.nodes.remove(position);
        self.primary = self.nodes.last().copied().unwrap_or(Guid::NONE);
    }

    /// Removes the node when selected, otherwise adds it.
    pub fn toggle(&mut self, node: Guid) {
        if self.contains(node) {
            self.remove(node);
            return;
        }
        self.add(node);
    }

    /// Whether the node is selected.
    pub fn contains(&self, node: Guid) -> bool {
        self.nodes.contains(&node)
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The primary node, or unset when nothing is selected.
    pub fn primary(&self) -> Guid {
        self.primary
    }

    /// The selected nodes in selection order.
    pub fn nodes(&self) -> &[Guid] {
        &self.nodes
    }

    /// Drops nodes that no longer exist in the document and repairs the primary
    /// node.
    pub fn retain_valid(&mut self, document: &EntityDocument) {
        self.nodes.retain(|node| document.has_node(*node));
        if !document.has_node(self.primary) {
            self.primary = self.nodes.last().copied().unwrap_or(Guid::NONE);
        }
    }
}
