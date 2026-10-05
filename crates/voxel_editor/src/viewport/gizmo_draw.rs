//! Projection of world-space gizmo shapes to the screen and their emission into
//! an abstract two-dimensional sink.

use std::f32::consts::PI;
use voxel_math::{Aabb, Transform, Vec3};
use voxel_scene::CameraSource;

/// The relative length of an arrow head.
const ARROW_HEAD_RATIO: f32 = 0.22;
/// The least reported on-screen size of a meter.
const MINIMUM_PIXELS_PER_METER: f32 = 1e-3;
/// Segments of a drawn circle.
const CIRCLE_SEGMENTS: usize = 48;
/// Segments of a cone's base.
const CONE_SEGMENTS: usize = 32;
/// Every this many grid lines is a major line.
const MAJOR_GRID_STEP: i32 = 10;
/// The world up axis.
const WORLD_UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// An 8-bit RGBA colour.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha.
    pub a: u8,
}

impl Color {
    /// Builds a colour from its channels.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// The same colour with another alpha.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

/// The two-dimensional surface gizmos are emitted into, in screen pixels.
pub trait GizmoSink {
    /// Draws a line segment.
    fn line(&mut self, from: [f32; 2], to: [f32; 2], color: Color, thickness: f32);
    /// Draws connected line segments through the points.
    fn polyline(&mut self, points: &[[f32; 2]], color: Color, thickness: f32);
    /// Draws a filled triangle.
    fn triangle_filled(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], color: Color);
    /// Draws a ring.
    fn circle(&mut self, center: [f32; 2], radius: f32, color: Color, thickness: f32);
    /// Draws a filled disc.
    fn circle_filled(&mut self, center: [f32; 2], radius: f32, color: Color);
    /// Draws text with its top-left corner at the position.
    fn text(&mut self, position: [f32; 2], color: Color, text: &str);
}

/// The screen rectangle and aspect ratio that world positions are projected
/// into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoView {
    /// Top-left corner in pixels.
    pub min: [f32; 2],
    /// Size in pixels.
    pub size: [f32; 2],
    /// The aspect ratio of the projection.
    pub aspect: f32,
}

/// Line colour and thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoStroke {
    /// The colour.
    pub color: Color,
    /// The thickness in pixels.
    pub thickness: f32,
}

/// A line segment in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoSegment {
    /// The start.
    pub from: Vec3,
    /// The end.
    pub to: Vec3,
}

/// A circle in world space, given by centre, plane normal and radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoCircle {
    /// The centre.
    pub center: Vec3,
    /// The plane normal.
    pub normal: Vec3,
    /// The radius.
    pub radius: f32,
}

/// A cone in world space, given by apex, axis direction, half angle in degrees
/// and length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoCone {
    /// The apex.
    pub apex: Vec3,
    /// The axis direction.
    pub direction: Vec3,
    /// The half angle in degrees.
    pub angle_degrees: f32,
    /// The length along the axis.
    pub range: f32,
}

/// A ground grid centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoGrid {
    /// The half extent.
    pub extent: f32,
    /// The line spacing.
    pub spacing: f32,
    /// The colour of minor lines.
    pub minor: Color,
    /// The colour of every tenth line.
    pub major: Color,
}

/// Returns a unit vector perpendicular to an axis.
pub fn any_perpendicular(axis: Vec3) -> Vec3 {
    let reference = if axis.y.abs() < 0.9 {
        WORLD_UP
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    reference.cross(axis).normalize()
}

/// Projects world-space shapes through a camera and emits them into a sink.
#[derive(Clone, Copy, Debug)]
pub struct GizmoDraw {
    /// The camera to project through.
    camera: CameraSource,
    /// The screen rectangle and aspect to project into.
    view: GizmoView,
}

impl GizmoDraw {
    /// Creates a drawer projecting through a camera into a view.
    pub fn new(camera: CameraSource, view: GizmoView) -> Self {
        Self { camera, view }
    }

    /// Projects a world position to screen pixels; none when it is behind the
    /// camera.
    pub fn project(&self, world: Vec3) -> Option<[f32; 2]> {
        if self.camera.is_behind(world) {
            return None;
        }
        let ndc = self.camera.unproject(world, self.view.aspect)?;
        Some([
            self.view.min[0] + (((ndc[0] * 0.5) + 0.5) * self.view.size[0]),
            self.view.min[1] + ((0.5 - (ndc[1] * 0.5)) * self.view.size[1]),
        ])
    }

    /// Estimates the on-screen size of one meter at a world position.
    pub fn pixels_per_meter(&self, world: Vec3) -> f32 {
        let right = self.camera.camera_transform().basis.x;
        let (Some(here), Some(there)) = (self.project(world), self.project(world + right)) else {
            return MINIMUM_PIXELS_PER_METER;
        };
        let dx = there[0] - here[0];
        let dy = there[1] - here[1];
        voxel_math::max(((dx * dx) + (dy * dy)).sqrt(), MINIMUM_PIXELS_PER_METER)
    }

    /// Draws a segment; nothing is drawn when an end is behind the camera.
    pub fn line(&self, sink: &mut dyn GizmoSink, segment: &GizmoSegment, stroke: GizmoStroke) {
        let (Some(start), Some(end)) = (self.project(segment.from), self.project(segment.to))
        else {
            return;
        };
        sink.line(start, end, stroke.color, stroke.thickness);
    }

    /// Draws a segment with a filled arrow head at its end.
    pub fn arrow(&self, sink: &mut dyn GizmoSink, segment: &GizmoSegment, stroke: GizmoStroke) {
        self.line(sink, segment, stroke);
        let direction = segment.to - segment.from;
        let span = direction.length();
        if span <= 0.0 {
            return;
        }
        let axis = direction / span;
        let side = any_perpendicular(axis) * (span * ARROW_HEAD_RATIO * 0.45);
        let base = segment.to - (axis * (span * ARROW_HEAD_RATIO));
        let (Some(tip), Some(left), Some(right)) = (
            self.project(segment.to),
            self.project(base + side),
            self.project(base - side),
        ) else {
            return;
        };
        sink.triangle_filled(tip, left, right, stroke.color);
    }

    /// Draws the twelve edges of a transformed box.
    pub fn draw_box(
        &self,
        sink: &mut dyn GizmoSink,
        transform: &Transform,
        local: &Aabb,
        stroke: GizmoStroke,
    ) {
        let (low, high) = (local.min, local.max);
        let corners = [
            Vec3::new(low.x, low.y, low.z),
            Vec3::new(high.x, low.y, low.z),
            Vec3::new(high.x, high.y, low.z),
            Vec3::new(low.x, high.y, low.z),
            Vec3::new(low.x, low.y, high.z),
            Vec3::new(high.x, low.y, high.z),
            Vec3::new(high.x, high.y, high.z),
            Vec3::new(low.x, high.y, high.z),
        ];
        let world = corners.map(|corner| transform.transform_point(corner));
        const EDGES: [(usize, usize); 12] = [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        for (first, second) in EDGES {
            let segment = GizmoSegment {
                from: world[first],
                to: world[second],
            };
            self.line(sink, &segment, stroke);
        }
    }

    /// Draws a ring of world points as connected runs of projected points.
    #[allow(
        clippy::too_many_arguments,
        reason = "a ring is fully described by its frame, radius and stroke"
    )]
    fn ring(
        &self,
        sink: &mut dyn GizmoSink,
        center: Vec3,
        first: Vec3,
        second: Vec3,
        radius: f32,
        segments: usize,
        stroke: GizmoStroke,
    ) {
        let mut run: Vec<[f32; 2]> = Vec::with_capacity(segments + 1);
        let mut previous = self.project(center + (first * radius));
        if let Some(point) = previous {
            run.push(point);
        }
        for step in 1..=segments {
            let angle = (2.0 * PI * step as f32) / segments as f32;
            let point = self.project(
                center + (first * (angle.cos() * radius)) + (second * (angle.sin() * radius)),
            );
            match (previous, point) {
                (Some(_), Some(current)) => run.push(current),
                (None, Some(current)) => {
                    run.clear();
                    run.push(current);
                }
                (Some(_), None) => {
                    if run.len() > 1 {
                        sink.polyline(&run, stroke.color, stroke.thickness);
                    }
                    run.clear();
                }
                (None, None) => {}
            }
            previous = point;
        }
        if run.len() > 1 {
            sink.polyline(&run, stroke.color, stroke.thickness);
        }
    }

    /// Draws a circle as a polyline.
    pub fn circle(&self, sink: &mut dyn GizmoSink, circle: &GizmoCircle, stroke: GizmoStroke) {
        let axis = circle.normal.normalize();
        let first = any_perpendicular(axis);
        let second = axis.cross(first);
        self.ring(
            sink,
            circle.center,
            first,
            second,
            circle.radius,
            CIRCLE_SEGMENTS,
            stroke,
        );
    }

    /// Draws a cone as its base circle and four edges to the apex.
    pub fn cone(&self, sink: &mut dyn GizmoSink, cone: &GizmoCone, color: Color) {
        let stroke = GizmoStroke {
            color,
            thickness: 1.0,
        };
        let axis = cone.direction.normalize();
        let half_angle = voxel_math::clamp(cone.angle_degrees, 1.0, 89.0) * (PI / 180.0);
        let center = cone.apex + (axis * cone.range);
        let radius = cone.range * half_angle.tan();
        let first = any_perpendicular(axis);
        let second = axis.cross(first);
        self.ring(sink, center, first, second, radius, CONE_SEGMENTS, stroke);
        for offset in [
            first * radius,
            -(first * radius),
            second * radius,
            -(second * radius),
        ] {
            let segment = GizmoSegment {
                from: cone.apex,
                to: center + offset,
            };
            self.line(sink, &segment, stroke);
        }
    }

    /// Draws a ring with a filled dot at a world position.
    pub fn marker(&self, sink: &mut dyn GizmoSink, center: Vec3, radius: f32, stroke: GizmoStroke) {
        let Some(point) = self.project(center) else {
            return;
        };
        sink.circle(point, radius, stroke.color, stroke.thickness);
        sink.circle_filled(point, radius * 0.35, stroke.color);
    }

    /// Draws text at a world position.
    pub fn label(&self, sink: &mut dyn GizmoSink, world: Vec3, color: Color, text: &str) {
        if let Some(point) = self.project(world) {
            sink.text(point, color, text);
        }
    }

    /// Draws a grid on the XZ plane; every tenth line uses the major colour and
    /// nothing is drawn for a non-positive spacing.
    pub fn grid(&self, sink: &mut dyn GizmoSink, plan: &GizmoGrid) {
        if plan.spacing <= 0.0 {
            return;
        }
        let steps = (plan.extent / plan.spacing) as i32;
        for step in -steps..=steps {
            let offset = step as f32 * plan.spacing;
            let color = if step % MAJOR_GRID_STEP == 0 {
                plan.major
            } else {
                plan.minor
            };
            let stroke = GizmoStroke {
                color,
                thickness: 1.0,
            };
            let along_z = GizmoSegment {
                from: Vec3::new(offset, 0.0, -plan.extent),
                to: Vec3::new(offset, 0.0, plan.extent),
            };
            let along_x = GizmoSegment {
                from: Vec3::new(-plan.extent, 0.0, offset),
                to: Vec3::new(plan.extent, 0.0, offset),
            };
            self.line(sink, &along_z, stroke);
            self.line(sink, &along_x, stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_math::projection::ClipRange;

    /// A sink that records what it was asked to draw.
    #[derive(Default)]
    struct Recorder {
        /// Line segments.
        lines: Vec<([f32; 2], [f32; 2])>,
        /// Polylines.
        polylines: usize,
        /// Filled triangles.
        triangles: usize,
        /// Strings.
        texts: Vec<String>,
    }

    impl GizmoSink for Recorder {
        /// Records a line.
        fn line(&mut self, from: [f32; 2], to: [f32; 2], _: Color, _: f32) {
            self.lines.push((from, to));
        }
        /// Records a polyline.
        fn polyline(&mut self, _: &[[f32; 2]], _: Color, _: f32) {
            self.polylines += 1;
        }
        /// Records a triangle.
        fn triangle_filled(&mut self, _: [f32; 2], _: [f32; 2], _: [f32; 2], _: Color) {
            self.triangles += 1;
        }
        /// Ignores a ring.
        fn circle(&mut self, _: [f32; 2], _: f32, _: Color, _: f32) {}
        /// Ignores a disc.
        fn circle_filled(&mut self, _: [f32; 2], _: f32, _: Color) {}
        /// Records text.
        fn text(&mut self, _: [f32; 2], _: Color, text: &str) {
            self.texts.push(text.to_owned());
        }
    }

    /// A drawer for a camera at z = 5 looking at the origin on a 100 pixel view.
    fn drawer() -> GizmoDraw {
        let camera = CameraSource {
            transform: Transform::new(voxel_math::Basis::IDENTITY, Vec3::new(0.0, 0.0, 5.0)),
            orthographic: false,
            fov_degrees: 60.0,
            size: 10.0,
            clip: ClipRange {
                z_near: 0.1,
                z_far: 100.0,
            },
            keep_width: false,
            h_offset: 0.0,
            v_offset: 0.0,
        };
        GizmoDraw::new(
            camera,
            GizmoView {
                min: [0.0, 0.0],
                size: [100.0, 100.0],
                aspect: 1.0,
            },
        )
    }

    #[test]
    fn origin_projects_to_the_centre_and_behind_is_none() {
        let draw = drawer();
        let centre = draw.project(Vec3::ZERO);
        assert!(centre.is_some_and(|p| (p[0] - 50.0).abs() < 1e-3 && (p[1] - 50.0).abs() < 1e-3));
        assert!(draw.project(Vec3::new(0.0, 0.0, 10.0)).is_none());
        assert!(draw.pixels_per_meter(Vec3::ZERO) > 1.0);
    }

    #[test]
    fn shapes_emit_into_the_sink() {
        let draw = drawer();
        let stroke = GizmoStroke {
            color: Color::new(255, 0, 0, 255),
            thickness: 2.0,
        };
        let mut sink = Recorder::default();
        draw.arrow(
            &mut sink,
            &GizmoSegment {
                from: Vec3::ZERO,
                to: Vec3::new(1.0, 0.0, 0.0),
            },
            stroke,
        );
        assert_eq!(sink.lines.len(), 1);
        assert_eq!(sink.triangles, 1);

        draw.circle(
            &mut sink,
            &GizmoCircle {
                center: Vec3::ZERO,
                normal: Vec3::new(0.0, 1.0, 0.0),
                radius: 1.0,
            },
            stroke,
        );
        assert_eq!(sink.polylines, 1);

        draw.draw_box(
            &mut sink,
            &Transform::IDENTITY,
            &Aabb::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)),
            stroke,
        );
        assert_eq!(sink.lines.len(), 13);

        draw.label(&mut sink, Vec3::ZERO, stroke.color, "origin");
        assert_eq!(sink.texts, vec!["origin".to_owned()]);

        let mut grid = Recorder::default();
        draw.grid(
            &mut grid,
            &GizmoGrid {
                extent: 2.0,
                spacing: 1.0,
                minor: stroke.color,
                major: stroke.color,
            },
        );
        assert_eq!(grid.lines.len(), 10);
        draw.grid(
            &mut grid,
            &GizmoGrid {
                extent: 2.0,
                spacing: 0.0,
                minor: stroke.color,
                major: stroke.color,
            },
        );
        assert_eq!(grid.lines.len(), 10);
    }
}
