//! The dock as an element: groups with tab bars, sashes between them, the
//! pass-through central node, and the overlay shown while a tab is dragged to
//! be docked.
//!
//! [`dock_view`] builds the element from a [`DockState`] and a function that
//! gives each visible panel its title and content. Everything the user does to
//! the arrangement comes back as a [`DockMsg`] wrapped in the host's message
//! type, to be applied with [`DockState::apply`]; the view never changes the
//! state itself, except that a sash drag moves the split's shared sizes as it
//! goes, as every split does.
//!
//! While a [`TabDrag`] is carried, a group under the pointer shows where the
//! panel would go: dropped on the middle of a group it becomes a tab, dropped
//! near an edge it splits the group, and dropped within a few pixels of the
//! window edge it is docked along the whole window. The central node accepts
//! only edge drops. The pure functions [`drop_zone`], [`zone_preview`],
//! [`window_zone`] and [`window_preview`] decide all of that.

use std::cell::Cell;
use std::rc::Rc;

use crate::behavior::{Behavior, DropTarget};
use crate::dock::{
    DockMsg, DockNode, DockState, DockTarget, EDGE_SHARE, Edge, NodeId, OUTER_SHARE, PanelId,
};
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Axis, Point, Rect, Size};
use crate::split::split;
use crate::style::{Length, Style};
use crate::tabs::{TabDrag, TabItem, tab_bar};
use crate::theme::Theme;

/// How wide the band along the window edge is that docks to the window.
const WINDOW_BAND: f32 = 10.0;
/// The share of a group's width or height near each edge that docks to it.
const EDGE_BAND: f32 = 0.28;
/// The side of a square of the compass shown over a group.
const COMPASS_CELL: f32 = 20.0;
/// The gap between squares of the compass.
const COMPASS_GAP: f32 = 4.0;

/// What a panel shows in the dock.
pub struct DockPanel<M> {
    /// The tab label.
    pub title: String,
    /// The icon before the label.
    pub icon: Option<char>,
    /// Whether the panel has unsaved changes.
    pub dirty: bool,
    /// Whether the tab has a close button.
    pub closable: bool,
    /// What the panel shows; only the active panel of a group needs it.
    pub content: Option<Box<dyn Element<M>>>,
}

impl<M> DockPanel<M> {
    /// A panel with content.
    pub fn new(title: impl Into<String>, content: impl IntoElement<M>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            dirty: false,
            closable: true,
            content: Some(content.into_element()),
        }
    }

    /// A panel known only by its tab, for a panel that is not shown.
    pub fn tab(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            dirty: false,
            closable: true,
            content: None,
        }
    }

    /// The panel with an icon.
    pub fn icon(mut self, icon: char) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The panel marked as having unsaved changes.
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// The panel with or without a close button.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }
}

/// Where in a node a panel is being dropped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropZone {
    /// Into the node as a tab.
    Center,
    /// Beside the node, splitting it.
    Edge(Edge),
}

impl DropZone {
    /// The target this zone of a group or of the central node stands for;
    /// `tabs` is the number of tabs a centre drop is appended after.
    pub fn target(self, node: NodeId, tabs: usize) -> DockTarget {
        match self {
            Self::Center => DockTarget::Tabs {
                group: node,
                index: tabs,
            },
            Self::Edge(edge) => DockTarget::Beside { node, edge },
        }
    }
}

/// The zone of a node's rectangle a point is in, or none outside it.
///
/// Within [`EDGE_BAND`] of an edge the zone is that edge, the nearest one when
/// two bands overlap at a corner; elsewhere it is the centre, or, when the
/// node has no tabs to receive a centre drop, the nearest edge.
pub fn drop_zone(rect: Rect, point: Point, allow_center: bool) -> Option<DropZone> {
    if !rect.contains(point) || rect.is_empty() {
        return None;
    }
    let distances = [
        (
            Edge::Left,
            (point.x - rect.left()) / (rect.width() * EDGE_BAND),
        ),
        (
            Edge::Right,
            (rect.right() - point.x) / (rect.width() * EDGE_BAND),
        ),
        (
            Edge::Top,
            (point.y - rect.top()) / (rect.height() * EDGE_BAND),
        ),
        (
            Edge::Bottom,
            (rect.bottom() - point.y) / (rect.height() * EDGE_BAND),
        ),
    ];
    let nearest = distances.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1));
    match nearest {
        Some((edge, distance)) if distance < 1.0 || !allow_center => Some(DropZone::Edge(edge)),
        _ => Some(DropZone::Center),
    }
}

/// The part of a node's rectangle the dropped panel would take.
pub fn zone_preview(rect: Rect, zone: DropZone, share: f32) -> Rect {
    match zone {
        DropZone::Center => rect,
        DropZone::Edge(edge) => edge_part(rect, edge, share),
    }
}

/// The `share` of a rectangle along one of its edges.
fn edge_part(rect: Rect, edge: Edge, share: f32) -> Rect {
    let width = rect.width() * share;
    let height = rect.height() * share;
    match edge {
        Edge::Left => Rect::from_xywh(rect.left(), rect.top(), width, rect.height()),
        Edge::Right => Rect::from_xywh(rect.right() - width, rect.top(), width, rect.height()),
        Edge::Top => Rect::from_xywh(rect.left(), rect.top(), rect.width(), height),
        Edge::Bottom => Rect::from_xywh(rect.left(), rect.bottom() - height, rect.width(), height),
    }
}

/// The window edge a point is within [`WINDOW_BAND`] of, the nearest when it
/// is in a corner.
pub fn window_zone(area: Rect, point: Point) -> Option<Edge> {
    if !area.contains(point) {
        return None;
    }
    [
        (Edge::Left, point.x - area.left()),
        (Edge::Right, area.right() - point.x),
        (Edge::Top, point.y - area.top()),
        (Edge::Bottom, area.bottom() - point.y),
    ]
    .into_iter()
    .filter(|(_, distance)| *distance < WINDOW_BAND)
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(edge, _)| edge)
}

/// The part of the dock area a panel docked along a window edge would take.
pub fn window_preview(area: Rect, edge: Edge) -> Rect {
    edge_part(area, edge, OUTER_SHARE)
}

/// What the parts of one view share.
struct ViewContext<M> {
    /// Wraps a dock message in the host's.
    wrap: Rc<dyn Fn(DockMsg) -> M>,
    /// The rectangle of the whole dock as last painted.
    area: Rc<Cell<Rect>>,
}

impl<M> ViewContext<M> {
    /// Wraps a message.
    fn send(&self, message: DockMsg) -> M {
        (self.wrap)(message)
    }
}

/// Paints the preview of a drop: the part of the window the panel would take,
/// and, over a group, the compass whose square for the zone is lit.
fn paint_preview<M>(
    cx: &mut PaintContext<'_, M>,
    preview: Rect,
    compass: Option<(Rect, DropZone)>,
) {
    let accent = cx.theme.accent;
    let palette = cx.theme.palette;
    let radius = cx.theme.metrics.radius;
    cx.add_overlay_rect(preview);
    cx.with_layer(|cx| {
        cx.rect(
            preview,
            &RectStyle::filled(accent.alpha(0.22))
                .rounded(radius)
                .bordered(2.0, accent),
        );
        let Some((rect, zone)) = compass else {
            return;
        };
        if rect.width() < 120.0 || rect.height() < 120.0 {
            return;
        }
        let center = rect.center();
        let step = COMPASS_CELL + COMPASS_GAP;
        let cells = [
            (DropZone::Center, 0.0, 0.0),
            (DropZone::Edge(Edge::Left), -step, 0.0),
            (DropZone::Edge(Edge::Right), step, 0.0),
            (DropZone::Edge(Edge::Top), 0.0, -step),
            (DropZone::Edge(Edge::Bottom), 0.0, step),
        ];
        for (cell_zone, dx, dy) in cells {
            let cell = Rect::from_xywh(
                center.x + dx - COMPASS_CELL * 0.5,
                center.y + dy - COMPASS_CELL * 0.5,
                COMPASS_CELL,
                COMPASS_CELL,
            );
            let lit = cell_zone == zone;
            let fill = if lit {
                accent.alpha(0.85)
            } else {
                palette.panel_background.alpha(0.9)
            };
            cx.rect(
                cell,
                &RectStyle::filled(fill)
                    .rounded(radius)
                    .bordered(1.0, if lit { accent } else { palette.border }),
            );
            let mark = if lit {
                palette.window_background
            } else {
                palette.text_secondary
            };
            let inner = match cell_zone {
                DropZone::Center => cell.inset(5.0),
                DropZone::Edge(edge) => edge_part(cell.inset(5.0), edge, 0.5),
            };
            cx.fill_rect(inner, mark);
        }
    });
}

/// A group: its tab bar over the active panel, with the drop overlay.
struct GroupView<M> {
    /// The group.
    group: NodeId,
    /// How many panels it has.
    count: usize,
    /// The tab bar.
    tabs: crate::tabs::TabBar<M>,
    /// The active panel's content.
    content: Option<Box<dyn Element<M>>>,
    /// What the view shares.
    context: Rc<ViewContext<M>>,
}

impl<M: 'static> GroupView<M> {
    /// Whether the carried tab may be dropped on this group.
    fn accepts(&self, drag: &TabDrag) -> bool {
        !(self.count == 1 && drag.bar == u64::from(self.group.0))
    }

    /// The behaviour that receives a dropped tab over the group.
    fn drop_behavior(&self, rect: Rect) -> Behavior<M> {
        let group = self.group;
        let count = self.count;
        let context = self.context.clone();
        let own = u64::from(group.0);
        Behavior {
            drop_target: Some(DropTarget {
                accepts: Rc::new(move |payload| {
                    payload
                        .downcast_ref::<TabDrag>()
                        .is_some_and(|drag| !(count == 1 && drag.bar == own))
                }),
                on_drop: Rc::new(move |payload, at| {
                    let drag = payload.downcast_ref::<TabDrag>()?;
                    let zone = drop_zone(rect, at, true)?;
                    Some(context.send(DockMsg::Move {
                        panel: PanelId::new(&drag.key),
                        target: zone.target(group, count),
                    }))
                }),
            }),
            ..Behavior::default()
        }
    }
}

impl<M: 'static> Element<M> for GroupView<M> {
    /// A group fills the room its split gives it.
    fn layout_style(&self) -> Style {
        fill_style()
    }

    /// The room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        offered(available)
    }

    /// Paints the tab bar, the panel and, while a tab is carried, the preview.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let bar_height = cx.theme.control_height();
        let bar = Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), bar_height);
        let body = Rect::from_xywh(
            bounds.left(),
            bounds.top() + bar_height,
            bounds.width(),
            (bounds.height() - bar_height).max(0.0),
        );
        self.tabs.paint(bar, cx);
        cx.fill_rect(body, cx.theme.palette.panel_background);
        let carried = cx.carried::<TabDrag>().cloned();
        let receiving = carried.as_ref().is_some_and(|drag| self.accepts(drag));
        if receiving {
            cx.begin_region(body, self.drop_behavior(bounds));
        }
        if let Some(content) = &mut self.content {
            content.measure(body.size, &mut cx.layout());
            cx.with_clip(body, |cx| content.paint(body, cx));
        }
        if receiving {
            cx.end_region();
            let area = self.context.area.get();
            if let Some(pointer) = cx.pointer()
                && body.contains(pointer)
                && window_zone(area, pointer).is_none()
                && let Some(zone) = drop_zone(bounds, pointer, true)
            {
                let preview = zone_preview(bounds, zone, EDGE_SHARE);
                paint_preview(cx, preview, Some((bounds, zone)));
            }
        }
    }
}

/// The central node: nothing is painted, its rectangle is reported, and it
/// takes edge drops while a tab is carried.
struct CentralView<M> {
    /// The node.
    node: NodeId,
    /// What is shown in the node, painted over nothing.
    content: Option<Box<dyn Element<M>>>,
    /// Where it was painted.
    bounds: crate::measured::Bounds,
    /// What the view shares.
    context: Rc<ViewContext<M>>,
}

impl<M: 'static> Element<M> for CentralView<M> {
    /// The central node fills the room its split gives it.
    fn layout_style(&self) -> Style {
        fill_style()
    }

    /// The room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        offered(available)
    }

    /// Reports the rectangle, paints the content and, while a tab is carried,
    /// receives drops.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.bounds.set(bounds);
        if let Some(content) = &mut self.content {
            content.measure(bounds.size, &mut cx.layout());
            cx.with_clip(bounds, |cx| content.paint(bounds, cx));
        }
        if cx.carried::<TabDrag>().is_none() {
            return;
        }
        let node = self.node;
        let context = self.context.clone();
        cx.region(
            bounds,
            Behavior {
                drop_target: Some(DropTarget {
                    accepts: Rc::new(|payload| payload.is::<TabDrag>()),
                    on_drop: Rc::new(move |payload, at| {
                        let drag = payload.downcast_ref::<TabDrag>()?;
                        let zone = drop_zone(bounds, at, false)?;
                        Some(context.send(DockMsg::Move {
                            panel: PanelId::new(&drag.key),
                            target: zone.target(node, 0),
                        }))
                    }),
                }),
                ..Behavior::default()
            },
        );
        let area = self.context.area.get();
        if let Some(pointer) = cx.pointer()
            && bounds.contains(pointer)
            && window_zone(area, pointer).is_none()
            && let Some(DropZone::Edge(edge)) = drop_zone(bounds, pointer, false)
        {
            let preview = edge_part(bounds, edge, OUTER_SHARE * 2.0);
            paint_preview(cx, preview, None);
        }
    }
}

/// The style of a node that fills the room its parent gives it.
fn fill_style() -> Style {
    Style {
        width: Length::Full,
        height: Length::Full,
        ..Style::default()
    }
}

/// The room offered, or nothing along an axis with no limit.
fn offered(available: Size) -> Size {
    Size::new(
        if available.width.is_finite() {
            available.width
        } else {
            0.0
        },
        if available.height.is_finite() {
            available.height
        } else {
            0.0
        },
    )
}

/// The whole dock.
pub struct DockView<M> {
    /// The tree of splits, groups and the central node.
    root: Box<dyn Element<M>>,
    /// What the view shares.
    context: Rc<ViewContext<M>>,
}

/// The dock as an element, filling the room it is given.
///
/// `wrap` turns the dock's messages into the host's; `panels` is asked for
/// every visible panel with whether it is the active one of its group, and
/// need only build the content of the active ones.
pub fn dock_view<M: 'static>(
    state: &DockState,
    theme: &Theme,
    wrap: impl Fn(DockMsg) -> M + 'static,
    panels: impl FnMut(&PanelId, bool) -> DockPanel<M>,
) -> DockView<M> {
    dock_view_with(state, theme, wrap, panels, None)
}

/// [`dock_view`] with an element shown in the central node, which stays
/// pass-through: the element decides what, if anything, it paints there.
pub fn dock_view_with<M: 'static>(
    state: &DockState,
    theme: &Theme,
    wrap: impl Fn(DockMsg) -> M + 'static,
    mut panels: impl FnMut(&PanelId, bool) -> DockPanel<M>,
    mut central: Option<Box<dyn Element<M>>>,
) -> DockView<M> {
    let context = Rc::new(ViewContext {
        wrap: Rc::new(wrap),
        area: Rc::new(Cell::new(Rect::ZERO)),
    });
    state.prune_tab_states();
    let root = build_node(
        state,
        state.root(),
        theme,
        &context,
        &mut panels,
        &mut central,
    );
    DockView { root, context }
}

/// Builds the element of a node.
fn build_node<M: 'static>(
    state: &DockState,
    node: &DockNode,
    theme: &Theme,
    context: &Rc<ViewContext<M>>,
    panels: &mut impl FnMut(&PanelId, bool) -> DockPanel<M>,
    central: &mut Option<Box<dyn Element<M>>>,
) -> Box<dyn Element<M>> {
    match node {
        DockNode::Central { id } => Box::new(CentralView {
            node: *id,
            content: central.take(),
            bounds: state.central_bounds(),
            context: context.clone(),
        }),
        DockNode::Group {
            id,
            panels: ids,
            active,
        } => build_group(state, *id, ids, *active, context, panels),
        DockNode::Split {
            axis,
            sizes,
            first,
            second,
            ..
        } => {
            let line = theme.metrics.border;
            let minimum = |node: &DockNode, axis: Axis| state.min_length(node, axis, line);
            let resized = context.clone();
            let element = split(*axis, sizes.clone())
                .pane(
                    minimum(first, *axis),
                    build_node(state, first, theme, context, panels, central),
                )
                .pane(
                    minimum(second, *axis),
                    build_node(state, second, theme, context, panels, central),
                )
                .on_resize(move |_| resized.send(DockMsg::Resized));
            Box::new(element)
        }
    }
}

/// Builds the element of a group.
fn build_group<M: 'static>(
    state: &DockState,
    group: NodeId,
    ids: &[PanelId],
    active: usize,
    context: &Rc<ViewContext<M>>,
    panels: &mut impl FnMut(&PanelId, bool) -> DockPanel<M>,
) -> Box<dyn Element<M>> {
    let mut items = Vec::with_capacity(ids.len());
    let mut content = None;
    for (index, id) in ids.iter().enumerate() {
        let panel = panels(id, index == active);
        let mut item = TabItem::new(panel.title)
            .dirty(panel.dirty)
            .closable(panel.closable);
        if let Some(icon) = panel.icon {
            item = item.icon(icon);
        }
        items.push(item);
        if index == active {
            content = panel.content;
        }
    }
    let shared: Rc<Vec<PanelId>> = Rc::new(ids.to_vec());
    let select = (context.clone(), shared.clone());
    let close = (context.clone(), shared);
    let dropped = context.clone();
    let tabs = tab_bar(u64::from(group.0), items, active, state.tabs_handle(group))
        .keys(ids.iter().map(|id| id.as_str().to_owned()).collect())
        .draggable()
        .on_select(move |index| {
            let id = select
                .1
                .get(index)
                .cloned()
                .unwrap_or_else(|| PanelId::new(""));
            select.0.send(DockMsg::Activate(id))
        })
        .on_close(move |index| {
            let id = close
                .1
                .get(index)
                .cloned()
                .unwrap_or_else(|| PanelId::new(""));
            close.0.send(DockMsg::Close(id))
        })
        .on_drop(move |drag, insertion| {
            dropped.send(DockMsg::Move {
                panel: PanelId::new(&drag.key),
                target: DockTarget::Tabs {
                    group,
                    index: insertion,
                },
            })
        });
    Box::new(GroupView {
        group,
        count: ids.len(),
        tabs,
        content,
        context: context.clone(),
    })
}

impl<M: 'static> DockView<M> {
    /// The four bands along the window edge that dock to the window, and the
    /// preview of the one the pointer is in.
    fn paint_window_bands(&self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        if cx.carried::<TabDrag>().is_none() {
            return;
        }
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            let band = match edge {
                Edge::Left => {
                    Rect::from_xywh(bounds.left(), bounds.top(), WINDOW_BAND, bounds.height())
                }
                Edge::Right => Rect::from_xywh(
                    bounds.right() - WINDOW_BAND,
                    bounds.top(),
                    WINDOW_BAND,
                    bounds.height(),
                ),
                Edge::Top => {
                    Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), WINDOW_BAND)
                }
                Edge::Bottom => Rect::from_xywh(
                    bounds.left(),
                    bounds.bottom() - WINDOW_BAND,
                    bounds.width(),
                    WINDOW_BAND,
                ),
            };
            let context = self.context.clone();
            cx.region(
                band,
                Behavior {
                    drop_target: Some(DropTarget {
                        accepts: Rc::new(|payload| payload.is::<TabDrag>()),
                        on_drop: Rc::new(move |payload, at| {
                            let drag = payload.downcast_ref::<TabDrag>()?;
                            let edge = window_zone(bounds, at)?;
                            Some(context.send(DockMsg::Move {
                                panel: PanelId::new(&drag.key),
                                target: DockTarget::Window(edge),
                            }))
                        }),
                    }),
                    ..Behavior::default()
                },
            );
        }
        if let Some(pointer) = cx.pointer()
            && let Some(edge) = window_zone(bounds, pointer)
        {
            paint_preview(cx, window_preview(bounds, edge), None);
        }
    }
}

impl<M: 'static> Element<M> for DockView<M> {
    /// The dock fills the room it is given.
    fn layout_style(&self) -> Style {
        fill_style()
    }

    /// The room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        offered(available)
    }

    /// Paints the tree, then the bands that dock to the window edges.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.context.area.set(bounds);
        self.root.paint(bounds, cx);
        self.paint_window_bands(bounds, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group-sized rectangle.
    fn rect() -> Rect {
        Rect::from_xywh(100.0, 100.0, 400.0, 300.0)
    }

    /// The middle is a tab drop and each edge band is that edge.
    #[test]
    fn zones_of_a_group() {
        assert_eq!(
            drop_zone(rect(), Point::new(300.0, 250.0), true),
            Some(DropZone::Center)
        );
        assert_eq!(
            drop_zone(rect(), Point::new(110.0, 250.0), true),
            Some(DropZone::Edge(Edge::Left))
        );
        assert_eq!(
            drop_zone(rect(), Point::new(490.0, 250.0), true),
            Some(DropZone::Edge(Edge::Right))
        );
        assert_eq!(
            drop_zone(rect(), Point::new(300.0, 105.0), true),
            Some(DropZone::Edge(Edge::Top))
        );
        assert_eq!(
            drop_zone(rect(), Point::new(300.0, 395.0), true),
            Some(DropZone::Edge(Edge::Bottom))
        );
        assert_eq!(drop_zone(rect(), Point::new(50.0, 250.0), true), None);
        assert_eq!(drop_zone(rect(), Point::new(500.0, 250.0), true), None);
    }

    /// Where two bands meet the nearer edge wins, by share of the band.
    #[test]
    fn corners_pick_the_nearer_edge() {
        assert_eq!(
            drop_zone(rect(), Point::new(105.0, 200.0), true),
            Some(DropZone::Edge(Edge::Left))
        );
        assert_eq!(
            drop_zone(rect(), Point::new(160.0, 102.0), true),
            Some(DropZone::Edge(Edge::Top))
        );
    }

    /// A node without tabs never answers centre.
    #[test]
    fn central_has_only_edges() {
        let point = Point::new(250.0, 250.0);
        assert_eq!(drop_zone(rect(), point, true), Some(DropZone::Center));
        assert_eq!(
            drop_zone(rect(), point, false),
            Some(DropZone::Edge(Edge::Left))
        );
    }

    /// The preview of an edge drop is half of the group on that side.
    #[test]
    fn previews() {
        let left = zone_preview(rect(), DropZone::Edge(Edge::Left), 0.5);
        assert_eq!(left, Rect::from_xywh(100.0, 100.0, 200.0, 300.0));
        let bottom = zone_preview(rect(), DropZone::Edge(Edge::Bottom), 0.5);
        assert_eq!(bottom, Rect::from_xywh(100.0, 250.0, 400.0, 150.0));
        assert_eq!(zone_preview(rect(), DropZone::Center, 0.5), rect());
        let window = window_preview(Rect::from_xywh(0.0, 0.0, 1000.0, 600.0), Edge::Right);
        assert_eq!(window, Rect::from_xywh(750.0, 0.0, 250.0, 600.0));
    }

    /// The window bands are the outer ten pixels.
    #[test]
    fn window_zones() {
        let area = Rect::from_xywh(0.0, 0.0, 1000.0, 600.0);
        assert_eq!(window_zone(area, Point::new(5.0, 300.0)), Some(Edge::Left));
        assert_eq!(
            window_zone(area, Point::new(995.0, 300.0)),
            Some(Edge::Right)
        );
        assert_eq!(window_zone(area, Point::new(500.0, 3.0)), Some(Edge::Top));
        assert_eq!(
            window_zone(area, Point::new(500.0, 597.0)),
            Some(Edge::Bottom)
        );
        assert_eq!(window_zone(area, Point::new(500.0, 300.0)), None);
        assert_eq!(window_zone(area, Point::new(8.0, 2.0)), Some(Edge::Top));
    }

    /// A zone becomes the dock target for its node.
    #[test]
    fn zones_make_targets() {
        let node = NodeId(7);
        assert_eq!(
            DropZone::Center.target(node, 3),
            DockTarget::Tabs {
                group: node,
                index: 3
            }
        );
        assert_eq!(
            DropZone::Edge(Edge::Top).target(node, 3),
            DockTarget::Beside {
                node,
                edge: Edge::Top
            }
        );
    }
}
