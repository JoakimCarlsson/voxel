//! The canvas overlay: draws the frame, rulers, grid, guides and selection
//! handles of the interface being authored over the viewport, and turns
//! pointer input into selection, control drags, guide drags and the commands
//! that record them.

use std::collections::HashMap;

use voxel_authoring::document::{Command, Document, DocumentChange};
use voxel_document::{EntityRecord, Guid};
use voxel_gui::{CursorShape, Palette, Rect as GuiRect, Rgba, Theme};
use voxel_stage::{Preview, Stage};
use voxel_ui::geometry::{Rect, Vec2};
use voxel_ui::world::World;

use super::canvas::{
    ANCHOR_EXTENT, ControlDrag, ControlTree, DragEnd, GRID_MINIMUM_PIXELS, Geometry, GuideDrag,
    HANDLE_EXTENT, Handle, HandleCursor, Hit, RULER_STEP, RULER_THICKNESS, RULER_TICK,
    SAFE_FRACTION, Selected, SnapCandidates, anchor_point, apply_preset, container_owned, hit_test,
    pick_handle, snap_settings, ui_component,
};
use super::guides::GuideLine;
use super::layout::{PointerTarget, PresetChoice, SIDE_COUNT, begins_drag, layout_of};
use crate::app::context::EditorContext;
use crate::app::subsystem::OverlayInput;
use crate::viewport::gizmo_draw::GizmoSink;
use crate::viewport::recorder::{OverlayCommand, Recorder, gizmo_color};

/// The alpha of user guides.
const GUIDE_ALPHA: f32 = 150.0 / 255.0;
/// The alpha of the grid lines.
const GRID_ALPHA: f32 = 40.0 / 255.0;
/// The alpha of the safe-area outline.
const SAFE_ALPHA: f32 = 70.0 / 255.0;
/// The anchor handle sides in drawing order.
const ANCHOR_HANDLES: [Handle; SIDE_COUNT] = [
    Handle::AnchorLeft,
    Handle::AnchorTop,
    Handle::AnchorRight,
    Handle::AnchorBottom,
];

/// The control tree of a stage's interface, for hit testing and snapping.
pub struct StageTree<'a> {
    /// The controls.
    world: &'a World,
    /// The root control of the interface.
    root: voxel_ui::Handle,
}

impl<'a> StageTree<'a> {
    /// The tree of a stage's interface.
    pub fn new(stage: &'a Stage) -> Self {
        Self {
            world: stage.ui().world(),
            root: stage.ui().root(),
        }
    }
}

impl ControlTree for StageTree<'_> {
    type Id = voxel_ui::Handle;

    /// The root control.
    fn root(&self) -> Self::Id {
        self.root
    }

    /// Whether the control itself is shown.
    fn visible(&self, control: Self::Id) -> bool {
        self.world
            .control(control)
            .is_some_and(|control| control.visible)
    }

    /// The rectangle of the control in screen pixels.
    fn global_rect(&self, control: Self::Id) -> Rect {
        self.world.global_rect(control)
    }

    /// The children in drawing order.
    fn children(&self, control: Self::Id) -> Vec<Self::Id> {
        self.world
            .control(control)
            .map(|control| control.children.clone())
            .unwrap_or_default()
    }
}

/// What the overlay produced for one frame.
#[derive(Clone, Debug, Default)]
pub struct CanvasFrame {
    /// Whether the overlay took the pointer, so the viewport must not act on
    /// it.
    pub consumed: bool,
    /// What to paint over the viewport.
    pub commands: Vec<OverlayCommand>,
    /// The cursor the overlay asks for.
    pub cursor: CursorShape,
    /// What the toolbar needs to know.
    pub info: CanvasInfo,
}

/// What the toolbar shows of the selection and the document.
#[derive(Clone, Debug, Default)]
pub struct CanvasInfo {
    /// Whether the overlay is active: the document authors an interface or an
    /// interface instance is selected.
    pub active: bool,
    /// Whether the selected node has an interface component.
    pub editable: bool,
    /// Whether the selected node is free of a container.
    pub movable: bool,
    /// Whether the document has user guides.
    pub any_guide: bool,
    /// The path of the selected interface instance's prefab, when one is
    /// selected.
    pub instance_path: Option<String>,
    /// The selection as the toolbar's presets act on it.
    pub selected: Selected,
}

/// A press of the primary button that was taken by the overlay and has not
/// ended.
#[derive(Debug, Default)]
enum Gesture {
    /// Nothing is held.
    #[default]
    Idle,
    /// A control is being moved or resized.
    Control(Box<ControlDrag>),
    /// A guide is being dragged.
    Guide(GuideDrag),
    /// A press selected a control; the button is held until release.
    Select,
}

/// The state of the canvas overlay between frames.
#[derive(Debug, Default)]
pub struct UiCanvas {
    /// The gesture in progress.
    gesture: Gesture,
    /// The path of the document the overlay last worked on.
    document: String,
}

/// Converts a toolkit rectangle to the interface's.
fn ui_rect(rect: GuiRect) -> Rect {
    Rect::new(
        Vec2::new(rect.left(), rect.top()),
        Vec2::new(rect.width(), rect.height()),
    )
}

/// A point of the screen from an interface vector.
fn screen(point: Vec2) -> [f32; 2] {
    [point.x, point.y]
}

/// A colour as a gizmo colour with its alpha replaced.
fn faded(color: Rgba, alpha: f32) -> crate::viewport::gizmo_draw::Color {
    gizmo_color(color.with_alpha(alpha))
}

/// The cursor a handle asks for.
fn cursor_of(handle: Handle) -> CursorShape {
    match handle.cursor() {
        HandleCursor::Arrow => CursorShape::Arrow,
        HandleCursor::ResizeHorizontal => CursorShape::ResizeHorizontal,
        HandleCursor::ResizeVertical => CursorShape::ResizeVertical,
        HandleCursor::ResizeNorthWestSouthEast => CursorShape::ResizeDiagonalDown,
        HandleCursor::ResizeNorthEastSouthWest => CursorShape::ResizeDiagonalUp,
    }
}

/// The authored controls of the previewed document: the control of each node
/// that has one, keyed by control.
pub fn control_nodes(
    stage: &Stage,
    preview: &Preview,
    document: &Document,
) -> HashMap<voxel_ui::Handle, Guid> {
    let mut nodes = HashMap::new();
    for entity in &document.content().entities {
        let control = preview
            .entity_for(entity.id)
            .and_then(|handle| stage.find_ui_node(handle));
        if let Some(control) = control {
            nodes.insert(control, entity.id);
        }
    }
    nodes
}

/// Describes the primary selected node for the overlay. `editable` needs an
/// interface component and `movable` that no container lays the node out.
pub fn resolve_selection(
    context: &EditorContext,
    document: &Document,
    geometry: &Geometry,
    stage: &Stage,
    preview: &Preview,
) -> (Selected, Option<voxel_ui::Handle>) {
    let mut selected = Selected::default();
    let node = document.selection().primary();
    if !node.valid() {
        return (selected, None);
    }
    selected.node = node;
    selected.parent_size = geometry.reference;
    let Some(entity) = document.content().find_entity(node) else {
        return (selected, None);
    };
    let registry = &context.registry;
    let Some(record) = ui_component(entity, &|kind| registry.is_ui_component(kind)) else {
        return (selected, None);
    };
    selected.editable = true;
    selected.component = record.id;
    selected.layout = layout_of(record);

    let control = preview
        .entity_for(node)
        .and_then(|handle| stage.find_ui_node(handle));
    let world = stage.ui().world();
    let realized = control.and_then(|control| {
        let own = world.control(control)?;
        let parent = own.parent.and_then(|parent| {
            let parent_control = world.control(parent)?;
            Some((world.global_position(parent), parent_control.size))
        });
        Some((Rect::new(own.position, own.size), parent))
    });
    selected.place(geometry, realized);
    let parent = document
        .content()
        .find_entity(document.content().node_parent(node));
    selected.movable = !container_owned(parent, &|kind| registry.is_ui_container(kind));
    (selected, control)
}

impl UiCanvas {
    /// A canvas with no gesture in progress.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a drag of a control or a guide is in progress.
    pub fn dragging(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle)
    }

    /// Ends the gesture in progress; a cancelled control drag restores the
    /// entity and an uncancelled one records its edit as one undo entry.
    pub fn finish(&mut self, context: &mut EditorContext, cancelled: bool) {
        match std::mem::take(&mut self.gesture) {
            Gesture::Idle | Gesture::Select => {}
            Gesture::Guide(drag) => {
                let document = self.document.clone();
                drag.finish(cancelled, &mut context.project_state.guides, &document);
            }
            Gesture::Control(drag) => {
                let node = drag.node;
                let Some(document) = context.documents.current_mut() else {
                    return;
                };
                match drag.finish(cancelled) {
                    DragEnd::Restore(before) => document.preview_entity(node, &before),
                    DragEnd::Commit {
                        before,
                        after,
                        name,
                    } => document.apply(Command::set_entity(
                        before,
                        after,
                        name,
                        DocumentChange::Node,
                    )),
                }
            }
        }
    }

    /// Applies a layout preset to the selected control as one undo entry.
    pub fn apply_preset(context: &mut EditorContext, selected: &Selected, choice: &PresetChoice) {
        let Some(document) = context.documents.current_mut() else {
            return;
        };
        if !selected.editable {
            return;
        }
        let Some(entity) = document.content().find_entity(selected.node).cloned() else {
            return;
        };
        if let Some(after) = apply_preset(&entity, selected.component, selected.local.size, choice)
        {
            document.apply(Command::set_entity(
                entity,
                after,
                "Layout Preset",
                DocumentChange::Node,
            ));
        }
    }

    /// Runs one frame: records the overlay, handles the pointer and the gesture
    /// in progress. `area` is the viewport in window pixels and `reference`
    /// the project's reference resolution.
    pub fn update(
        &mut self,
        context: &mut EditorContext,
        stage: &Stage,
        preview: &Preview,
        theme: &Theme,
        area: GuiRect,
        input: &OverlayInput,
    ) -> CanvasFrame {
        let mut frame = CanvasFrame::default();
        let Some(document) = context.documents.current() else {
            self.finish(context, true);
            return frame;
        };
        let registry = &context.registry;
        let authors_interface = document.content().entities.iter().any(|entity| {
            entity
                .components
                .iter()
                .any(|component| registry.is_ui_component(&component.kind))
        });
        let primary = document.selection().primary();
        let instance = (primary.valid() && document.content().find_instance(primary).is_some())
            .then_some(primary);
        if !authors_interface && instance.is_none() {
            self.finish(context, true);
            return frame;
        }
        let reference = Vec2::new(
            context.project.viewport_width as f32,
            context.project.viewport_height as f32,
        );
        let Some(geometry) = Geometry::new(ui_rect(area), reference) else {
            self.finish(context, true);
            return frame;
        };
        self.document = document.path().to_string_lossy().replace('\\', "/");
        let (selected, control) = resolve_selection(context, document, &geometry, stage, preview);
        let guides_here = context
            .project_state
            .guides
            .iter()
            .any(|guide| guide.document == self.document);
        frame.info = CanvasInfo {
            active: true,
            editable: selected.editable,
            movable: selected.movable,
            any_guide: guides_here,
            instance_path: instance
                .and_then(|id| document.content().find_instance(id))
                .map(|record| record.prefab.last_known_path.clone()),
            selected: selected.clone(),
        };
        if !authors_interface {
            return frame;
        }

        let mut recorder = Recorder::default();
        self.record(&mut recorder, context, theme, &geometry, &selected);

        if self.dragging() {
            frame.consumed = true;
            if input.cancel {
                self.finish(context, true);
            } else if input.down {
                self.drag(context, stage, preview, &geometry, input, control);
            } else {
                self.finish(context, false);
            }
            self.record_dragging(&mut recorder, context, theme, &geometry);
            frame.commands = recorder.into_commands();
            return frame;
        }

        let pointer = Vec2::new(input.pointer[0], input.pointer[1]);
        let handle = if input.hovered {
            pick_handle(&geometry, &selected, pointer)
        } else {
            Handle::None
        };
        if handle != Handle::None && handle != Handle::Body {
            frame.cursor = cursor_of(handle);
        }
        let Some(document) = context.documents.current() else {
            return frame;
        };
        let nodes = control_nodes(stage, preview, document);
        let tree = StageTree::new(stage);
        let mut best: Option<Hit<voxel_ui::Handle>> = None;
        if input.hovered && geometry.area.contains(pointer) {
            hit_test(
                &tree,
                tree.root(),
                pointer,
                &|id| nodes.contains_key(&id),
                &mut best,
            );
        }
        let under = best.map(|hit| hit.control);

        if input.pressed {
            if let Some(drag) = GuideDrag::begin(
                &geometry,
                context.settings.ui_rulers,
                pointer,
                &mut context.project_state.guides,
                &self.document,
            ) {
                self.gesture = Gesture::Guide(drag);
                frame.consumed = true;
            } else {
                let world = stage.ui().world();
                let target = PointerTarget {
                    movable: selected.movable,
                    on_handle: handle != Handle::None,
                    on_edge: handle != Handle::None && handle != Handle::Body,
                    over_descendant: matches!((under, control), (Some(under), Some(control))
                        if under != control && world.is_ancestor_of(control, under)),
                };
                let entity = context
                    .documents
                    .current()
                    .and_then(|document| document.content().find_entity(selected.node).cloned());
                if begins_drag(&target)
                    && let Some(entity) = entity
                {
                    self.gesture = Gesture::Control(Box::new(ControlDrag::begin(
                        &selected,
                        handle,
                        geometry.to_reference(pointer),
                        &entity,
                    )));
                    frame.consumed = true;
                } else if let Some(under) = under
                    && let Some(node) = nodes.get(&under).copied()
                    && let Some(document) = context.documents.current_mut()
                {
                    if input.control {
                        document.selection_mut().toggle(node);
                    } else {
                        document.selection_mut().set(node);
                    }
                    self.gesture = Gesture::Select;
                    frame.consumed = true;
                }
            }
        }
        if !frame.consumed {
            frame.consumed = input.hovered && (handle != Handle::None || under.is_some());
        }
        if matches!(self.gesture, Gesture::Select) && !input.down {
            self.gesture = Gesture::Idle;
        }
        self.record_dragging(&mut recorder, context, theme, &geometry);
        frame.commands = recorder.into_commands();
        frame
    }

    /// Advances the drag in progress to the pointer.
    fn drag(
        &mut self,
        context: &mut EditorContext,
        stage: &Stage,
        preview: &Preview,
        geometry: &Geometry,
        input: &OverlayInput,
        skip: Option<voxel_ui::Handle>,
    ) {
        let pointer = Vec2::new(input.pointer[0], input.pointer[1]);
        match &mut self.gesture {
            Gesture::Idle | Gesture::Select => {}
            Gesture::Guide(drag) => drag.update(geometry, pointer),
            Gesture::Control(drag) => {
                let settings = snap_settings(
                    context.settings.ui_grid,
                    context.settings.ui_grid_step,
                    context.settings.ui_snap,
                    geometry.scale,
                );
                let mut candidates = SnapCandidates::default();
                let Some(document) = context.documents.current() else {
                    return;
                };
                if settings.guides {
                    let nodes = control_nodes(stage, preview, document);
                    let tree = StageTree::new(stage);
                    candidates.collect_controls(
                        &tree,
                        tree.root(),
                        &|id| nodes.contains_key(&id),
                        skip,
                        geometry,
                    );
                    candidates.add_frame(geometry.reference);
                    candidates.add_guides(&context.project_state.guides, &self.document);
                }
                let reference = geometry.to_reference(pointer);
                let node = drag.node;
                let preview_entity: Option<EntityRecord> = drag
                    .update(geometry, reference, &settings, &candidates)
                    .cloned();
                if let (Some(entity), Some(document)) =
                    (preview_entity, context.documents.current_mut())
                {
                    document.preview_entity(node, &entity);
                }
            }
        }
    }

    /// Records the frame, safe area, grid, rulers, guides and selection.
    fn record(
        &self,
        sink: &mut Recorder,
        context: &EditorContext,
        theme: &Theme,
        geometry: &Geometry,
        selected: &Selected,
    ) {
        let palette = &theme.palette;
        let area = geometry.area;
        sink.rect_outline(
            screen(area.position),
            screen(area.end()),
            gizmo_color(palette.border),
            1.0,
        );
        let inset = geometry.reference * SAFE_FRACTION;
        sink.rect_outline(
            screen(geometry.to_screen(inset)),
            screen(geometry.to_screen(geometry.reference - inset)),
            faded(palette.border, SAFE_ALPHA),
            1.0,
        );
        self.record_grid(sink, context, palette, geometry);
        if context.settings.ui_rulers {
            record_rulers(sink, theme, geometry);
        }
        let guide_color = faded(palette.accent, GUIDE_ALPHA);
        for guide in &context.project_state.guides {
            if guide.document == self.document {
                record_guide(sink, geometry, guide.vertical, guide.position, guide_color);
            }
        }
        record_selection(sink, palette, geometry, selected);
    }

    /// Records the grid lines.
    fn record_grid(
        &self,
        sink: &mut Recorder,
        context: &EditorContext,
        palette: &Palette,
        geometry: &Geometry,
    ) {
        let step = context.settings.ui_grid_step;
        if !context.settings.ui_grid || step <= 0.0 || step * geometry.scale < GRID_MINIMUM_PIXELS {
            return;
        }
        let color = faded(palette.border, GRID_ALPHA);
        let area = geometry.area;
        let mut line = 1;
        while line as f32 * step < geometry.reference.x {
            let x = geometry.to_screen(Vec2::new(line as f32 * step, 0.0)).x;
            sink.rect_filled([x, area.top()], [x + 1.0, area.bottom()], color);
            line += 1;
        }
        line = 1;
        while line as f32 * step < geometry.reference.y {
            let y = geometry.to_screen(Vec2::new(0.0, line as f32 * step)).y;
            sink.rect_filled([area.left(), y], [area.right(), y + 1.0], color);
            line += 1;
        }
    }

    /// Records the guide and the alignment lines of the gesture in progress.
    fn record_dragging(
        &self,
        sink: &mut Recorder,
        context: &EditorContext,
        theme: &Theme,
        geometry: &Geometry,
    ) {
        let palette = &theme.palette;
        let _ = context;
        match &self.gesture {
            Gesture::Guide(drag) => record_guide(
                sink,
                geometry,
                drag.vertical,
                drag.position,
                faded(palette.accent, GUIDE_ALPHA),
            ),
            Gesture::Control(drag) => {
                let color = gizmo_color(palette.warning);
                if drag.snapped_x {
                    record_guide(sink, geometry, true, drag.snap_line_x, color);
                }
                if drag.snapped_y {
                    record_guide(sink, geometry, false, drag.snap_line_y, color);
                }
            }
            Gesture::Idle | Gesture::Select => {}
        }
    }
}

/// Records one guide as a thin line across the interface.
fn record_guide(
    sink: &mut Recorder,
    geometry: &Geometry,
    vertical: bool,
    position: f32,
    color: crate::viewport::gizmo_draw::Color,
) {
    let area = geometry.area;
    if vertical {
        let x = geometry.to_screen(Vec2::new(position, 0.0)).x;
        sink.rect_filled([x, area.top()], [x + 1.0, area.bottom()], color);
    } else {
        let y = geometry.to_screen(Vec2::new(0.0, position)).y;
        sink.rect_filled([area.left(), y], [area.right(), y + 1.0], color);
    }
}

/// Records the top and left rulers with a tick every [`RULER_STEP`] reference
/// units.
fn record_rulers(sink: &mut Recorder, theme: &Theme, geometry: &Geometry) {
    let palette = &theme.palette;
    let area = geometry.area;
    let top = geometry.ruler_top();
    let left = geometry.ruler_left();
    let background = gizmo_color(palette.panel_background);
    let text = gizmo_color(palette.text_secondary);
    sink.rect_filled(
        [left, top],
        [area.right(), top + RULER_THICKNESS],
        background,
    );
    sink.rect_filled(
        [left, top],
        [left + RULER_THICKNESS, area.bottom()],
        background,
    );
    let mut tick = 0;
    while tick as f32 * RULER_STEP <= geometry.reference.x {
        let mark = tick as f32 * RULER_STEP;
        let x = geometry.to_screen(Vec2::new(mark, 0.0)).x;
        sink.rect_filled(
            [x, top + RULER_THICKNESS - RULER_TICK],
            [x + 1.0, top + RULER_THICKNESS],
            text,
        );
        sink.text([x + 2.0, top], text, &format!("{}", mark as i32));
        tick += 1;
    }
    tick = 0;
    while tick as f32 * RULER_STEP <= geometry.reference.y {
        let mark = tick as f32 * RULER_STEP;
        let y = geometry.to_screen(Vec2::new(0.0, mark)).y;
        sink.rect_filled(
            [left + RULER_THICKNESS - RULER_TICK, y],
            [left + RULER_THICKNESS, y + 1.0],
            text,
        );
        sink.text([left, y + 2.0], text, &format!("{}", mark as i32));
        tick += 1;
    }
}

/// Records the outline, the eight resize handles and the four anchor handles
/// of the selected control; nothing unless it is editable.
fn record_selection(
    sink: &mut Recorder,
    palette: &Palette,
    geometry: &Geometry,
    selected: &Selected,
) {
    if !selected.editable {
        return;
    }
    let global = selected.global();
    let min = geometry.to_screen(global.position);
    let max = geometry.to_screen(global.end());
    let accent = gizmo_color(palette.accent);
    sink.rect_outline(screen(min), screen(max), accent, 1.5);
    let fill = if selected.movable {
        accent
    } else {
        gizmo_color(palette.text_disabled)
    };
    let mid = Vec2::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5);
    let handles = [
        Vec2::new(min.x, min.y),
        Vec2::new(mid.x, min.y),
        Vec2::new(max.x, min.y),
        Vec2::new(max.x, mid.y),
        Vec2::new(max.x, max.y),
        Vec2::new(mid.x, max.y),
        Vec2::new(min.x, max.y),
        Vec2::new(min.x, mid.y),
    ];
    for handle in handles {
        sink.rect_filled(
            [handle.x - HANDLE_EXTENT, handle.y - HANDLE_EXTENT],
            [handle.x + HANDLE_EXTENT, handle.y + HANDLE_EXTENT],
            fill,
        );
    }
    let warning = gizmo_color(palette.warning);
    for handle in ANCHOR_HANDLES {
        let at = geometry.to_screen(anchor_point(selected, handle.anchor_side()));
        sink.polyline(
            &[
                [at.x, at.y - ANCHOR_EXTENT],
                [at.x + ANCHOR_EXTENT, at.y],
                [at.x, at.y + ANCHOR_EXTENT],
                [at.x - ANCHOR_EXTENT, at.y],
                [at.x, at.y - ANCHOR_EXTENT],
            ],
            warning,
            2.0,
        );
        sink.circle_filled([at.x, at.y], ANCHOR_EXTENT * 0.6, warning);
    }
}

/// The guides of one document, for tests and the toolbar.
pub fn guides_of<'a>(
    guides: &'a [GuideLine],
    document: &'a str,
) -> impl Iterator<Item = &'a GuideLine> {
    guides
        .iter()
        .filter(move |guide| guide.document == document)
}
