//! Ray queries: the public query and hit types and the ray-versus-box test.

use crate::body::RigidHandle;
use crate::body::StaticHandle;
use crate::shape;
use voxel_math::{Vec3, select_min};

use crate::collision::BoxPose;

/// Translation components at or below this magnitude count as parallel to an
/// axis.
const PARALLEL_RAY_EPSILON: f32 = 1e-8;

/// A ray from an origin along a translation whose length is the ray length.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Query {
    /// Start of the ray.
    pub origin: Vec3,
    /// Vector from the start to the end of the ray.
    pub translation: Vec3,
}

/// The nearest shape a ray hit, as a fraction of the query translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    /// Rigid body that was hit; invalid for a static body.
    pub rigid_body: RigidHandle,
    /// Static body that was hit; invalid for a rigid body.
    pub static_body: StaticHandle,
    /// Index of the shape that was hit.
    pub shape: shape::Index,
    /// World position of the hit.
    pub position: Vec3,
    /// World normal of the face that was hit.
    pub normal: Vec3,
    /// Fraction of the query translation at which the ray hit.
    pub fraction: f32,
}

impl Hit {
    /// Reports whether the hit shape belongs to a static body.
    pub const fn is_static(&self) -> bool {
        self.static_body.valid()
    }

    /// Returns the distance from the query origin to the hit.
    pub fn distance(&self, query: &Query) -> f32 {
        query.translation.length() * self.fraction
    }
}

/// The result of a ray against one box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxHit {
    /// World position of the entry point.
    pub position: Vec3,
    /// World normal of the entered face.
    pub normal: Vec3,
    /// Fraction of the translation at the entry point.
    pub fraction: f32,
    /// Whether the ray enters the box.
    pub hit: bool,
}

/// Casts a ray against an oriented box in the box's local space with slab
/// intervals. The ray hits only when it enters the box from outside within
/// `max_fraction`; a ray that starts inside misses.
pub fn against_box(query: &Query, boxed: &BoxPose, max_fraction: f32) -> BoxHit {
    let inverse_basis = boxed.basis.transposed();
    let origin = inverse_basis * (query.origin - boxed.center);
    let translation = inverse_basis * query.translation;
    let origins = [origin.x, origin.y, origin.z];
    let translations = [translation.x, translation.y, translation.z];
    let extents = [
        boxed.half_extents.x,
        boxed.half_extents.y,
        boxed.half_extents.z,
    ];
    let mut entry_fraction = 0.0_f32;
    let mut exit_fraction = max_fraction;
    let mut entry_axis = -1_i32;
    let mut entry_sign = 0.0_f32;

    for axis in 0..3 {
        let origin_axis = origins[axis];
        let translation_axis = translations[axis];
        let extent = extents[axis];
        if translation_axis.abs() <= PARALLEL_RAY_EPSILON {
            if origin_axis < -extent || origin_axis > extent {
                return BoxHit::default();
            }
            continue;
        }

        let mut first = (-extent - origin_axis) / translation_axis;
        let mut last = (extent - origin_axis) / translation_axis;
        let mut normal_sign = -1.0_f32;
        if first > last {
            std::mem::swap(&mut first, &mut last);
            normal_sign = 1.0;
        }
        if first > entry_fraction {
            entry_fraction = first;
            entry_axis = axis as i32;
            entry_sign = normal_sign;
        }
        exit_fraction = select_min(exit_fraction, last);
        if entry_fraction > exit_fraction {
            return BoxHit::default();
        }
    }

    if entry_axis < 0 || entry_fraction <= 0.0 || entry_fraction > max_fraction {
        return BoxHit::default();
    }

    let mut local_normal = Vec3::ZERO;
    match entry_axis {
        0 => local_normal.x = entry_sign,
        1 => local_normal.y = entry_sign,
        _ => local_normal.z = entry_sign,
    }
    BoxHit {
        position: query.origin + query.translation * entry_fraction,
        normal: boxed.basis * local_normal,
        fraction: entry_fraction,
        hit: true,
    }
}
