//! Queries and structural edits over the nodes of an entity document: sibling
//! order, hierarchy walks, transforms and the removal, extraction and
//! insertion of subtrees.

use voxel_document::{EntityDocument, EntityRecord, Guid, MAX_DEPTH, PrefabInstanceRecord};
use voxel_math::Transform;

/// Whether a node is an entity or a prefab instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeKind {
    /// An entity record.
    #[default]
    Entity,
    /// A prefab instance record.
    Instance,
}

/// A node of a document: its kind and identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeRef {
    /// Whether the node is an entity or an instance.
    pub kind: NodeKind,
    /// The node identity.
    pub id: Guid,
}

impl NodeRef {
    /// Whether the reference names a node.
    pub const fn valid(self) -> bool {
        self.id.valid()
    }
}

/// The entity with an identity, mutable.
pub fn find_entity_mut(document: &mut EntityDocument, id: Guid) -> Option<&mut EntityRecord> {
    document.entities.iter_mut().find(|entity| entity.id == id)
}

/// The prefab instance with an identity, mutable.
pub fn find_instance_mut(
    document: &mut EntityDocument,
    id: Guid,
) -> Option<&mut PrefabInstanceRecord> {
    document
        .instances
        .iter_mut()
        .find(|instance| instance.id == id)
}

/// Whether the document holds no entity and no instance.
pub fn is_empty(document: &EntityDocument) -> bool {
    document.entities.is_empty() && document.instances.is_empty()
}

/// The node with an identity; an unset reference when there is none.
pub fn find_node(document: &EntityDocument, id: Guid) -> NodeRef {
    if document.find_entity(id).is_some() {
        return NodeRef {
            kind: NodeKind::Entity,
            id,
        };
    }
    if document.find_instance(id).is_some() {
        return NodeRef {
            kind: NodeKind::Instance,
            id,
        };
    }
    NodeRef::default()
}

/// Appends the children of a parent in sibling order; an unset parent selects
/// the roots.
fn append_children(document: &EntityDocument, parent: Guid, out: &mut Vec<NodeRef>) {
    let mut children: Vec<(i32, NodeRef)> = Vec::new();
    for entity in &document.entities {
        if entity.parent == parent {
            children.push((
                entity.order,
                NodeRef {
                    kind: NodeKind::Entity,
                    id: entity.id,
                },
            ));
        }
    }
    for instance in &document.instances {
        if instance.parent == parent {
            children.push((
                instance.order,
                NodeRef {
                    kind: NodeKind::Instance,
                    id: instance.id,
                },
            ));
        }
    }
    children.sort_by_key(|(order, _)| *order);
    out.extend(children.into_iter().map(|(_, node)| node));
}

/// Appends the descendants of a parent depth first, each before its own
/// children; recursion stops beyond the maximum depth.
fn visit_depth_first(document: &EntityDocument, parent: Guid, out: &mut Vec<NodeRef>, depth: i32) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut children = Vec::new();
    append_children(document, parent, &mut children);
    for child in children {
        out.push(child);
        visit_depth_first(document, child.id, out, depth + 1);
    }
}

/// Every node, depth first in sibling order.
pub fn node_order(document: &EntityDocument) -> Vec<NodeRef> {
    let mut order = Vec::with_capacity(document.entities.len() + document.instances.len());
    visit_depth_first(document, Guid::NONE, &mut order, 0);
    order
}

/// The children of a parent in sibling order; an unset parent selects the
/// roots.
pub fn child_nodes(document: &EntityDocument, parent: Guid) -> Vec<NodeRef> {
    let mut children = Vec::new();
    append_children(document, parent, &mut children);
    children
}

/// A node and its descendants, depth first; empty for an unknown node.
pub fn subtree_nodes(document: &EntityDocument, root: Guid) -> Vec<NodeRef> {
    let node = find_node(document, root);
    if !node.valid() {
        return Vec::new();
    }
    let mut result = vec![node];
    visit_depth_first(document, root, &mut result, 0);
    result
}

/// The name of a node; empty when absent.
pub fn node_name(document: &EntityDocument, id: Guid) -> &str {
    if let Some(entity) = document.find_entity(id) {
        return &entity.name;
    }
    document
        .find_instance(id)
        .map_or("", |instance| &instance.name)
}

/// The local transform of a node; the identity when absent.
pub fn node_transform(document: &EntityDocument, id: Guid) -> Transform {
    if let Some(entity) = document.find_entity(id) {
        return entity.transform;
    }
    document
        .find_instance(id)
        .map_or(Transform::IDENTITY, |instance| instance.transform)
}

/// The transform of a node in document space; the identity when absent.
pub fn node_global_transform(document: &EntityDocument, id: Guid) -> Transform {
    if !document.has_node(id) {
        return Transform::IDENTITY;
    }
    let mut result = node_transform(document, id);
    let mut current = document.node_parent(id);
    let mut depth = 0;
    while depth < MAX_DEPTH && current.valid() {
        if !document.has_node(current) {
            break;
        }
        result = node_transform(document, current) * result;
        current = document.node_parent(current);
        depth += 1;
    }
    result
}

/// Whether a node is active; false when absent.
pub fn node_active(document: &EntityDocument, id: Guid) -> bool {
    if let Some(entity) = document.find_entity(id) {
        return entity.active;
    }
    document
        .find_instance(id)
        .is_some_and(|instance| instance.active)
}

/// Whether `ancestor` is the node or one of its ancestors.
pub fn is_ancestor(document: &EntityDocument, ancestor: Guid, node: Guid) -> bool {
    if !ancestor.valid() || ancestor == node {
        return ancestor == node;
    }
    let mut current = node;
    let mut depth = 0;
    while depth < MAX_DEPTH && current.valid() {
        if current == ancestor {
            return true;
        }
        current = document.node_parent(current);
        depth += 1;
    }
    false
}

/// Renames a node; unknown nodes are ignored.
pub fn set_node_name(document: &mut EntityDocument, id: Guid, name: String) {
    if let Some(entity) = find_entity_mut(document, id) {
        entity.name = name;
        return;
    }
    if let Some(instance) = find_instance_mut(document, id) {
        instance.name = name;
    }
}

/// Sets the local transform of a node; unknown nodes are ignored.
pub fn set_node_transform(document: &mut EntityDocument, id: Guid, transform: Transform) {
    if let Some(entity) = find_entity_mut(document, id) {
        entity.transform = transform;
        return;
    }
    if let Some(instance) = find_instance_mut(document, id) {
        instance.transform = transform;
    }
}

/// Sets the active flag of a node; unknown nodes are ignored.
pub fn set_node_active(document: &mut EntityDocument, id: Guid, active: bool) {
    if let Some(entity) = find_entity_mut(document, id) {
        entity.active = active;
        return;
    }
    if let Some(instance) = find_instance_mut(document, id) {
        instance.active = active;
    }
}

/// Makes a node the last child of a parent, optionally keeping its document
/// space transform; refused for unknown nodes and for moves into the node's own
/// subtree.
pub fn set_node_parent(document: &mut EntityDocument, id: Guid, parent: Guid, keep_global: bool) {
    if id == parent || !document.has_node(id) {
        return;
    }
    if parent.valid() && !document.has_node(parent) {
        return;
    }
    if parent.valid() && is_ancestor(document, id, parent) {
        return;
    }
    if document.node_parent(id) == parent {
        return;
    }
    let global = node_global_transform(document, id);
    let order = document.next_sibling_order(parent);
    if let Some(entity) = find_entity_mut(document, id) {
        entity.parent = parent;
        entity.order = order;
    } else if let Some(instance) = find_instance_mut(document, id) {
        instance.parent = parent;
        instance.order = order;
    }
    if !keep_global {
        return;
    }
    let parent_global = if parent.valid() {
        node_global_transform(document, parent)
    } else {
        Transform::IDENTITY
    };
    set_node_transform(document, id, parent_global.inverse_orthonormal() * global);
}

/// The index of a node among its siblings; the sibling count for unknown nodes.
pub fn node_sibling_index(document: &EntityDocument, id: Guid) -> usize {
    let siblings = child_nodes(document, document.node_parent(id));
    siblings
        .iter()
        .position(|sibling| sibling.id == id)
        .unwrap_or(siblings.len())
}

/// The sibling order slot of a node.
fn order_of(document: &mut EntityDocument, id: Guid) -> Option<&mut i32> {
    if document.entities.iter().any(|entity| entity.id == id) {
        return find_entity_mut(document, id).map(|entity| &mut entity.order);
    }
    find_instance_mut(document, id).map(|instance| &mut instance.order)
}

/// Moves a node to an index among its siblings and renumbers them.
pub fn set_node_sibling_index(document: &mut EntityDocument, id: Guid, index: usize) {
    if !document.has_node(id) {
        return;
    }
    let mut siblings = child_nodes(document, document.node_parent(id));
    let Some(position) = siblings.iter().position(|sibling| sibling.id == id) else {
        return;
    };
    let moved = siblings.remove(position);
    siblings.insert(index.min(siblings.len()), moved);
    for (order, sibling) in siblings.iter().enumerate() {
        if let Some(slot) = order_of(document, sibling.id) {
            *slot = order as i32;
        }
    }
}

/// Reparents a node and moves it to an index among its new siblings.
pub fn move_node(
    document: &mut EntityDocument,
    id: Guid,
    parent: Guid,
    index: usize,
    keep_global: bool,
) {
    if !document.has_node(id) || id == parent {
        return;
    }
    if parent.valid() && (!document.has_node(parent) || is_ancestor(document, id, parent)) {
        return;
    }
    if document.node_parent(id) != parent {
        set_node_parent(document, id, parent, keep_global);
    }
    set_node_sibling_index(document, id, index);
}

/// The listed nodes that are not below another listed node, in document order.
pub fn selection_roots(document: &EntityDocument, nodes: &[Guid]) -> Vec<Guid> {
    let mut roots: Vec<Guid> = Vec::new();
    for node in node_order(document) {
        if !nodes.contains(&node.id) {
            continue;
        }
        let nested = roots
            .iter()
            .any(|root| is_ancestor(document, *root, node.id));
        if !nested {
            roots.push(node.id);
        }
    }
    roots
}

/// The document without the nodes and their descendants.
pub fn removed_nodes(document: &EntityDocument, nodes: &[Guid]) -> EntityDocument {
    let mut removed: Vec<Guid> = Vec::new();
    for root in selection_roots(document, nodes) {
        removed.extend(
            subtree_nodes(document, root)
                .into_iter()
                .map(|node| node.id),
        );
    }
    if removed.is_empty() {
        return document.clone();
    }
    EntityDocument {
        entities: document
            .entities
            .iter()
            .filter(|entity| !removed.contains(&entity.id))
            .cloned()
            .collect(),
        instances: document
            .instances
            .iter()
            .filter(|instance| !removed.contains(&instance.id))
            .cloned()
            .collect(),
    }
}

/// A copy of the nodes and their descendants as a fragment whose roots have no
/// parent.
pub fn extracted_nodes(document: &EntityDocument, nodes: &[Guid]) -> EntityDocument {
    let mut fragment = EntityDocument::default();
    for root in selection_roots(document, nodes) {
        for node in subtree_nodes(document, root) {
            match node.kind {
                NodeKind::Entity => {
                    if let Some(entity) = document.find_entity(node.id) {
                        let mut copy = entity.clone();
                        if node.id == root {
                            copy.parent = Guid::NONE;
                        }
                        fragment.entities.push(copy);
                    }
                }
                NodeKind::Instance => {
                    if let Some(instance) = document.find_instance(node.id) {
                        let mut copy = instance.clone();
                        if node.id == root {
                            copy.parent = Guid::NONE;
                        }
                        fragment.instances.push(copy);
                    }
                }
            }
        }
    }
    fragment
}

/// Inserts a fragment under a parent with fresh identifiers; returns the new
/// roots.
pub fn inserted_document(
    document: &mut EntityDocument,
    source: &EntityDocument,
    parent: Guid,
) -> Vec<Guid> {
    document.insert_fragment(source, parent)
}
