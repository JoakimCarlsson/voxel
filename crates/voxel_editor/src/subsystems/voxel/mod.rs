//! The voxel subsystem of the editor: the voxel model inspector with the size
//! of the model in metres, and the bounds gizmo of a voxel body.

use std::cell::Cell;
use std::rc::Rc;

use voxel_authoring::document::ComponentTarget;
use voxel_authoring::document::nodes::node_global_transform;
use voxel_document::builtin_schema::{VOXEL_BODY, VOXEL_MODEL};
use voxel_document::{ComponentRecord, Guid};
use voxel_grid::VOXEL_SIZE_METERS;
use voxel_math::{Aabb, Vec3};
use voxel_stage::bounds::{entity_local_bounds, node_local_bounds};
use voxel_stage::props::{property_bool, property_int, property_string};

use crate::app::context::EditorContext;
use crate::app::message::Message;
use crate::app::subsystem::{
    FrameContribution, FrameInfo, GizmoContribution, InspectorContribution, SubsystemRegistry,
};
use crate::panels::property_table::{PropertyRow, RowContext};
use crate::viewport::GizmoScene;
use crate::viewport::gizmo_draw::{Color, GizmoDraw, GizmoSink, GizmoStroke};
use crate::viewport::recorder::gizmo_color;

/// The size of the model of the primary selection, shared between the frame
/// contribution that measures it and the inspector that shows it.
pub type SharedSize = Rc<Cell<Option<(Guid, Vec3)>>>;

/// The text for the size of a model: its extent in metres.
pub fn size_text(extent: Vec3) -> String {
    format!("{:.3} x {:.3} x {:.3} m", extent.x, extent.y, extent.z)
}

/// Shows the schema rows of a voxel model and its size in metres.
pub struct VoxelModelInspector {
    /// The size measured each frame.
    size: SharedSize,
}

impl InspectorContribution for VoxelModelInspector {
    /// The voxel model component key.
    fn component_type(&self) -> &str {
        VOXEL_MODEL
    }

    /// The schema rows followed by the read-only size.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let mut rows = cx.component_rows(target);
        if let Some((entity, extent)) = self.size.get()
            && entity == target.entity
        {
            rows.push(cx.readonly("Size", &size_text(extent)));
        }
        rows
    }
}

/// Measures the primary selection's model each frame, because measuring may
/// load the model and the inspector cannot.
pub struct ModelMeasure {
    /// Where the measurement goes.
    size: SharedSize,
}

impl FrameContribution for ModelMeasure {
    /// Measures the local bounds of the primary selected entity.
    fn update(&mut self, context: &mut EditorContext, _frame: &FrameInfo) {
        let Some(document) = context.documents.current() else {
            self.size.set(None);
            return;
        };
        let node = document.selection().primary();
        let Some(entity) = document.content().find_entity(node) else {
            self.size.set(None);
            return;
        };
        if entity.find_component(VOXEL_MODEL).is_none() {
            self.size.set(None);
            return;
        }
        let Some(library) = context.assets.library_mut() else {
            return;
        };
        let bounds = entity_local_bounds(&context.registry, library, entity);
        self.size.set(Some((node, bounds.max - bounds.min)));
    }

    /// Forgets the measurement of a closed document.
    fn document_closed(&mut self, _context: &mut EditorContext) {
        self.size.set(None);
    }
}

/// The colour of a voxel body's bounds by its mode.
pub fn body_stroke(mode: &str, scene: &GizmoScene<'_>) -> GizmoStroke {
    let palette = &scene.theme.palette;
    let color = match mode {
        "dynamic" => palette.axis_y,
        "kinematic" => palette.axis_z,
        _ => palette.text_secondary,
    };
    GizmoStroke {
        color: gizmo_color(color),
        thickness: 1.0,
    }
}

/// Outlines the bounds of a selected voxel body, coloured by its mode.
pub struct VoxelBodyGizmo;

impl GizmoContribution for VoxelBodyGizmo {
    /// The voxel body component key.
    fn component_type(&self) -> &str {
        VOXEL_BODY
    }

    /// Draws the local bounds of a selected entity and, when anchored below a
    /// height, the anchored slab; a body held at its sides has its whole
    /// bounds outlined as anchored too.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        if !selected {
            return;
        }
        let local = node_local_bounds(scene.registry, scene.assets, scene.content, node);
        let global = node_global_transform(scene.content, node);
        let mode = property_string(component, "mode", "static");
        draw.draw_box(sink, &global, &local, body_stroke(&mode, scene));
        let warning = gizmo_color(scene.theme.palette.warning);
        let anchored = GizmoStroke {
            color: Color::new(warning.r, warning.g, warning.b, warning.a),
            thickness: 1.0,
        };
        if property_bool(component, "anchor_sides", false) {
            draw.draw_box(sink, &global, &local, anchored);
        }
        let anchor = property_int(component, "anchor_below", -1);
        if anchor >= 0 {
            let height = anchor as f32 * VOXEL_SIZE_METERS;
            let slab = Aabb::new(local.min, Vec3::new(local.max.x, height, local.max.z));
            draw.draw_box(sink, &global, &slab, anchored);
        }
    }
}

/// Registers the voxel model inspector, its measurement and the body gizmo.
pub fn register(registry: &mut SubsystemRegistry) {
    let size: SharedSize = Rc::new(Cell::new(None));
    registry.add_inspector(Box::new(VoxelModelInspector { size: size.clone() }));
    registry.add_frame(Box::new(ModelMeasure { size }));
    registry.add_gizmo(Rc::new(VoxelBodyGizmo));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size reads as three extents in metres.
    #[test]
    fn size_reads_in_metres() {
        assert_eq!(
            size_text(Vec3::new(1.0, 2.5, 0.125)),
            "1.000 x 2.500 x 0.125 m"
        );
    }
}
