//! The headless logic of the UI canvas overlay: where the interface sits on
//! screen, which handle or control lies under the pointer, the snapping
//! candidates, and the state machines of control and guide drags. Drawing and
//! the document commands stay with the caller.

use super::guides::GuideLine;
use super::layout::{
    ControlLayout, OffsetDrag, SIDE_BOTTOM, SIDE_COUNT, SIDE_LEFT, SIDE_RIGHT, SIDE_TOP,
    SnapSettings, anchor_dragged, gather_edges, letterboxed_rect, offset_dragged, rect_of,
    snap_axis, write_layout,
};
use voxel_document::{ComponentRecord, EntityRecord, Guid};
use voxel_ui::flags::Side;
use voxel_ui::geometry::{Rect, Vec2};

/// The half extent of a resize handle in pixels.
pub const HANDLE_EXTENT: f32 = 4.0;
/// The half extent of an anchor handle in pixels.
pub const ANCHOR_EXTENT: f32 = 5.0;
/// The pointer distance in pixels within which a handle or guide is grabbed.
pub const GRAB_PIXELS: f32 = 7.0;
/// The thickness of the rulers in pixels.
pub const RULER_THICKNESS: f32 = 18.0;
/// The spacing of ruler ticks in reference units.
pub const RULER_STEP: f32 = 50.0;
/// The length of a ruler tick in pixels.
pub const RULER_TICK: f32 = 5.0;
/// The fraction of the reference size kept as a safe-area margin.
pub const SAFE_FRACTION: f32 = 0.05;
/// The guide snapping distance in pixels.
pub const SNAP_PIXELS: f32 = 7.0;
/// The smallest extent a resize leaves a control, in reference units.
pub const MINIMUM_EXTENT: f32 = 1.0;
/// The pointer travel in pixels before a drag starts.
pub const DRAG_THRESHOLD_PIXELS: f32 = 4.0;
/// The smallest grid spacing in pixels that is drawn.
pub const GRID_MINIMUM_PIXELS: f32 = 4.0;

/// The left, top, right and bottom edge positions of a rectangle.
type Edges = [f32; SIDE_COUNT];

/// A grab point on the selected control: its body, an edge or corner, or one of
/// its anchors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Handle {
    /// No handle.
    None,
    /// The inside of the control.
    Body,
    /// The left edge.
    Left,
    /// The top edge.
    Top,
    /// The right edge.
    Right,
    /// The bottom edge.
    Bottom,
    /// The top left corner.
    TopLeft,
    /// The top right corner.
    TopRight,
    /// The bottom left corner.
    BottomLeft,
    /// The bottom right corner.
    BottomRight,
    /// The left anchor.
    AnchorLeft,
    /// The top anchor.
    AnchorTop,
    /// The right anchor.
    AnchorRight,
    /// The bottom anchor.
    AnchorBottom,
}

/// The mouse cursor shape to show over a handle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandleCursor {
    /// The ordinary arrow.
    Arrow,
    /// Resize horizontally.
    ResizeHorizontal,
    /// Resize vertically.
    ResizeVertical,
    /// Resize along the diagonal from the top left to the bottom right.
    ResizeNorthWestSouthEast,
    /// Resize along the diagonal from the top right to the bottom left.
    ResizeNorthEastSouthWest,
}

impl Handle {
    /// Whether dragging the handle moves the left edge.
    pub fn moves_left(self) -> bool {
        matches!(self, Self::Left | Self::TopLeft | Self::BottomLeft)
    }

    /// Whether dragging the handle moves the right edge.
    pub fn moves_right(self) -> bool {
        matches!(self, Self::Right | Self::TopRight | Self::BottomRight)
    }

    /// Whether dragging the handle moves the top edge.
    pub fn moves_top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }

    /// Whether dragging the handle moves the bottom edge.
    pub fn moves_bottom(self) -> bool {
        matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight)
    }

    /// Whether the handle is one of the four anchor handles.
    pub fn is_anchor(self) -> bool {
        matches!(
            self,
            Self::AnchorLeft | Self::AnchorTop | Self::AnchorRight | Self::AnchorBottom
        )
    }

    /// The side index of an anchor handle; any other handle maps to the bottom.
    pub fn anchor_side(self) -> usize {
        match self {
            Self::AnchorLeft => SIDE_LEFT,
            Self::AnchorTop => SIDE_TOP,
            Self::AnchorRight => SIDE_RIGHT,
            _ => SIDE_BOTTOM,
        }
    }

    /// The cursor shown over the handle: a resize cursor for edges and corners,
    /// otherwise the arrow.
    pub fn cursor(self) -> HandleCursor {
        match self {
            Self::Left | Self::Right => HandleCursor::ResizeHorizontal,
            Self::Top | Self::Bottom => HandleCursor::ResizeVertical,
            Self::TopLeft | Self::BottomRight => HandleCursor::ResizeNorthWestSouthEast,
            Self::TopRight | Self::BottomLeft => HandleCursor::ResizeNorthEastSouthWest,
            _ => HandleCursor::Arrow,
        }
    }

    /// The undo entry name of a committed drag of the handle.
    pub fn command_name(self) -> &'static str {
        if self.is_anchor() {
            "Anchor Control"
        } else if self != Self::Body {
            "Resize Control"
        } else {
            "Move Control"
        }
    }
}

/// Where the interface appears on screen: the panel, the letterboxed area, the
/// reference resolution and the scale between them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    /// The letterboxed screen area of the interface.
    pub area: Rect,
    /// The viewport panel.
    pub panel: Rect,
    /// The reference resolution.
    pub reference: Vec2,
    /// Screen pixels per reference unit.
    pub scale: f32,
}

impl Geometry {
    /// Places the interface in a panel; `None` when the reference or the panel
    /// width is not positive.
    pub fn new(panel: Rect, reference: Vec2) -> Option<Self> {
        if reference.x <= 0.0 || reference.y <= 0.0 || panel.size.x <= 0.0 {
            return None;
        }
        let area = letterboxed_rect(panel.position, panel.size, reference);
        Some(Self {
            area,
            panel,
            reference,
            scale: area.size.x / reference.x,
        })
    }

    /// The y coordinate of the top ruler, kept inside the panel.
    pub fn ruler_top(&self) -> f32 {
        (self.area.top() - RULER_THICKNESS).max(self.panel.top())
    }

    /// The x coordinate of the left ruler, kept inside the panel.
    pub fn ruler_left(&self) -> f32 {
        (self.area.left() - RULER_THICKNESS).max(self.panel.left())
    }

    /// Converts a position in reference units to screen pixels.
    pub fn to_screen(&self, value: Vec2) -> Vec2 {
        self.area.position + (value * self.scale)
    }

    /// Converts a screen position to reference units.
    pub fn to_reference(&self, value: Vec2) -> Vec2 {
        (value - self.area.position) * (1.0 / self.scale)
    }
}

/// The snap settings of a drag from the editor switches: the guide threshold
/// is `SNAP_PIXELS` in reference units.
pub fn snap_settings(grid: bool, step: f32, snap: bool, scale: f32) -> SnapSettings {
    SnapSettings {
        grid,
        step,
        guides: snap,
        threshold: SNAP_PIXELS / scale,
    }
}

/// A read-only view of the realized control tree, kept abstract so the overlay
/// logic runs without a scene.
pub trait ControlTree {
    /// The identity of a control.
    type Id: Copy + PartialEq;

    /// The root control.
    fn root(&self) -> Self::Id;
    /// Whether a control is visible.
    fn visible(&self, control: Self::Id) -> bool;
    /// The screen rectangle of a control.
    fn global_rect(&self, control: Self::Id) -> Rect;
    /// The children of a control in order.
    fn children(&self, control: Self::Id) -> Vec<Self::Id>;
}

/// The smallest visible, authored control containing a point and its area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit<Id> {
    /// The control found.
    pub control: Id,
    /// Its area.
    pub area: f32,
}

/// Finds the smallest visible, authored control containing a point, searching a
/// control and its descendants; later siblings win ties.
pub fn hit_test<T: ControlTree>(
    tree: &T,
    control: T::Id,
    pointer: Vec2,
    is_authored: &dyn Fn(T::Id) -> bool,
    best: &mut Option<Hit<T::Id>>,
) {
    if !tree.visible(control) {
        return;
    }
    let rect = tree.global_rect(control);
    if rect.contains(pointer) && is_authored(control) {
        let area = rect.size.x * rect.size.y;
        if best.is_none_or(|hit| area <= hit.area) {
            *best = Some(Hit { control, area });
        }
    }
    for child in tree.children(control) {
        hit_test(tree, child, pointer, is_authored, best);
    }
}

/// The snapping targets along each axis, in reference units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapCandidates {
    /// The x positions.
    pub horizontal: Vec<f32>,
    /// The y positions.
    pub vertical: Vec<f32>,
}

impl SnapCandidates {
    /// Gathers the edges of authored controls, converted from screen to
    /// reference units, skipping a control together with its descendants.
    pub fn collect_controls<T: ControlTree>(
        &mut self,
        tree: &T,
        control: T::Id,
        is_authored: &dyn Fn(T::Id) -> bool,
        skip: Option<T::Id>,
        geometry: &Geometry,
    ) {
        if skip == Some(control) {
            return;
        }
        if is_authored(control) {
            let screen = tree.global_rect(control);
            let inverse = 1.0 / geometry.scale;
            gather_edges(
                &Rect::new(
                    (screen.position - geometry.area.position) * inverse,
                    screen.size * inverse,
                ),
                &mut self.horizontal,
                &mut self.vertical,
            );
        }
        for child in tree.children(control) {
            self.collect_controls(tree, child, is_authored, skip, geometry);
        }
    }

    /// Adds the edges of the whole interface and of its safe area.
    pub fn add_frame(&mut self, reference: Vec2) {
        let inset = reference * SAFE_FRACTION;
        gather_edges(
            &Rect::new(Vec2::default(), reference),
            &mut self.horizontal,
            &mut self.vertical,
        );
        gather_edges(
            &Rect::new(inset, reference - (inset * 2.0)),
            &mut self.horizontal,
            &mut self.vertical,
        );
    }

    /// Adds the saved guides of a document; vertical guides snap x positions.
    pub fn add_guides(&mut self, guides: &[GuideLine], document: &str) {
        for guide in guides.iter().filter(|guide| guide.document == document) {
            if guide.vertical {
                self.horizontal.push(guide.position);
            } else {
                self.vertical.push(guide.position);
            }
        }
    }
}

/// The selected node and the control state needed to draw and drag it, in
/// reference units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selected {
    /// The selected node.
    pub node: Guid,
    /// The UI component of the node.
    pub component: Guid,
    /// The control's rectangle relative to its parent.
    pub local: Rect,
    /// The parent's origin in the interface.
    pub parent_origin: Vec2,
    /// The parent's size.
    pub parent_size: Vec2,
    /// The authored layout.
    pub layout: ControlLayout,
    /// Whether the node has a UI component.
    pub editable: bool,
    /// Whether no container lays the node out.
    pub movable: bool,
}

impl Selected {
    /// The control's rectangle in the interface.
    pub fn global(&self) -> Rect {
        Rect::new(self.parent_origin + self.local.position, self.local.size)
    }

    /// Works out the rectangle and parent frame of a selection from the control's
    /// realized local rectangle (in screen pixels) and its parent's global
    /// origin and size (in screen pixels), or from the layout when the node has
    /// no realized control.
    pub fn place(&mut self, geometry: &Geometry, realized: Option<(Rect, Option<(Vec2, Vec2)>)>) {
        self.parent_origin = Vec2::default();
        self.parent_size = geometry.reference;
        match realized {
            Some((local, parent)) => {
                let inverse = 1.0 / geometry.scale;
                self.local = Rect::new(local.position * inverse, local.size * inverse);
                if let Some((origin, size)) = parent {
                    self.parent_origin = geometry.to_reference(origin);
                    self.parent_size = size * inverse;
                }
            }
            None => self.local = rect_of(&self.layout, self.parent_size),
        }
    }
}

/// Finds the first UI component of an entity.
pub fn ui_component<'a>(
    entity: &'a EntityRecord,
    is_ui_component: &dyn Fn(&str) -> bool,
) -> Option<&'a ComponentRecord> {
    entity
        .components
        .iter()
        .find(|component| is_ui_component(&component.kind))
}

/// Whether a node's parent is a UI container, which then lays the node out.
pub fn container_owned(parent: Option<&EntityRecord>, is_container: &dyn Fn(&str) -> bool) -> bool {
    parent.is_some_and(|parent| {
        parent
            .components
            .iter()
            .any(|component| is_container(&component.kind))
    })
}

/// Splits a rectangle into its four edge positions.
fn rect_edges(rect: &Rect) -> Edges {
    [rect.left(), rect.top(), rect.right(), rect.bottom()]
}

/// Finds where an anchor handle sits: on the parent edge for its side, centred
/// between the other two anchors, in reference units.
pub fn anchor_point(selected: &Selected, side: usize) -> Vec2 {
    let origin = selected.parent_origin;
    let span = selected.parent_size;
    let layout = &selected.layout;
    let middle_x = (layout.anchors[SIDE_LEFT] + layout.anchors[SIDE_RIGHT]) * 0.5;
    let middle_y = (layout.anchors[SIDE_TOP] + layout.anchors[SIDE_BOTTOM]) * 0.5;
    if side == SIDE_LEFT || side == SIDE_RIGHT {
        return Vec2::new(
            origin.x + (layout.anchors[side] * span.x),
            origin.y + (middle_y * span.y),
        );
    }
    Vec2::new(
        origin.x + (middle_x * span.x),
        origin.y + (layout.anchors[side] * span.y),
    )
}

/// Whether the pointer is within grabbing distance of a screen point on both
/// axes.
fn near_point(pointer: Vec2, target: Vec2) -> bool {
    (pointer.x - target.x).abs() <= GRAB_PIXELS && (pointer.y - target.y).abs() <= GRAB_PIXELS
}

/// The four anchor handles in picking order.
const ANCHOR_HANDLES: [Handle; 4] = [
    Handle::AnchorLeft,
    Handle::AnchorTop,
    Handle::AnchorRight,
    Handle::AnchorBottom,
];

/// Finds the handle under the pointer, preferring anchors, then edges and
/// corners, then the body.
pub fn pick_handle(geometry: &Geometry, selected: &Selected, pointer: Vec2) -> Handle {
    if !selected.editable {
        return Handle::None;
    }
    for handle in ANCHOR_HANDLES {
        if near_point(
            pointer,
            geometry.to_screen(anchor_point(selected, handle.anchor_side())),
        ) {
            return handle;
        }
    }
    let global = selected.global();
    let min = geometry.to_screen(global.position);
    let max = geometry.to_screen(global.end());
    let mid = Vec2::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5);
    let corners = [
        (Vec2::new(min.x, min.y), Handle::TopLeft),
        (Vec2::new(mid.x, min.y), Handle::Top),
        (Vec2::new(max.x, min.y), Handle::TopRight),
        (Vec2::new(max.x, mid.y), Handle::Right),
        (Vec2::new(max.x, max.y), Handle::BottomRight),
        (Vec2::new(mid.x, max.y), Handle::Bottom),
        (Vec2::new(min.x, max.y), Handle::BottomLeft),
        (Vec2::new(min.x, mid.y), Handle::Left),
    ];
    for (position, handle) in corners {
        if near_point(pointer, position) {
            return handle;
        }
    }
    if Rect::new(min, max - min).contains(pointer) {
        Handle::Body
    } else {
        Handle::None
    }
}

/// A guide being dragged out of a ruler or picked up from the document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuideDrag {
    /// Whether the guide is vertical.
    pub vertical: bool,
    /// The current position in reference units.
    pub position: f32,
    /// Whether the pointer is inside the interface area; a guide dropped outside
    /// is discarded.
    pub inside: bool,
}

impl GuideDrag {
    /// Starts a new guide from a ruler, or picks up an existing guide of the
    /// document near the pointer, which is removed from `guides` until dropped.
    pub fn begin(
        geometry: &Geometry,
        rulers: bool,
        pointer: Vec2,
        guides: &mut Vec<GuideLine>,
        document: &str,
    ) -> Option<Self> {
        let area = &geometry.area;
        let top = geometry.ruler_top();
        let left = geometry.ruler_left();
        let in_top = pointer.y >= top
            && pointer.y < top + RULER_THICKNESS
            && pointer.x >= left
            && pointer.x <= area.right();
        let in_left = pointer.x >= left
            && pointer.x < left + RULER_THICKNESS
            && pointer.y >= top
            && pointer.y <= area.bottom();
        if rulers && (in_top || in_left) {
            let reference = geometry.to_reference(pointer);
            return Some(Self {
                vertical: in_left,
                position: if in_left { reference.x } else { reference.y },
                inside: true,
            });
        }
        if !area.contains(pointer) {
            return None;
        }
        let index = guides.iter().position(|guide| {
            if guide.document != document {
                return false;
            }
            let screen = geometry.to_screen(if guide.vertical {
                Vec2::new(guide.position, 0.0)
            } else {
                Vec2::new(0.0, guide.position)
            });
            let distance = if guide.vertical {
                (pointer.x - screen.x).abs()
            } else {
                (pointer.y - screen.y).abs()
            };
            distance <= GRAB_PIXELS
        })?;
        let guide = guides.remove(index);
        Some(Self {
            vertical: guide.vertical,
            position: guide.position,
            inside: true,
        })
    }

    /// Follows the pointer, given in screen pixels.
    pub fn update(&mut self, geometry: &Geometry, pointer: Vec2) {
        let reference = geometry.to_reference(pointer);
        self.position = if self.vertical {
            reference.x
        } else {
            reference.y
        };
        self.inside = geometry.area.contains(pointer);
    }

    /// Drops the guide: it is added to `guides` unless cancelled or outside the
    /// interface area.
    pub fn finish(self, cancelled: bool, guides: &mut Vec<GuideLine>, document: &str) {
        if !cancelled && self.inside {
            guides.push(GuideLine {
                document: document.to_string(),
                vertical: self.vertical,
                position: self.position,
            });
        }
    }
}

/// How a control drag ended.
#[derive(Clone, Debug, PartialEq)]
pub enum DragEnd {
    /// The drag changed nothing or was cancelled; restore this entity.
    Restore(EntityRecord),
    /// The drag is committed as one undo entry.
    Commit {
        /// The entity before the drag.
        before: EntityRecord,
        /// The entity after the drag.
        after: EntityRecord,
        /// The undo entry name.
        name: &'static str,
    },
}

/// A drag of the selected control's body, edge, corner or anchor.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlDrag {
    /// The handle grabbed.
    pub handle: Handle,
    /// The node dragged.
    pub node: Guid,
    /// The UI component edited.
    pub component: Guid,
    /// The entity as it was when the drag began.
    pub before: EntityRecord,
    /// The entity carrying the previewed layout.
    pub working: EntityRecord,
    /// Whether the pointer travelled past the threshold.
    pub moved: bool,
    /// Whether the x position snapped to a guide.
    pub snapped_x: bool,
    /// Whether the y position snapped to a guide.
    pub snapped_y: bool,
    /// The guide line snapped to on x.
    pub snap_line_x: f32,
    /// The guide line snapped to on y.
    pub snap_line_y: f32,
    /// The layout when the drag began.
    start: ControlLayout,
    /// The local rectangle when the drag began.
    start_local: Rect,
    /// The parent origin.
    parent_origin: Vec2,
    /// The parent size.
    parent_size: Vec2,
    /// The pointer position when the drag began, in reference units.
    grab: Vec2,
}

impl ControlDrag {
    /// Records the starting state of a drag; `pointer` is in reference units.
    pub fn begin(
        selected: &Selected,
        handle: Handle,
        pointer: Vec2,
        entity: &EntityRecord,
    ) -> Self {
        Self {
            handle,
            node: selected.node,
            component: selected.component,
            before: entity.clone(),
            working: entity.clone(),
            moved: false,
            snapped_x: false,
            snapped_y: false,
            snap_line_x: 0.0,
            snap_line_y: 0.0,
            start: selected.layout,
            start_local: selected.local,
            parent_origin: selected.parent_origin,
            parent_size: selected.parent_size,
            grab: pointer,
        }
    }

    /// Computes the dragged layout from the pointer (in reference units),
    /// snapping to the candidates and the grid; `None` while the pointer has not
    /// travelled past the threshold.
    pub fn layout_at(
        &mut self,
        geometry: &Geometry,
        pointer: Vec2,
        settings: &SnapSettings,
        candidates: &SnapCandidates,
    ) -> Option<ControlLayout> {
        self.snapped_x = false;
        self.snapped_y = false;
        if !self.moved {
            let travel = (pointer - self.grab) * geometry.scale;
            if travel.x.abs() < DRAG_THRESHOLD_PIXELS && travel.y.abs() < DRAG_THRESHOLD_PIXELS {
                return None;
            }
            self.moved = true;
        }
        if self.handle.is_anchor() {
            return Some(self.dragged_anchor(pointer));
        }
        Some(self.dragged_edges(pointer, settings, candidates))
    }

    /// The layout with the grabbed anchor moved under the pointer.
    fn dragged_anchor(&self, pointer: Vec2) -> ControlLayout {
        let side = self.handle.anchor_side();
        let horizontal = side == SIDE_LEFT || side == SIDE_RIGHT;
        let span = if horizontal {
            self.parent_size.x
        } else {
            self.parent_size.y
        };
        let origin = if horizontal {
            self.parent_origin.x
        } else {
            self.parent_origin.y
        };
        let position = if horizontal { pointer.x } else { pointer.y };
        let value = if span <= 0.0 {
            0.0
        } else {
            (position - origin) / span
        };
        anchor_dragged(&self.start, Side::from_index(side), value, self.parent_size)
    }

    /// The layout with the grabbed edges, corner or body moved and snapped.
    fn dragged_edges(
        &mut self,
        pointer: Vec2,
        settings: &SnapSettings,
        candidates: &SnapCandidates,
    ) -> ControlLayout {
        let handle = self.handle;
        let start = rect_edges(&Rect::new(
            self.parent_origin + self.start_local.position,
            self.start_local.size,
        ));
        let mut delta = pointer - self.grab;
        let body = handle == Handle::Body;
        let left = body || handle.moves_left();
        let right = body || handle.moves_right();
        let top = body || handle.moves_top();
        let bottom = body || handle.moves_bottom();

        let mut moving_x = Vec::new();
        let mut moving_y = Vec::new();
        if left {
            moving_x.push(start[SIDE_LEFT] + delta.x);
        }
        if right {
            moving_x.push(start[SIDE_RIGHT] + delta.x);
        }
        if body {
            moving_x.push(((start[SIDE_LEFT] + start[SIDE_RIGHT]) * 0.5) + delta.x);
        }
        if top {
            moving_y.push(start[SIDE_TOP] + delta.y);
        }
        if bottom {
            moving_y.push(start[SIDE_BOTTOM] + delta.y);
        }
        if body {
            moving_y.push(((start[SIDE_TOP] + start[SIDE_BOTTOM]) * 0.5) + delta.y);
        }

        let snap_x = snap_axis(&moving_x, &candidates.horizontal, settings);
        let snap_y = snap_axis(&moving_y, &candidates.vertical, settings);
        delta.x += snap_x.delta;
        delta.y += snap_y.delta;
        self.snapped_x = snap_x.guided;
        self.snapped_y = snap_y.guided;
        self.snap_line_x = snap_x.line;
        self.snap_line_y = snap_y.line;

        if !body {
            let width = start[SIDE_RIGHT] - start[SIDE_LEFT];
            let height = start[SIDE_BOTTOM] - start[SIDE_TOP];
            if handle.moves_left() {
                delta.x = delta.x.min(width - MINIMUM_EXTENT);
            } else if handle.moves_right() {
                delta.x = delta.x.max(MINIMUM_EXTENT - width);
            }
            if handle.moves_top() {
                delta.y = delta.y.min(height - MINIMUM_EXTENT);
            } else if handle.moves_bottom() {
                delta.y = delta.y.max(MINIMUM_EXTENT - height);
            }
        }
        offset_dragged(
            &self.start,
            &OffsetDrag {
                amount: delta,
                left,
                top,
                right,
                bottom,
            },
        )
    }

    /// Updates the previewed entity from the pointer; returns it when it should
    /// be previewed in the document.
    pub fn update(
        &mut self,
        geometry: &Geometry,
        pointer: Vec2,
        settings: &SnapSettings,
        candidates: &SnapCandidates,
    ) -> Option<&EntityRecord> {
        let next = self.layout_at(geometry, pointer, settings, candidates)?;
        for record in &mut self.working.components {
            if record.id == self.component {
                write_layout(record, &next, super::layout::CUSTOM_PRESET);
            }
        }
        Some(&self.working)
    }

    /// Ends the drag: committed as one undo entry, or restored when cancelled,
    /// unmoved or unchanged.
    pub fn finish(self, cancelled: bool) -> DragEnd {
        if cancelled || !self.moved || self.working == self.before {
            return DragEnd::Restore(self.before);
        }
        DragEnd::Commit {
            name: self.handle.command_name(),
            before: self.before,
            after: self.working,
        }
    }
}

/// Applies a layout preset to an entity's UI component, keeping the control's
/// current size; `None` when nothing changes.
pub fn apply_preset(
    entity: &EntityRecord,
    component: Guid,
    size: Vec2,
    choice: &super::layout::PresetChoice,
) -> Option<EntityRecord> {
    let mut after = entity.clone();
    let layout = super::layout::preset_layout(choice.preset, size, 0.0);
    for record in &mut after.components {
        if record.id == component {
            write_layout(record, &layout, choice.key);
        }
    }
    (after != *entity).then_some(after)
}
