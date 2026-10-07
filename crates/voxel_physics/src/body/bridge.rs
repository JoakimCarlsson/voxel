//! The bridge that gives the physics world access to private body state.

use crate::body::mass_properties;
use voxel_math::{Basis, Quat, Vec3};

use crate::body::{ChangeLog, Rigid, Static};

/// Engine-internal bridge to the state of bodies that games must not touch
/// directly. It mirrors the friend struct that plays the same part.
pub struct WorldAccess;

impl WorldAccess {
    /// Recomputes mass, centre of mass, inertia and extents when the shapes
    /// changed since the last refresh.
    pub fn refresh_mass_properties(body: &mut Rigid) {
        if body.mass_generation == body.shape_generation {
            return;
        }
        let properties = mass_properties::compute(&body.shapes);
        body.collidable = properties.valid;
        body.center_of_mass = properties.center;
        body.min_extent = properties.min_extent;
        body.max_extent = properties.max_extent;
        if body.mass_override > 0.0 {
            let scale = body.mass_override / properties.mass;
            body.mass = body.mass_override;
            body.inertia = properties.inertia * scale;
        } else {
            body.mass = properties.mass;
            body.inertia = properties.inertia;
        }
        body.inverse_mass = 1.0 / body.mass;
        body.inverse_inertia_local = body.inertia.inverse();
        body.mass_generation = body.shape_generation;
        Self::refresh_world_inertia(body);
    }

    /// Rebuilds the world-space inverse inertia from the current rotation as
    /// `R * inverse_local * transpose(R)`.
    pub fn refresh_world_inertia(body: &mut Rigid) {
        let rotation = body.transform.basis;
        body.inverse_inertia_world = rotation * body.inverse_inertia_local * rotation.transposed();
    }

    /// Places a body so its centre of mass sits at a world position. The
    /// rotation must be normalised.
    pub fn set_pose(body: &mut Rigid, center_of_mass_world: Vec3, rotation: Quat) {
        body.rotation = rotation;
        body.transform.basis = rotation.to_basis();
        body.transform.origin = center_of_mass_world - body.transform.basis * body.center_of_mass;
        Self::refresh_world_inertia(body);
    }

    /// Zeroes the force and torque accumulated for the current step.
    pub fn clear_applied_forces(body: &mut Rigid) {
        body.applied_force = Vec3::ZERO;
        body.applied_torque = Vec3::ZERO;
    }

    /// Connects a body to the world change log and resets its logged flag.
    pub fn attach_change_log(body: &mut Rigid, log: &ChangeLog, slot: u32) {
        body.change_log = Some(log.clone());
        body.slot = slot;
        body.logged = false;
    }

    /// Disconnects a body from the world change log.
    pub fn detach_change_log(body: &mut Rigid) {
        body.change_log = None;
    }

    /// Returns the flag recording whether the body is already in the change
    /// log.
    pub fn logged_mut(body: &mut Rigid) -> &mut bool {
        &mut body.logged
    }

    /// Returns the force accumulated for the current step.
    pub fn applied_force(body: &Rigid) -> Vec3 {
        body.applied_force
    }

    /// Returns the torque accumulated for the current step.
    pub fn applied_torque(body: &Rigid) -> Vec3 {
        body.applied_torque
    }

    /// Returns the body linear velocity for in-place modification.
    pub fn linear_velocity_mut(body: &mut Rigid) -> &mut Vec3 {
        &mut body.linear_velocity
    }

    /// Returns the body angular velocity for in-place modification.
    pub fn angular_velocity_mut(body: &mut Rigid) -> &mut Vec3 {
        &mut body.angular_velocity
    }

    /// Returns the inverse inertia tensor in the body frame.
    pub fn inverse_inertia_local(body: &Rigid) -> &Basis {
        &body.inverse_inertia_local
    }

    /// Returns the smallest box half extent of the body.
    pub fn min_extent(body: &Rigid) -> f32 {
        body.min_extent
    }

    /// Returns the per-axis farthest reach of the body from its centre of
    /// mass.
    pub fn max_extent(body: &Rigid) -> Vec3 {
        body.max_extent
    }

    /// Returns the time the body has been below the sleep thresholds, for
    /// in-place modification.
    pub fn sleep_time_mut(body: &mut Rigid) -> &mut f32 {
        &mut body.sleep_time
    }

    /// Returns the time the body has been awake, for in-place modification.
    pub fn awake_time_mut(body: &mut Rigid) -> &mut f32 {
        &mut body.awake_time
    }

    /// Returns the motion measure the sleep test last computed for the body,
    /// for in-place modification.
    pub fn sleep_velocity_mut(body: &mut Rigid) -> &mut f32 {
        &mut body.sleep_velocity
    }

    /// Returns the representative island body slot stored on the body, for
    /// in-place modification.
    pub fn island_mut(body: &mut Rigid) -> &mut u32 {
        &mut body.island
    }

    /// Returns the body sleeping flag for in-place modification.
    pub fn sleeping_mut(body: &mut Rigid) -> &mut bool {
        &mut body.sleeping
    }

    /// Returns the counter that increments whenever the rigid body shapes
    /// change.
    pub fn shape_generation(body: &Rigid) -> u32 {
        body.shape_generation
    }

    /// Returns the counter that increments whenever the static body shapes or
    /// pose change.
    pub fn static_shape_generation(body: &Static) -> u32 {
        body.shape_generation
    }

    /// Returns whether the body has shapes with positive mass and so can
    /// collide.
    pub fn has_collision(body: &Rigid) -> bool {
        body.collidable
    }

    /// Derives kinematic velocities from the pose change since the last step.
    pub fn advance_kinematic(body: &mut Static, inverse_step_seconds: f32) {
        body.advance_kinematic(inverse_step_seconds);
    }
}
