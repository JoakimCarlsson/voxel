//! The particle emitter component's editor contribution: the viewport gizmo
//! geometry over an abstract sink and the inspector's counts and button rules.

use voxel_document::{AssetReference, Emission, EmissionShape, ParticleEffect};
use voxel_math::{Aabb, Basis, Transform, Vec3};

use super::effect::field_count;

/// The length of the direction arrow and the spread cone, in metres.
pub const DIRECTION_LENGTH: f32 = 0.6;
/// The number of particles a burst emits when the effect cannot be loaded.
pub const DEFAULT_BURST: u32 = 16;
/// The spread above which a cone is drawn, in degrees.
const MIN_CONE_SPREAD: f32 = 0.5;
/// The spread below which a cone is drawn, in degrees.
const MAX_CONE_SPREAD: f32 = 89.0;
/// The world up direction.
const WORLD_UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// The colour role of a gizmo line, resolved by the drawer from the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoColor {
    /// The error colour, for an emitter without an effect.
    Error,
    /// The disabled text colour.
    Disabled,
    /// The accent colour of a selected emitter.
    Accent,
    /// The secondary text colour of an unselected emitter.
    Secondary,
}

/// A line colour role and thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoStroke {
    /// The colour role.
    pub color: GizmoColor,
    /// The thickness in pixels.
    pub thickness: f32,
}

/// A circle in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoCircle {
    /// The centre.
    pub center: Vec3,
    /// The normal of the circle's plane.
    pub normal: Vec3,
    /// The radius.
    pub radius: f32,
}

/// A segment in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoSegment {
    /// The start.
    pub from: Vec3,
    /// The end.
    pub to: Vec3,
}

/// A cone in world space, given by apex, axis, half angle in degrees and length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoCone {
    /// The apex.
    pub apex: Vec3,
    /// The axis direction.
    pub axis: Vec3,
    /// The half angle in degrees.
    pub degrees: f32,
    /// The length along the axis.
    pub length: f32,
}

/// What the gizmo of an emitter draws into.
pub trait GizmoSink {
    /// Draws a marker at a point with a pixel size.
    fn marker(&mut self, center: Vec3, size: f32, stroke: GizmoStroke);
    /// Draws a circle.
    fn circle(&mut self, circle: GizmoCircle, stroke: GizmoStroke);
    /// Draws the box of a transform around local bounds.
    fn bounds(&mut self, transform: Transform, bounds: Aabb, stroke: GizmoStroke);
    /// Draws a segment with an arrow head at its end.
    fn arrow(&mut self, segment: GizmoSegment, stroke: GizmoStroke);
    /// Draws a cone as its base circle and edges to the apex.
    fn cone(&mut self, cone: GizmoCone, color: GizmoColor);
    /// Draws a text label at a point.
    fn label(&mut self, at: Vec3, color: GizmoColor, text: &str);
}

/// The mean of the column lengths of a basis, negative columns of a mirrored
/// basis included.
fn uniform_scale(basis: &Basis) -> f32 {
    let mut scale = Vec3::new(basis.x.length(), basis.y.length(), basis.z.length());
    if basis.determinant() < 0.0 {
        scale.x = -scale.x;
    }
    (scale.x + scale.y + scale.z) / 3.0
}

/// Draws an emission shape as circles, a box or a point, scaled by the entity's
/// average scale.
pub fn draw_shape(
    sink: &mut dyn GizmoSink,
    global: &Transform,
    emission: &Emission,
    stroke: GizmoStroke,
) {
    let center = global.transform_point(emission.offset);
    let uniform = uniform_scale(&global.basis);
    match emission.shape {
        EmissionShape::Sphere | EmissionShape::SphereSurface => {
            let radius = emission.sphere_radius * uniform;
            for normal in [global.basis.x, global.basis.y, global.basis.z] {
                sink.circle(
                    GizmoCircle {
                        center,
                        normal,
                        radius,
                    },
                    stroke,
                );
            }
        }
        EmissionShape::Box => sink.bounds(
            Transform::new(global.basis, center),
            Aabb::new(-emission.box_extents, emission.box_extents),
            stroke,
        ),
        EmissionShape::Ring => draw_ring(sink, global, emission, (center, uniform), stroke),
        EmissionShape::Point => sink.marker(center, 4.0, stroke),
    }
}

/// Draws the two rings of a ring emission, lifted along its axis by half the
/// height, with the inner ring when it has a radius.
fn draw_ring(
    sink: &mut dyn GizmoSink,
    global: &Transform,
    emission: &Emission,
    (center, uniform): (Vec3, f32),
    stroke: GizmoStroke,
) {
    let axis_size = emission.ring_axis.length();
    let axis = global.basis.apply(if axis_size > 0.0 {
        emission.ring_axis / axis_size
    } else {
        WORLD_UP
    });
    let normal = if axis.length() > 0.0 {
        axis.normalize()
    } else {
        WORLD_UP
    };
    let lift = normal * (emission.ring_height * 0.5 * uniform);
    for offset in [lift, -lift] {
        sink.circle(
            GizmoCircle {
                center: center + offset,
                normal,
                radius: emission.ring_radius * uniform,
            },
            stroke,
        );
        if emission.ring_inner_radius > 0.0 {
            sink.circle(
                GizmoCircle {
                    center: center + offset,
                    normal,
                    radius: emission.ring_inner_radius * uniform,
                },
                stroke,
            );
        }
    }
}

/// What the gizmo of one emitter component needs to draw.
#[derive(Clone, Copy, Debug)]
pub struct EmitterGizmo<'a> {
    /// The global transform of the emitter's entity.
    pub global: Transform,
    /// The effect the emitter references, or `None` when it is missing.
    pub effect: Option<&'a ParticleEffect>,
    /// Whether the component is enabled.
    pub enabled: bool,
    /// Whether the entity is selected.
    pub selected: bool,
    /// The world bounds of the live preview particles, when there are any.
    pub preview_bounds: Option<Aabb>,
}

/// The colour role and stroke of an emitter's gizmo.
pub fn emitter_stroke(gizmo: &EmitterGizmo<'_>) -> GizmoStroke {
    let color = if gizmo.effect.is_none() {
        GizmoColor::Error
    } else if !gizmo.enabled {
        GizmoColor::Disabled
    } else if gizmo.selected {
        GizmoColor::Accent
    } else {
        GizmoColor::Secondary
    };
    GizmoStroke {
        color,
        thickness: if gizmo.selected { 1.5 } else { 1.0 },
    }
}

/// Draws an emitter's marker and, when the entity is selected, a label for a
/// missing effect, or the field box or emission shape, direction arrow, spread
/// cone and live particle bounds.
pub fn draw_emitter(sink: &mut dyn GizmoSink, gizmo: &EmitterGizmo<'_>) {
    let stroke = emitter_stroke(gizmo);
    let origin = gizmo.global.origin;
    sink.marker(origin, if gizmo.selected { 7.0 } else { 5.0 }, stroke);
    let Some(effect) = gizmo.effect else {
        if gizmo.selected {
            sink.label(origin, stroke.color, "no effect");
        }
        return;
    };
    if !gizmo.selected {
        return;
    }
    if effect.field.enabled {
        let half = effect.field.extents * 0.5;
        sink.bounds(
            Transform::new(Basis::IDENTITY, origin),
            Aabb::new(-half, half),
            stroke,
        );
        return;
    }
    draw_shape(sink, &gizmo.global, &effect.emission, stroke);
    draw_direction(sink, gizmo, effect, stroke);
    if let Some(bounds) = gizmo.preview_bounds {
        sink.bounds(
            Transform::IDENTITY,
            bounds,
            GizmoStroke {
                color: GizmoColor::Disabled,
                thickness: 1.0,
            },
        );
    }
}

/// Draws the direction arrow and, for a moderate spread, the spread cone.
fn draw_direction(
    sink: &mut dyn GizmoSink,
    gizmo: &EmitterGizmo<'_>,
    effect: &ParticleEffect,
    stroke: GizmoStroke,
) {
    let size = effect.direction.length();
    if size <= 0.0 {
        return;
    }
    let origin = gizmo.global.origin;
    let direction = gizmo
        .global
        .basis
        .apply(effect.direction / size)
        .normalize();
    sink.arrow(
        GizmoSegment {
            from: origin,
            to: origin + direction * DIRECTION_LENGTH,
        },
        stroke,
    );
    if effect.spread_degrees > MIN_CONE_SPREAD && effect.spread_degrees < MAX_CONE_SPREAD {
        sink.cone(
            GizmoCone {
                apex: origin,
                axis: direction,
                degrees: effect.spread_degrees,
                length: DIRECTION_LENGTH,
            },
            GizmoColor::Disabled,
        );
    }
}

/// The particle count of a live preview emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewEmitter {
    /// The particles alive.
    pub alive: u32,
    /// The share of the full amount the emitter emits.
    pub amount_ratio: f32,
}

/// The read-only row the inspector shows after the schema rows: the field
/// particle count for a field effect, otherwise the alive count; `-` without a
/// preview emitter.
pub fn inspector_count_row(
    effect: Option<&ParticleEffect>,
    emitter: Option<PreviewEmitter>,
) -> (&'static str, String) {
    let dash = || "-".to_owned();
    match effect {
        Some(effect) if effect.field.enabled => (
            "Field particles",
            emitter.map_or_else(dash, |emitter| {
                field_count(&effect.field, emitter.amount_ratio).to_string()
            }),
        ),
        _ => (
            "Alive",
            emitter.map_or_else(dash, |emitter| emitter.alive.to_string()),
        ),
    }
}

/// The project path the Edit effect button opens: the referenced effect's path,
/// empty (disabling the button) when the reference is unset or unindexed.
pub fn edit_effect_path<'a>(
    reference: &AssetReference,
    path_for: impl FnOnce(&AssetReference) -> Option<&'a str>,
) -> &'a str {
    if reference.asset.valid() {
        path_for(reference).unwrap_or("")
    } else {
        ""
    }
}

/// The amount a Burst emits: the effect's amount, or a default without one.
pub fn burst_amount(effect: Option<&ParticleEffect>) -> u32 {
    effect.map_or(DEFAULT_BURST, |effect| effect.amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink recording the calls made on it.
    #[derive(Default)]
    struct Recorder {
        /// The markers drawn.
        markers: Vec<(Vec3, f32)>,
        /// The circles drawn.
        circles: Vec<GizmoCircle>,
        /// The boxes drawn.
        boxes: Vec<(Transform, Aabb)>,
        /// The arrows drawn.
        arrows: Vec<GizmoSegment>,
        /// The cones drawn.
        cones: Vec<GizmoCone>,
        /// The labels drawn.
        labels: Vec<String>,
    }

    impl GizmoSink for Recorder {
        /// Records the marker.
        fn marker(&mut self, center: Vec3, size: f32, _stroke: GizmoStroke) {
            self.markers.push((center, size));
        }

        /// Records the circle.
        fn circle(&mut self, circle: GizmoCircle, _stroke: GizmoStroke) {
            self.circles.push(circle);
        }

        /// Records the box.
        fn bounds(&mut self, transform: Transform, bounds: Aabb, _stroke: GizmoStroke) {
            self.boxes.push((transform, bounds));
        }

        /// Records the arrow.
        fn arrow(&mut self, segment: GizmoSegment, _stroke: GizmoStroke) {
            self.arrows.push(segment);
        }

        /// Records the cone.
        fn cone(&mut self, cone: GizmoCone, _color: GizmoColor) {
            self.cones.push(cone);
        }

        /// Records the label.
        fn label(&mut self, _at: Vec3, _color: GizmoColor, text: &str) {
            self.labels.push(text.to_owned());
        }
    }

    /// Builds the gizmo inputs of an emitter at the origin.
    fn gizmo(effect: Option<&ParticleEffect>, selected: bool) -> EmitterGizmo<'_> {
        EmitterGizmo {
            global: Transform::IDENTITY,
            effect,
            enabled: true,
            selected,
            preview_bounds: None,
        }
    }

    /// A missing effect draws the error marker and a label when selected.
    #[test]
    fn missing_effect() {
        let mut sink = Recorder::default();
        draw_emitter(&mut sink, &gizmo(None, true));
        assert_eq!(sink.markers.len(), 1);
        assert_eq!(sink.labels, vec!["no effect"]);
        assert_eq!(emitter_stroke(&gizmo(None, false)).color, GizmoColor::Error);
        let mut quiet = Recorder::default();
        draw_emitter(&mut quiet, &gizmo(None, false));
        assert!(quiet.labels.is_empty());
    }

    /// An unselected emitter draws only its marker.
    #[test]
    fn unselected_draws_marker_only() {
        let effect = ParticleEffect::default();
        let mut sink = Recorder::default();
        draw_emitter(&mut sink, &gizmo(Some(&effect), false));
        assert_eq!(sink.markers, vec![(Vec3::new(0.0, 0.0, 0.0), 5.0)]);
        assert!(sink.arrows.is_empty() && sink.circles.is_empty());
    }

    /// A selected simulated emitter draws its shape, arrow and cone.
    #[test]
    fn selected_draws_shape_arrow_and_cone() {
        let mut effect = ParticleEffect::default();
        effect.emission.shape = EmissionShape::Sphere;
        effect.emission.sphere_radius = 2.0;
        let mut sink = Recorder::default();
        let mut inputs = gizmo(Some(&effect), true);
        inputs.preview_bounds = Some(Aabb::new(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 2.0, 1.0),
        ));
        draw_emitter(&mut sink, &inputs);
        assert_eq!(sink.circles.len(), 3);
        assert_eq!(sink.circles[0].radius, 2.0);
        assert_eq!(sink.arrows.len(), 1);
        assert!((sink.arrows[0].to.y - DIRECTION_LENGTH).abs() < 1e-5);
        assert_eq!(sink.cones.len(), 1);
        assert_eq!(sink.boxes.len(), 1);
        effect.spread_degrees = 0.25;
        let mut flat = Recorder::default();
        draw_emitter(&mut flat, &gizmo(Some(&effect), true));
        assert!(flat.cones.is_empty());
    }

    /// A field draws its extents box and nothing else.
    #[test]
    fn field_draws_its_box() {
        let mut effect = ParticleEffect::default();
        effect.field.enabled = true;
        effect.field.extents = Vec3::new(4.0, 2.0, 6.0);
        let mut sink = Recorder::default();
        draw_emitter(&mut sink, &gizmo(Some(&effect), true));
        assert_eq!(sink.boxes.len(), 1);
        assert_eq!(sink.boxes[0].1.max, Vec3::new(2.0, 1.0, 3.0));
        assert!(sink.arrows.is_empty());
    }

    /// Rings draw two lifted circles, with inner circles when they have a radius.
    #[test]
    fn ring_draws_lifted_circles() {
        let mut effect = ParticleEffect::default();
        effect.emission.shape = EmissionShape::Ring;
        effect.emission.ring_axis = Vec3::new(0.0, 0.0, 0.0);
        effect.emission.ring_radius = 1.0;
        effect.emission.ring_height = 2.0;
        let mut sink = Recorder::default();
        draw_shape(
            &mut sink,
            &Transform::IDENTITY,
            &effect.emission,
            emitter_stroke(&gizmo(Some(&effect), true)),
        );
        assert_eq!(sink.circles.len(), 2);
        assert_eq!(sink.circles[0].center.y, 1.0);
        assert_eq!(sink.circles[1].center.y, -1.0);
        effect.emission.ring_inner_radius = 0.5;
        let mut inner = Recorder::default();
        draw_shape(
            &mut inner,
            &Transform::IDENTITY,
            &effect.emission,
            emitter_stroke(&gizmo(Some(&effect), true)),
        );
        assert_eq!(inner.circles.len(), 4);
    }

    /// A point shape draws a small marker, a box shape draws a box.
    #[test]
    fn point_and_box_shapes() {
        let mut effect = ParticleEffect::default();
        let stroke = emitter_stroke(&gizmo(Some(&effect), true));
        let mut sink = Recorder::default();
        draw_shape(&mut sink, &Transform::IDENTITY, &effect.emission, stroke);
        assert_eq!(sink.markers.len(), 1);
        effect.emission.shape = EmissionShape::Box;
        effect.emission.box_extents = Vec3::new(1.0, 2.0, 3.0);
        draw_shape(&mut sink, &Transform::IDENTITY, &effect.emission, stroke);
        assert_eq!(sink.boxes.len(), 1);
    }

    /// The stroke role follows enabled, selected and missing effect.
    #[test]
    fn stroke_roles() {
        let effect = ParticleEffect::default();
        let mut inputs = gizmo(Some(&effect), false);
        assert_eq!(emitter_stroke(&inputs).color, GizmoColor::Secondary);
        inputs.selected = true;
        assert_eq!(emitter_stroke(&inputs).color, GizmoColor::Accent);
        assert_eq!(emitter_stroke(&inputs).thickness, 1.5);
        inputs.enabled = false;
        assert_eq!(emitter_stroke(&inputs).color, GizmoColor::Disabled);
    }

    /// The inspector rows and buttons follow the effect and the preview.
    #[test]
    fn inspector_rules() {
        let mut effect = ParticleEffect::default();
        let live = Some(PreviewEmitter {
            alive: 9,
            amount_ratio: 1.0,
        });
        assert_eq!(
            inspector_count_row(Some(&effect), live),
            ("Alive", "9".to_owned())
        );
        assert_eq!(inspector_count_row(None, None), ("Alive", "-".to_owned()));
        effect.field.enabled = true;
        effect.field.density = 1.0;
        effect.field.extents = Vec3::new(2.0, 2.0, 2.0);
        assert_eq!(
            inspector_count_row(Some(&effect), live),
            ("Field particles", "8".to_owned())
        );
        assert_eq!(
            inspector_count_row(Some(&effect), None),
            ("Field particles", "-".to_owned())
        );
        assert_eq!(burst_amount(None), DEFAULT_BURST);
        effect.amount = 99;
        assert_eq!(burst_amount(Some(&effect)), 99);
        let unset = AssetReference::default();
        assert_eq!(edit_effect_path(&unset, |_| Some("a.particles")), "");
        let set = AssetReference {
            asset: voxel_document::Guid::generate(),
            last_known_path: String::new(),
        };
        assert_eq!(
            edit_effect_path(&set, |_| Some("a.particles")),
            "a.particles"
        );
        assert_eq!(edit_effect_path(&set, |_| None), "");
    }
}
