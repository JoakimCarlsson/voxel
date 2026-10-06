//! The viewport gizmo of the particle emitter component: the geometry decided
//! in [`super::emitter`] drawn through the viewport's gizmo painter.

use std::rc::Rc;

use voxel_authoring::document::nodes::node_global_transform;
use voxel_document::builtin_schema::PARTICLE_EMITTER;
use voxel_document::{ComponentRecord, Guid};
use voxel_gui::Rgba;
use voxel_math::{Aabb, Transform, Vec3};
use voxel_stage::props::property_asset;

use super::emitter::{
    EmitterGizmo, GizmoCircle as ShapeCircle, GizmoColor, GizmoCone, GizmoSegment as ShapeSegment,
    GizmoSink as ShapeSink, GizmoStroke as ShapeStroke, draw_emitter,
};
use super::inspector::live_emitter;
use crate::app::subsystem::{GizmoContribution, SubsystemRegistry};
use crate::viewport::GizmoScene;
use crate::viewport::gizmo_draw::{
    Color, GizmoCircle, GizmoCone as DrawCone, GizmoDraw, GizmoSegment, GizmoSink, GizmoStroke,
};

/// An 8-bit colour from a toolkit colour.
fn color_of(color: Rgba) -> Color {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::new(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// The emitter gizmo geometry painted through a viewport gizmo painter.
struct Painter<'a> {
    /// Projects world positions.
    draw: &'a GizmoDraw,
    /// Receives the lines.
    sink: &'a mut dyn GizmoSink,
    /// Resolves colour roles.
    roles: [Color; 4],
}

impl Painter<'_> {
    /// The colour of a role.
    fn color(&self, role: GizmoColor) -> Color {
        match role {
            GizmoColor::Error => self.roles[0],
            GizmoColor::Disabled => self.roles[1],
            GizmoColor::Accent => self.roles[2],
            GizmoColor::Secondary => self.roles[3],
        }
    }

    /// The stroke of a role.
    fn stroke(&self, stroke: ShapeStroke) -> GizmoStroke {
        GizmoStroke {
            color: self.color(stroke.color),
            thickness: stroke.thickness,
        }
    }
}

impl ShapeSink for Painter<'_> {
    /// Draws a marker.
    fn marker(&mut self, center: Vec3, size: f32, stroke: ShapeStroke) {
        let stroke = self.stroke(stroke);
        self.draw.marker(self.sink, center, size, stroke);
    }

    /// Draws a circle.
    fn circle(&mut self, circle: ShapeCircle, stroke: ShapeStroke) {
        let stroke = self.stroke(stroke);
        let circle = GizmoCircle {
            center: circle.center,
            normal: circle.normal,
            radius: circle.radius,
        };
        self.draw.circle(self.sink, &circle, stroke);
    }

    /// Draws a box.
    fn bounds(&mut self, transform: Transform, bounds: Aabb, stroke: ShapeStroke) {
        let stroke = self.stroke(stroke);
        self.draw.draw_box(self.sink, &transform, &bounds, stroke);
    }

    /// Draws an arrow.
    fn arrow(&mut self, segment: ShapeSegment, stroke: ShapeStroke) {
        let stroke = self.stroke(stroke);
        let segment = GizmoSegment {
            from: segment.from,
            to: segment.to,
        };
        self.draw.arrow(self.sink, &segment, stroke);
    }

    /// Draws a cone.
    fn cone(&mut self, cone: GizmoCone, color: GizmoColor) {
        let cone = DrawCone {
            apex: cone.apex,
            direction: cone.axis,
            angle_degrees: cone.degrees,
            range: cone.length,
        };
        let color = self.color(color);
        self.draw.cone(self.sink, &cone, color);
    }

    /// Draws a label.
    fn label(&mut self, at: Vec3, color: GizmoColor, text: &str) {
        let color = self.color(color);
        self.draw.label(self.sink, at, color, text);
    }
}

/// Draws an emitter's marker and, when selected, its field box or emission
/// shape, direction, spread and particle bounds.
pub struct ParticleEmitterGizmo;

impl GizmoContribution for ParticleEmitterGizmo {
    /// The particle emitter component key.
    fn component_type(&self) -> &str {
        PARTICLE_EMITTER
    }

    /// Draws the gizmo of one emitter component.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        let palette = scene.theme.palette;
        let roles = [
            color_of(palette.error),
            color_of(palette.text_disabled),
            color_of(palette.accent),
            color_of(palette.text_secondary),
        ];
        let reference = property_asset(component, "effect");
        let effect = if reference.asset.valid()
            && !scene.assets.index().path_for(reference.asset).is_empty()
        {
            scene.assets.particle_effect_of(&reference).ok()
        } else {
            None
        };
        let gizmo = EmitterGizmo {
            global: node_global_transform(scene.content, node),
            effect: effect.as_deref(),
            enabled: component.enabled,
            selected,
            preview_bounds: live_emitter(node).and_then(|live| live.bounds),
        };
        let mut painter = Painter { draw, sink, roles };
        draw_emitter(&mut painter, &gizmo);
    }
}

/// Registers the emitter gizmo.
pub fn register(registry: &mut SubsystemRegistry) {
    registry.add_gizmo(Rc::new(ParticleEmitterGizmo));
}
