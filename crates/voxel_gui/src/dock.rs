//! The dock tree: how the editor's panels are arranged in the window.
//!
//! A [`DockState`] is a binary tree. A *split* divides its room between two
//! children along an axis, in a ratio the sash between them changes; a *group*
//! is a set of panels sharing one place, shown as tabs with one active; the
//! single *central* node has no content and no background, it is the hole the
//! world is rendered through, and its rectangle is reported through a
//! [`Bounds`] cell. The tree is plain data: it is laid out, edited and written
//! to the per-user layout file without a window or a device. [`dock_view`]
//! (see the `dock_view` module) turns it into an element, and the messages
//! that element sends are applied back with [`DockState::apply`].
//!
//! Panels are named by [`PanelId`]. Closing a panel removes it from the tree
//! and remembers where it was, so reopening puts it back beside the panels it
//! shared a group with, or at the edge it was docked to.

use std::sync::Arc;

use crate::dock_format::{Json, parse};
use crate::geometry::{Axis, Rect, Size};
use crate::measured::{Bounds, bounds_cell};
use crate::split::{PaneSize, SplitHandle, resolve_sizes, split_state};
use crate::tabs::{TabsHandle, tabs_state};

/// The name of a panel.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PanelId(Arc<str>);

impl PanelId {
    /// A panel id from a name.
    pub fn new(name: &str) -> Self {
        Self(Arc::from(name))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for PanelId {
    /// A panel id from a name.
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl std::fmt::Display for PanelId {
    /// Writes the name.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The identity of a node of the tree, stable while the node lives.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NodeId(pub u32);

/// A side of a rectangle.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Edge {
    /// The left side.
    Left,
    /// The right side.
    Right,
    /// The top side.
    Top,
    /// The bottom side.
    Bottom,
}

impl Edge {
    /// The axis a split at this edge lays its children along.
    pub fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Top | Self::Bottom => Axis::Vertical,
        }
    }

    /// Whether a node docked at this edge comes first along the axis.
    pub fn leading(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }

    /// The name written in a layout file.
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// The edge a name stands for.
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// The share of a group that a panel docked to its edge takes.
pub const EDGE_SHARE: f32 = 0.5;
/// The share of the window or of the central node that a panel docked to its
/// edge takes.
pub const OUTER_SHARE: f32 = 0.25;
/// The least a split gives either side, as a share.
const RATIO_LIMIT: f32 = 0.02;

/// A node of the dock tree.
pub enum DockNode {
    /// Two children divided along an axis.
    Split {
        /// The node's identity.
        id: NodeId,
        /// The axis the children are laid out along: horizontal puts the first
        /// child left of the second.
        axis: Axis,
        /// The sizes of the two children as weights, shared with the sash that
        /// drags them.
        sizes: SplitHandle,
        /// The first (left or top) child.
        first: Box<DockNode>,
        /// The second (right or bottom) child.
        second: Box<DockNode>,
    },
    /// Panels sharing one place as tabs.
    Group {
        /// The node's identity.
        id: NodeId,
        /// The panels in tab order.
        panels: Vec<PanelId>,
        /// The position of the shown panel.
        active: usize,
    },
    /// The node with no content, through which the world shows.
    Central {
        /// The node's identity.
        id: NodeId,
    },
}

impl Clone for DockNode {
    /// Copies the tree; a copied split gets sizes of its own.
    fn clone(&self) -> Self {
        match self {
            Self::Split {
                id,
                axis,
                sizes,
                first,
                second,
            } => Self::Split {
                id: *id,
                axis: *axis,
                sizes: split_state(sizes.borrow().sizes.clone()),
                first: first.clone(),
                second: second.clone(),
            },
            Self::Group { id, panels, active } => Self::Group {
                id: *id,
                panels: panels.clone(),
                active: *active,
            },
            Self::Central { id } => Self::Central { id: *id },
        }
    }
}

impl std::fmt::Debug for DockNode {
    /// Writes the tree compactly.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Split {
                axis,
                sizes,
                first,
                second,
                ..
            } => formatter
                .debug_struct("Split")
                .field("axis", axis)
                .field("ratio", &split_ratio(sizes))
                .field("first", first)
                .field("second", second)
                .finish(),
            Self::Group { panels, active, .. } => formatter
                .debug_struct("Group")
                .field(
                    "panels",
                    &panels.iter().map(PanelId::as_str).collect::<Vec<_>>(),
                )
                .field("active", active)
                .finish(),
            Self::Central { .. } => formatter.write_str("Central"),
        }
    }
}

/// The share of a split's room that its first child has.
pub fn split_ratio(sizes: &SplitHandle) -> f32 {
    let state = sizes.borrow();
    match state.sizes.as_slice() {
        [PaneSize::Weight(first), PaneSize::Weight(second)] if first + second > 0.0 => {
            first / (first + second)
        }
        _ => 0.5,
    }
}

/// A split's sizes for a ratio of its first child.
fn ratio_sizes(ratio: f32) -> SplitHandle {
    let ratio = ratio.clamp(RATIO_LIMIT, 1.0 - RATIO_LIMIT);
    split_state(vec![PaneSize::Weight(ratio), PaneSize::Weight(1.0 - ratio)])
}

impl DockNode {
    /// The node's identity.
    pub fn id(&self) -> NodeId {
        match self {
            Self::Split { id, .. } | Self::Group { id, .. } | Self::Central { id } => *id,
        }
    }

    /// Appends the panels below this node in tab order, first child first.
    fn collect_panels(&self, out: &mut Vec<PanelId>) {
        match self {
            Self::Split { first, second, .. } => {
                first.collect_panels(out);
                second.collect_panels(out);
            }
            Self::Group { panels, .. } => out.extend(panels.iter().cloned()),
            Self::Central { .. } => {}
        }
    }

    /// The node below this one, or this one, with an identity.
    pub fn find(&self, target: NodeId) -> Option<&DockNode> {
        if self.id() == target {
            return Some(self);
        }
        match self {
            Self::Split { first, second, .. } => first.find(target).or_else(|| second.find(target)),
            _ => None,
        }
    }

    /// The node below this one, or this one, with an identity, to change.
    fn find_mut(&mut self, target: NodeId) -> Option<&mut DockNode> {
        if self.id() == target {
            return Some(self);
        }
        match self {
            Self::Split { first, second, .. } => match first.find_mut(target) {
                Some(found) => Some(found),
                None => second.find_mut(target),
            },
            _ => None,
        }
    }

    /// The group that holds a panel.
    fn group_of(&self, panel: &PanelId) -> Option<NodeId> {
        match self {
            Self::Split { first, second, .. } => {
                first.group_of(panel).or_else(|| second.group_of(panel))
            }
            Self::Group { id, panels, .. } => panels.contains(panel).then_some(*id),
            Self::Central { .. } => None,
        }
    }

    /// The first group in tree order.
    fn first_group(&self) -> Option<NodeId> {
        match self {
            Self::Split { first, second, .. } => {
                first.first_group().or_else(|| second.first_group())
            }
            Self::Group { id, .. } => Some(*id),
            Self::Central { .. } => None,
        }
    }

    /// Whether this node holds every panel given and, when asked, the central
    /// node.
    fn covers(&self, anchors: &[PanelId], central: bool) -> bool {
        anchors.iter().all(|anchor| self.group_of(anchor).is_some())
            && (!central || self.central_count() > 0)
    }

    /// The smallest node below this one, or this one, that covers the panels.
    fn lowest_covering(&self, anchors: &[PanelId], central: bool) -> Option<NodeId> {
        if !self.covers(anchors, central) {
            return None;
        }
        if let Self::Split { first, second, .. } = self
            && let Some(found) = first
                .lowest_covering(anchors, central)
                .or_else(|| second.lowest_covering(anchors, central))
        {
            return Some(found);
        }
        Some(self.id())
    }

    /// The identity of the central node below this one.
    fn central_id(&self) -> Option<NodeId> {
        match self {
            Self::Split { first, second, .. } => first.central_id().or_else(|| second.central_id()),
            Self::Central { id } => Some(*id),
            Self::Group { .. } => None,
        }
    }

    /// How many central nodes the tree holds.
    fn central_count(&self) -> usize {
        match self {
            Self::Split { first, second, .. } => first.central_count() + second.central_count(),
            Self::Central { .. } => 1,
            Self::Group { .. } => 0,
        }
    }
}

/// Where a closed panel goes when it is reopened.
#[derive(Clone, Debug, PartialEq)]
pub struct ReopenHint {
    /// The panels of the node that sat beside the place the panel had. The
    /// panel returns beside the smallest node that still holds them all.
    pub anchors: Vec<PanelId>,
    /// Whether that node held the central node.
    pub central: bool,
    /// Which side of that node the panel was docked to.
    pub edge: Edge,
    /// The share of the node the panel had.
    pub share: f32,
}

impl ReopenHint {
    /// The hint for a panel that was docked at `edge` of `sibling`.
    fn beside(sibling: &DockNode, edge: Edge, share: f32) -> Self {
        let mut anchors = Vec::new();
        sibling.collect_panels(&mut anchors);
        Self {
            anchors,
            central: sibling.central_count() > 0,
            edge,
            share,
        }
    }
}

/// A panel that is not shown, and where it used to be.
#[derive(Clone, Debug, PartialEq)]
pub struct ClosedPanel {
    /// The panel.
    pub panel: PanelId,
    /// The panels it shared a group with when it was closed.
    pub mates: Vec<PanelId>,
    /// Where its group was, if it was alone in it.
    pub hint: Option<ReopenHint>,
}

/// A place a panel can be docked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockTarget {
    /// Into a group as a tab, before the tab at `index`.
    Tabs {
        /// The group.
        group: NodeId,
        /// The position among its tabs.
        index: usize,
    },
    /// Beside a group or the central node, which is split.
    Beside {
        /// The group or the central node.
        node: NodeId,
        /// The side the panel is docked to.
        edge: Edge,
    },
    /// Along an edge of the whole dock area.
    Window(Edge),
}

/// What the dock view asks the host to do to its state.
#[derive(Clone, Debug, PartialEq)]
pub enum DockMsg {
    /// Shows a panel of a group.
    Activate(PanelId),
    /// Closes a panel.
    Close(PanelId),
    /// Docks a panel somewhere else.
    Move {
        /// The panel.
        panel: PanelId,
        /// Where it goes.
        target: DockTarget,
    },
    /// A sash drag ended; the layout changed and may be saved.
    Resized,
}

/// The least sizes of the places in the tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockLimits {
    /// The least size of a group.
    pub group: Size,
    /// The least size of the central node.
    pub central: Size,
}

impl Default for DockLimits {
    /// Groups of 140 by 80 and a central node of 160 by 120.
    fn default() -> Self {
        Self {
            group: Size::new(140.0, 80.0),
            central: Size::new(160.0, 120.0),
        }
    }
}

/// Where the parts of the tree landed in an area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockLayout {
    /// Each group and its rectangle, in tree order.
    pub groups: Vec<(NodeId, Rect)>,
    /// The rectangle of the central node.
    pub central: Rect,
    /// Each split and the line between its children.
    pub sashes: Vec<(NodeId, Rect)>,
}

/// Builds a layout: the root starts as the central node and is split up.
pub struct DockBuilder {
    /// The nodes; the first is the root.
    nodes: Vec<BuildNode>,
}

/// A node being built.
enum BuildNode {
    /// The central node.
    Central,
    /// A place nothing is docked at yet.
    Empty,
    /// Panels docked together.
    Group(Vec<PanelId>),
    /// A split, by the indices of its children.
    Split {
        /// The axis.
        axis: Axis,
        /// The share of the first child.
        ratio: f32,
        /// The first child.
        first: usize,
        /// The second child.
        second: usize,
    },
}

/// A node of a [`DockBuilder`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildId(usize);

impl DockBuilder {
    /// A builder holding only the central node.
    fn new() -> Self {
        Self {
            nodes: vec![BuildNode::Central],
        }
    }

    /// The node that fills the whole area.
    pub fn root(&self) -> BuildId {
        BuildId(0)
    }

    /// Splits a node, giving `share` of it to a new empty node at `edge`.
    /// Returns the new node and the node that keeps what was there. The id
    /// given now names the split.
    pub fn split(&mut self, node: BuildId, edge: Edge, share: f32) -> (BuildId, BuildId) {
        let side = self.nodes.len();
        let rest = side + 1;
        let old = std::mem::replace(&mut self.nodes[node.0], BuildNode::Empty);
        self.nodes.push(BuildNode::Empty);
        self.nodes.push(old);
        let (first, second, ratio) = if edge.leading() {
            (side, rest, share)
        } else {
            (rest, side, 1.0 - share)
        };
        self.nodes[node.0] = BuildNode::Split {
            axis: edge.axis(),
            ratio,
            first,
            second,
        };
        (BuildId(side), BuildId(rest))
    }

    /// Docks a panel in an empty node or a group.
    pub fn dock(&mut self, node: BuildId, panel: &str) {
        let panel = PanelId::new(panel);
        match &mut self.nodes[node.0] {
            slot @ BuildNode::Empty => *slot = BuildNode::Group(vec![panel]),
            BuildNode::Group(panels) => panels.push(panel),
            BuildNode::Central | BuildNode::Split { .. } => {}
        }
    }
}

/// The layout of the editor: the hierarchy and the project on the left, the
/// inspector on the right, the console, animation and profiler tabbed along
/// the bottom, and the central node in the middle.
///
/// The bottom takes 0.24 of the height, the right 0.25 of what is left of the
/// width, the left 0.20 of what is then left, and the project 0.45 of the left
/// column's height.
pub fn editor_layout(builder: &mut DockBuilder) {
    let (bottom, rest) = builder.split(builder.root(), Edge::Bottom, 0.24);
    let (right, rest) = builder.split(rest, Edge::Right, 0.25);
    let (left, _central) = builder.split(rest, Edge::Left, 0.20);
    let (project, hierarchy) = builder.split(left, Edge::Bottom, 0.45);
    builder.dock(hierarchy, "Hierarchy");
    builder.dock(project, "Project");
    builder.dock(right, "Inspector");
    builder.dock(bottom, "Console");
    builder.dock(bottom, "Animation");
    builder.dock(bottom, "Profiler");
}

/// Why a layout could not be read.
#[derive(Clone, Debug, PartialEq)]
pub enum DockError {
    /// The text is not JSON.
    Syntax(String),
    /// The file is of another version.
    Version {
        /// The version in the file, as written, or `none`.
        found: String,
        /// The version this program reads.
        required: u32,
    },
    /// The JSON is not a dock layout.
    Layout(String),
}

impl std::fmt::Display for DockError {
    /// Describes the problem, naming both versions for a mismatch.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(what) => write!(formatter, "the dock layout is not valid JSON: {what}"),
            Self::Version { found, required } => write!(
                formatter,
                "the dock layout is version {found}, this program reads version {required}"
            ),
            Self::Layout(what) => write!(formatter, "the dock layout is invalid: {what}"),
        }
    }
}

impl std::error::Error for DockError {}

/// The version of the layout file this program reads and writes.
pub const LAYOUT_VERSION: u32 = 1;
/// The format name written in a layout file.
const FORMAT: &str = "voxel-dock";

/// The arrangement of the editor's panels.
#[derive(Clone, Debug)]
pub struct DockState {
    /// The root of the tree.
    root: DockNode,
    /// The identity the next node gets.
    next_id: u32,
    /// The panels that are not shown.
    closed: Vec<ClosedPanel>,
    /// Where the central node was last painted.
    central: Bounds,
    /// The least sizes.
    limits: DockLimits,
    /// The scroll state of each group's tab bar, by node identity.
    tab_states: std::cell::RefCell<std::collections::HashMap<u32, TabsHandle>>,
}

impl DockState {
    /// A state arranged by a builder.
    pub fn from_builder(build: impl FnOnce(&mut DockBuilder)) -> Self {
        let mut state = Self {
            root: DockNode::Central { id: NodeId(0) },
            next_id: 1,
            closed: Vec::new(),
            central: bounds_cell(),
            limits: DockLimits::default(),
            tab_states: std::cell::RefCell::default(),
        };
        state.reset(build);
        state
    }

    /// The layout of the editor, [`editor_layout`].
    pub fn editor_default() -> Self {
        Self::from_builder(editor_layout)
    }

    /// Replaces the arrangement with one a builder makes, showing every panel
    /// it docks and forgetting closed panels.
    pub fn reset(&mut self, build: impl FnOnce(&mut DockBuilder)) {
        let mut builder = DockBuilder::new();
        build(&mut builder);
        self.closed.clear();
        self.next_id = 1;
        let root = self
            .realize(&builder, 0)
            .unwrap_or(DockNode::Central { id: NodeId(0) });
        self.root = root;
    }

    /// Makes the node a builder node stands for, dropping empty places.
    fn realize(&mut self, builder: &DockBuilder, index: usize) -> Option<DockNode> {
        match &builder.nodes[index] {
            BuildNode::Central => Some(DockNode::Central { id: self.fresh() }),
            BuildNode::Empty => None,
            BuildNode::Group(panels) => Some(DockNode::Group {
                id: self.fresh(),
                panels: panels.clone(),
                active: 0,
            }),
            BuildNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (axis, ratio, first, second) = (*axis, *ratio, *first, *second);
                let first = self.realize(builder, first);
                let second = self.realize(builder, second);
                match (first, second) {
                    (Some(first), Some(second)) => Some(DockNode::Split {
                        id: self.fresh(),
                        axis,
                        sizes: ratio_sizes(ratio),
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    (only, None) | (None, only) => only,
                }
            }
        }
    }

    /// A node identity not used before.
    fn fresh(&mut self) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        id
    }

    /// The root of the tree.
    pub fn root(&self) -> &DockNode {
        &self.root
    }

    /// The least sizes.
    pub fn limits(&self) -> DockLimits {
        self.limits
    }

    /// Sets the least sizes.
    pub fn set_limits(&mut self, limits: DockLimits) {
        self.limits = limits;
    }

    /// The scroll state of a group's tab bar, made on first use and dropped
    /// with the group.
    pub fn tabs_handle(&self, group: NodeId) -> TabsHandle {
        let mut states = self.tab_states.borrow_mut();
        states.entry(group.0).or_insert_with(tabs_state).clone()
    }

    /// Forgets the tab bar states of groups that no longer exist.
    pub fn prune_tab_states(&self) {
        self.tab_states
            .borrow_mut()
            .retain(|id, _| self.root.find(NodeId(*id)).is_some());
    }

    /// The identity of the central node.
    pub fn central_id(&self) -> NodeId {
        self.root.central_id().unwrap_or(NodeId(0))
    }

    /// The cell the central node writes its rectangle to as it is painted.
    pub fn central_bounds(&self) -> Bounds {
        self.central.clone()
    }

    /// Where the central node was last painted.
    pub fn central_rect(&self) -> Rect {
        self.central.get()
    }

    /// The shown panels in tab order, left to right and top to bottom.
    pub fn panels(&self) -> Vec<PanelId> {
        let mut panels = Vec::new();
        self.root.collect_panels(&mut panels);
        panels
    }

    /// The panels that are not shown, in the order they were closed.
    pub fn closed(&self) -> &[ClosedPanel] {
        &self.closed
    }

    /// Whether a panel is shown.
    pub fn is_visible(&self, panel: &PanelId) -> bool {
        self.root.group_of(panel).is_some()
    }

    /// The group that holds a panel.
    pub fn group_of(&self, panel: &PanelId) -> Option<NodeId> {
        self.root.group_of(panel)
    }

    /// The panels of a group and the position of the shown one.
    pub fn group(&self, group: NodeId) -> Option<(&[PanelId], usize)> {
        match self.root.find(group)? {
            DockNode::Group { panels, active, .. } => Some((panels, *active)),
            _ => None,
        }
    }

    /// The panel a group shows.
    pub fn active_panel(&self, group: NodeId) -> Option<&PanelId> {
        let (panels, active) = self.group(group)?;
        panels.get(active)
    }

    /// Applies a message of the dock view; true when the arrangement changed
    /// and is worth saving.
    pub fn apply(&mut self, message: &DockMsg) -> bool {
        match message {
            DockMsg::Activate(panel) => self.activate(panel),
            DockMsg::Close(panel) => self.close(panel),
            DockMsg::Move { panel, target } => self.move_panel(panel, *target),
            DockMsg::Resized => true,
        }
    }

    /// Shows a panel as the active tab of its group; true when it changed.
    pub fn activate(&mut self, panel: &PanelId) -> bool {
        let Some(group) = self.root.group_of(panel) else {
            return false;
        };
        match self.root.find_mut(group) {
            Some(DockNode::Group { panels, active, .. }) => {
                let position = panels.iter().position(|candidate| candidate == panel);
                match position {
                    Some(position) if position != *active => {
                        *active = position;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Shows or hides a panel; true when that changed anything.
    pub fn set_visible(&mut self, panel: &PanelId, visible: bool) -> bool {
        if visible {
            self.reopen(panel)
        } else {
            self.close(panel)
        }
    }

    /// Shows a hidden panel and hides a shown one.
    pub fn toggle(&mut self, panel: &PanelId) -> bool {
        let visible = self.is_visible(panel);
        self.set_visible(panel, !visible)
    }

    /// Takes a panel out of the tree, collapsing a group it leaves empty into
    /// its sibling. Returns what was learned about where it was.
    fn detach(&mut self, panel: &PanelId) -> Option<(Vec<PanelId>, Option<ReopenHint>)> {
        let placeholder = DockNode::Central { id: NodeId(0) };
        let root = std::mem::replace(&mut self.root, placeholder);
        let (root, found) = detach(root, panel);
        self.root = root.unwrap_or(DockNode::Central { id: NodeId(0) });
        found
    }

    /// Hides a panel, remembering where it was; true when it was shown.
    pub fn close(&mut self, panel: &PanelId) -> bool {
        match self.detach(panel) {
            Some((mates, hint)) => {
                self.closed.retain(|closed| &closed.panel != panel);
                self.closed.push(ClosedPanel {
                    panel: panel.clone(),
                    mates,
                    hint,
                });
                true
            }
            None => false,
        }
    }

    /// Shows a closed panel where it was; true when it was closed.
    pub fn reopen(&mut self, panel: &PanelId) -> bool {
        let Some(position) = self.closed.iter().position(|closed| &closed.panel == panel) else {
            return false;
        };
        let closed = self.closed.remove(position);
        let mate_group = closed
            .mates
            .iter()
            .find_map(|mate| self.root.group_of(mate));
        if let Some(group) = mate_group {
            return self.insert_tab(group, usize::MAX, panel);
        }
        if let Some(hint) = &closed.hint {
            let present: Vec<PanelId> = hint
                .anchors
                .iter()
                .filter(|anchor| self.root.group_of(anchor).is_some())
                .cloned()
                .collect();
            if (!present.is_empty() || hint.central)
                && let Some(node) = self.root.lowest_covering(&present, hint.central)
                && self.insert_beside(node, hint.edge, hint.share, panel)
            {
                return true;
            }
        }
        match self.root.first_group() {
            Some(group) => self.insert_tab(group, usize::MAX, panel),
            None => {
                let root = self.root.id();
                self.insert_beside(root, Edge::Right, OUTER_SHARE, panel)
            }
        }
    }

    /// Inserts a panel as a tab of a group and makes it the active one.
    fn insert_tab(&mut self, group: NodeId, index: usize, panel: &PanelId) -> bool {
        match self.root.find_mut(group) {
            Some(DockNode::Group { panels, active, .. }) => {
                let at = index.min(panels.len());
                panels.insert(at, panel.clone());
                *active = at;
                true
            }
            _ => false,
        }
    }

    /// Splits a node, docking a panel in a new group at one of its edges.
    fn insert_beside(&mut self, node: NodeId, edge: Edge, share: f32, panel: &PanelId) -> bool {
        let group_id = self.fresh();
        let split_id = self.fresh();
        let Some(target) = self.root.find_mut(node) else {
            return false;
        };
        let old = std::mem::replace(target, DockNode::Central { id: NodeId(0) });
        let group = DockNode::Group {
            id: group_id,
            panels: vec![panel.clone()],
            active: 0,
        };
        let (first, second, ratio) = if edge.leading() {
            (group, old, share)
        } else {
            (old, group, 1.0 - share)
        };
        *target = DockNode::Split {
            id: split_id,
            axis: edge.axis(),
            sizes: ratio_sizes(ratio),
            first: Box::new(first),
            second: Box::new(second),
        };
        true
    }

    /// Docks a shown panel at a target; true when the tree changed. A panel
    /// that is alone in its group stays when it is dropped on that group.
    pub fn move_panel(&mut self, panel: &PanelId, target: DockTarget) -> bool {
        let Some(source) = self.root.group_of(panel) else {
            return false;
        };
        let Some((panels, _)) = self.group(source) else {
            return false;
        };
        let position = panels.iter().position(|candidate| candidate == panel);
        let alone = panels.len() == 1;
        let target_node = match target {
            DockTarget::Tabs { group, .. } => group,
            DockTarget::Beside { node, .. } => node,
            DockTarget::Window(_) => self.root.id(),
        };
        if alone && target_node == source {
            return false;
        }
        match self.root.find(target_node) {
            Some(DockNode::Group { .. }) => {}
            Some(DockNode::Central { .. }) if !matches!(target, DockTarget::Tabs { .. }) => {}
            Some(_) if matches!(target, DockTarget::Window(_)) => {}
            _ => return false,
        }
        let before = self.root.clone();
        let _ = self.detach(panel);
        let moved = self.insert_at(panel, target, position, source);
        if !moved {
            self.root = before;
        }
        moved
    }

    /// Docks a panel at a target; `from` is the position and group the panel
    /// was taken from, so that moving right within one group lands where the
    /// drop showed.
    fn insert_at(
        &mut self,
        panel: &PanelId,
        target: DockTarget,
        position: Option<usize>,
        source: NodeId,
    ) -> bool {
        match target {
            DockTarget::Tabs { group, index } => {
                let index = match position {
                    Some(from) if group == source && index > from => index - 1,
                    _ => index,
                };
                self.insert_tab(group, index, panel)
            }
            DockTarget::Beside { node, edge } => {
                let share = match self.root.find(node) {
                    Some(DockNode::Central { .. }) => OUTER_SHARE,
                    _ => EDGE_SHARE,
                };
                self.insert_beside(node, edge, share, panel)
            }
            DockTarget::Window(edge) => {
                let root = self.root.id();
                self.insert_beside(root, edge, OUTER_SHARE, panel)
            }
        }
    }

    /// Shows a closed panel at a target instead of where it was; true when it
    /// was closed and the target exists.
    pub fn place_closed(&mut self, panel: &PanelId, target: DockTarget) -> bool {
        let Some(position) = self.closed.iter().position(|closed| &closed.panel == panel) else {
            return false;
        };
        let closed = self.closed.remove(position);
        if self.insert_at(panel, target, None, NodeId(0)) {
            return true;
        }
        self.closed.insert(position, closed);
        false
    }

    /// Makes the state agree with the panels the program has: panels it no
    /// longer has are dropped, and panels it has that the layout lacks are
    /// added as closed panels.
    pub fn reconcile(&mut self, known: &[PanelId]) {
        for panel in self.panels() {
            if !known.contains(&panel) {
                let _ = self.detach(&panel);
            }
        }
        self.closed.retain(|closed| known.contains(&closed.panel));
        for closed in &mut self.closed {
            closed.mates.retain(|mate| known.contains(mate));
        }
        let shown = self.panels();
        for panel in known {
            if !shown.contains(panel) && !self.closed.iter().any(|closed| &closed.panel == panel) {
                self.closed.push(ClosedPanel {
                    panel: panel.clone(),
                    mates: Vec::new(),
                    hint: None,
                });
            }
        }
    }

    /// The least length of a node along an axis, with `line` between children.
    pub fn min_length(&self, node: &DockNode, axis: Axis, line: f32) -> f32 {
        match node {
            DockNode::Group { .. } => self.limits.group.along(axis),
            DockNode::Central { .. } => self.limits.central.along(axis),
            DockNode::Split {
                axis: own,
                first,
                second,
                ..
            } => {
                let a = self.min_length(first, axis, line);
                let b = self.min_length(second, axis, line);
                if *own == axis { a + b + line } else { a.max(b) }
            }
        }
    }

    /// Where every part of the tree lands in an area, `line` being the width
    /// of the sash between two children.
    pub fn layout(&self, area: Rect, line: f32) -> DockLayout {
        let mut layout = DockLayout::default();
        self.layout_node(&self.root, area, line, &mut layout);
        layout
    }

    /// Lays one node out into a rectangle.
    fn layout_node(&self, node: &DockNode, area: Rect, line: f32, layout: &mut DockLayout) {
        match node {
            DockNode::Group { id, .. } => layout.groups.push((*id, area)),
            DockNode::Central { .. } => layout.central = area,
            DockNode::Split {
                id,
                axis,
                sizes,
                first,
                second,
            } => {
                let minimums = [
                    self.min_length(first, *axis, line),
                    self.min_length(second, *axis, line),
                ];
                let room = (area.size.along(*axis) - line).max(0.0);
                let resolved = resolve_sizes(&sizes.borrow().sizes, &minimums, room);
                let across = area.size.across(*axis);
                let (a, b) = (resolved[0], resolved[1]);
                let (first_area, gap, second_area) = match axis {
                    Axis::Horizontal => (
                        Rect::from_xywh(area.left(), area.top(), a, across),
                        Rect::from_xywh(area.left() + a, area.top(), line, across),
                        Rect::from_xywh(area.left() + a + line, area.top(), b, across),
                    ),
                    Axis::Vertical => (
                        Rect::from_xywh(area.left(), area.top(), across, a),
                        Rect::from_xywh(area.left(), area.top() + a, across, line),
                        Rect::from_xywh(area.left(), area.top() + a + line, across, b),
                    ),
                };
                layout.sashes.push((*id, gap));
                self.layout_node(first, first_area, line, layout);
                self.layout_node(second, second_area, line, layout);
            }
        }
    }

    /// The layout as JSON text for the per-user layout file.
    pub fn to_json(&self) -> String {
        let closed = self
            .closed
            .iter()
            .map(|closed| {
                let mut pairs = vec![
                    ("panel", Json::string(closed.panel.as_str())),
                    (
                        "mates",
                        Json::Array(
                            closed
                                .mates
                                .iter()
                                .map(|mate| Json::string(mate.as_str()))
                                .collect(),
                        ),
                    ),
                ];
                if let Some(hint) = &closed.hint {
                    pairs.push((
                        "hint",
                        Json::object(vec![
                            (
                                "anchors",
                                Json::Array(
                                    hint.anchors
                                        .iter()
                                        .map(|anchor| Json::string(anchor.as_str()))
                                        .collect(),
                                ),
                            ),
                            ("central", Json::Bool(hint.central)),
                            ("edge", Json::string(hint.edge.name())),
                            ("share", Json::Number(f64::from(hint.share))),
                        ]),
                    ));
                }
                Json::object(pairs)
            })
            .collect();
        Json::object(vec![
            ("format", Json::string(FORMAT)),
            ("version", Json::Number(f64::from(LAYOUT_VERSION))),
            ("root", node_json(&self.root)),
            ("closed", Json::Array(closed)),
        ])
        .write()
    }

    /// Reads a layout written by [`DockState::to_json`], refusing another
    /// version, a file that is not a layout, and a tree without exactly one
    /// central node or with a panel twice.
    pub fn from_json(text: &str) -> Result<Self, DockError> {
        let json = parse(text).map_err(DockError::Syntax)?;
        if json.get("format").and_then(Json::as_str) != Some(FORMAT) {
            return Err(DockError::Layout(format!("the format is not {FORMAT}")));
        }
        let version = json.get("version").and_then(Json::as_f64);
        if version != Some(f64::from(LAYOUT_VERSION)) {
            return Err(DockError::Version {
                found: version.map_or_else(|| "none".to_owned(), |found| found.to_string()),
                required: LAYOUT_VERSION,
            });
        }
        let root = json
            .get("root")
            .ok_or_else(|| DockError::Layout("there is no root".to_owned()))?;
        let mut state = Self::from_builder(|_| {});
        state.next_id = 1;
        let root = read_node(&mut state, root)?.ok_or_else(|| {
            DockError::Layout("the root holds no panels and no central node".to_owned())
        })?;
        if root.central_count() != 1 {
            return Err(DockError::Layout(format!(
                "there must be exactly one central node, found {}",
                root.central_count()
            )));
        }
        let mut panels = Vec::new();
        root.collect_panels(&mut panels);
        for (index, panel) in panels.iter().enumerate() {
            if panels[..index].contains(panel) {
                return Err(DockError::Layout(format!("panel {panel} is docked twice")));
            }
        }
        state.root = root;
        state.closed = read_closed(&json, &panels)?;
        Ok(state)
    }
}

/// Removes a panel from a subtree. Returns what remains of the subtree, if
/// anything, and, when the panel was found, the panels it shared a group with
/// and where its group was if it was alone.
#[expect(
    clippy::type_complexity,
    reason = "a node and the facts about the panel found in it"
)]
fn detach(
    node: DockNode,
    panel: &PanelId,
) -> (Option<DockNode>, Option<(Vec<PanelId>, Option<ReopenHint>)>) {
    match node {
        DockNode::Central { .. } => (Some(node), None),
        DockNode::Group {
            id,
            mut panels,
            mut active,
        } => {
            let Some(position) = panels.iter().position(|candidate| candidate == panel) else {
                return (Some(DockNode::Group { id, panels, active }), None);
            };
            panels.remove(position);
            if panels.is_empty() {
                return (None, Some((Vec::new(), None)));
            }
            if active > position || active >= panels.len() {
                active = active.saturating_sub(1).min(panels.len() - 1);
            }
            let mates = panels.clone();
            (
                Some(DockNode::Group { id, panels, active }),
                Some((mates, None)),
            )
        }
        DockNode::Split {
            id,
            axis,
            sizes,
            first,
            second,
        } => {
            let ratio = split_ratio(&sizes);
            let (first_node, found) = detach(*first, panel);
            if let Some((mates, carried)) = found {
                return match first_node {
                    Some(first) => (
                        Some(DockNode::Split {
                            id,
                            axis,
                            sizes,
                            first: Box::new(first),
                            second,
                        }),
                        Some((mates, carried)),
                    ),
                    None => {
                        let _ = carried;
                        let edge = if axis == Axis::Horizontal {
                            Edge::Left
                        } else {
                            Edge::Top
                        };
                        let hint = ReopenHint::beside(&second, edge, ratio);
                        (Some(*second), Some((mates, Some(hint))))
                    }
                };
            }
            let first =
                first_node.map_or_else(|| Box::new(DockNode::Central { id: NodeId(0) }), Box::new);
            let (second_node, found) = detach(*second, panel);
            if let Some((mates, carried)) = found {
                return match second_node {
                    Some(second) => (
                        Some(DockNode::Split {
                            id,
                            axis,
                            sizes,
                            first,
                            second: Box::new(second),
                        }),
                        Some((mates, carried)),
                    ),
                    None => {
                        let _ = carried;
                        let edge = if axis == Axis::Horizontal {
                            Edge::Right
                        } else {
                            Edge::Bottom
                        };
                        let hint = ReopenHint::beside(&first, edge, 1.0 - ratio);
                        (Some(*first), Some((mates, Some(hint))))
                    }
                };
            }
            let second =
                second_node.map_or_else(|| Box::new(DockNode::Central { id: NodeId(0) }), Box::new);
            (
                Some(DockNode::Split {
                    id,
                    axis,
                    sizes,
                    first,
                    second,
                }),
                None,
            )
        }
    }
}

/// A node as JSON.
fn node_json(node: &DockNode) -> Json {
    match node {
        DockNode::Central { .. } => Json::object(vec![("type", Json::string("central"))]),
        DockNode::Group { panels, active, .. } => Json::object(vec![
            ("type", Json::string("tabs")),
            (
                "panels",
                Json::Array(
                    panels
                        .iter()
                        .map(|panel| Json::string(panel.as_str()))
                        .collect(),
                ),
            ),
            ("active", Json::Number(*active as f64)),
        ]),
        DockNode::Split {
            axis,
            sizes,
            first,
            second,
            ..
        } => Json::object(vec![
            ("type", Json::string("split")),
            (
                "axis",
                Json::string(match axis {
                    Axis::Horizontal => "horizontal",
                    Axis::Vertical => "vertical",
                }),
            ),
            ("ratio", Json::Number(f64::from(split_ratio(sizes)))),
            ("first", node_json(first)),
            ("second", node_json(second)),
        ]),
    }
}

/// Reads a node from JSON; a group without panels reads as nothing.
fn read_node(state: &mut DockState, json: &Json) -> Result<Option<DockNode>, DockError> {
    let kind = json
        .get("type")
        .and_then(Json::as_str)
        .ok_or_else(|| DockError::Layout("a node has no type".to_owned()))?;
    match kind {
        "central" => Ok(Some(DockNode::Central { id: state.fresh() })),
        "tabs" => {
            let panels: Vec<PanelId> = json
                .get("panels")
                .and_then(Json::as_array)
                .ok_or_else(|| DockError::Layout("a tabs node has no panels".to_owned()))?
                .iter()
                .filter_map(Json::as_str)
                .map(PanelId::new)
                .collect();
            if panels.is_empty() {
                return Ok(None);
            }
            let active = json
                .get("active")
                .and_then(Json::as_f64)
                .map_or(0, |active| active.max(0.0) as usize)
                .min(panels.len() - 1);
            Ok(Some(DockNode::Group {
                id: state.fresh(),
                panels,
                active,
            }))
        }
        "split" => {
            let axis = match json.get("axis").and_then(Json::as_str) {
                Some("horizontal") => Axis::Horizontal,
                Some("vertical") => Axis::Vertical,
                other => {
                    return Err(DockError::Layout(format!("a split has the axis {other:?}")));
                }
            };
            let ratio = json
                .get("ratio")
                .and_then(Json::as_f64)
                .filter(|ratio| ratio.is_finite())
                .ok_or_else(|| DockError::Layout("a split has no ratio".to_owned()))?
                as f32;
            let first = json
                .get("first")
                .ok_or_else(|| DockError::Layout("a split has no first child".to_owned()))?;
            let second = json
                .get("second")
                .ok_or_else(|| DockError::Layout("a split has no second child".to_owned()))?;
            let first = read_node(state, first)?;
            let second = read_node(state, second)?;
            Ok(match (first, second) {
                (Some(first), Some(second)) => Some(DockNode::Split {
                    id: state.fresh(),
                    axis,
                    sizes: ratio_sizes(ratio),
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (only, None) | (None, only) => only,
            })
        }
        other => Err(DockError::Layout(format!("a node has the type {other:?}"))),
    }
}

/// Reads the closed panels, refusing one that is also shown.
fn read_closed(json: &Json, shown: &[PanelId]) -> Result<Vec<ClosedPanel>, DockError> {
    let Some(items) = json.get("closed").and_then(Json::as_array) else {
        return Ok(Vec::new());
    };
    let mut closed = Vec::new();
    for item in items {
        let panel = item
            .get("panel")
            .and_then(Json::as_str)
            .map(PanelId::new)
            .ok_or_else(|| DockError::Layout("a closed panel has no name".to_owned()))?;
        if shown.contains(&panel) {
            return Err(DockError::Layout(format!(
                "panel {panel} is both shown and closed"
            )));
        }
        let mates = item
            .get("mates")
            .and_then(Json::as_array)
            .map(|mates| {
                mates
                    .iter()
                    .filter_map(Json::as_str)
                    .map(PanelId::new)
                    .collect()
            })
            .unwrap_or_default();
        let hint = item.get("hint").and_then(|hint| {
            Some(ReopenHint {
                anchors: hint
                    .get("anchors")?
                    .as_array()?
                    .iter()
                    .filter_map(Json::as_str)
                    .map(PanelId::new)
                    .collect(),
                central: matches!(hint.get("central"), Some(Json::Bool(true))),
                edge: Edge::from_name(hint.get("edge")?.as_str()?)?,
                share: hint.get("share")?.as_f64()? as f32,
            })
        });
        closed.push(ClosedPanel { panel, mates, hint });
    }
    Ok(closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel id.
    fn id(name: &str) -> PanelId {
        PanelId::new(name)
    }

    /// The area the layout tests use.
    fn area() -> Rect {
        Rect::from_xywh(0.0, 0.0, 1001.0, 701.0)
    }

    /// The rectangle of the group that holds a panel.
    fn rect_of(state: &DockState, layout: &DockLayout, name: &str) -> Rect {
        let group = state.group_of(&id(name));
        layout
            .groups
            .iter()
            .find(|(candidate, _)| Some(*candidate) == group)
            .map(|(_, rect)| *rect)
            .unwrap_or_default()
    }

    /// The default layout has the editor's ratios of the C++ dock builder.
    #[test]
    fn default_layout_matches_the_editor() {
        let state = DockState::editor_default();
        let layout = state.layout(area(), 1.0);
        let bottom = rect_of(&state, &layout, "Console");
        assert_eq!(bottom, rect_of(&state, &layout, "Profiler"));
        assert_eq!(bottom.left(), 0.0);
        assert_eq!(bottom.width(), 1001.0);
        assert!((bottom.height() - 0.24 * 700.0).abs() < 0.01, "{bottom:?}");
        let right = rect_of(&state, &layout, "Inspector");
        let above = 700.0 - bottom.height();
        assert!((right.height() - above).abs() < 0.01);
        assert!((right.width() - 0.25 * 1000.0).abs() < 0.01, "{right:?}");
        let left = rect_of(&state, &layout, "Hierarchy");
        let central_row = 1000.0 - right.width();
        assert!(
            (left.width() - 0.20 * (central_row - 1.0)).abs() < 0.01,
            "{left:?}"
        );
        let project = rect_of(&state, &layout, "Project");
        let column = left.height() + project.height() + 1.0;
        assert!(
            (project.height() - 0.45 * (column - 1.0)).abs() < 0.01,
            "{project:?}"
        );
        assert!(left.top() < project.top());
        assert_eq!(layout.central.top(), 0.0);
        assert!(layout.central.left() > left.right());
        assert!(layout.central.right() < right.left());
        assert!(layout.central.bottom() < bottom.top());
        assert_eq!(
            state
                .panels()
                .iter()
                .map(PanelId::as_str)
                .collect::<Vec<_>>(),
            [
                "Hierarchy",
                "Project",
                "Inspector",
                "Console",
                "Animation",
                "Profiler"
            ]
        );
        assert_eq!(
            state.active_panel(state.group_of(&id("Console")).unwrap_or(NodeId(0))),
            Some(&id("Console"))
        );
    }

    /// A group never shrinks below its limit when the area is small.
    #[test]
    fn minimum_sizes_hold() {
        let state = DockState::editor_default();
        let layout = state.layout(Rect::from_xywh(0.0, 0.0, 700.0, 450.0), 1.0);
        for (_, rect) in &layout.groups {
            assert!(
                rect.width() >= 140.0 - 0.01 && rect.height() >= 80.0 - 0.01,
                "{rect:?}"
            );
        }
        assert!(layout.central.width() >= 160.0 - 0.01);
        assert!(layout.central.height() >= 120.0 - 0.01);
    }

    /// Closing a panel of a group keeps the others; closing the last one
    /// collapses the group into its sibling.
    #[test]
    fn closing_collapses_empty_groups() {
        let mut state = DockState::editor_default();
        assert!(state.close(&id("Animation")));
        assert!(!state.is_visible(&id("Animation")));
        assert_eq!(state.closed().len(), 1);
        assert!(!state.close(&id("Animation")));
        assert!(state.close(&id("Inspector")));
        let layout = state.layout(area(), 1.0);
        assert_eq!(layout.groups.len(), 3);
        assert!(layout.central.right() > 990.0, "{:?}", layout.central);
    }

    /// Reopening a panel puts it back with its group mates, or at the edge it
    /// was docked to when the group is gone.
    #[test]
    fn reopen_restores_the_place() {
        let mut state = DockState::editor_default();
        let layout = state.layout(area(), 1.0);
        let before = rect_of(&state, &layout, "Inspector");
        state.close(&id("Animation"));
        assert!(state.reopen(&id("Animation")));
        assert_eq!(
            state.group_of(&id("Animation")),
            state.group_of(&id("Console"))
        );
        assert_eq!(
            state.active_panel(state.group_of(&id("Animation")).unwrap_or(NodeId(0))),
            Some(&id("Animation"))
        );

        state.close(&id("Inspector"));
        assert!(state.is_visible(&id("Console")));
        assert!(state.set_visible(&id("Inspector"), true));
        let layout = state.layout(area(), 1.0);
        let after = rect_of(&state, &layout, "Inspector");
        assert!(after.left() > layout.central.right(), "{after:?}");
        assert!(
            (after.width() - before.width()).abs() < 2.0,
            "{after:?} {before:?}"
        );
        assert!(!state.reopen(&id("Inspector")));
    }

    /// Dropping on a group's centre makes a tab at the index; reordering
    /// within a group accounts for the panel taken out.
    #[test]
    fn tabs_move_and_reorder() {
        let mut state = DockState::editor_default();
        let hierarchy = state.group_of(&id("Hierarchy")).unwrap_or(NodeId(0));
        assert!(state.move_panel(
            &id("Console"),
            DockTarget::Tabs {
                group: hierarchy,
                index: 0
            }
        ));
        let (panels, active) = state.group(hierarchy).unwrap_or((&[], 0));
        assert_eq!(panels, [id("Console"), id("Hierarchy")]);
        assert_eq!(active, 0);
        assert!(state.move_panel(
            &id("Console"),
            DockTarget::Tabs {
                group: hierarchy,
                index: 2
            }
        ));
        let (panels, _) = state.group(hierarchy).unwrap_or((&[], 0));
        assert_eq!(panels, [id("Hierarchy"), id("Console")]);
        assert!(state.move_panel(
            &id("Profiler"),
            DockTarget::Tabs {
                group: hierarchy,
                index: 1
            }
        ));
        let (panels, _) = state.group(hierarchy).unwrap_or((&[], 0));
        assert_eq!(panels, [id("Hierarchy"), id("Profiler"), id("Console")]);
    }

    /// Dropping on an edge splits the target and a lone panel dropped on its
    /// own group does nothing.
    #[test]
    fn edge_drops_split() {
        let mut state = DockState::editor_default();
        let inspector = state.group_of(&id("Inspector")).unwrap_or(NodeId(0));
        assert!(!state.move_panel(
            &id("Inspector"),
            DockTarget::Beside {
                node: inspector,
                edge: Edge::Left
            }
        ));
        assert!(!state.move_panel(
            &id("Inspector"),
            DockTarget::Tabs {
                group: inspector,
                index: 0
            }
        ));
        assert!(state.move_panel(
            &id("Project"),
            DockTarget::Beside {
                node: inspector,
                edge: Edge::Bottom
            }
        ));
        let layout = state.layout(area(), 1.0);
        let top = rect_of(&state, &layout, "Inspector");
        let low = rect_of(&state, &layout, "Project");
        assert!(top.bottom() <= low.top());
        assert!((top.height() - low.height()).abs() < 1.0);
        assert_eq!(top.left(), low.left());
        assert_eq!(layout.groups.len(), 4);
    }

    /// Docking to the window edge and to the central node.
    #[test]
    fn window_and_central_drops() {
        let mut state = DockState::editor_default();
        assert!(state.move_panel(&id("Project"), DockTarget::Window(Edge::Right)));
        let layout = state.layout(area(), 1.0);
        let project = rect_of(&state, &layout, "Project");
        assert!((project.width() - 250.0).abs() < 1.0, "{project:?}");
        assert_eq!(project.top(), 0.0);
        assert_eq!(project.height(), 701.0);
        let mut central_node = None;
        fn find_central(node: &DockNode, found: &mut Option<NodeId>) {
            match node {
                DockNode::Central { id } => *found = Some(*id),
                DockNode::Split { first, second, .. } => {
                    find_central(first, found);
                    find_central(second, found);
                }
                DockNode::Group { .. } => {}
            }
        }
        find_central(state.root(), &mut central_node);
        let node = central_node.unwrap_or(NodeId(0));
        assert!(state.move_panel(
            &id("Console"),
            DockTarget::Beside {
                node,
                edge: Edge::Left
            }
        ));
        assert!(!state.move_panel(
            &id("Animation"),
            DockTarget::Tabs {
                group: node,
                index: 0
            }
        ));
        assert!(state.layout(area(), 1.0).central.width() > 0.0);
    }

    /// Reset builds a layout from a closure and forgets closed panels.
    #[test]
    fn reset_uses_the_builder() {
        let mut state = DockState::editor_default();
        state.close(&id("Console"));
        state.reset(|builder| {
            let (side, _rest) = builder.split(builder.root(), Edge::Left, 0.3);
            builder.dock(side, "A");
            builder.dock(side, "B");
        });
        assert!(state.closed().is_empty());
        assert_eq!(state.panels(), [id("A"), id("B")]);
        let layout = state.layout(area(), 1.0);
        assert!((layout.groups[0].1.width() - 0.3 * 1000.0).abs() < 0.01);
        state.reset(editor_layout);
        assert_eq!(state.panels().len(), 6);
    }

    /// Reconcile drops panels the program lost and closes ones it gained.
    #[test]
    fn reconcile_matches_the_known_panels() {
        let mut state = DockState::editor_default();
        let known = ["Hierarchy", "Inspector", "Console", "Profiler", "Extra"].map(PanelId::new);
        state.reconcile(&known);
        assert!(!state.is_visible(&id("Project")));
        assert!(!state.is_visible(&id("Animation")));
        assert!(
            state
                .closed()
                .iter()
                .any(|closed| closed.panel == id("Extra"))
        );
        assert!(state.reopen(&id("Extra")));
        assert!(state.is_visible(&id("Extra")));
    }

    /// A layout survives being written and read, hidden panels included.
    #[test]
    fn json_round_trip() {
        let mut state = DockState::editor_default();
        state.close(&id("Animation"));
        state.close(&id("Inspector"));
        state.move_panel(
            &id("Profiler"),
            DockTarget::Tabs {
                group: state.group_of(&id("Hierarchy")).unwrap_or(NodeId(0)),
                index: 1,
            },
        );
        if let Some(DockNode::Split { sizes, .. }) = Some(state.root()) {
            sizes.borrow_mut().sizes = vec![PaneSize::Weight(0.6), PaneSize::Weight(0.4)];
        }
        let text = state.to_json();
        let back = DockState::from_json(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(back.to_json(), text);
        assert_eq!(back.panels(), state.panels());
        assert_eq!(back.closed(), state.closed());
        let a = state.layout(area(), 1.0);
        let b = back.layout(area(), 1.0);
        assert_eq!(a.groups.len(), b.groups.len());
        for ((_, left), (_, right)) in a.groups.iter().zip(&b.groups) {
            assert!((left.width() - right.width()).abs() < 0.01);
            assert!((left.height() - right.height()).abs() < 0.01);
        }
        assert!(back.root().find(back.root().id()).is_some());
    }

    /// Another version, another format and broken trees are refused with a
    /// diagnostic.
    #[test]
    fn json_rejects_what_it_cannot_read() {
        let text = DockState::editor_default().to_json();
        let other = text.replace("\"version\": 1", "\"version\": 2");
        match DockState::from_json(&other) {
            Err(DockError::Version { found, required }) => {
                assert_eq!(found, "2");
                assert_eq!(required, 1);
            }
            other => panic!("{other:?}"),
        }
        let message = DockState::from_json(&other)
            .err()
            .map(|error| error.to_string());
        assert!(
            message.is_some_and(
                |message| message.contains("version 2") && message.contains("version 1")
            )
        );
        assert!(matches!(
            DockState::from_json("{"),
            Err(DockError::Syntax(_))
        ));
        assert!(matches!(
            DockState::from_json("{\"format\": \"x\"}"),
            Err(DockError::Layout(_))
        ));
        let no_version = text.replace("\"version\": 1", "\"versio\": 1");
        assert!(matches!(
            DockState::from_json(&no_version),
            Err(DockError::Version { .. })
        ));
        let no_central = r#"{"format": "voxel-dock", "version": 1, "root": {"type": "tabs", "panels": ["A"], "active": 0}}"#;
        assert!(matches!(
            DockState::from_json(no_central),
            Err(DockError::Layout(_))
        ));
        let twice = r#"{"format": "voxel-dock", "version": 1, "root": {"type": "split", "axis": "horizontal", "ratio": 0.5, "first": {"type": "tabs", "panels": ["A", "A"], "active": 0}, "second": {"type": "central"}}}"#;
        assert!(matches!(
            DockState::from_json(twice),
            Err(DockError::Layout(_))
        ));
    }

    /// Applying messages changes the state and reports whether it did.
    #[test]
    fn messages_apply() {
        let mut state = DockState::editor_default();
        assert!(state.apply(&DockMsg::Activate(id("Profiler"))));
        assert!(!state.apply(&DockMsg::Activate(id("Profiler"))));
        let group = state.group_of(&id("Profiler")).unwrap_or(NodeId(0));
        assert_eq!(state.active_panel(group), Some(&id("Profiler")));
        assert!(state.apply(&DockMsg::Close(id("Profiler"))));
        assert_eq!(state.active_panel(group), Some(&id("Animation")));
        assert!(state.apply(&DockMsg::Resized));
    }

    /// A closed panel is shown at a chosen target, not where it was.
    #[test]
    fn place_closed_docks_at_a_target() {
        let mut state = DockState::editor_default();
        assert!(state.close(&id("Profiler")));
        let console = state.group_of(&id("Console")).unwrap_or(NodeId(0));
        let target = DockTarget::Tabs {
            group: console,
            index: 0,
        };
        assert!(state.place_closed(&id("Profiler"), target));
        assert_eq!(state.group_of(&id("Profiler")), Some(console));
        assert_eq!(state.active_panel(console), Some(&id("Profiler")));
        assert!(!state.place_closed(&id("Profiler"), target));
        assert!(state.close(&id("Profiler")));
        let missing = DockTarget::Tabs {
            group: NodeId(999),
            index: 0,
        };
        assert!(!state.place_closed(&id("Profiler"), missing));
        assert!(
            state
                .closed()
                .iter()
                .any(|closed| closed.panel == id("Profiler"))
        );
    }
}
