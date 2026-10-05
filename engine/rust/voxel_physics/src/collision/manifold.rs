//! Contact manifolds produced by the box narrowphase.

use voxel_math::Vec3;

/// Most points a manifold keeps.
pub const MAX_POINTS: u32 = 4;

/// One contact point with its impulses and the local-space data used to
/// recycle it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// World position, halfway between the two surfaces.
    pub point: Vec3,
    /// Signed distance between the surfaces along the normal.
    pub separation: f32,
    /// Normal impulse accumulated by the solver.
    pub normal_impulse: f32,
    /// Normal impulse summed over the substeps.
    pub total_normal_impulse: f32,
    /// Largest normal impulse of any substep.
    pub peak_normal_impulse: f32,
    /// Approach speed along the normal before the solve.
    pub relative_velocity: f32,
    /// Point in the local space of shape a.
    pub local_a: Vec3,
    /// Point in the local space of shape b.
    pub local_b: Vec3,
    /// Separation recorded when the manifold was built.
    pub cached_separation: f32,
    /// Feature identifier used to match points across steps.
    pub feature_id: u32,
    /// Whether the point matched a point of the previous manifold.
    pub persisted: bool,
}

/// A contact manifold: normal, separating axis and up to four points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Manifold {
    /// World normal from the first shape to the second.
    pub normal: Vec3,
    /// Axis of the last separating test, tried first next step.
    pub separating_axis: Vec3,
    /// Normal in the local space of shape a.
    pub local_normal: Vec3,
    /// Contact points; the first `point_count` are live.
    pub points: [Point; MAX_POINTS as usize],
    /// Number of live points.
    pub point_count: u32,
}
