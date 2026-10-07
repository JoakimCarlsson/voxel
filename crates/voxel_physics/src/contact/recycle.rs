//! Reusing the previous manifold of a contact while its boxes barely move.

use crate::collision;
use voxel_math::{Basis, Quat, Transform, Vec3, select_min};

use crate::collision::BoxPose;
use crate::contact::Contact;

/// Multiple of the linear slop the relative position may drift before a
/// manifold is rebuilt.
pub const DISTANCE_SCALE: f32 = 10.0;

/// Smallest squared quaternion dot product at which a manifold is recycled,
/// the square of the cosine of ten degrees.
pub const ANGULAR_DISTANCE: f32 = 0.992_403_88;

/// World poses of both boxes of a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Poses {
    /// Pose of the first box.
    pub a: BoxPose,
    /// Pose of the second box.
    pub b: BoxPose,
}

/// Transforms a world point into the local space of a box pose.
fn to_local(pose: &BoxPose, world: Vec3) -> Vec3 {
    pose.basis.transposed() * (world - pose.center)
}

/// Transforms a point in the local space of a box pose into world space.
fn to_world(pose: &BoxPose, local: Vec3) -> Vec3 {
    pose.center + pose.basis * local
}

/// Computes a cross product with every term added, as used for a conservative
/// arc bound.
fn modified_cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z + a.z * b.y,
        a.z * b.x + a.x * b.z,
        a.x * b.y + a.y * b.x,
    )
}

/// Measures how close two orientations are as the squared dot product, one when
/// identical.
fn rotation_closeness(current: Quat, cached: Quat) -> f32 {
    let cosine = current.dot(cached);
    cosine * cosine
}

/// Caches the poses and local manifold data so the contact can be recycled
/// later. The cache is invalidated when the manifold has no points.
pub fn cache_poses(contact: &mut Contact, poses: &Poses) {
    let manifold = &mut contact.manifold;
    contact.cache.valid = manifold.point_count > 0;
    if !contact.cache.valid {
        return;
    }
    contact.cache.rotation_a = Quat::from_basis(poses.a.basis);
    contact.cache.rotation_b = Quat::from_basis(poses.b.basis);
    contact.cache.relative_pose = Transform::new(
        poses.a.basis.transposed() * poses.b.basis,
        to_local(&poses.a, poses.b.center),
    );
    manifold.local_normal = to_local(&poses.a, poses.a.center + manifold.normal);

    for index in 0..manifold.point_count as usize {
        let point = &mut manifold.points[index];
        point.local_a = to_local(&poses.a, point.point);
        point.local_b = to_local(&poses.b, point.point);
        point.cached_separation = point.separation;
    }
}

/// Reuses the previous manifold when the boxes moved less than the recycle
/// tolerance. Returns true when the manifold was recycled, in which case its
/// normal, separations and points are refreshed and its points are marked
/// persisted; returns false, leaving the contact untouched, when the manifold
/// must be rebuilt.
pub fn try_reuse(contact: &mut Contact, poses: &Poses, tolerances: &collision::Tolerances) -> bool {
    if !contact.cache.valid || contact.manifold.point_count == 0 {
        return false;
    }

    let rotation_a = Quat::from_basis(poses.a.basis);
    let rotation_b = Quat::from_basis(poses.b.basis);
    let angular = select_min(
        rotation_closeness(rotation_a, contact.cache.rotation_a),
        rotation_closeness(rotation_b, contact.cache.rotation_b),
    );
    if angular < ANGULAR_DISTANCE {
        return false;
    }

    let tolerance = DISTANCE_SCALE * tolerances.linear_slop;
    let relative = to_local(&poses.a, poses.b.center);
    let drift = relative - contact.cache.relative_pose.origin;
    let distance_squared = drift.dot(drift);
    if distance_squared >= tolerance * tolerance {
        return false;
    }

    let slack = tolerance - distance_squared.sqrt();
    let relative_rotation: Basis = contact.cache.relative_pose.basis.transposed()
        * (poses.a.basis.transposed() * poses.b.basis);
    let turn = Quat::from_basis(relative_rotation);
    let lever = contact.manifold.points[..contact.manifold.point_count as usize]
        .iter()
        .fold(0.0_f32, |reach, point| {
            reach
                .max(point.local_a.length())
                .max(point.local_b.length())
        });
    let extent = Vec3::new(lever, lever, lever);
    let arc = modified_cross(Vec3::new(turn.x, turn.y, turn.z).abs(), extent);
    if 4.0 * arc.dot(arc) >= slack * slack {
        return false;
    }

    let manifold = &mut contact.manifold;
    let normal = (poses.a.basis * manifold.local_normal).normalize();
    manifold.normal = normal;
    manifold.separating_axis = normal;
    for index in 0..manifold.point_count as usize {
        let point = &mut manifold.points[index];
        let world_a = to_world(&poses.a, point.local_a);
        let world_b = to_world(&poses.b, point.local_b);
        point.separation = point.cached_separation + (world_b - world_a).dot(normal);
        point.point = (world_a + world_b) * 0.5;
        point.persisted = true;
    }
    true
}
