//! The camera subsystem of the editor: the frustum gizmo of a camera
//! component.

use std::rc::Rc;

use voxel_authoring::document::nodes::node_global_transform;
use voxel_document::{ComponentRecord, Guid, builtin_schema::CAMERA};
use voxel_math::Vec3;
use voxel_stage::props::{property_bool, property_float, property_string};

use crate::app::subsystem::{GizmoContribution, SubsystemRegistry};
use crate::viewport::GizmoScene;
use crate::viewport::gizmo_draw::{Color, GizmoDraw, GizmoSegment, GizmoSink, GizmoStroke};

/// How far in front of the camera its frustum rectangle is drawn.
const GIZMO_DEPTH: f32 = 1.5;
/// The tint of a camera gizmo, as red, green and blue.
const TINT: [u8; 3] = [140, 199, 255];
/// The alpha of a gizmo of a node that is not selected.
const IDLE_ALPHA: u8 = 140;
/// How far the up marker above the frustum reaches, relative to its half
/// height.
const UP_MARKER: f32 = 0.35;

/// The half height of the frustum rectangle: from the field of view of a
/// perspective camera, from the size of an orthographic one.
pub fn frustum_half_height(component: &ComponentRecord) -> f32 {
    if property_string(component, "projection", "perspective") == "perspective" {
        let half_fov = (property_float(component, "fov_degrees", 75.0) * 0.5).to_radians();
        half_fov.tan() * GIZMO_DEPTH
    } else {
        property_float(component, "size", 1.0) * 0.5
    }
}

/// Draws a camera's frustum outline at a fixed depth.
pub struct CameraGizmo;

impl GizmoContribution for CameraGizmo {
    /// The camera component key.
    fn component_type(&self) -> &str {
        CAMERA
    }

    /// Draws the marker, the frustum rectangle with lines to its corners, an
    /// up marker and the word `current` for the current camera.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        let global = node_global_transform(scene.content, node);
        let alpha = if selected { 255 } else { IDLE_ALPHA };
        let color = Color::new(TINT[0], TINT[1], TINT[2], alpha);
        let stroke = GizmoStroke {
            color,
            thickness: if selected { 1.5 } else { 1.0 },
        };
        draw.marker(
            sink,
            global.origin,
            if selected { 7.0 } else { 5.0 },
            stroke,
        );

        let half = frustum_half_height(component);
        let forward = -global.basis.z * GIZMO_DEPTH;
        let right = global.basis.x * half;
        let up = global.basis.y * half;
        let center = global.origin + forward;
        let corners: [Vec3; 4] = [
            center - right - up,
            center + right - up,
            center + right + up,
            center - right + up,
        ];
        for (index, from) in corners.iter().enumerate() {
            let to = corners[(index + 1) % corners.len()];
            draw.line(sink, &GizmoSegment { from: *from, to }, stroke);
            draw.line(
                sink,
                &GizmoSegment {
                    from: global.origin,
                    to: *from,
                },
                stroke,
            );
        }
        for corner in &corners[2..] {
            draw.line(
                sink,
                &GizmoSegment {
                    from: *corner,
                    to: *corner + up * UP_MARKER,
                },
                stroke,
            );
        }
        if property_bool(component, "current", false) {
            draw.label(sink, global.origin, color, "current");
        }
    }
}

/// Registers the camera gizmo.
pub fn register(registry: &mut SubsystemRegistry) {
    registry.add_gizmo(Rc::new(CameraGizmo));
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_document::{PropertyEntry, PropertyValue};

    /// A camera component with the given properties.
    fn camera(projection: &str, fov: f32, size: f32) -> ComponentRecord {
        let text = |value: &str| PropertyValue {
            text: value.to_owned(),
            ..PropertyValue::of_kind(voxel_document::PropertyType::Enum)
        };
        let number = |value: f32| PropertyValue {
            number: value,
            ..PropertyValue::of_kind(voxel_document::PropertyType::Float)
        };
        ComponentRecord {
            kind: CAMERA.to_owned(),
            properties: vec![
                PropertyEntry {
                    key: "projection".to_owned(),
                    value: text(projection),
                },
                PropertyEntry {
                    key: "fov_degrees".to_owned(),
                    value: number(fov),
                },
                PropertyEntry {
                    key: "size".to_owned(),
                    value: number(size),
                },
            ],
            ..ComponentRecord::default()
        }
    }

    /// A perspective camera's frustum follows its field of view and an
    /// orthographic one its size.
    #[test]
    fn frustum_follows_projection() {
        let wide = frustum_half_height(&camera("perspective", 90.0, 4.0));
        assert!((wide - GIZMO_DEPTH).abs() < 1e-4);
        assert!((frustum_half_height(&camera("orthographic", 90.0, 4.0)) - 2.0).abs() < 1e-6);
    }
}
