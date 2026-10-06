//! The light subsystem of the editor: the gizmos of directional, point and
//! spot lights, tinted with the light's own colour.

use std::rc::Rc;

use voxel_authoring::document::nodes::node_global_transform;
use voxel_document::builtin_schema::{DIRECTIONAL_LIGHT, POINT_LIGHT, SPOT_LIGHT};
use voxel_document::{Color as LightColor, ComponentRecord, Guid};
use voxel_math::Vec3;
use voxel_stage::props::{property_color, property_float};

use crate::app::subsystem::{GizmoContribution, SubsystemRegistry};
use crate::viewport::GizmoScene;
use crate::viewport::gizmo_draw::{
    Color, GizmoCircle, GizmoCone, GizmoDraw, GizmoSegment, GizmoSink, GizmoStroke,
};

/// The alpha of a gizmo of a node that is not selected.
const IDLE_ALPHA: u8 = 140;
/// The length of the direction line of a directional light.
const DIRECTION_LENGTH: f32 = 1.0;

/// The colour of a light's gizmo: the light's colour, fainter while its node is
/// not selected.
pub fn light_tint(component: &ComponentRecord, selected: bool) -> Color {
    let tint = property_color(component, "color", LightColor::default());
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::new(
        channel(tint.r),
        channel(tint.g),
        channel(tint.b),
        if selected { 255 } else { IDLE_ALPHA },
    )
}

/// Draws the gizmo of one light type.
pub struct LightGizmo {
    /// The component key of the light type.
    kind: &'static str,
}

impl LightGizmo {
    /// The gizmo of a light type.
    pub const fn new(kind: &'static str) -> Self {
        Self { kind }
    }
}

impl GizmoContribution for LightGizmo {
    /// The light component key this gizmo draws.
    fn component_type(&self) -> &str {
        self.kind
    }

    /// Draws a marker plus a direction line for directional lights, a cone for
    /// spot lights and range rings for point lights.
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
        let color = light_tint(component, selected);
        let direction = -global.basis.z;
        let stroke = GizmoStroke {
            color,
            thickness: 1.0,
        };
        draw.marker(
            sink,
            global.origin,
            if selected { 7.0 } else { 5.0 },
            stroke,
        );
        if self.kind == DIRECTIONAL_LIGHT {
            draw.line(
                sink,
                &GizmoSegment {
                    from: global.origin,
                    to: global.origin + direction * DIRECTION_LENGTH,
                },
                GizmoStroke {
                    color,
                    thickness: 1.5,
                },
            );
            return;
        }
        let range = property_float(component, "range", 5.0);
        if self.kind == SPOT_LIGHT {
            draw.cone(
                sink,
                &GizmoCone {
                    apex: global.origin,
                    direction,
                    angle_degrees: property_float(component, "angle_degrees", 45.0) * 0.5,
                    range,
                },
                color,
            );
            return;
        }
        for normal in [Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0)] {
            draw.circle(
                sink,
                &GizmoCircle {
                    center: global.origin,
                    normal,
                    radius: range,
                },
                stroke,
            );
        }
    }
}

/// Registers the gizmos of the three light types.
pub fn register(registry: &mut SubsystemRegistry) {
    for kind in [DIRECTIONAL_LIGHT, POINT_LIGHT, SPOT_LIGHT] {
        registry.add_gizmo(Rc::new(LightGizmo::new(kind)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_document::{PropertyEntry, PropertyType, PropertyValue};

    /// A light component with a colour.
    fn light(color: LightColor) -> ComponentRecord {
        ComponentRecord {
            kind: POINT_LIGHT.to_owned(),
            properties: vec![PropertyEntry {
                key: "color".to_owned(),
                value: PropertyValue {
                    color,
                    ..PropertyValue::of_kind(PropertyType::Color)
                },
            }],
            ..ComponentRecord::default()
        }
    }

    /// The tint is the light colour, fainter when not selected.
    #[test]
    fn tint_follows_the_light_colour() {
        let component = light(LightColor::new(1.0, 0.5, 0.0));
        assert_eq!(light_tint(&component, true), Color::new(255, 128, 0, 255));
        assert_eq!(
            light_tint(&component, false),
            Color::new(255, 128, 0, IDLE_ALPHA)
        );
    }

    /// A light without a colour is white.
    #[test]
    fn missing_colour_is_white() {
        let component = ComponentRecord::default();
        assert_eq!(light_tint(&component, true), Color::new(255, 255, 255, 255));
    }
}
