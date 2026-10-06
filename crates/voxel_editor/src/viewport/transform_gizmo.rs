//! The move and rotate handles of the selected node: hover, drag anchoring,
//! previewing and committing, over an abstract target and an abstract sink.

use crate::viewport::gizmo_draw::{
    Color, GizmoCircle, GizmoDraw, GizmoSegment, GizmoSink, GizmoStroke,
};
use crate::viewport::picking::{PickRay, closest_point_on_axis, ray_plane_point};
use std::f32::consts::PI;
use voxel_math::{Basis, Quat, Transform, Vec3};

/// Length of the move handles in pixels.
const HANDLE_PIXELS: f32 = 90.0;
/// Radius of the rotate rings in pixels.
const ROTATE_PIXELS: f32 = 100.0;
/// Pixels within which a handle is hovered.
const HIT_PIXELS: f32 = 9.0;
/// Radius of the screen-plane handle in pixels.
const SCREEN_HANDLE_PIXELS: f32 = 12.0;
/// Thickness of a handle line in pixels.
const AXIS_THICKNESS: f32 = 2.0;
/// Half length of the guide line along a dragged axis.
const GUIDE_METERS: f32 = 1000.0;
/// Alpha of a guide line.
const GUIDE_ALPHA: u8 = 120;
/// Segments used to hit-test a rotate ring.
const HIT_SEGMENTS: usize = 48;
/// The world up axis.
const WORLD_UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// The active viewport tool.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GizmoMode {
    /// Picking only; no handles.
    Select,
    /// Translate handles.
    Move,
    /// Rotate rings.
    Rotate,
}

/// Whether gizmo axes follow the world or the selected node.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GizmoSpace {
    /// The world axes.
    World,
    /// The node's own axes.
    Local,
}

/// Pointer and key state for one frame of gizmo interaction, with the picking
/// ray under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoInput {
    /// Whether the pointer is over the viewport.
    pub hovered: bool,
    /// The pointer position in pixels.
    pub pointer: [f32; 2],
    /// The picking ray under the pointer.
    pub ray: PickRay,
    /// Whether the button went down this frame.
    pub pressed: bool,
    /// Whether the button is down.
    pub down: bool,
    /// Whether the button went up this frame.
    pub released: bool,
    /// Whether the drag is cancelled.
    pub cancel: bool,
    /// The axis a key constrains the drag to, or -1 for none.
    pub constrain_axis: i32,
    /// Whether the constraint is the plane normal to the axis.
    pub constrain_plane: bool,
}

impl Default for GizmoInput {
    /// An idle pointer with no constraint.
    fn default() -> Self {
        Self {
            hovered: false,
            pointer: [0.0, 0.0],
            ray: PickRay::default(),
            pressed: false,
            down: false,
            released: false,
            cancel: false,
            constrain_axis: -1,
            constrain_plane: false,
        }
    }
}

/// The colours the gizmo is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoColors {
    /// The colours of the x, y and z axes.
    pub axes: [Color; 3],
    /// The colour of a hovered or dragged handle.
    pub accent: Color,
    /// The colour of the idle screen handle.
    pub secondary: Color,
}

/// What the gizmo manipulates: the document's nodes, with live previews and one
/// committed edit per drag.
pub trait GizmoTarget {
    /// The handle of a node.
    type Node: Copy + PartialEq;

    /// Tells whether the node exists.
    fn has_node(&self, node: Self::Node) -> bool;
    /// The global transform of a node.
    fn global_transform(&self, node: Self::Node) -> Transform;
    /// The pivot the handles are drawn at.
    fn pivot(&self, node: Self::Node) -> Vec3;
    /// The global rotation of the node's parent, identity at the root.
    fn parent_basis(&self, node: Self::Node) -> Basis;
    /// The local transform of a node, as previewed so far.
    fn local_transform(&self, node: Self::Node) -> Transform;
    /// Shows a local transform without recording an edit.
    fn preview(&mut self, node: Self::Node, transform: &Transform);
    /// Records the edit from `before` to `after` as one undo entry.
    fn commit(&mut self, node: Self::Node, before: &Transform, after: &Transform, label: &str);
}

/// One draggable part of the gizmo: an axis, an axis-normal plane, or the
/// screen plane.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Handle {
    /// Nothing.
    None,
    /// The x axis.
    AxisX,
    /// The y axis.
    AxisY,
    /// The z axis.
    AxisZ,
    /// The plane normal to x.
    PlaneX,
    /// The plane normal to y.
    PlaneY,
    /// The plane normal to z.
    PlaneZ,
    /// The plane facing the screen.
    Screen,
}

impl Handle {
    /// The axis handle of an index.
    fn axis(index: usize) -> Self {
        match index {
            0 => Self::AxisX,
            1 => Self::AxisY,
            _ => Self::AxisZ,
        }
    }

    /// The plane handle of an index.
    fn plane(index: usize) -> Self {
        match index {
            0 => Self::PlaneX,
            1 => Self::PlaneY,
            _ => Self::PlaneZ,
        }
    }

    /// The axis index of an axis or plane handle, or -1 for others.
    fn axis_index(self) -> i32 {
        match self {
            Self::AxisX | Self::PlaneX => 0,
            Self::AxisY | Self::PlaneY => 1,
            Self::AxisZ | Self::PlaneZ => 2,
            Self::None | Self::Screen => -1,
        }
    }

    /// Tells whether the handle is an axis-normal plane.
    fn is_plane(self) -> bool {
        matches!(self, Self::PlaneX | Self::PlaneY | Self::PlaneZ)
    }
}

/// Returns the distance from a point to a segment, in pixels.
fn segment_distance(point: [f32; 2], from: [f32; 2], to: [f32; 2]) -> f32 {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let square = (dx * dx) + (dy * dy);
    if square <= 0.0 {
        let ox = point[0] - from[0];
        let oy = point[1] - from[1];
        return ((ox * ox) + (oy * oy)).sqrt();
    }
    let travel = voxel_math::clamp(
        (((point[0] - from[0]) * dx) + ((point[1] - from[1]) * dy)) / square,
        0.0,
        1.0,
    );
    let cx = from[0] + (dx * travel) - point[0];
    let cy = from[1] + (dy * travel) - point[1];
    ((cx * cx) + (cy * cy)).sqrt()
}

/// Returns the unit vector of a basis axis: 0 for x, 1 for y, else z.
fn axis_vector(basis: &Basis, axis: i32) -> Vec3 {
    match axis {
        0 => basis.x.normalize(),
        1 => basis.y.normalize(),
        _ => basis.z.normalize(),
    }
}

/// Returns a unit vector in the plane with the given normal.
fn plane_tangent(normal: Vec3) -> Vec3 {
    let reference = if normal.y.abs() < 0.9 {
        WORLD_UP
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    normal.cross(reference).normalize()
}

/// Returns the screen distance from the pointer to a projected circle.
fn circle_distance(draw: &GizmoDraw, pointer: [f32; 2], circle: &GizmoCircle) -> f32 {
    let axis = circle.normal.normalize();
    let first = plane_tangent(axis);
    let second = axis.cross(first);
    let mut best = f32::MAX;
    let mut previous = draw.project(circle.center + (first * circle.radius));
    for step in 1..=HIT_SEGMENTS {
        let angle = (2.0 * PI * step as f32) / HIT_SEGMENTS as f32;
        let point = draw.project(
            circle.center
                + (first * (angle.cos() * circle.radius))
                + (second * (angle.sin() * circle.radius)),
        );
        if let (Some(from), Some(to)) = (previous, point) {
            best = voxel_math::min(best, segment_distance(pointer, from, to));
        }
        previous = point;
    }
    best
}

/// Returns the angle of the ray's hit point around an origin within a plane.
fn plane_angle(ray: &PickRay, origin: Vec3, normal: Vec3) -> f32 {
    let point = ray_plane_point(ray, origin, normal).unwrap_or(origin);
    let reference = point - origin;
    let first = plane_tangent(normal);
    let second = normal.cross(first);
    reference.dot(second).atan2(reference.dot(first))
}

/// The move and rotate handles of the selected node, with drag state; edits go
/// through the target as one undo entry per drag.
#[derive(Clone, Copy, Debug)]
pub struct TransformGizmo<N> {
    /// The handle under the pointer.
    hovered: Handle,
    /// The handle being dragged.
    dragging: Handle,
    /// The node being dragged.
    node: Option<N>,
    /// The local transform when the drag began.
    before: Transform,
    /// Where the pointer grabbed the handle.
    grab_point: Vec3,
    /// The pivot when the drag began.
    grab_origin: Vec3,
    /// The node's global origin when the drag began.
    grab_node_origin: Vec3,
    /// The normal of the screen plane when the drag began.
    grab_normal: Vec3,
    /// The axis frame when the drag began.
    grab_basis: Basis,
    /// The angle the pointer grabbed a ring at.
    grab_angle: f32,
}

impl<N> Default for TransformGizmo<N> {
    /// An idle gizmo.
    fn default() -> Self {
        Self {
            hovered: Handle::None,
            dragging: Handle::None,
            node: None,
            before: Transform::IDENTITY,
            grab_point: Vec3::ZERO,
            grab_origin: Vec3::ZERO,
            grab_node_origin: Vec3::ZERO,
            grab_normal: Vec3::ZERO,
            grab_basis: Basis::IDENTITY,
            grab_angle: 0.0,
        }
    }
}

impl<N: Copy + PartialEq> TransformGizmo<N> {
    /// Tells whether a handle is being dragged.
    pub fn active(&self) -> bool {
        self.dragging != Handle::None
    }

    /// Tells whether the pointer is over a handle.
    pub fn hovered(&self) -> bool {
        self.hovered != Handle::None
    }

    /// Ends any drag and hover without touching the target.
    pub fn cancel(&mut self) {
        self.dragging = Handle::None;
        self.hovered = Handle::None;
        self.node = None;
    }

    /// Records where the pointer grabbed the active handle, so the drag
    /// measures from there.
    fn anchor(&mut self, ray: &PickRay, mode: GizmoMode) {
        let axis = self.dragging.axis_index();
        if mode == GizmoMode::Rotate {
            let normal = if axis < 0 {
                self.grab_normal
            } else {
                axis_vector(&self.grab_basis, axis)
            };
            self.grab_angle = plane_angle(ray, self.grab_origin, normal);
            return;
        }
        if axis < 0 {
            self.grab_point = ray_plane_point(ray, self.grab_origin, self.grab_normal)
                .unwrap_or(self.grab_origin);
            return;
        }
        let direction = axis_vector(&self.grab_basis, axis);
        if self.dragging.is_plane() {
            self.grab_point =
                ray_plane_point(ray, self.grab_origin, direction).unwrap_or(self.grab_origin);
            return;
        }
        self.grab_point = closest_point_on_axis(ray, self.grab_origin, direction);
    }

    /// Finds the handle under the pointer for a mode, the nearest within the
    /// hit radius.
    #[allow(
        clippy::too_many_arguments,
        reason = "hover testing reads the whole frame state explicitly"
    )]
    fn hover_handle(
        &self,
        draw: &GizmoDraw,
        input: &GizmoInput,
        mode: GizmoMode,
        frame: &Basis,
        origin: Vec3,
        length_meters: f32,
        screen_origin: [f32; 2],
    ) -> Handle {
        let mut best = HIT_PIXELS;
        let mut found = Handle::None;
        for axis in 0..3_usize {
            let direction = axis_vector(frame, axis as i32);
            let distance = if mode == GizmoMode::Move {
                let Some(tip) = draw.project(origin + (direction * length_meters)) else {
                    continue;
                };
                segment_distance(input.pointer, screen_origin, tip)
            } else {
                circle_distance(
                    draw,
                    input.pointer,
                    &GizmoCircle {
                        center: origin,
                        normal: direction,
                        radius: length_meters,
                    },
                )
            };
            if distance < best {
                best = distance;
                found = Handle::axis(axis);
            }
        }
        if mode == GizmoMode::Move && found == Handle::None {
            let dx = input.pointer[0] - screen_origin[0];
            let dy = input.pointer[1] - screen_origin[1];
            if ((dx * dx) + (dy * dy)).sqrt() < SCREEN_HANDLE_PIXELS {
                found = Handle::Screen;
            }
        }
        found
    }

    /// Computes the previewed local transform for the pointer ray, or none when
    /// the ray does not reach the drag plane.
    fn drag_transform(&self, ray: &PickRay, mode: GizmoMode, parent: &Basis) -> Option<Transform> {
        let axis = self.dragging.axis_index();
        let parent_inverse = parent.inverse();
        let mut working = self.before;
        if mode == GizmoMode::Move {
            let point = if axis < 0 {
                ray_plane_point(ray, self.grab_origin, self.grab_normal)
            } else if self.dragging.is_plane() {
                ray_plane_point(ray, self.grab_origin, axis_vector(&self.grab_basis, axis))
            } else {
                Some(closest_point_on_axis(
                    ray,
                    self.grab_origin,
                    axis_vector(&self.grab_basis, axis),
                ))
            }?;
            working.origin = self.before.origin + (parent_inverse * (point - self.grab_point));
            return Some(working);
        }
        let normal = if axis < 0 {
            self.grab_normal
        } else {
            axis_vector(&self.grab_basis, axis)
        };
        let angle = plane_angle(ray, self.grab_origin, normal);
        let turn = Quat::from_axis_angle(normal, angle - self.grab_angle).to_basis();
        working.basis = (parent_inverse * turn * *parent) * self.before.basis;
        let offset = self.grab_node_origin - self.grab_origin;
        let swing = (self.grab_origin + (turn * offset)) - self.grab_node_origin;
        working.origin = self.before.origin + (parent_inverse * swing);
        Some(working)
    }

    /// Hovers, drags and draws the handles for one frame; a drag previews the
    /// transform live and commits it on release, or restores it on cancel.
    /// Returns true when the gizmo consumed the pointer this frame.
    #[allow(
        clippy::too_many_arguments,
        reason = "one frame of gizmo interaction takes its collaborators explicitly"
    )]
    pub fn update<T: GizmoTarget<Node = N>>(
        &mut self,
        target: &mut T,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        colors: &GizmoColors,
        input: &GizmoInput,
        mode: GizmoMode,
        space: GizmoSpace,
        node: N,
    ) -> bool {
        if mode == GizmoMode::Select || !target.has_node(node) {
            self.cancel();
            return false;
        }
        if self.dragging != Handle::None && self.node != Some(node) {
            self.cancel();
        }

        let global = target.global_transform(node);
        let origin = target.pivot(node);
        let per_meter = draw.pixels_per_meter(origin);
        let length_meters = (if mode == GizmoMode::Rotate {
            ROTATE_PIXELS
        } else {
            HANDLE_PIXELS
        }) / per_meter;
        let frame = if space == GizmoSpace::Local {
            global.basis
        } else {
            Basis::IDENTITY
        };
        let screen_origin = draw.project(origin);

        if self.dragging == Handle::None {
            self.hovered = Handle::None;
            if let (true, Some(screen)) = (input.hovered, screen_origin) {
                self.hovered =
                    self.hover_handle(draw, input, mode, &frame, origin, length_meters, screen);
            }
            if input.pressed && self.hovered != Handle::None {
                self.dragging = self.hovered;
                self.node = Some(node);
                self.before = target.local_transform(node);
                self.grab_origin = origin;
                self.grab_node_origin = global.origin;
                self.grab_normal = input.ray.direction * -1.0;
                self.grab_basis = frame;
                self.anchor(&input.ray, mode);
            }
        }

        let mut changed = false;
        let mut finished = false;
        if self.dragging != Handle::None {
            if (0..3).contains(&input.constrain_axis) {
                let index = input.constrain_axis as usize;
                let wanted = if input.constrain_plane {
                    Handle::plane(index)
                } else {
                    Handle::axis(index)
                };
                self.dragging = if self.dragging == wanted {
                    Handle::Screen
                } else {
                    wanted
                };
                target.preview(node, &self.before);
                self.anchor(&input.ray, mode);
            }

            let parent = target.parent_basis(node);
            if let Some(working) = self.drag_transform(&input.ray, mode, &parent) {
                target.preview(node, &working);
                changed = true;
            }

            if input.cancel {
                target.preview(node, &self.before);
                self.cancel();
                finished = true;
            } else if input.released || !input.down {
                let after = target.local_transform(node);
                let label = if mode == GizmoMode::Move {
                    "Move"
                } else {
                    "Rotate"
                };
                target.commit(node, &self.before, &after, label);
                self.cancel();
                finished = true;
            }
        }

        for axis in 0..3_usize {
            let line = Handle::axis(axis);
            let plane = Handle::plane(axis);
            let lit = self.hovered == line || self.dragging == line || self.dragging == plane;
            let color = if lit {
                colors.accent
            } else {
                colors.axes[axis]
            };
            let direction = axis_vector(&frame, axis as i32);
            let stroke = GizmoStroke {
                color,
                thickness: AXIS_THICKNESS,
            };
            if mode == GizmoMode::Move {
                draw.arrow(
                    sink,
                    &GizmoSegment {
                        from: origin,
                        to: origin + (direction * length_meters),
                    },
                    stroke,
                );
            } else {
                draw.circle(
                    sink,
                    &GizmoCircle {
                        center: origin,
                        normal: direction,
                        radius: length_meters,
                    },
                    stroke,
                );
            }
            if self.dragging == line {
                draw.line(
                    sink,
                    &GizmoSegment {
                        from: origin - (direction * GUIDE_METERS),
                        to: origin + (direction * GUIDE_METERS),
                    },
                    GizmoStroke {
                        color: colors.axes[axis].with_alpha(GUIDE_ALPHA),
                        thickness: 1.0,
                    },
                );
            }
        }
        if let (GizmoMode::Move, Some(screen)) = (mode, screen_origin) {
            let color = if self.hovered == Handle::Screen || self.dragging == Handle::Screen {
                colors.accent
            } else {
                colors.secondary
            };
            sink.circle(screen, SCREEN_HANDLE_PIXELS, color, 1.0);
        }
        changed || finished || self.dragging != Handle::None || self.hovered != Handle::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::gizmo_draw::GizmoView;
    use voxel_math::projection::ClipRange;
    use voxel_scene::CameraSource;

    /// A sink that draws nothing.
    struct Null;

    impl GizmoSink for Null {
        /// Ignores a line.
        fn line(&mut self, _: [f32; 2], _: [f32; 2], _: Color, _: f32) {}
        /// Ignores a polyline.
        fn polyline(&mut self, _: &[[f32; 2]], _: Color, _: f32) {}
        /// Ignores a triangle.
        fn triangle_filled(&mut self, _: [f32; 2], _: [f32; 2], _: [f32; 2], _: Color) {}
        /// Ignores a ring.
        fn circle(&mut self, _: [f32; 2], _: f32, _: Color, _: f32) {}
        /// Ignores a disc.
        fn circle_filled(&mut self, _: [f32; 2], _: f32, _: Color) {}
        /// Ignores text.
        fn text(&mut self, _: [f32; 2], _: Color, _: &str) {}
    }

    /// A single root node with a recorded edit history.
    struct Node {
        /// The node's local transform, as previewed.
        transform: Transform,
        /// Committed edits as (before, after, label).
        commits: Vec<(Transform, Transform, String)>,
    }

    impl GizmoTarget for Node {
        type Node = u32;

        /// Only node 1 exists.
        fn has_node(&self, node: u32) -> bool {
            node == 1
        }
        /// The root's local transform is global.
        fn global_transform(&self, _: u32) -> Transform {
            self.transform
        }
        /// The pivot is the origin.
        fn pivot(&self, _: u32) -> Vec3 {
            self.transform.origin
        }
        /// The root has no parent rotation.
        fn parent_basis(&self, _: u32) -> Basis {
            Basis::IDENTITY
        }
        /// The previewed transform.
        fn local_transform(&self, _: u32) -> Transform {
            self.transform
        }
        /// Stores the preview.
        fn preview(&mut self, _: u32, transform: &Transform) {
            self.transform = *transform;
        }
        /// Records the commit.
        fn commit(&mut self, _: u32, before: &Transform, after: &Transform, label: &str) {
            self.commits.push((*before, *after, label.to_owned()));
        }
    }

    /// A drawer for a camera at z = 5 looking down the negative z axis.
    fn drawer() -> GizmoDraw {
        let camera = CameraSource {
            transform: Transform::new(Basis::IDENTITY, Vec3::new(0.0, 0.0, 5.0)),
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
                size: [200.0, 200.0],
                aspect: 1.0,
            },
        )
    }

    /// The colours used by the tests.
    fn colors() -> GizmoColors {
        GizmoColors {
            axes: [Color::new(255, 0, 0, 255); 3],
            accent: Color::new(255, 255, 0, 255),
            secondary: Color::new(128, 128, 128, 255),
        }
    }

    /// The pointer state looking at a screen position through the test camera.
    fn pointing(draw: &GizmoDraw, world: Vec3) -> GizmoInput {
        let pointer = draw.project(world).unwrap_or([0.0, 0.0]);
        GizmoInput {
            hovered: true,
            pointer,
            ray: PickRay {
                origin: Vec3::new(0.0, 0.0, 5.0),
                direction: (world - Vec3::new(0.0, 0.0, 5.0)).normalize(),
            },
            ..GizmoInput::default()
        }
    }

    /// Lets the gizmo see one frame.
    fn step(
        gizmo: &mut TransformGizmo<u32>,
        target: &mut Node,
        input: &GizmoInput,
        mode: GizmoMode,
    ) -> bool {
        gizmo.update(
            target,
            &drawer(),
            &mut Null,
            &colors(),
            input,
            mode,
            GizmoSpace::World,
            1,
        )
    }

    #[test]
    fn hover_finds_the_x_axis_and_a_drag_commits_one_edit() {
        let draw = drawer();
        let mut target = Node {
            transform: Transform::IDENTITY,
            commits: Vec::new(),
        };
        let mut gizmo = TransformGizmo::default();
        let meters = HANDLE_PIXELS / draw.pixels_per_meter(Vec3::ZERO);

        let mut input = pointing(&draw, Vec3::new(meters * 0.5, 0.0, 0.0));
        assert!(step(&mut gizmo, &mut target, &input, GizmoMode::Move));
        assert!(gizmo.hovered() && !gizmo.active());

        input.pressed = true;
        input.down = true;
        step(&mut gizmo, &mut target, &input, GizmoMode::Move);
        assert!(gizmo.active());

        let mut drag = pointing(&draw, Vec3::new(meters * 0.5 + 0.5, 0.0, 0.0));
        drag.down = true;
        step(&mut gizmo, &mut target, &drag, GizmoMode::Move);
        assert!(target.transform.origin.x > 0.1);
        assert!(target.transform.origin.y.abs() < 1e-3);
        assert!(target.commits.is_empty());

        drag.down = false;
        drag.released = true;
        step(&mut gizmo, &mut target, &drag, GizmoMode::Move);
        assert!(!gizmo.active());
        assert_eq!(target.commits.len(), 1);
        assert_eq!(target.commits[0].2, "Move");
        assert_eq!(target.commits[0].0, Transform::IDENTITY);
    }

    #[test]
    fn cancel_restores_the_transform_and_commits_nothing() {
        let draw = drawer();
        let mut target = Node {
            transform: Transform::IDENTITY,
            commits: Vec::new(),
        };
        let mut gizmo = TransformGizmo::default();
        let meters = HANDLE_PIXELS / draw.pixels_per_meter(Vec3::ZERO);

        let mut input = pointing(&draw, Vec3::new(meters * 0.5, 0.0, 0.0));
        input.pressed = true;
        input.down = true;
        step(&mut gizmo, &mut target, &input, GizmoMode::Move);
        step(&mut gizmo, &mut target, &input, GizmoMode::Move);

        let mut drag = pointing(&draw, Vec3::new(meters * 0.5 + 0.5, 0.0, 0.0));
        drag.down = true;
        step(&mut gizmo, &mut target, &drag, GizmoMode::Move);
        assert!(target.transform.origin.x > 0.1);

        drag.cancel = true;
        step(&mut gizmo, &mut target, &drag, GizmoMode::Move);
        assert!(!gizmo.active());
        assert_eq!(target.transform, Transform::IDENTITY);
        assert!(target.commits.is_empty());
    }

    #[test]
    fn select_mode_and_missing_nodes_cancel_the_gizmo() {
        let mut target = Node {
            transform: Transform::IDENTITY,
            commits: Vec::new(),
        };
        let mut gizmo = TransformGizmo::default();
        let input = GizmoInput::default();
        assert!(!step(&mut gizmo, &mut target, &input, GizmoMode::Select));
        let consumed = gizmo.update(
            &mut target,
            &drawer(),
            &mut Null,
            &colors(),
            &input,
            GizmoMode::Move,
            GizmoSpace::World,
            9,
        );
        assert!(!consumed);
    }

    #[test]
    fn handle_axis_helpers() {
        assert_eq!(Handle::PlaneY.axis_index(), 1);
        assert_eq!(Handle::Screen.axis_index(), -1);
        assert!(Handle::PlaneZ.is_plane() && !Handle::AxisZ.is_plane());
        assert!((segment_distance([0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]) - 1.0).abs() < 1e-6);
    }
}
