//! The headless side of a tree: flattened visible rows, which nodes are
//! expanded, which are selected and where the keyboard moves.
//!
//! None of it knows about painting. A panel flattens its hierarchy into a
//! [`TreeModel`] every frame from the nodes' keys, keeps an [`ExpandState`] and
//! a [`TreeSelection`] across frames, and feeds the clicks and keys the
//! [`TreeRow`](crate::TreeRow)s report into them.

use std::collections::HashSet;
use std::hash::Hash;

use crate::input::{KeyEvent, Modifiers, ModifiersExt, PhysicalKey};

/// Which nodes of a tree are open.
#[derive(Clone, Debug)]
pub struct ExpandState<K> {
    /// The keys of the open nodes.
    open: HashSet<K>,
}

impl<K: Clone + Eq + Hash> ExpandState<K> {
    /// A tree with every node closed.
    pub fn new() -> Self {
        Self {
            open: HashSet::new(),
        }
    }

    /// Whether a node is open.
    pub fn is_expanded(&self, key: &K) -> bool {
        self.open.contains(key)
    }

    /// Opens or closes a node.
    pub fn set(&mut self, key: &K, expanded: bool) {
        if expanded {
            self.open.insert(key.clone());
        } else {
            self.open.remove(key);
        }
    }

    /// Opens a closed node and closes an open one; returns the new state.
    pub fn toggle(&mut self, key: &K) -> bool {
        let expanded = !self.is_expanded(key);
        self.set(key, expanded);
        expanded
    }

    /// Opens every node of `path`, so a node under them shows.
    pub fn expand_all_of<'a>(&mut self, path: impl IntoIterator<Item = &'a K>)
    where
        K: 'a,
    {
        for key in path {
            self.open.insert(key.clone());
        }
    }

    /// Closes every node.
    pub fn collapse_all(&mut self) {
        self.open.clear();
    }

    /// How many nodes are open.
    pub fn len(&self) -> usize {
        self.open.len()
    }

    /// Whether every node is closed.
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
}

impl<K: Clone + Eq + Hash> Default for ExpandState<K> {
    /// A tree with every node closed.
    fn default() -> Self {
        Self::new()
    }
}

/// One visible row of a tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeItem<K> {
    /// The node.
    pub key: K,
    /// How many ancestors it has.
    pub depth: usize,
    /// Whether it has children, shown or not.
    pub has_children: bool,
    /// Whether its children are shown.
    pub expanded: bool,
    /// The row of its parent.
    pub parent: Option<usize>,
}

/// A key the tree reacts to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeKey {
    /// The row above.
    Up,
    /// The row below.
    Down,
    /// Close the node, or go to its parent.
    Left,
    /// Open the node, or go to its first child.
    Right,
    /// The first row.
    Home,
    /// The last row.
    End,
    /// A page up.
    PageUp,
    /// A page down.
    PageDown,
}

impl TreeKey {
    /// The tree key of a key press, if it is one.
    pub fn from_event(event: &KeyEvent) -> Option<Self> {
        if !event.pressed {
            return None;
        }
        match event.key {
            PhysicalKey::Up => Some(Self::Up),
            PhysicalKey::Down => Some(Self::Down),
            PhysicalKey::Left => Some(Self::Left),
            PhysicalKey::Right => Some(Self::Right),
            PhysicalKey::Home => Some(Self::Home),
            PhysicalKey::End => Some(Self::End),
            PhysicalKey::PageUp => Some(Self::PageUp),
            PhysicalKey::PageDown => Some(Self::PageDown),
            _ => None,
        }
    }
}

/// What a tree key does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeStep {
    /// The cursor goes to this row.
    Move(usize),
    /// The node of this row opens.
    Expand(usize),
    /// The node of this row closes.
    Collapse(usize),
    /// Nothing happens.
    Stay,
}

/// The visible rows of a tree, parents before children.
#[derive(Clone, Debug)]
pub struct TreeModel<K> {
    /// The rows from top to bottom.
    items: Vec<TreeItem<K>>,
    /// The nodes whose children are being pushed, as rows.
    open_path: Vec<usize>,
}

impl<K: Clone + Eq + Hash> TreeModel<K> {
    /// A tree with no rows, to be filled with [`TreeModel::push`].
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            open_path: Vec::new(),
        }
    }

    /// Flattens a hierarchy: `children` lists the children of a node in
    /// order, and only the children of nodes open in `expanded` get rows.
    pub fn flatten(
        roots: &[K],
        children: impl Fn(&K) -> Vec<K>,
        expanded: &ExpandState<K>,
    ) -> Self {
        let mut model = Self::new();
        for root in roots {
            model.walk(root, 0, None, &children, expanded);
        }
        model
    }

    /// Adds the row of `key` and, when it is open, the rows of its subtree.
    fn walk(
        &mut self,
        key: &K,
        depth: usize,
        parent: Option<usize>,
        children: &impl Fn(&K) -> Vec<K>,
        expanded: &ExpandState<K>,
    ) {
        let kids = children(key);
        let open = !kids.is_empty() && expanded.is_expanded(key);
        let index = self.items.len();
        self.items.push(TreeItem {
            key: key.clone(),
            depth,
            has_children: !kids.is_empty(),
            expanded: open,
            parent,
        });
        if open {
            for kid in &kids {
                self.walk(kid, depth + 1, Some(index), children, expanded);
            }
        }
    }

    /// Adds a row at `depth`; its parent is the nearest earlier row one level
    /// up. For callers that walk their own hierarchy.
    pub fn push(&mut self, key: K, depth: usize, has_children: bool, expanded: bool) {
        self.open_path.truncate(depth);
        let parent = if depth == 0 {
            None
        } else {
            self.open_path.last().copied()
        };
        let index = self.items.len();
        self.items.push(TreeItem {
            key,
            depth,
            has_children,
            expanded,
            parent,
        });
        self.open_path.push(index);
    }

    /// The rows.
    pub fn items(&self) -> &[TreeItem<K>] {
        &self.items
    }

    /// How many rows there are.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The row at an index.
    pub fn get(&self, index: usize) -> Option<&TreeItem<K>> {
        self.items.get(index)
    }

    /// The row of a node, if it is visible.
    pub fn index_of(&self, key: &K) -> Option<usize> {
        self.items.iter().position(|item| &item.key == key)
    }

    /// The keys of the rows from `a` to `b` inclusive, in either order. Empty
    /// when either is not visible.
    pub fn range_keys(&self, a: &K, b: &K) -> Vec<K> {
        let (Some(first), Some(second)) = (self.index_of(a), self.index_of(b)) else {
            return Vec::new();
        };
        let (low, high) = (first.min(second), first.max(second));
        self.items[low..=high]
            .iter()
            .map(|item| item.key.clone())
            .collect()
    }

    /// What a key does with the cursor on row `current`.
    pub fn navigate(&self, current: Option<usize>, key: TreeKey, page: usize) -> TreeStep {
        let Some(last) = self.items.len().checked_sub(1) else {
            return TreeStep::Stay;
        };
        let Some(at) = current.map(|row| row.min(last)) else {
            return match key {
                TreeKey::Up | TreeKey::End | TreeKey::PageUp => TreeStep::Move(last),
                _ => TreeStep::Move(0),
            };
        };
        let item = &self.items[at];
        match key {
            TreeKey::Up => TreeStep::Move(at.saturating_sub(1)),
            TreeKey::Down => TreeStep::Move((at + 1).min(last)),
            TreeKey::Home => TreeStep::Move(0),
            TreeKey::End => TreeStep::Move(last),
            TreeKey::PageUp => TreeStep::Move(at.saturating_sub(page.max(1))),
            TreeKey::PageDown => TreeStep::Move((at + page.max(1)).min(last)),
            TreeKey::Right if item.has_children && !item.expanded => TreeStep::Expand(at),
            TreeKey::Right if item.has_children && at < last => TreeStep::Move(at + 1),
            TreeKey::Left if item.has_children && item.expanded => TreeStep::Collapse(at),
            TreeKey::Left => item.parent.map_or(TreeStep::Stay, TreeStep::Move),
            TreeKey::Right => TreeStep::Stay,
        }
    }
}

impl<K: Clone + Eq + Hash> Default for TreeModel<K> {
    /// A tree with no rows.
    fn default() -> Self {
        Self::new()
    }
}

/// Which nodes are selected, with the anchor ranges grow from and the cursor
/// the keyboard moves.
#[derive(Clone, Debug)]
pub struct TreeSelection<K> {
    /// The selected nodes in the order they were added.
    selected: Vec<K>,
    /// Where a range selection starts.
    anchor: Option<K>,
    /// The node the keyboard is on.
    cursor: Option<K>,
}

impl<K: Clone + Eq + Hash> TreeSelection<K> {
    /// Nothing selected.
    pub fn new() -> Self {
        Self {
            selected: Vec::new(),
            anchor: None,
            cursor: None,
        }
    }

    /// The selected nodes.
    pub fn selected(&self) -> &[K] {
        &self.selected
    }

    /// Whether a node is selected.
    pub fn contains(&self, key: &K) -> bool {
        self.selected.contains(key)
    }

    /// The node the keyboard is on.
    pub fn cursor(&self) -> Option<&K> {
        self.cursor.as_ref()
    }

    /// The node ranges grow from.
    pub fn anchor(&self) -> Option<&K> {
        self.anchor.as_ref()
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// Selects `key` alone.
    pub fn select_only(&mut self, key: &K) {
        self.selected.clear();
        self.selected.push(key.clone());
        self.anchor = Some(key.clone());
        self.cursor = Some(key.clone());
    }

    /// Selects nodes, the first becoming the anchor and the last the cursor.
    pub fn set(&mut self, keys: Vec<K>) {
        self.anchor = keys.first().cloned();
        self.cursor = keys.last().cloned();
        self.selected = keys;
    }

    /// Clears the selection.
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    /// Adds a node to the selection unless it is already in it.
    fn add(&mut self, key: &K) {
        if !self.selected.contains(key) {
            self.selected.push(key.clone());
        }
    }

    /// Applies a click on `key` held with `modifiers`: control toggles the
    /// node, Shift selects the rows from the anchor to it (added to the
    /// selection with control), and a plain click selects it alone.
    pub fn click(&mut self, model: &TreeModel<K>, key: &K, modifiers: Modifiers) {
        let range = modifiers
            .shift()
            .then(|| self.anchor.clone())
            .flatten()
            .map(|anchor| model.range_keys(&anchor, key))
            .filter(|keys| !keys.is_empty());
        match range {
            Some(keys) => {
                if !modifiers.command() {
                    self.selected.clear();
                }
                for item in &keys {
                    self.add(item);
                }
                self.cursor = Some(key.clone());
            }
            None if modifiers.command() => {
                if let Some(at) = self.selected.iter().position(|item| item == key) {
                    self.selected.remove(at);
                } else {
                    self.selected.push(key.clone());
                }
                self.anchor = Some(key.clone());
                self.cursor = Some(key.clone());
            }
            None => self.select_only(key),
        }
    }

    /// Moves the cursor to a row, as arrow keys do: Shift extends the range
    /// from the anchor, otherwise the row alone is selected.
    pub fn move_to(&mut self, model: &TreeModel<K>, row: usize, modifiers: Modifiers) {
        if let Some(item) = model.get(row) {
            let key = item.key.clone();
            self.click(model, &key, Modifiers(modifiers.0 & Modifiers::SHIFT));
        }
    }

    /// Selects every visible row.
    pub fn select_all(&mut self, model: &TreeModel<K>) {
        self.selected = model.items().iter().map(|item| item.key.clone()).collect();
        self.anchor = self.selected.first().cloned();
        self.cursor = self.selected.last().cloned();
    }

    /// Forgets the nodes that are no longer rows of the model.
    pub fn retain_visible(&mut self, model: &TreeModel<K>) {
        self.selected.retain(|key| model.index_of(key).is_some());
    }
}

impl<K: Clone + Eq + Hash> Default for TreeSelection<K> {
    /// Nothing selected.
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small hierarchy: a(b(d, e), c).
    fn children(key: &&str) -> Vec<&'static str> {
        match *key {
            "a" => vec!["b", "c"],
            "b" => vec!["d", "e"],
            _ => Vec::new(),
        }
    }

    /// Only the children of open nodes get rows, with depths and parents.
    #[test]
    fn flatten_follows_expansion() {
        let mut open = ExpandState::new();
        let closed = TreeModel::flatten(&["a"], children, &open);
        assert_eq!(closed.len(), 1);
        assert!(closed.items()[0].has_children);
        assert!(!closed.items()[0].expanded);
        open.set(&"a", true);
        let one = TreeModel::flatten(&["a"], children, &open);
        let keys: Vec<_> = one.items().iter().map(|item| item.key).collect();
        assert_eq!(keys, vec!["a", "b", "c"]);
        open.toggle(&"b");
        let two = TreeModel::flatten(&["a"], children, &open);
        let shape: Vec<_> = two
            .items()
            .iter()
            .map(|item| (item.key, item.depth, item.parent))
            .collect();
        assert_eq!(
            shape,
            vec![
                ("a", 0, None),
                ("b", 1, Some(0)),
                ("d", 2, Some(1)),
                ("e", 2, Some(1)),
                ("c", 1, Some(0)),
            ]
        );
    }

    /// Pushed rows find their parents from their depths.
    #[test]
    fn push_tracks_parents() {
        let mut model = TreeModel::new();
        model.push("a", 0, true, true);
        model.push("b", 1, true, true);
        model.push("d", 2, false, false);
        model.push("c", 1, false, false);
        model.push("z", 0, false, false);
        let parents: Vec<_> = model.items().iter().map(|item| item.parent).collect();
        assert_eq!(parents, vec![None, Some(0), Some(1), Some(0), None]);
    }

    /// A model of a(b(d, e), c) fully open.
    fn open_model() -> TreeModel<&'static str> {
        let mut open = ExpandState::new();
        open.expand_all_of(&["a", "b"]);
        TreeModel::flatten(&["a"], children, &open)
    }

    /// Clicks select alone, toggle with control and extend with Shift.
    #[test]
    fn click_modifiers() {
        let model = open_model();
        let mut selection = TreeSelection::new();
        selection.click(&model, &"b", Modifiers(0));
        assert_eq!(selection.selected(), &["b"]);
        selection.click(&model, &"c", Modifiers(Modifiers::CONTROL));
        assert_eq!(selection.selected(), &["b", "c"]);
        selection.click(&model, &"b", Modifiers(Modifiers::CONTROL));
        assert_eq!(selection.selected(), &["c"]);
        selection.click(&model, &"d", Modifiers(0));
        selection.click(&model, &"c", Modifiers(Modifiers::SHIFT));
        assert_eq!(selection.selected(), &["d", "e", "c"]);
        selection.click(&model, &"a", Modifiers(Modifiers::SHIFT));
        assert_eq!(selection.selected(), &["a", "b", "d"]);
        assert_eq!(selection.anchor(), Some(&"d"));
        selection.click(&model, &"e", Modifiers(0));
        selection.click(
            &model,
            &"c",
            Modifiers(Modifiers::SHIFT | Modifiers::CONTROL),
        );
        assert_eq!(selection.selected(), &["e", "c"]);
    }

    /// Without an anchor a Shift click is a plain click.
    #[test]
    fn shift_without_anchor_selects_alone() {
        let model = open_model();
        let mut selection = TreeSelection::new();
        selection.click(&model, &"c", Modifiers(Modifiers::SHIFT));
        assert_eq!(selection.selected(), &["c"]);
    }

    /// Arrow keys open, close and walk the tree.
    #[test]
    fn navigation() {
        let model = open_model();
        assert_eq!(model.navigate(Some(0), TreeKey::Down, 5), TreeStep::Move(1));
        assert_eq!(model.navigate(Some(4), TreeKey::Down, 5), TreeStep::Move(4));
        assert_eq!(model.navigate(Some(0), TreeKey::Up, 5), TreeStep::Move(0));
        assert_eq!(
            model.navigate(Some(1), TreeKey::Left, 5),
            TreeStep::Collapse(1)
        );
        assert_eq!(model.navigate(Some(2), TreeKey::Left, 5), TreeStep::Move(1));
        assert_eq!(
            model.navigate(Some(0), TreeKey::Left, 5),
            TreeStep::Collapse(0)
        );
        assert_eq!(model.navigate(Some(2), TreeKey::Right, 5), TreeStep::Stay);
        assert_eq!(
            model.navigate(Some(1), TreeKey::Right, 5),
            TreeStep::Move(2)
        );
        assert_eq!(model.navigate(None, TreeKey::Down, 5), TreeStep::Move(0));
        assert_eq!(model.navigate(None, TreeKey::Up, 5), TreeStep::Move(4));
        assert_eq!(
            model.navigate(Some(0), TreeKey::PageDown, 3),
            TreeStep::Move(3)
        );
        assert_eq!(model.navigate(Some(4), TreeKey::Home, 3), TreeStep::Move(0));
        let closed = TreeModel::flatten(&["a"], children, &ExpandState::new());
        assert_eq!(
            closed.navigate(Some(0), TreeKey::Right, 5),
            TreeStep::Expand(0)
        );
        assert_eq!(
            TreeModel::<&str>::new().navigate(None, TreeKey::Down, 5),
            TreeStep::Stay
        );
    }

    /// Moving with Shift extends from the anchor and without it replaces.
    #[test]
    fn move_to_extends_with_shift() {
        let model = open_model();
        let mut selection = TreeSelection::new();
        selection.move_to(&model, 1, Modifiers(0));
        selection.move_to(&model, 3, Modifiers(Modifiers::SHIFT));
        assert_eq!(selection.selected(), &["b", "d", "e"]);
        selection.move_to(&model, 4, Modifiers(0));
        assert_eq!(selection.selected(), &["c"]);
        assert_eq!(selection.cursor(), Some(&"c"));
    }

    /// Select all and retain keep only what is visible.
    #[test]
    fn select_all_and_retain() {
        let model = open_model();
        let mut selection = TreeSelection::new();
        selection.select_all(&model);
        assert_eq!(selection.selected().len(), 5);
        let closed = TreeModel::flatten(&["a"], children, &ExpandState::new());
        selection.retain_visible(&closed);
        assert_eq!(selection.selected(), &["a"]);
    }
}
