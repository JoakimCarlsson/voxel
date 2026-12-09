//! Per-body solver data and the two integration stages that bracket the
//! constraint stages of a substep.

use std::f32::consts::PI;
use std::ops::Range;

use voxel_math::{Basis, Quat, Vec3};

use crate::body::{Rigid, WorldAccess};
use crate::solver::BodyState;

/// Largest rotation a body may make in one step, a quarter turn of a half
/// circle.
pub const MAX_ROTATION_PER_STEP: f32 = 0.25 * PI;

/// What the solver reads from one active body at the start of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyInput {
    /// World position of the centre of mass.
    pub center: Vec3,
    /// Linear velocity.
    pub linear_velocity: Vec3,
    /// Angular velocity.
    pub angular_velocity: Vec3,
    /// Reciprocal of the mass.
    pub inverse_mass: f32,
    /// Inverse inertia tensor in world space.
    pub inverse_inertia: Basis,
    /// Orientation.
    pub rotation: Quat,
    /// Force accumulated for this step.
    pub applied_force: Vec3,
    /// Torque accumulated for this step.
    pub applied_torque: Vec3,
    /// Force applied every step.
    pub constant_force: Vec3,
    /// Torque applied every step.
    pub constant_torque: Vec3,
    /// Multiplier applied to gravity.
    pub gravity_scale: f32,
    /// Mass in kilograms.
    pub mass: f32,
    /// Linear damping.
    pub linear_damp: f32,
    /// Angular damping.
    pub angular_damp: f32,
}

impl Default for BodyInput {
    /// Returns the inputs of an immovable body at rest at the origin.
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            inverse_mass: 0.0,
            inverse_inertia: Basis::IDENTITY * 0.0,
            rotation: Quat::IDENTITY,
            applied_force: Vec3::ZERO,
            applied_torque: Vec3::ZERO,
            constant_force: Vec3::ZERO,
            constant_torque: Vec3::ZERO,
            gravity_scale: 0.0,
            mass: 0.0,
            linear_damp: 0.0,
            angular_damp: 0.0,
        }
    }
}

impl BodyInput {
    /// Reads the solver inputs of a body whose mass properties are current.
    pub fn from_body(body: &Rigid) -> Self {
        Self {
            center: body.world_center_of_mass(),
            linear_velocity: body.linear_velocity(),
            angular_velocity: body.angular_velocity(),
            inverse_mass: body.inverse_mass(),
            inverse_inertia: *body.inverse_inertia_world(),
            rotation: body.rotation(),
            applied_force: WorldAccess::applied_force(body),
            applied_torque: WorldAccess::applied_torque(body),
            constant_force: body.constant_force(),
            constant_torque: body.constant_torque(),
            gravity_scale: body.gravity_scale(),
            mass: body.mass(),
            linear_damp: body.linear_damp(),
            angular_damp: body.angular_damp(),
        }
    }
}

/// Per-body integration inputs: pose, mass properties, applied loads and
/// damping factors. The default describes an immovable body at the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyProps {
    /// World position of the centre of mass.
    pub center: Vec3,
    /// Reciprocal of the mass.
    pub inverse_mass: f32,
    /// Inverse inertia tensor in world space.
    pub inverse_inertia: Basis,
    /// Orientation.
    pub rotation: Quat,
    /// Total force: applied, constant and gravity.
    pub force: Vec3,
    /// Total torque: applied and constant.
    pub torque: Vec3,
    /// Per-substep linear velocity factor.
    pub linear_damping: f32,
    /// Per-substep angular velocity factor.
    pub angular_damping: f32,
}

impl Default for BodyProps {
    /// Returns an immovable body: zero inverse mass and inertia, no loads.
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            inverse_mass: 0.0,
            inverse_inertia: Basis::IDENTITY * 0.0,
            rotation: Quat::IDENTITY,
            force: Vec3::ZERO,
            torque: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
        }
    }
}

impl BodyProps {
    /// Combines a body's inputs with the step gravity and substep length into
    /// its integration inputs.
    pub fn from_input(input: &BodyInput, gravity: Vec3, h: f32) -> Self {
        Self {
            center: input.center,
            inverse_mass: input.inverse_mass,
            inverse_inertia: input.inverse_inertia,
            rotation: input.rotation,
            force: input.applied_force
                + input.constant_force
                + gravity * (input.gravity_scale * input.mass),
            torque: input.applied_torque + input.constant_torque,
            linear_damping: 1.0 / (1.0 + h * input.linear_damp),
            angular_damping: 1.0 / (1.0 + h * input.angular_damp),
        }
    }
}

/// Builds the state of a body from its inputs.
pub fn body_state_from_input(input: &BodyInput) -> BodyState {
    BodyState {
        velocity: input.linear_velocity,
        angular_velocity: input.angular_velocity,
        ..BodyState::default()
    }
}

/// Applies force and torque to the velocities of the bodies in a range, then
/// damps them. This is the first stage of every substep.
pub fn integrate_velocities(
    states: &mut [BodyState],
    props: &[BodyProps],
    range: Range<usize>,
    h: f32,
) {
    for index in range {
        let state = &mut states[index];
        let body = &props[index];
        state.velocity =
            (state.velocity + body.force * (body.inverse_mass * h)) * body.linear_damping;
        state.angular_velocity = (state.angular_velocity + body.inverse_inertia * body.torque * h)
            * body.angular_damping;
    }
}

/// Clamps the angular speed of the bodies in a range and moves their poses and
/// accumulated deltas by the substep. This is the stage between the biased
/// solve and the relax solve of every substep.
pub fn integrate_positions(
    states: &mut [BodyState],
    props: &mut [BodyProps],
    range: Range<usize>,
    h: f32,
    inv_dt: f32,
) {
    let max_angular_speed = MAX_ROTATION_PER_STEP * inv_dt;
    for index in range {
        let state = &mut states[index];
        let body = &mut props[index];
        let angular_speed = state.angular_velocity.length();
        if angular_speed > max_angular_speed {
            state.angular_velocity *= max_angular_speed / angular_speed;
        }
        let step = state.velocity * h;
        let turn = state.angular_velocity * h;
        body.center += step;
        body.rotation = body.rotation.integrate(turn);
        state.delta_position += step;
        state.delta_rotation = state.delta_rotation.integrate(turn);
    }
}
