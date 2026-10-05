//! The rules of the hierarchy panel that do not paint: which rows are visible,
//! how clicks and keys change the selection, which nodes a drag carries, where a
//! drop lands, and what icon and filter a node has.

use voxel_authoring::document::nodes::{child_nodes, node_active, node_order, subtree_nodes};
use voxel_authoring::document::{NodeKind, NodeRef, Selection};
use voxel_authoring::registry::Registry;
use voxel_document::builtin_schema as keys;
use voxel_document::{ComponentSchema, ComponentSource, EntityDocument, Guid, MAX_DEPTH};
use voxel_gui::{
    ExpandState, KeyEvent, Modifiers, ModifiersExt, PhysicalKey, RowZone, Tone, TreeKey, TreeModel,
    icons,
};

use super::search::matches_query;

/// The prefix of a filter that matches component types instead of names.
pub const TYPE_QUERY_PREFIX: &str = "t:";

/// The name a node without one is shown under.
pub const UNNAMED: &str = "Entity";

/// The icon and tone that stand for a node in its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Badge {
    /// The glyph.
    pub glyph: char,
    /// The tone it is drawn in.
    pub tone: Tone,
}

/// What a key does in the hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    /// Moves the selection by rows, extending it when asked.
    Step {
        /// The rows to move: negative is up.
        delta: isize,
        /// Whether the row is added to the selection.
        extend: bool,
    },
    /// Moves the cursor or opens or closes a node.
    Tree(TreeKey),
    /// Starts renaming the primary node.
    Rename,
    /// Deletes the selection.
    Delete,
    /// Toggles the active state of the selection.
    ToggleActive,
    /// Clears the selection.
    ClearSelection,
}

/// The command a key press is in the hierarchy, if it is one.
pub fn key_command(event: &KeyEvent) -> Option<KeyCommand> {
    if !event.pressed {
        return None;
    }
    let modifiers: Modifiers = event.modifiers;
    if modifiers.ctrl() || modifiers.alt() {
        return None;
    }
    let extend = modifiers.shift();
    match event.key {
        PhysicalKey::Down => Some(KeyCommand::Step { delta: 1, extend }),
        PhysicalKey::Up => Some(KeyCommand::Step { delta: -1, extend }),
        PhysicalKey::Left => Some(KeyCommand::Tree(TreeKey::Left)),
        PhysicalKey::Right => Some(KeyCommand::Tree(TreeKey::Right)),
        PhysicalKey::Home => Some(KeyCommand::Tree(TreeKey::Home)),
        PhysicalKey::End => Some(KeyCommand::Tree(TreeKey::End)),
        PhysicalKey::PageUp => Some(KeyCommand::Tree(TreeKey::PageUp)),
        PhysicalKey::PageDown => Some(KeyCommand::Tree(TreeKey::PageDown)),
        PhysicalKey::F2 => Some(KeyCommand::Rename),
        PhysicalKey::Delete => Some(KeyCommand::Delete),
        PhysicalKey::H if !event.repeat => Some(KeyCommand::ToggleActive),
        PhysicalKey::Escape => Some(KeyCommand::ClearSelection),
        _ => None,
    }
}

/// The icon of a component type; the plain component icon for an unknown type.
pub fn component_glyph(schema: Option<&ComponentSchema>) -> char {
    let Some(schema) = schema else {
        return icons::COMPONENT;
    };
    match schema.key.as_str() {
        keys::DIRECTIONAL_LIGHT => icons::SUN,
        keys::POINT_LIGHT => icons::BULB,
        keys::SPOT_LIGHT => icons::LAMP,
        keys::CAMERA => icons::CAMERA,
        keys::AUDIO_SOURCE => icons::AUDIO,
        keys::AUDIO_LISTENER => icons::LISTENER,
        keys::AUDIO_ZONE => icons::ZONE,
        keys::PARTICLE_EMITTER => icons::PARTICLES,
        keys::VOXEL_MODEL | keys::VOXEL_BODY => icons::VOXEL,
        _ if schema.source == ComponentSource::Game => icons::SCRIPT,
        _ => icons::COMPONENT,
    }
}

/// The icon of a node, read off what it is: an instance is a prefab or an
/// interface, an entity takes the icon of its first registered component.
pub fn node_badge(registry: &Registry, document: &EntityDocument, node: NodeRef) -> Badge {
    if node.kind == NodeKind::Instance {
        let interface = document
            .find_instance(node.id)
            .is_some_and(|instance| instance.prefab.last_known_path.ends_with(".ui"));
        return if interface {
            Badge {
                glyph: icons::TEXT,
                tone: Tone::Secondary,
            }
        } else {
            Badge {
                glyph: icons::PREFAB,
                tone: Tone::Accent,
            }
        };
    }
    let Some(record) = document
        .find_entity(node.id)
        .filter(|record| !record.components.is_empty())
    else {
        return Badge {
            glyph: icons::ENTITY,
            tone: Tone::Disabled,
        };
    };
    for component in &record.components {
        let Some(schema) = registry.find(&component.kind) else {
            continue;
        };
        return Badge {
            glyph: component_glyph(Some(schema)),
            tone: if schema.category == "Light" {
                Tone::Warning
            } else {
                Tone::Secondary
            },
        };
    }
    Badge {
        glyph: icons::COMPONENT,
        tone: Tone::Secondary,
    }
}

/// The name a node is shown under.
pub fn row_label(document: &EntityDocument, node: Guid) -> String {
    let name = voxel_authoring::document::nodes::node_name(document, node);
    if name.is_empty() {
        UNNAMED.to_owned()
    } else {
        name.to_owned()
    }
}

/// Whether a node has a component whose label or key matches a query; an
/// instance matches the word "prefab".
pub fn matches_type(
    registry: &Registry,
    document: &EntityDocument,
    node: Guid,
    query: &str,
) -> bool {
    let Some(record) = document.find_entity(node) else {
        return matches_query(query, "prefab");
    };
    record.components.iter().any(|part| {
        let label = registry
            .find(&part.kind)
            .map_or(part.kind.as_str(), |schema| schema.label.as_str());
        matches_query(query, label) || matches_query(query, &part.kind)
    })
}

/// Whether a node passes the filter: a `t:` prefix matches component types,
/// anything else the node name.
pub fn matches_filter(
    registry: &Registry,
    document: &EntityDocument,
    node: Guid,
    query: &str,
) -> bool {
    if let Some(wanted) = query.strip_prefix(TYPE_QUERY_PREFIX) {
        return wanted.is_empty() || matches_type(registry, document, node, wanted);
    }
    matches_query(
        query,
        voxel_authoring::document::nodes::node_name(document, node),
    )
}

/// Whether a node and all of its ancestors are active.
pub fn inherited_active(document: &EntityDocument, node: Guid) -> bool {
    let mut walk = node;
    let mut depth = 0;
    while walk.valid() && depth <= MAX_DEPTH {
        if !node_active(document, walk) {
            return false;
        }
        walk = document.node_parent(walk);
        depth += 1;
    }
    true
}

/// Adds the visible children of a node, and theirs while open, to a model.
fn push_children(
    model: &mut TreeModel<Guid>,
    document: &EntityDocument,
    collapsed: &ExpandState<Guid>,
    parent: Guid,
    depth: usize,
) {
    if depth as i32 > MAX_DEPTH {
        return;
    }
    for child in child_nodes(document, parent) {
        let has_children = !child_nodes(document, child.id).is_empty();
        let open = has_children && !collapsed.is_expanded(&child.id);
        model.push(child.id, depth, has_children, open);
        if open {
            push_children(model, document, collapsed, child.id, depth + 1);
        }
    }
}

/// The visible rows: the document root and the open nodes below it, or, while a
/// filter is typed, the matching nodes as a flat list. Nodes are open unless
/// they are in `collapsed`; the root row has the unset identifier as its key.
pub fn visible_model(
    registry: &Registry,
    document: &EntityDocument,
    collapsed: &ExpandState<Guid>,
    query: &str,
) -> TreeModel<Guid> {
    let mut model = TreeModel::new();
    if query.is_empty() {
        let open = !collapsed.is_expanded(&Guid::NONE);
        model.push(Guid::NONE, 0, true, open);
        if open {
            push_children(&mut model, document, collapsed, Guid::NONE, 1);
        }
        return model;
    }
    for node in node_order(document) {
        if matches_filter(registry, document, node.id, query) {
            model.push(node.id, 0, false, false);
        }
    }
    model
}

/// The selectable nodes of a model in order: every row but the document root.
pub fn selectable_ids(model: &TreeModel<Guid>) -> Vec<Guid> {
    model
        .items()
        .iter()
        .map(|item| item.key)
        .filter(|key| key.valid())
        .collect()
}

/// Opens or closes a node and all its descendants; the unset identifier is the
/// document root and covers every node.
pub fn open_subtree(
    collapsed: &mut ExpandState<Guid>,
    document: &EntityDocument,
    root: Guid,
    open: bool,
) {
    let nodes = if root.valid() {
        subtree_nodes(document, root)
    } else {
        collapsed.set(&Guid::NONE, !open);
        node_order(document)
    };
    for node in nodes {
        collapsed.set(&node.id, !open);
    }
}

/// Opens every ancestor of a node, so its row is visible.
pub fn reveal_ancestors(collapsed: &mut ExpandState<Guid>, document: &EntityDocument, node: Guid) {
    collapsed.set(&Guid::NONE, false);
    let mut walk = document.node_parent(node);
    let mut depth = 0;
    while walk.valid() && depth <= MAX_DEPTH {
        collapsed.set(&walk, false);
        walk = document.node_parent(walk);
        depth += 1;
    }
}

/// Selects every row from an anchor to a target, inclusive; the target alone
/// when either is not among the rows.
pub fn select_range(selection: &mut Selection, rows: &[Guid], anchor: Guid, target: Guid) {
    let begin = rows.iter().position(|row| *row == anchor);
    let end = rows.iter().position(|row| *row == target);
    let (Some(begin), Some(end)) = (begin, end) else {
        selection.set(target);
        return;
    };
    let (first, last) = (begin.min(end), begin.max(end));
    selection.clear();
    for row in &rows[first..=last] {
        selection.add(*row);
    }
    selection.add(target);
}

/// Moves the selection up or down the rows, clamped to the list; with nothing
/// selected a downward move starts at the first row and an upward one at the
/// last.
pub fn move_selection(selection: &mut Selection, rows: &[Guid], delta: isize, extend: bool) {
    if rows.is_empty() {
        return;
    }
    let count = rows.len() as isize;
    let found = rows.iter().position(|row| *row == selection.primary());
    let index = match found {
        Some(index) => index as isize,
        None if delta > 0 => -1,
        None => count,
    };
    let index = (index + delta).clamp(0, count - 1);
    let node = rows[index as usize];
    if extend {
        selection.add(node);
    } else {
        selection.set(node);
    }
}

/// The nodes a drag carries: the whole selection when the grabbed row is part of
/// it, otherwise just that row.
pub fn drag_nodes(selection: &Selection, grabbed: Guid) -> Vec<Guid> {
    if selection.contains(grabbed) {
        selection.nodes().to_vec()
    } else {
        vec![grabbed]
    }
}

/// The position of a node among its siblings.
fn position_among_siblings(document: &EntityDocument, node: Guid) -> usize {
    let parent = document.node_parent(node);
    child_nodes(document, parent)
        .iter()
        .position(|sibling| sibling.id == node)
        .unwrap_or(0)
}

/// The parent and child position a drop on a row lands at. Dropping on a row
/// makes the dropped nodes its last children, above or below it makes them its
/// siblings; below an open node with children makes them its first children.
/// The unset target is the document root, which only takes children.
pub fn drop_destination(
    document: &EntityDocument,
    target: Guid,
    zone: RowZone,
    open_branch: bool,
) -> (Guid, usize) {
    let inside = (target, child_nodes(document, target).len());
    if !target.valid() {
        return inside;
    }
    match zone {
        RowZone::Inside => inside,
        RowZone::Before => (
            document.node_parent(target),
            position_among_siblings(document, target),
        ),
        RowZone::After if open_branch => (target, 0),
        RowZone::After => (
            document.node_parent(target),
            position_among_siblings(document, target) + 1,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_authoring::document::nodes::set_node_active;
    use voxel_document::EntityRecord;

    /// A document with a root `a` holding `b` and `c`, and `b` holding `d`.
    fn sample() -> (EntityDocument, [Guid; 4]) {
        let mut document = EntityDocument::default();
        let mut ids = [Guid::NONE; 4];
        let parents = [0, 0, 0, 1];
        for (index, parent) in parents.iter().enumerate() {
            let mut record = EntityRecord {
                id: Guid::generate(),
                name: ["a", "b", "c", "d"][index].to_owned(),
                active: true,
                ..EntityRecord::default()
            };
            record.parent = if *parent == 0 && index > 0 {
                ids[0]
            } else if index == 3 {
                ids[1]
            } else {
                Guid::NONE
            };
            record.order = index as i32;
            ids[index] = record.id;
            document.entities.push(record);
        }
        (document, ids)
    }

    /// Ranges select every row between the anchor and the target, either way.
    #[test]
    fn range_selection_covers_rows_between() {
        let (_, ids) = sample();
        let mut selection = Selection::default();
        select_range(&mut selection, &ids, ids[3], ids[1]);
        assert_eq!(selection.nodes().len(), 3);
        assert!(selection.contains(ids[2]));
        assert_eq!(selection.primary(), ids[1]);
        select_range(&mut selection, &ids, Guid::generate(), ids[0]);
        assert_eq!(selection.nodes(), &[ids[0]]);
    }

    /// Moving clamps to the list and starts at an end with nothing selected.
    #[test]
    fn moving_the_selection_clamps() {
        let (_, ids) = sample();
        let mut selection = Selection::default();
        move_selection(&mut selection, &ids, 1, false);
        assert_eq!(selection.primary(), ids[0]);
        move_selection(&mut selection, &ids, 9, false);
        assert_eq!(selection.primary(), ids[3]);
        move_selection(&mut selection, &ids, -1, true);
        assert_eq!(selection.nodes().len(), 2);
        let mut empty = Selection::default();
        move_selection(&mut empty, &ids, -1, false);
        assert_eq!(empty.primary(), ids[3]);
    }

    /// A drag carries the selection when the grabbed row is in it.
    #[test]
    fn drags_carry_the_selection() {
        let (_, ids) = sample();
        let mut selection = Selection::default();
        selection.add(ids[0]);
        selection.add(ids[2]);
        assert_eq!(drag_nodes(&selection, ids[2]).len(), 2);
        assert_eq!(drag_nodes(&selection, ids[1]), vec![ids[1]]);
    }

    /// A node is inactive when any ancestor is.
    #[test]
    fn activity_is_inherited() {
        let (mut document, ids) = sample();
        assert!(inherited_active(&document, ids[3]));
        set_node_active(&mut document, ids[1], false);
        assert!(!inherited_active(&document, ids[3]));
        assert!(inherited_active(&document, ids[2]));
    }

    /// Filters match names, and `t:` matches component types.
    #[test]
    fn filters_match_names_and_types() {
        let (mut document, ids) = sample();
        let registry = Registry::builtin();
        assert!(matches_filter(&registry, &document, ids[0], "a"));
        assert!(!matches_filter(&registry, &document, ids[0], "zz"));
        assert!(matches_filter(&registry, &document, ids[0], "t:"));
        assert!(!matches_filter(&registry, &document, ids[0], "t:camera"));
        if let Some(record) =
            voxel_authoring::document::nodes::find_entity_mut(&mut document, ids[0])
        {
            record.components.push(voxel_document::ComponentRecord {
                kind: keys::CAMERA.to_owned(),
                ..voxel_document::ComponentRecord::default()
            });
        }
        assert!(matches_filter(&registry, &document, ids[0], "t:camera"));
    }

    /// Drops land inside, before and after rows with the right positions.
    #[test]
    fn drops_resolve_to_a_parent_and_index() {
        let (document, ids) = sample();
        assert_eq!(
            drop_destination(&document, ids[0], RowZone::Inside, true),
            (ids[0], 2)
        );
        assert_eq!(
            drop_destination(&document, ids[2], RowZone::Before, false),
            (ids[0], 1)
        );
        assert_eq!(
            drop_destination(&document, ids[1], RowZone::After, false),
            (ids[0], 1)
        );
        assert_eq!(
            drop_destination(&document, ids[1], RowZone::After, true),
            (ids[1], 0)
        );
        assert_eq!(
            drop_destination(&document, Guid::NONE, RowZone::Before, false),
            (Guid::NONE, 1)
        );
    }

    /// Closed nodes hide their children, and revealing opens the ancestors.
    #[test]
    fn model_follows_collapse_and_reveal() {
        let (document, ids) = sample();
        let registry = Registry::builtin();
        let mut collapsed = ExpandState::new();
        let all = visible_model(&registry, &document, &collapsed, "");
        assert_eq!(all.len(), 5);
        collapsed.set(&ids[0], true);
        let hidden = visible_model(&registry, &document, &collapsed, "");
        assert_eq!(hidden.len(), 2);
        reveal_ancestors(&mut collapsed, &document, ids[3]);
        assert_eq!(visible_model(&registry, &document, &collapsed, "").len(), 5);
        open_subtree(&mut collapsed, &document, Guid::NONE, false);
        assert_eq!(visible_model(&registry, &document, &collapsed, "").len(), 1);
        let flat = visible_model(&registry, &document, &collapsed, "c");
        assert_eq!(selectable_ids(&flat), vec![ids[2]]);
    }

    /// Keys map to commands, ignoring releases and control chords.
    #[test]
    fn keys_map_to_commands() {
        let press = |key| KeyEvent {
            key,
            character: None,
            modifiers: Modifiers::default(),
            pressed: true,
            repeat: false,
        };
        assert_eq!(
            key_command(&press(PhysicalKey::Down)),
            Some(KeyCommand::Step {
                delta: 1,
                extend: false
            })
        );
        assert_eq!(
            key_command(&press(PhysicalKey::F2)),
            Some(KeyCommand::Rename)
        );
        assert_eq!(
            key_command(&press(PhysicalKey::Delete)),
            Some(KeyCommand::Delete)
        );
        let mut release = press(PhysicalKey::Down);
        release.pressed = false;
        assert_eq!(key_command(&release), None);
    }
}
