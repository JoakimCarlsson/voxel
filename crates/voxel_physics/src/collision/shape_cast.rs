//! Shape queries: the public query and hit types and the conservative
//! advancement of a moving box against a target box.

use crate::body::RigidHandle;
use crate::body::StaticHandle;
use crate::collision;
use crate::shape;
use voxel_math::{Transform, Vec3, select_max};

use crate::collision::{BoxPose, Manifold, box_separation, collide_boxes};

/// Most advancement iterations a cast runs.
const MAX_ADVANCEMENT_ITERATIONS: u32 = 20;

/// Fraction of the translation length below which an approach counts as not
/// closing.
const APPROACH_TOLERANCE: f32 = 1e-4;

/// A box swept along a translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Query {
    /// Half size of the box along each local axis.
    pub half_extents: Vec3,
    /// Start pose of the box.
    pub from: Transform,
    /// Vector the box is swept along.
    pub translation: Vec3,
    /// Largest fraction of the translation to test.
    pub max_fraction: f32,
    /// Rigid body whose shapes are ignored.
    pub exclude_rigid_body: RigidHandle,
    /// Static body whose shapes are ignored.
    pub exclude_static_body: StaticHandle,
}

impl Default for Query {
    /// Returns a unit cube at the origin with no translation and a maximum
    /// fraction of one.
    fn default() -> Self {
        Self {
            half_extents: Vec3::new(0.5, 0.5, 0.5),
            from: Transform::IDENTITY,
            translation: Vec3::ZERO,
            max_fraction: 1.0,
            exclude_rigid_body: RigidHandle::default(),
            exclude_static_body: StaticHandle::default(),
        }
    }
}

/// The first contact found by a shape cast.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    /// Rigid body that was hit; invalid for a static body.
    pub rigid_body: RigidHandle,
    /// Static body that was hit; invalid for a rigid body.
    pub static_body: StaticHandle,
    /// Index of the shape that was hit.
    pub shape: shape::Index,
    /// World position of the contact.
    pub position: Vec3,
    /// World normal of the contact, pointing against the motion.
    pub normal: Vec3,
    /// Fraction of the translation at the contact.
    pub fraction: f32,
    /// Whether the box already overlapped the shape at the start.
    pub initial_overlap: bool,
}

impl Hit {
    /// Reports whether the hit shape belongs to a static body.
    pub const fn is_static(&self) -> bool {
        self.static_body.valid()
    }

    /// Converts the hit fraction to the distance travelled along the query
    /// translation, in metres.
    pub fn distance(&self, query: &Query) -> f32 {
        query.translation.length() * self.fraction
    }
}

/// A box tested for overlap at a fixed pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlapQuery {
    /// Half size of the box along each local axis.
    pub half_extents: Vec3,
    /// Pose of the box.
    pub at: Transform,
    /// Rigid body whose shapes are ignored.
    pub exclude_rigid_body: RigidHandle,
    /// Static body whose shapes are ignored.
    pub exclude_static_body: StaticHandle,
}

impl Default for OverlapQuery {
    /// Returns a unit cube at the origin.
    fn default() -> Self {
        Self {
            half_extents: Vec3::new(0.5, 0.5, 0.5),
            at: Transform::IDENTITY,
            exclude_rigid_body: RigidHandle::default(),
            exclude_static_body: StaticHandle::default(),
        }
    }
}

/// One shape overlapping an overlap query.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlapContact {
    /// Rigid body that overlaps; invalid for a static body.
    pub rigid_body: RigidHandle,
    /// Static body that overlaps; invalid for a rigid body.
    pub static_body: StaticHandle,
    /// Index of the overlapping shape.
    pub shape: shape::Index,
    /// World position of the deepest contact point.
    pub position: Vec3,
    /// World normal of the contact.
    pub normal: Vec3,
    /// Penetration depth.
    pub depth: f32,
}

impl OverlapContact {
    /// Reports whether the overlapped shape belongs to a static body.
    pub const fn is_static(&self) -> bool {
        self.static_body.valid()
    }
}

/// The result of a box swept against one target box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxHit {
    /// World position of the contact.
    pub position: Vec3,
    /// World normal of the contact, pointing against the motion.
    pub normal: Vec3,
    /// Fraction of the translation at the contact.
    pub fraction: f32,
    /// Number of advancement iterations that ran.
    pub iterations: u32,
    /// Whether the boxes already overlapped at the start.
    pub initial_overlap: bool,
    /// Whether the sweep found a contact.
    pub hit: bool,
}

/// Returns the moving box advanced along the translation by a fraction.
fn advanced(moving: &BoxPose, translation: Vec3, fraction: f32) -> BoxPose {
    let mut pose = *moving;
    pose.center = moving.center + translation * fraction;
    pose
}

/// Returns how far a box reaches along a unit axis from its centre.
fn support_offset(boxed: &BoxPose, n: Vec3) -> f32 {
    n.dot(boxed.basis.x).abs() * boxed.half_extents.x
        + n.dot(boxed.basis.y).abs() * boxed.half_extents.y
        + n.dot(boxed.basis.z).abs() * boxed.half_extents.z
}

/// Fills in the position and normal of a hit from the deepest manifold point
/// of the two boxes, or from the separating axis when the narrowphase keeps no
/// point.
fn resolve_contact(
    moving: &BoxPose,
    target: &BoxPose,
    tolerances: &collision::Tolerances,
    axis: Vec3,
    hit: &mut BoxHit,
) {
    let mut manifold = Manifold::default();
    collide_boxes(moving, target, tolerances, &mut manifold);
    let count = manifold.point_count;
    let mut deepest = count;
    let mut deepest_separation = f32::MAX;
    for i in 0..count {
        if manifold.points[i as usize].separation < deepest_separation {
            deepest_separation = manifold.points[i as usize].separation;
            deepest = i;
        }
    }
    if deepest < count {
        hit.position = manifold.points[deepest as usize].point;
        hit.normal = -manifold.normal;
        return;
    }
    hit.position = moving.center + axis * support_offset(moving, axis);
    hit.normal = -axis;
}

/// Sweeps a box along a translation against a target box with conservative
/// advancement: each iteration moves the box by the remaining gap divided by
/// the closing speed along the axis of greatest separation, until the gap is
/// within a quarter of the linear slop of the slop itself. Returns no hit when
/// the box moves away, does not reach the target within `max_fraction`, or
/// starts overlapping while not approaching it. A box that starts overlapping
/// while approaching reports a hit at fraction zero with `initial_overlap`.
/// After 20 iterations the current fraction is reported as a hit.
pub fn against_box(
    moving: &BoxPose,
    translation: Vec3,
    target: &BoxPose,
    tolerances: &collision::Tolerances,
    max_fraction: f32,
) -> BoxHit {
    let target_distance = select_max(tolerances.linear_slop, 0.0);
    let tolerance = 0.25 * tolerances.linear_slop;
    let approach_epsilon = APPROACH_TOLERANCE * translation.length();

    let mut hit = BoxHit::default();
    let mut fraction = 0.0_f32;
    let mut pose = *moving;
    let mut axis = Vec3::ZERO;

    for iteration in 0..MAX_ADVANCEMENT_ITERATIONS {
        hit.iterations = iteration + 1;
        pose = advanced(moving, translation, fraction);
        let separation = box_separation(&pose, target);
        axis = separation.axis;
        let denominator = -translation.dot(axis);

        if separation.distance < target_distance + tolerance {
            if iteration == 0 {
                if denominator >= -approach_epsilon {
                    return hit;
                }
                hit.initial_overlap = true;
            }
            hit.fraction = fraction;
            hit.hit = true;
            resolve_contact(&pose, target, tolerances, axis, &mut hit);
            return hit;
        }

        if denominator >= 0.0 {
            return hit;
        }

        fraction += (target_distance - separation.distance) / denominator;
        if fraction >= max_fraction {
            return hit;
        }
    }

    hit.fraction = fraction;
    hit.hit = true;
    resolve_contact(&pose, target, tolerances, axis, &mut hit);
    hit
}
